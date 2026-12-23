//! Alat yang boleh dipanggil agen beserta tingkat risikonya.
//!
//! Alat T0 dan T1 langsung berjalan. Alat T2 dan T3 hanya membuat usulan: tidak ada jalur di
//! berkas ini yang menjalankan perubahan data atau mengirim email.

use crate::{Ctx, Result};
use chrono::{Duration, NaiveDate};
use gate::{actions::*, Action, Proposal, Tier};
use provider::ToolDef;
use serde::Deserialize;
use serde_json::{json, Value};
use store::{
    attendance, leave,
    metrics::{self, Group, Metric},
    payroll, people, schedule, tasks,
};

#[derive(Debug)]
pub enum Outcome {
    Done(Value),
    Waiting {
        approval_id: i64,
        title: String,
    },
    /// Argumen salah atau aksi tidak masuk akal. Model bisa memperbaikinya.
    Refused(String),
}

struct Spec {
    name: &'static str,
    tier: Tier,
    label: &'static str,
    description: &'static str,
    schema: fn() -> Value,
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

fn date(what: &str) -> Value {
    json!({"type": "string", "description": format!("{what}, format TTTT-BB-HH")})
}

fn employee() -> Value {
    json!({"type": "string", "description": "Kode pegawai, misalnya P-014"})
}

#[rustfmt::skip]
const SPECS: &[Spec] = &[
    Spec { name: "query_metric", tier: Tier::T0, label: "Ambil angka performa",
        description: "Menghitung satu metrik untuk perusahaan, tiap unit, atau tiap pegawai pada rentang tanggal. Hasil diurutkan dari nilai terkecil. kpi_score hanya bermakna per pegawai.",
        schema: || object(json!({
            "metric": {"type": "string", "enum": Metric::ALL},
            "group": {"type": "string", "enum": [Group::Company, Group::Unit, Group::Employee]},
            "from": date("Tanggal awal"), "to": date("Tanggal akhir"),
            "unit": {"type": "string", "description": "Batasi ke satu unit"}}), &["metric", "group", "from", "to"]) },
    Spec { name: "get_attendance", tier: Tier::T0, label: "Baca presensi",
        description: "Daftar presensi pada satu tanggal, bisa disaring menurut status.",
        schema: || object(json!({"date": date("Tanggal"),
            "status": {"type": "string", "enum": ["hadir", "terlambat", "izin", "belum_hadir", "tidak_hadir"]}}), &["date"]) },
    Spec { name: "get_schedule", tier: Tier::T0, label: "Baca jadwal shift",
        description: "Jadwal shift satu unit pada rentang paling lama 14 hari.",
        schema: || object(json!({"unit": {"type": "string"}, "from": date("Tanggal awal"), "to": date("Tanggal akhir")}), &["unit", "from", "to"]) },
    Spec { name: "get_workload", tier: Tier::T0, label: "Baca beban kerja",
        description: "Jam tugas aktif, kapasitas mingguan, dan rata-rata kerumitan tiap pegawai.",
        schema: || object(json!({"unit": {"type": "string", "description": "Batasi ke satu unit"}}), &[]) },
    Spec { name: "get_employee_factors", tier: Tier::T0, label: "Periksa faktor kinerja",
        description: "Komponen KPI satu pegawai, perbandingan dengan rata-rata unitnya dan dengan periode sebelumnya, beserta lembur, tugas alihan, dan beban aktif. Pakai ini untuk mencari kemungkinan sebab.",
        schema: || object(json!({"employee_id": employee(), "from": date("Tanggal awal"), "to": date("Tanggal akhir")}), &["employee_id", "from", "to"]) },
    Spec { name: "get_leave_impact", tier: Tier::T0, label: "Hitung dampak izin",
        description: "Tugas dan shift yang terganggu oleh satu pengajuan izin.",
        schema: || object(json!({"leave_id": {"type": "integer"}}), &["leave_id"]) },
    Spec { name: "run_payroll_checks", tier: Tier::T0, label: "Periksa payroll",
        description: "Kejanggalan pada draf payroll satu bulan.",
        schema: || object(json!({"period": {"type": "string", "description": "Format TTTT-BB"}}), &["period"]) },
    Spec { name: "rank_candidates", tier: Tier::T1, label: "Beri skor kandidat",
        description: "Mengurutkan pegawai yang bisa menerima satu tugas, termasuk alasan kandidat yang gugur.",
        schema: || object(json!({"task_id": {"type": "integer"}}), &["task_id"]) },
    Spec { name: "assign_task", tier: Tier::T2, label: "Usulkan penerima tugas",
        description: "Mengusulkan pengalihan tugas. Perlu persetujuan admin, lalu persetujuan pegawai penerima.",
        schema: || object(json!({"task_id": {"type": "integer"}, "to": employee(),
            "handover": {"type": "string", "description": "Catatan serah terima untuk penerima"},
            "reason": {"type": "string", "description": "Alasan satu kalimat untuk admin"}}), &["task_id", "to", "handover", "reason"]) },
    Spec { name: "change_shift", tier: Tier::T2, label: "Usulkan perubahan shift",
        description: "Mengusulkan perubahan jadwal satu pegawai pada satu hari. shift_id null berarti libur.",
        schema: || object(json!({"employee_id": employee(), "date": date("Tanggal"), "shift_id": {"type": ["integer", "null"]},
            "reason": {"type": "string"}}), &["employee_id", "date", "shift_id", "reason"]) },
    Spec { name: "correct_attendance", tier: Tier::T2, label: "Usulkan koreksi presensi",
        description: "Mengusulkan koreksi jam masuk dan pulang. Jangan menebak jam yang tidak diberikan pengguna.",
        schema: || object(json!({"employee_id": employee(), "date": date("Tanggal"),
            "clock_in": {"type": "string", "description": "JJ:MM"}, "clock_out": {"type": "string", "description": "JJ:MM"},
            "reason": {"type": "string"}}), &["employee_id", "date", "clock_in", "reason"]) },
    Spec { name: "send_email", tier: Tier::T3, label: "Usulkan email",
        description: "Menyiapkan email ke pegawai. Admin memeriksa isinya sebelum terkirim. Tulis {nama_penerima} untuk nama penerima dan jangan menulis nominal gaji.",
        schema: || object(json!({"to": {"type": "array", "items": employee()}, "subject": {"type": "string"}, "body": {"type": "string"},
            "reason": {"type": "string"}}), &["to", "subject", "body", "reason"]) },
];

pub fn definitions() -> Vec<ToolDef> {
    SPECS.iter().map(|s| ToolDef { name: s.name, description: s.description, schema: (s.schema)() }).collect()
}

pub fn tier(name: &str) -> Option<Tier> {
    SPECS.iter().find(|s| s.name == name).map(|s| s.tier)
}

pub fn label(name: &str) -> &'static str {
    SPECS.iter().find(|s| s.name == name).map_or("Alat tidak dikenal", |s| s.label)
}

