//! Metode khusus admin.

use crate::{arg, export, invalid, mailer, staff::ById, staff::ByPeriod, Host, HostError, Mode, Result, Session, Workspace};
use agent::{
    leave_flow, plan, recommend,
    tools::{self, Outcome},
    Ctx,
};
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use domain::score::Weights;
use gate::{actions::*, Action, Approved, Decider, GateError, Proposal};
use provider::{Model, ModelConfig, Msg};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use store::{
    attendance, auth, leave,
    metrics::{self, Group, Metric, Span},
    outbox, payroll, people, runs, schedule, seed, settings, tasks,
};

const HEADLINE: [Metric; 5] =
    [Metric::AttendanceRate, Metric::PunctualityRate, Metric::TasksOnTimeRate, Metric::OvertimeHours, Metric::PayrollCost];

impl Host {
    pub(crate) async fn admin(self: &Arc<Self>, w: &Workspace, me: &Session, method: &str, params: &Value) -> Result<Value> {
        let (db, now) = (&w.db, self.now());
        let today = now.date_naive();
        match method {
            "summary" => {
                #[derive(Deserialize)]
                struct P {
                    span: Span,
                }
                let p: P = arg(params)?;
                let ((from, to), (old_from, old_to)) = metrics::ranges(p.span, today);
                let total =
                    |list: Vec<metrics::Stats>| metrics::group(&list, Group::Company).remove("perusahaan").unwrap_or_default();
                let current = total(metrics::collect(db, from, to, now).await?);
                let previous = total(metrics::collect(db, old_from, old_to, now).await?);
                let entries = attendance::log(db, today, today, now).await?;
                let count = |s: &str| entries.iter().filter(|e| e.status == s).count();
                let ctx = self.ctx(w, &me.employee_id).await?;
                Ok(json!({
                    "from": from, "to": to, "previous_from": old_from, "previous_to": old_to,
                    "metrics": HEADLINE.iter().map(|m| json!({"metric": m, "value": m.value(&current), "previous": m.value(&previous)})).collect::<Vec<_>>(),
                    "attendance": {"hadir": count("hadir"), "terlambat": count("terlambat"), "izin": count("izin"), "belum_hadir": count("belum_hadir")},
                    "entries": entries,
                    "advice": recommend::today(&ctx).await?,
                    "waiting": w.gate.list(true, 100).await?.len() + leave::list(db, None).await?.iter().filter(|l| l.status == "menunggu").count(),
                    "updated": now,
                    "model": ctx.model_label,
                }))
            }
            "attendance.log" => {
                let p: Range = arg(params)?;
                p.check(92)?;
                Ok(json!(attendance::log(db, p.from, p.to, now).await?))
            }
            "attendance.export" => {
                let p: Range = arg(params)?;
                p.check(366)?;
                let entries = attendance::log(db, p.from, p.to, now).await?;
                Ok(json!(export::attendance_csv(self, &entries, &format!("presensi-{}-{}.csv", p.from, p.to))?))
            }
            "attendance.correct" => {
                let action: CorrectAttendance = arg(params)?;
                let ctx = self.ctx(w, &me.employee_id).await?;
                let id = waiting(tools::propose_correction(&ctx, None, &me.employee_id, &action).await?)?;
                let by = self.decider(w, me, None).await?;
                let ok = self.direct::<CorrectAttendance>(w, &by, id, &attendance::version(db, &action).await?).await?;
                self.settle(w, id, attendance::correct(db, ok, now.date_naive()).await).await?;
                Ok(Value::Null)
            }
            "leave.list" => {
                let ctx = self.ctx(w, &me.employee_id).await?;
                let mut out = Vec::new();
                for l in leave::list(db, None).await? {
                    let impact = if l.status == "menunggu" { Some(leave_flow::impact(&ctx, &l).await?) } else { None };
                    out.push(json!({"leave": l, "impact": impact}));
                }
                Ok(json!(out))
            }
            "leave.impact" => {
                let ctx = self.ctx(w, &me.employee_id).await?;
                Ok(json!(leave_flow::impact(&ctx, &leave::get(db, arg::<ById>(params)?.id).await?).await?))
            }
            "leave.decide" => {
                #[derive(Deserialize)]
                struct P {
                    id: i64,
                    approve: bool,
                    #[serde(default)]
                    note: String,
                }
                let p: P = arg(params)?;
                let l = leave::decide(db, p.id, p.approve, &me.employee_id, &p.note, now.to_utc()).await?;
                let word = if p.approve { "izin_disetujui" } else { "izin_ditolak" };
                self.record(w, &me.employee_id, word, &format!("izin:{}", l.id), &p.note).await?;
                if p.approve {
                    let ctx = self.ctx(w, &me.employee_id).await?;
                    self.follow_up(ctx.model.is_some(), async move { leave_flow::start(&ctx, &l).await.map(|_| ()) }).await?;
                }
                Ok(Value::Null)
            }
            "approval.list" => Ok(json!({"waiting": w.gate.list(true, 100).await?, "recent": w.gate.list(false, 40).await?})),
            "approval.decide" => self.decide(w, me, arg(params)?).await,
            "agent.ask" => {
                #[derive(Deserialize)]
                struct P {
                    question: String,
                }
                let question = arg::<P>(params)?.question.trim().to_owned();
                if question.is_empty() || question.chars().count() > 1000 {
                    return invalid("Tulis pertanyaan paling banyak 1.000 huruf.");
                }
                let ctx = self.ctx(w, &me.employee_id).await?;
                if ctx.model.is_none() {
                    return Ok(json!(plan::answer(&ctx, &question).await?));
                }
                let id = agent::chat::start(&ctx, &question).await?;
                self.follow_up(true, async move { agent::chat::advance(&ctx, id).await }).await?;
                Ok(json!(id))
            }
            "agent.runs" => {
                let mut list = runs::list(db, 60).await?;
                for r in &mut list {
                    self.unmask(w, r).await?;
                }
                Ok(json!(list))
            }
            "agent.run" => {
                let id = arg::<ById>(params)?.id;
                let mut run = runs::get(db, id).await?;
                self.unmask(w, &mut run).await?;
                Ok(json!({"run": run, "steps": runs::steps(db, id).await?}))
            }
            "agent.stop" => {
                let id = arg::<ById>(params)?.id;
                let run = runs::get(db, id).await?;
                if ["selesai", "gagal", "dihentikan"].contains(&run.status.as_str()) {
                    return invalid("Proses ini sudah berhenti.");
                }
                runs::set_status(db, id, "dihentikan", Some(&json!({"text": "Dihentikan oleh admin."})), now.to_utc()).await?;
                for a in w.gate.list(true, 200).await?.into_iter().filter(|a| a.run_id == Some(id)) {
                    w.gate.withdraw(a.id, "Proses agen dihentikan admin.", now.to_utc()).await?;
                    if let Some(s) = runs::step_for_approval(db, a.id).await? {
                        runs::finish_step(db, s, "ditarik", None).await?;
                    }
                }
                Ok(Value::Null)
            }
            "audit.list" => {
                let rows: Vec<(i64, String, String, String, String, String)> =
                    sqlx::query_as("SELECT id, at, actor, action, object, detail FROM audit_log ORDER BY id DESC LIMIT 200")
                        .fetch_all(db)
                        .await
                        .map_err(store::StoreError::from)?;
                let entries: Vec<_> = rows
                    .into_iter()
                    .map(|(id, at, actor, action, object, detail)| gate::AuditEntry { id, at, actor, action, object, detail })
                    .collect();
                let check = gate::verify_audit(db).await.map_err(store::StoreError::from)?;
                Ok(json!({"entries": entries, "intact": check.is_ok(), "broken_at": check.err().map(|b| b.id)}))
            }
            "payroll.draft" => {
                let p: ByPeriod = arg(params)?;
                Ok(json!(payroll::draft(db, &p.period, today).await?))
            }
            "payroll.set_ptkp" => {
                #[derive(Deserialize)]
                struct P {
                    employee_id: String,
                    ptkp: String,
                }
                let p: P = arg(params)?;
                payroll::set_ptkp(db, &p.employee_id, &p.ptkp).await?;
                self.record(w, &me.employee_id, "ptkp_diubah", &p.employee_id, &p.ptkp).await?;
                Ok(Value::Null)
            }
            "payroll.lock" => {
                #[derive(Deserialize)]
                struct P {
                    period: String,
                    pin: String,
                }
                let p: P = arg(params)?;
                let draft = payroll::draft(db, &p.period, today).await?;
                payroll::check_lockable(&draft)?;
                let by = self.decider(w, me, Some(&p.pin)).await?;
                if !by.pin_verified {
                    return Err(GateError::PinRequired.into());
                }
                let action = LockPayroll { period: p.period.clone() };
                let version = payroll::version(db, &p.period, today).await?;
                let total: i64 = draft.lines.iter().filter_map(|l| l.slip.as_ref()).map(|s| s.net_pay).sum();
                let id = self
                    .file(
                        w,
                        me,
                        &action,
                        format!("Kunci payroll {}", p.period),
                        json!({"status": "draf"}),
                        json!({"status": "terkunci", "pegawai": draft.lines.len(), "total_diterima": total}),
                        &version,
                    )
                    .await?;
                let ok = self.direct::<LockPayroll>(w, &by, id, &version).await?;
                let n = self.settle(w, id, payroll::lock(db, ok, &me.employee_id, today, now.to_utc()).await).await?;
                Ok(json!(n))
            }
            "schedule.week" => {
                #[derive(Deserialize)]
                struct P {
                    date: NaiveDate,
                }
                let (from, to) = schedule::week_of(arg::<P>(params)?.date);
                let mut days_off = Vec::new();
                for e in people::all(db).await? {
                    for d in leave::days_off(db, &e.id, from, to).await? {
                        days_off.push(json!({"employee_id": e.id, "date": d}));
                    }
                }
                Ok(
                    json!({"from": from, "to": to, "shifts": schedule::shifts(db).await?, "assignments": schedule::between(db, from, to).await?, "leaves": days_off}),
                )
            }
            "schedule.check" => Ok(json!(schedule::check(db, &arg(params)?).await?)),
            "schedule.change" => {
                #[derive(Deserialize)]
                struct P {
                    change: ChangeShift,
                    #[serde(default)]
                    confirm: bool,
                }
                let p: P = arg(params)?;
                let conflicts = schedule::check(db, &p.change).await?;
                if !conflicts.is_empty() && !p.confirm {
                    return Ok(json!({"saved": false, "conflicts": conflicts}));
                }
                let ctx = self.ctx(w, &me.employee_id).await?;
                let id = waiting(tools::propose_shift(&ctx, None, &p.change, "Diubah langsung oleh admin.").await?)?;
                let by = self.decider(w, me, None).await?;
                let ok = self.direct::<ChangeShift>(w, &by, id, &schedule::version(db, &p.change).await?).await?;
                self.settle(w, id, schedule::apply(db, ok).await).await?;
                Ok(json!({"saved": true, "conflicts": conflicts}))
            }
            "shift.create" => {
                #[derive(Deserialize)]
                struct P {
                    name: String,
                    unit: String,
                    start: NaiveTime,
                    end: NaiveTime,
                    min_staff: i64,
                }
                let p: P = arg(params)?;
                if p.name.trim().is_empty() || p.unit.trim().is_empty() || p.start == p.end || !(0..=500).contains(&p.min_staff) {
                    return invalid("Lengkapi nama, unit, jam, dan jumlah minimum orang.");
                }
                sqlx::query("INSERT INTO shift (name, unit, start, end, min_staff) VALUES (?,?,?,?,?)")
                    .bind(p.name.trim())
                    .bind(p.unit.trim())
                    .bind(p.start)
                    .bind(p.end)
                    .bind(p.min_staff)
                    .execute(db)
                    .await
                    .map_err(store::StoreError::from)?;
                Ok(Value::Null)
            }
            "holiday.list" => Ok(json!(schedule::holidays(db).await?)),
            "holiday.save" | "holiday.delete" => {
                #[derive(Deserialize)]
                struct P {
                    date: NaiveDate,
                    #[serde(default)]
                    name: String,
                }
                let p: P = arg(params)?;
                let name = (method == "holiday.save").then_some(p.name.as_str());
                schedule::set_holiday(db, p.date, name).await?;
                self.record(w, &me.employee_id, "hari_libur_diubah", &p.date.to_string(), name.unwrap_or("dihapus")).await?;
                Ok(Value::Null)
            }
            "overtime.save" => {
                #[derive(Deserialize)]
                struct P {
                    employee_id: String,
                    date: NaiveDate,
                    minutes: i64,
                    reason: String,
                }
                let p: P = arg(params)?;
                people::get(db, &p.employee_id).await?;
                if !(0..=600).contains(&p.minutes) || p.date > today {
                    return invalid("Lembur harus 0 sampai 600 menit dan tidak di masa depan.");
                }
                if payroll::is_locked(db, &p.date.format("%Y-%m").to_string()).await? {
                    return invalid("Periode payroll tanggal itu sudah dikunci.");
                }
                sqlx::query("INSERT INTO overtime (employee_id, date, minutes, reason) VALUES (?,?,?,?) ON CONFLICT (employee_id, date) DO UPDATE SET minutes=excluded.minutes, reason=excluded.reason")
                    .bind(&p.employee_id)
                    .bind(p.date)
                    .bind(p.minutes)
                    .bind(p.reason.trim())
                    .execute(db)
                    .await
                    .map_err(store::StoreError::from)?;
                self.record(
                    w,
                    &me.employee_id,
                    "lembur_dicatat",
                    &p.employee_id,
                    &format!("{} menit pada {}", p.minutes, p.date),
                )
                .await?;
                Ok(Value::Null)
            }
            "task.list" => Ok(
                json!({"tasks": tasks::active(db, None).await?, "loads": tasks::loads(db).await?, "transfers": tasks::transfers(db, None, false).await?}),
            ),
            "task.create" => {
                #[derive(Deserialize)]
                struct P {
                    title: String,
                    #[serde(default)]
                    description: String,
                    owner_id: String,
                    hours: f64,
                    complexity: i64,
                    required_skill: Option<String>,
                    due: DateTime<Utc>,
                }
                let p: P = arg(params)?;
                let new = tasks::NewTask {
                    title: &p.title,
                    description: &p.description,
                    owner_id: &p.owner_id,
                    hours: p.hours,
                    complexity: p.complexity,
                    required_skill: p.required_skill.as_deref(),
                    support_skills: &[],
                    due: p.due,
                };
                Ok(json!(tasks::create(db, &new).await?))
            }
            "task.candidates" => {
                let t = tasks::get(db, arg::<ById>(params)?.id).await?;
                Ok(json!(tasks::candidates(db, &t, None, now).await?))
            }
            "task.offer" => {
                #[derive(Deserialize)]
                struct P {
                    task_id: i64,
                    to: String,
                    #[serde(default)]
                    handover: String,
                    run_id: Option<i64>,
                }
                let p: P = arg(params)?;
                let task = tasks::get(db, p.task_id).await?;
                let handover = if p.handover.trim().is_empty() { task.progress.clone() } else { p.handover };
                let action = AssignTask { task_id: task.id, from: task.owner_id.clone(), to: p.to, score: None, handover };
                let ctx = self.ctx(w, &me.employee_id).await?;
                let id = waiting(tools::propose_assignment(&ctx, p.run_id, &action, &task, tools::MANUAL, json!([])).await?)?;
                let by = self.decider(w, me, None).await?;
                let ok = self.direct::<AssignTask>(w, &by, id, &tasks::version(db, &action).await?).await?;
                match p.run_id {
                    Some(run) => {
                        leave_flow::resolve_manually(&ctx, run, task.id).await?;
                        leave_flow::on_assignment(&ctx, run, ok).await?;
                    }
                    None => {
                        self.settle(w, id, tasks::offer(db, ok, None, None, now.to_utc()).await).await?;
                    }
                }
                Ok(Value::Null)
            }
            "mail.list" => Ok(json!(outbox::list(db, 60).await?)),
            "employee.list" => Ok(json!({"employees": people::all(db).await?, "accounts": accounts(w).await?})),
            "employee.save" => {
                let mut e: people::Employee = arg(params)?;
                e.id = e.id.trim().to_owned();
                if e.id.is_empty()
                    || e.name.trim().is_empty()
                    || e.unit.trim().is_empty()
                    || e.base_wage < 0
                    || e.fixed_allowance < 0
                    || e.weekly_capacity <= 0.0
                {
                    return invalid("Lengkapi kode, nama, unit, upah, dan kapasitas jam.");
                }
                if let Some(p) = &e.ptkp {
                    p.parse::<domain::tax::Ptkp>().map_err(|x| HostError::Invalid(x.to_string()))?;
                }
                people::upsert(db, &e).await?;
                sqlx::query(
                    "UPDATE employee SET skills=?, weekly_capacity=?, supervisor_id=?, work_type=?, jkk_bps=? WHERE id=?",
                )
                .bind(serde_json::to_string(&e.skills)?)
                .bind(e.weekly_capacity)
                .bind(&e.supervisor_id)
                .bind(&e.work_type)
                .bind(e.jkk_bps)
                .bind(&e.id)
                .execute(db)
                .await
                .map_err(store::StoreError::from)?;
                self.record(w, &me.employee_id, "pegawai_disimpan", &e.id, "").await?;
                Ok(Value::Null)
            }
            "account.create" => {
                #[derive(Deserialize)]
                struct P {
                    employee_id: String,
                    username: String,
                    password: String,
                }
                let p: P = arg(params)?;
                if p.username.trim().len() < 3 || p.password.chars().count() < 8 {
                    return invalid("Nama pengguna paling sedikit 3 huruf dan kata sandi paling sedikit 8 karakter.");
                }
                auth::create(db, &p.employee_id, &p.username.trim().to_lowercase(), "staf", &auth::hash(&p.password)?, None)
                    .await
                    .map_err(|_| {
                        HostError::Invalid("Pegawai ini sudah punya akun, atau nama penggunanya sudah dipakai.".into())
                    })?;
                self.record(w, &me.employee_id, "akun_dibuat", &p.employee_id, p.username.trim()).await?;
                Ok(Value::Null)
            }
            "settings.get" => {
                let model: ModelConfig = settings::get(db, "model").await?.unwrap_or_default();
                Ok(json!({
                    "mode": w.mode, "folder": self.dir(),
                    "model": model, "model_remote": model.is_remote(), "model_has_key": self.secrets().get("model").is_some(),
                    "smtp": settings::get::<mailer::Smtp>(db, "smtp").await?, "smtp_has_password": self.secrets().get("smtp").is_some(),
                    "weights": tasks::weights(db).await?,
                    "company_db": settings::get::<connector::Config>(db, "company_db").await?,
                    "mapping": {"employee": settings::get::<Value>(db, "mapping.employee").await?, "attendance": settings::get::<Value>(db, "mapping.attendance").await?},
                }))
            }
            "settings.model" => {
                #[derive(Deserialize)]
                struct P {
                    config: ModelConfig,
                    key: Option<String>,
                }
                let p: P = arg(params)?;
                p.config.check_max_tokens()?;
                if let Some(key) = p.key.filter(|k| !k.trim().is_empty()) {
                    self.secrets().set("model", key.trim()).map_err(HostError::Invalid)?;
                }
                if p.config != ModelConfig::Off {
                    Model::connect(&p.config, self.secrets().get("model"))?;
                }
                settings::set(db, "model", &p.config).await?;
                self.record(w, &me.employee_id, "model_diubah", "pengaturan", &p.config.label()).await?;
                Ok(Value::Null)
            }
            "settings.model_test" => {
                let config: ModelConfig = settings::get(db, "model").await?.unwrap_or_default();
                let model = Model::connect(&config, self.secrets().get("model"))?;
                let start = std::time::Instant::now();
                let ask = [Msg::User { text: "Panggil alat get_workload untuk unit Gudang.".into() }];
                let reply = model.chat("Kamu menguji sambungan. Panggil alat yang diminta.", &ask, &tools::definitions()).await?;
                let used =
                    matches!(&reply.message, Msg::Assistant { calls, .. } if calls.iter().any(|c| c.name == "get_workload"));
                Ok(json!({"seconds": start.elapsed().as_secs_f64(), "tool_called": used}))
            }
            "settings.ollama_models" => {
                #[derive(Deserialize)]
                struct P {
                    url: String,
                }
                Ok(json!(provider::ollama_models(&arg::<P>(params)?.url).await?))
            }
            "settings.smtp" => {
                #[derive(Deserialize)]
                struct P {
                    config: mailer::Smtp,
                    password: Option<String>,
                }
                let p: P = arg(params)?;
                let password = p.password.filter(|s| !s.is_empty()).or_else(|| self.secrets().get("smtp")).unwrap_or_default();
                mailer::test(&p.config, password.clone()).await?;
                self.secrets().set("smtp", &password).map_err(HostError::Invalid)?;
                settings::set(db, "smtp", &p.config).await?;
                self.record(w, &me.employee_id, "smtp_diubah", "pengaturan", &p.config.host).await?;
                Ok(Value::Null)
            }
            "settings.weights" => {
                let weights: Weights = arg(params)?;
                if !weights.is_valid() {
                    return invalid("Jumlah ketiga bobot harus 100%.");
                }
                settings::set(db, "score_weights", &weights).await?;
                self.record(w, &me.employee_id, "bobot_diubah", "pengaturan", &json!(weights).to_string()).await?;
                Ok(Value::Null)
            }
            "company_db.connect" | "company_db.sample" | "company_db.save_mapping" | "company_db.sync" => {
                self.company_db(w, me, method, params).await
            }
            "demo.simulate_leave" => {
                if w.mode != Mode::Demo {
                    return Err(HostError::Forbidden);
                }
                let id = leave::request(
                    db,
                    seed::DEMO_ABSENTEE,
                    "sakit",
                    today,
                    today + Duration::days(1),
                    "Sakit mendadak (simulasi)",
                    now.to_utc(),
                )
                .await
                .map_err(|_| HostError::Invalid("Rani sudah punya pengajuan izin hari ini. Lihat halaman Persetujuan.".into()))?;
                Ok(json!(id))
            }
            _ => Err(HostError::Forbidden),
        }
    }