/// Tabel alat untuk `docs/AGENT_TOOLS.md`.
pub fn markdown() -> String {
    let mut out = String::from("# Alat agen\n\nBerkas ini dibuat dari `crates/agent/src/tools.rs`. Perbarui dengan `UPDATE_DOCS=1 cargo test -p agent`.\n\nT0 membaca, T1 membuat draf, T2 mengubah data, T3 sulit dibatalkan. T2 dan T3 selalu menunggu persetujuan admin. Mengunci payroll dan menyimpan pemetaan skema juga lewat gerbang yang sama, tetapi hanya bisa dimulai admin.\n\n| Alat | Tingkat | Kegunaan |\n|---|---|---|\n");
    for s in SPECS {
        out.push_str(&format!("| `{}` | {:?} | {} |\n", s.name, s.tier, s.description));
    }
    out
}

fn refuse(why: impl Into<String>) -> Result<Outcome> {
    Ok(Outcome::Refused(why.into()))
}

macro_rules! args {
    ($value:expr, { $($field:ident : $ty:ty),* $(,)? }) => {{
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Args { $($field: $ty),* }
        match serde_json::from_value::<Args>($value.clone()) {
            Ok(a) => a,
            Err(e) => return refuse(format!("Argumen tidak valid: {e}")),
        }
    }};
}

pub async fn run(ctx: &Ctx, run_id: i64, name: &str, args: &Value) -> Result<Outcome> {
    let out = execute(ctx, run_id, name, args).await;
    // Kesalahan isi dikembalikan ke model. Kesalahan basis data tetap menghentikan proses.
    match out {
        Err(crate::AgentError::Store(e @ (store::StoreError::Invalid(_) | store::StoreError::NotFound))) => refuse(e.to_string()),
        other => other,
    }
}

async fn execute(ctx: &Ctx, run_id: i64, name: &str, args: &Value) -> Result<Outcome> {
    let (db, now) = (&ctx.db, ctx.now);
    let done = |v: Value| Ok(Outcome::Done(v));
    match name {
        "query_metric" => {
            let a = args!(args, { metric: Metric, group: Group, from: NaiveDate, to: NaiveDate, unit: Option<String> });
            if a.to < a.from || (a.to - a.from).num_days() > 400 {
                return refuse("Rentang tanggal tidak valid.");
            }
            if a.metric == Metric::KpiScore && a.group != Group::Employee {
                return refuse("kpi_score hanya tersedia untuk group employee.");
            }
            let mut stats = metrics::collect(db, a.from, a.to, now).await?;
            if let Some(u) = &a.unit {
                stats.retain(|s| s.unit.eq_ignore_ascii_case(u));
            }
            let mut rows: Vec<(String, f64)> =
                metrics::group(&stats, a.group).into_iter().filter_map(|(k, s)| Some((k, a.metric.value(&s)?))).collect();
            rows.sort_by(|x, y| x.1.total_cmp(&y.1));
            let skipped = if a.metric == Metric::KpiScore { stats.len() - rows.len() } else { 0 };
            done(json!({
                "metric": a.metric, "from": a.from, "to": a.to, "tanpa_nilai_karena_data_kurang": skipped,
                "rows": rows.iter().map(|(k, v)| json!({"key": k, "value": v})).collect::<Vec<_>>(),
            }))
        }
        "get_attendance" => {
            let a = args!(args, { date: NaiveDate, status: Option<String> });
            let list = attendance::log(db, a.date, a.date, now).await?;
            let rows: Vec<Value> = list
                .iter()
                .filter(|e| a.status.as_ref().is_none_or(|s| *s == e.status))
                .map(|e| {
                    json!({"employee_id": e.employee_id, "unit": e.unit, "shift": e.shift, "status": e.status,
                           "clock_in": e.clock_in.map(|t| t.format("%H:%M").to_string())})
                })
                .collect();
            done(json!({"date": a.date, "count": rows.len(), "rows": rows}))
        }
        "get_schedule" => {
            let a = args!(args, { unit: String, from: NaiveDate, to: NaiveDate });
            if !(0..=14).contains(&(a.to - a.from).num_days()) {
                return refuse("Rentang jadwal paling lama 14 hari.");
            }
            let staff: Vec<String> =
                people::all(db).await?.into_iter().filter(|e| e.unit.eq_ignore_ascii_case(&a.unit)).map(|e| e.id).collect();
            let list = schedule::between(db, a.from, a.to).await?;
            let rows: Vec<_> = list.into_iter().filter(|s| staff.contains(&s.employee_id)).collect();
            let shifts: Vec<_> =
                schedule::shifts(db).await?.into_iter().filter(|s| s.unit.eq_ignore_ascii_case(&a.unit)).collect();
            done(json!({"shifts": shifts, "assignments": rows}))
        }
        "get_workload" => {
            let a = args!(args, { unit: Option<String> });
            let loads = tasks::loads(db).await?;
            let mut rows: Vec<_> = people::all(db)
                .await?
                .into_iter()
                .filter(|e| a.unit.as_ref().is_none_or(|u| e.unit.eq_ignore_ascii_case(u)))
                .map(|e| {
                    let l = loads.get(&e.id).copied().unwrap_or_default();
                    let used = (l.hours / e.weekly_capacity * 100.0).round();
                    (used, json!({"employee_id": e.id, "unit": e.unit, "active_hours": l.hours, "capacity_hours": e.weekly_capacity,
                                  "used_percent": used, "tasks": l.tasks, "avg_complexity": (l.avg_complexity * 10.0).round() / 10.0}))
                })
                .collect();
            rows.sort_by(|x, y| x.0.total_cmp(&y.0));
            done(json!({"rows": rows.into_iter().map(|r| r.1).collect::<Vec<_>>()}))
        }
        "get_employee_factors" => {
            let a = args!(args, { employee_id: String, from: NaiveDate, to: NaiveDate });
            done(factors(ctx, &a.employee_id, a.from, a.to).await?)
        }
        "get_leave_impact" => {
            let a = args!(args, { leave_id: i64 });
            let l = leave::get(db, a.leave_id).await?;
            done(serde_json::to_value(crate::leave_flow::impact(ctx, &l).await?)?)
        }
        "run_payroll_checks" => {
            let a = args!(args, { period: String });
            let d = payroll::draft(db, &a.period, now.date_naive()).await?;
            let findings: Vec<Value> = d
                .lines
                .iter()
                .flat_map(|l| {
                    l.findings.iter().map(move |f| json!({"employee_id": l.employee_id, "severity": f.severity, "text": f.text}))
                })
                .collect();
            done(
                json!({"period": d.period, "status": d.status, "blocked": d.blocked, "blocking": d.blocking, "warnings": d.warnings, "findings": findings}),
            )
        }
        "rank_candidates" => {
            let a = args!(args, { task_id: i64 });
            let task = tasks::get(db, a.task_id).await?;
            let ranked = tasks::candidates(db, &task, None, now).await?;
            done(
                json!({"task_id": task.id, "hours": task.hours, "candidates": ranked.iter().filter(|r| r.score.is_some()).collect::<Vec<_>>(),
                        "rejected": ranked.iter().filter(|r| r.score.is_none()).count()}),
            )
        }
        "assign_task" => {
            let a = args!(args, { task_id: i64, to: String, handover: String, reason: String });
            let task = tasks::get(db, a.task_id).await?;
            let ranked = tasks::candidates(db, &task, None, now).await?;
            let Some(pick) = ranked.iter().find(|r| r.employee_id == a.to) else {
                return refuse("Pegawai penerima tidak ditemukan.");
            };
            if let Some(why) = pick.rejection {
                return refuse(format!("Pegawai itu tidak memenuhi syarat: {why:?}."));
            }
            let action =
                AssignTask { task_id: task.id, from: task.owner_id.clone(), to: a.to, score: pick.score, handover: a.handover };
            propose_assignment(ctx, Some(run_id), &action, &task, &a.reason, json!(ranked)).await
        }
        "change_shift" => {
            let a = args!(args, { employee_id: String, date: String, shift_id: Option<i64>, reason: String });
            let action = ChangeShift { employee_id: a.employee_id, date: a.date, shift_id: a.shift_id };
            propose_shift(ctx, Some(run_id), &action, &a.reason).await
        }
        "correct_attendance" => {
            let a = args!(args, { employee_id: String, date: String, clock_in: Option<String>, clock_out: Option<String>, reason: String });
            let action = CorrectAttendance {
                employee_id: a.employee_id,
                date: a.date,
                clock_in: a.clock_in,
                clock_out: a.clock_out,
                note: a.reason,
            };
            propose_correction(ctx, Some(run_id), "agen", &action).await
        }
        "send_email" => {
            let a = args!(args, { to: Vec<String>, subject: String, body: String, reason: String });
            propose_email(ctx, run_id, &SendEmail { to: a.to, subject: a.subject, body: a.body }, &a.reason).await
        }
        _ => refuse("Alat ini tidak tersedia."),
    }
}