    /// Menyimpan usulan yang dibuat admin sendiri.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn file<A: Action>(
        &self,
        w: &Workspace,
        me: &Session,
        action: &A,
        title: String,
        before: Value,
        after: Value,
        version: &str,
    ) -> Result<i64> {
        let now = self.now().to_utc();
        let p = Proposal {
            action,
            title,
            reason: "Dimulai langsung oleh admin.".into(),
            before,
            after,
            evidence: json!([]),
            data_version: version.into(),
            run_id: None,
            proposed_by: me.employee_id.clone(),
            expires_at: gate::default_expiry(now),
        };
        Ok(w.gate.propose(p, now).await?)
    }

    /// Menandai persetujuan gagal bila aksinya ternyata tidak bisa dijalankan.
    pub(crate) async fn settle<T>(&self, w: &Workspace, id: i64, outcome: store::Result<T>) -> Result<T> {
        if let Err(e) = &outcome {
            w.gate.mark_failed(id, &e.to_string(), self.now().to_utc()).await?;
        }
        Ok(outcome?)
    }

    pub(crate) async fn record(&self, w: &Workspace, actor: &str, action: &str, object: &str, detail: &str) -> Result<()> {
        let mut tx = w.db.begin().await.map_err(store::StoreError::from)?;
        gate::audit(&mut tx, self.now().to_utc(), actor, action, object, detail).await.map_err(store::StoreError::from)?;
        tx.commit().await.map_err(store::StoreError::from)?;
        Ok(())
    }

    async fn decide(self: &Arc<Self>, w: &Workspace, me: &Session, d: Decision) -> Result<Value> {
        let a = w.gate.get(d.id).await?;
        let by = self.decider(w, me, d.pin.as_deref()).await?;
        let now = self.now().to_utc();
        if !d.approve {
            w.gate.reject(d.id, &by, &d.reason, now).await?;
            self.after_rejection(w, d.id, &d.reason).await?;
            return Ok(json!({"status": "ditolak"}));
        }
        let ctx = self.ctx(w, &me.employee_id).await?;
        let done = self.execute(w, me, &ctx, &a, &by, d.edited).await;
        if let Err(HostError::Gate(GateError::Stale)) = done {
            // Data berubah: agen menyusun usulan baru, bukan menjalankan yang lama.
            if let Some(run) = a.run_id {
                if runs::get(&w.db, run).await?.kind == "izin" {
                    leave_flow::on_stale(&ctx, run, a.id).await?;
                } else {
                    self.resume(ctx, run, a.id, json!({"status": "batal", "alasan": "data berubah, buat usulan baru"}), true)
                        .await?;
                }
            }
            return Ok(json!({"status": "usang"}));
        }
        done?;
        Ok(json!({"status": "dijalankan"}))
    }

    async fn resume(self: &Arc<Self>, ctx: Ctx, run: i64, approval: i64, result: Value, is_error: bool) -> Result<()> {
        if let Some(step) = runs::step_for_approval(&ctx.db, approval).await? {
            runs::finish_step(&ctx.db, step, if is_error { "usang" } else { "disetujui" }, None).await?;
        }
        self.follow_up(ctx.model.is_some(), async move { agent::chat::resume(&ctx, run, approval, &result, is_error).await })
            .await
    }

    async fn execute(
        self: &Arc<Self>,
        w: &Workspace,
        me: &Session,
        ctx: &Ctx,
        a: &gate::Approval,
        by: &Decider,
        edited: Option<Value>,
    ) -> Result<()> {
        let (db, now) = (&w.db, self.now());
        let leave_run = match a.run_id {
            Some(id) if runs::get(db, id).await?.kind == "izin" => Some(id),
            _ => None,
        };
        let result = match a.tool.as_str() {
            AssignTask::TOOL => {
                let (old, new) = parse::<AssignTask>(&a.args, edited)?;
                if let Some(n) = &new {
                    if (n.task_id, &n.from) != (old.task_id, &old.from) {
                        return invalid("Hanya penerima dan catatan serah terima yang bisa diubah.");
                    }
                }
                let ok = self.approve(w, by, a.id, &old, new, |x| async move { Ok(tasks::version(db, &x).await?) }).await?;
                if let Some(run) = leave_run {
                    leave_flow::on_assignment(ctx, run, ok).await?;
                    return Ok(());
                }
                let t = self.settle(w, a.id, tasks::offer(db, ok, None, a.run_id, now.to_utc()).await).await?;
                json!({"status": "ditawarkan ke pegawai, menunggu jawabannya", "transfer_id": t.id})
            }
            ChangeShift::TOOL => {
                let (old, new) = parse::<ChangeShift>(&a.args, edited)?;
                let ok = self.approve(w, by, a.id, &old, new, |x| async move { Ok(schedule::version(db, &x).await?) }).await?;
                self.settle(w, a.id, schedule::apply(db, ok).await).await?;
                json!({"status": "jadwal diubah"})
            }
            CorrectAttendance::TOOL => {
                let (old, new) = parse::<CorrectAttendance>(&a.args, edited)?;
                let ok = self.approve(w, by, a.id, &old, new, |x| async move { Ok(attendance::version(db, &x).await?) }).await?;
                self.settle(w, a.id, attendance::correct(db, ok, now.date_naive()).await).await?;
                json!({"status": "presensi dikoreksi"})
            }
            SendEmail::TOOL => {
                let (old, new) = parse::<SendEmail>(&a.args, edited)?;
                let ok = self.approve(w, by, a.id, &old, new, |x| async move { Ok(tools::email_version(&x)) }).await?;
                self.settle(w, a.id, outbox::enqueue(db, ok, now.to_utc()).await).await?;
                mailer::flush(self, w).await?;
                if let Some(run) = leave_run {
                    leave_flow::on_email(ctx, run, a.id).await?;
                    return Ok(());
                }
                json!({"status": "email masuk antrean kirim"})
            }
            other => return invalid(format!("Usulan {other} tidak bisa diputuskan dari sini. ({})", me.name)),
        };
        if let Some(run) = a.run_id {
            self.resume(ctx.clone(), run, a.id, result, false).await?;
        }
        Ok(())
    }

    /// Menyetujui lalu langsung menukar persetujuan, dengan versi data dihitung ulang di antaranya.
    async fn approve<A, V, F>(
        &self,
        w: &Workspace,
        by: &Decider,
        id: i64,
        old: &A,
        new: Option<A>,
        version: V,
    ) -> Result<Approved<A>>
    where
        A: Action + Clone,
        V: Fn(A) -> F,
        F: std::future::Future<Output = Result<String>>,
    {
        let now = self.now().to_utc();
        let current = version(new.clone().unwrap_or_else(|| old.clone())).await?;
        let edited = new.as_ref().map(|n| (n, current.as_str()));
        w.gate.approve(id, by, edited, now).await?;
        Ok(w.gate.redeem::<A>(id, &current, now).await?)
    }
}