/// Alasan untuk penugasan yang dipilih admin sendiri.
pub const MANUAL: &str = "Dipilih langsung oleh admin.";

/// Faktor yang bisa menjelaskan kinerja seorang pegawai. Hanya data, tanpa kesimpulan.
pub async fn factors(ctx: &Ctx, id: &str, from: NaiveDate, to: NaiveDate) -> Result<Value> {
    let who = people::get(&ctx.db, id).await?;
    let length = to - from + Duration::days(1);
    let current = metrics::collect(&ctx.db, from, to, ctx.now).await?;
    let previous = metrics::collect(&ctx.db, from - length, from - Duration::days(1), ctx.now).await?;
    let pick = |list: &[metrics::Stats]| list.iter().find(|s| s.employee_id == id).cloned().unwrap_or_default();
    let peers: Vec<_> = current.iter().filter(|s| s.unit == who.unit && s.employee_id != id).cloned().collect();
    let unit = metrics::group(&peers, Group::Company).remove("perusahaan").unwrap_or_default();
    let n = peers.len().max(1) as f64;
    let one = |x: f64| (x * 10.0).round() / 10.0;
    let kpis: Vec<f64> = peers.iter().filter_map(|s| Some(s.kpi()?.score)).collect();
    let show = |s: &metrics::Stats| {
        json!({
            "kpi": Metric::KpiScore.value(s), "attendance_rate": Metric::AttendanceRate.value(s),
            "punctuality_rate": Metric::PunctualityRate.value(s), "tasks_on_time_rate": Metric::TasksOnTimeRate.value(s),
            "overtime_hours": Metric::OvertimeHours.value(s), "transfers_received": s.transfers_in,
        })
    };
    let me = pick(&current);
    let load = tasks::loads(&ctx.db).await?.get(id).copied().unwrap_or_default();
    Ok(json!({
        "employee_id": id, "unit": who.unit, "from": from, "to": to,
        "current": show(&me),
        "previous": show(&pick(&previous)),
        "unit_average": {
            "kpi": (!kpis.is_empty()).then(|| one(kpis.iter().sum::<f64>() / kpis.len() as f64)),
            "attendance_rate": Metric::AttendanceRate.value(&unit), "punctuality_rate": Metric::PunctualityRate.value(&unit),
            "tasks_on_time_rate": Metric::TasksOnTimeRate.value(&unit),
            "overtime_hours": one(unit.overtime_minutes as f64 / 60.0 / n), "transfers_received": one(unit.transfers_in as f64 / n),
        },
        "active_now": {"hours": load.hours, "capacity_hours": who.weekly_capacity, "avg_complexity": one(load.avg_complexity)},
    }))
}

#[allow(clippy::too_many_arguments)]
async fn submit<A: Action>(
    ctx: &Ctx,
    run_id: Option<i64>,
    by: &str,
    action: &A,
    title: String,
    reason: String,
    before: Value,
    after: Value,
    evidence: Value,
    version: String,
) -> Result<Outcome> {
    let approval_id = ctx
        .gate
        .propose(
            Proposal {
                action,
                title: title.clone(),
                reason,
                before,
                after,
                evidence,
                data_version: version,
                run_id,
                proposed_by: by.into(),
                expires_at: gate::default_expiry(ctx.utc()),
            },
            ctx.utc(),
        )
        .await?;
    Ok(Outcome::Waiting { approval_id, title })
}

pub async fn propose_assignment(
    ctx: &Ctx,
    run_id: Option<i64>,
    a: &AssignTask,
    task: &tasks::Task,
    reason: &str,
    evidence: Value,
) -> Result<Outcome> {
    let to = people::get(&ctx.db, &a.to).await?;
    let version = tasks::version(&ctx.db, a).await?;
    let title = format!("Alihkan \u{201c}{}\u{201d} ke {}", task.title, to.name);
    let by = if reason == MANUAL { &ctx.user_id } else { "agen" };
    submit(ctx, run_id, by, a, title, reason.into(), json!({"pemilik": a.from}), json!({"pemilik": a.to}), evidence, version)
        .await
}