fn parse<A: Action>(args: &Value, edited: Option<Value>) -> Result<(A, Option<A>)> {
    Ok((serde_json::from_value(args.clone())?, edited.map(serde_json::from_value).transpose()?))
}

fn waiting(o: Outcome) -> Result<i64> {
    match o {
        Outcome::Waiting { approval_id, .. } => Ok(approval_id),
        Outcome::Refused(why) => invalid(why),
        Outcome::Done(_) => invalid("Usulan tidak dibuat."),
    }
}

async fn accounts(w: &Workspace) -> Result<Vec<Value>> {
    let rows: Vec<(String, String, String)> = sqlx::query_as("SELECT employee_id, username, role FROM user_account")
        .fetch_all(&w.db)
        .await
        .map_err(store::StoreError::from)?;
    Ok(rows.into_iter().map(|(id, username, role)| json!({"employee_id": id, "username": username, "role": role})).collect())
}

#[derive(Deserialize)]
struct Decision {
    id: i64,
    approve: bool,
    #[serde(default)]
    reason: String,
    pin: Option<String>,
    edited: Option<Value>,
}

#[derive(Deserialize)]
struct Range {
    from: NaiveDate,
    to: NaiveDate,
}

impl Range {
    fn check(&self, max: i64) -> Result<()> {
        if self.to < self.from || (self.to - self.from).num_days() > max {
            return invalid(format!("Rentang tanggal harus berurutan dan paling lama {max} hari."));
        }
        Ok(())
    }
}