pub async fn propose_shift(ctx: &Ctx, run_id: Option<i64>, a: &ChangeShift, reason: &str) -> Result<Outcome> {
    let who = people::get(&ctx.db, &a.employee_id).await?;
    let conflicts = schedule::check(&ctx.db, a).await?;
    let day: NaiveDate = a.date.parse().unwrap_or_default();
    let shifts = schedule::shifts(&ctx.db).await?;
    if let Some(s) = a.shift_id.and_then(|id| shifts.iter().find(|s| s.id == id)) {
        if s.unit != who.unit {
            return refuse("Shift itu milik unit lain.");
        }
    }
    let name =
        |id: Option<i64>| id.and_then(|id| shifts.iter().find(|s| s.id == id)).map_or("Libur".to_owned(), |s| s.name.clone());
    let before = schedule::shift_on(&ctx.db, &a.employee_id, day).await?.map(|s| s.id);
    let version = schedule::version(&ctx.db, a).await?;
    let title = format!("Ubah shift {} pada {} menjadi {}", who.name, a.date, name(a.shift_id));
    let by = if run_id.is_some() { "agen" } else { &ctx.user_id };
    submit(
        ctx,
        run_id,
        by,
        a,
        title,
        reason.into(),
        json!({"shift": name(before)}),
        json!({"shift": name(a.shift_id)}),
        json!({"bentrok": conflicts}),
        version,
    )
    .await
}

pub async fn propose_correction(ctx: &Ctx, run_id: Option<i64>, by: &str, a: &CorrectAttendance) -> Result<Outcome> {
    attendance::validate(a, ctx.now.date_naive())?;
    let who = people::get(&ctx.db, &a.employee_id).await?;
    let day: NaiveDate = a.date.parse().unwrap_or_default();
    let old = attendance::log(&ctx.db, day, day, ctx.now).await?.into_iter().find(|e| e.employee_id == a.employee_id);
    let hm = |t: Option<chrono::DateTime<chrono::FixedOffset>>| t.map(|t| t.format("%H:%M").to_string());
    let before = old
        .map(|e| json!({"masuk": hm(e.clock_in), "pulang": hm(e.clock_out)}))
        .unwrap_or(json!({"masuk": null, "pulang": null}));
    let version = attendance::version(&ctx.db, a).await?;
    let title = format!("Koreksi presensi {} pada {}", who.name, a.date);
    submit(
        ctx,
        run_id,
        by,
        a,
        title,
        a.note.clone(),
        before,
        json!({"masuk": a.clock_in, "pulang": a.clock_out}),
        json!([]),
        version,
    )
    .await
}

pub async fn propose_email(ctx: &Ctx, run_id: i64, a: &SendEmail, reason: &str) -> Result<Outcome> {
    if a.to.is_empty() || a.subject.trim().is_empty() || a.body.trim().is_empty() {
        return refuse("Penerima, subjek, dan isi email wajib diisi.");
    }
    let mut names = Vec::new();
    for id in &a.to {
        names.push(people::get(&ctx.db, id).await?.name);
    }
    let title = format!("Kirim email \u{201c}{}\u{201d} ke {}", a.subject, names.join(", "));
    submit(ctx, Some(run_id), "agen", a, title, reason.into(), Value::Null, json!(a), json!([]), email_version(a)).await
}

/// Isi email tidak bergantung pada data lain, jadi versinya tetap.
pub fn email_version(_: &SendEmail) -> String {
    "email".into()
}
