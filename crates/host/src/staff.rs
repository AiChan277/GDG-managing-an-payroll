//! Metode untuk pegawai yang sudah masuk. Pemilik data selalu diambil dari sesi, tidak pernah dari parameter.

use crate::{arg, invalid, payslip_pdf, Host, HostError, Mode, Result, Session, Workspace};
use agent::tools::{self, Outcome};
use chrono::{Datelike, Duration, NaiveDate};
use domain::{payroll::Payslip, rules::rupiah};
use gate::actions::CorrectAttendance;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use store::{
    attendance, leave,
    metrics::{self, Span},
    payroll, people, schedule, tasks,
};

impl Host {
    pub(crate) async fn staff(
        self: &Arc<Self>,
        w: &Workspace,
        me: &Session,
        window: &str,
        method: &str,
        params: &Value,
    ) -> Result<Value> {
        let (db, now) = (&w.db, self.now());
        let today = now.date_naive();
        match method {
            "auth.logout" => {
                self.sign_out(window);
                Ok(Value::Null)
            }
            "directory" => Ok(json!(people::directory(db).await?)),
            "me.home" => {
                let entry = attendance::log(db, today, today, now).await?.into_iter().find(|e| e.employee_id == me.employee_id);
                let shift = schedule::shift_on(db, &me.employee_id, today).await?;
                let (monday, sunday) = schedule::week_of(today);
                let shifts = schedule::shifts(db).await?;
                let week = schedule::between(db, monday, sunday + Duration::days(7)).await?;
                let mine: Vec<_> = week.iter().filter(|a| a.employee_id == me.employee_id).collect();
                let mut offers = Vec::new();
                for t in tasks::transfers(db, Some(&me.employee_id), true).await? {
                    offers.push(json!({"offer": t, "task": tasks::get(db, t.task_id).await?}));
                }
                let first = today.with_day(1).unwrap_or(today);
                let last_month = metrics::collect(db, first - chrono::Months::new(1), first - Duration::days(1), now).await?;
                let kpi = last_month.iter().find(|s| s.employee_id == me.employee_id).and_then(|s| s.kpi());
                Ok(json!({
                    "session": me,
                    "today": today,
                    "attendance": entry,
                    "shift": shift,
                    "week": mine.iter().filter_map(|a| shifts.iter().find(|s| s.id == a.shift_id).map(|s| json!({"date": a.date, "shift": s}))).collect::<Vec<_>>(),
                    "tasks": tasks::active(db, Some(&me.employee_id)).await?,
                    "done": tasks::recent_done(db, &me.employee_id, 5).await?,
                    "offers": offers,
                    "leaves": leave::list(db, Some(&me.employee_id)).await?,
                    "leave_left": leave::remaining(db, &me.employee_id, today).await?,
                    "kpi": kpi,
                }))
            }
            "me.clock" => Ok(json!(attendance::clock(db, &me.employee_id, now).await?)),
            "me.request_leave" => {
                #[derive(Deserialize)]
                struct P {
                    kind: String,
                    start: NaiveDate,
                    end: NaiveDate,
                    reason: String,
                }
                let p: P = arg(params)?;
                if p.start < today - Duration::days(7) {
                    return invalid("Izin paling lama diajukan 7 hari setelah tanggalnya.");
                }
                Ok(json!(leave::request(db, &me.employee_id, &p.kind, p.start, p.end, &p.reason, now.to_utc()).await?))
            }
            "me.request_correction" => {
                #[derive(Deserialize)]
                struct P {
                    date: String,
                    clock_in: Option<String>,
                    clock_out: Option<String>,
                    note: String,
                }
                let p: P = arg(params)?;
                let action = CorrectAttendance {
                    employee_id: me.employee_id.clone(),
                    date: p.date,
                    clock_in: p.clock_in.filter(|s| !s.is_empty()),
                    clock_out: p.clock_out.filter(|s| !s.is_empty()),
                    note: p.note,
                };
                let ctx = self.ctx(w, &me.employee_id).await?;
                match tools::propose_correction(&ctx, None, &me.employee_id, &action).await? {
                    Outcome::Waiting { approval_id, .. } => Ok(json!(approval_id)),
                    Outcome::Refused(why) => invalid(why),
                    Outcome::Done(_) => Ok(Value::Null),
                }
            }
            "me.answer_offer" => {
                #[derive(Deserialize)]
                struct P {
                    id: i64,
                    accept: bool,
                    #[serde(default)]
                    reason: String,
                }
                let p: P = arg(params)?;
                let t = tasks::answer(db, p.id, &me.employee_id, p.accept, &p.reason, now.to_utc()).await?;
                let ctx = self.ctx(w, "sistem").await?;
                let status = t.status.clone();
                self.follow_up(ctx.model.is_some(), async move { agent::leave_flow::on_answer(&ctx, &t).await }).await?;
                Ok(json!(status))
            }
            "me.task_progress" => {
                #[derive(Deserialize)]
                struct P {
                    id: i64,
                    progress: String,
                }
                let p: P = arg(params)?;
                tasks::set_progress(db, p.id, &me.employee_id, &p.progress).await?;
                Ok(Value::Null)
            }
            "me.task_complete" => {
                tasks::complete(db, arg::<ById>(params)?.id, &me.employee_id, now.to_utc()).await?;
                Ok(Value::Null)
            }
            "me.payslips" => {
                let list = payroll::slips_of(db, &me.employee_id).await?;
                Ok(json!(list.into_iter().map(|(period, slip)| json!({"period": period, "slip": slip})).collect::<Vec<_>>()))
            }
            "me.payslip_explain" => {
                let p: ByPeriod = arg(params)?;
                let current =
                    payroll::slip(db, &p.period, &me.employee_id).await?.ok_or(HostError::Store(store::StoreError::NotFound))?;
                let before = (payroll::first_day(&p.period)? - chrono::Months::new(1)).format("%Y-%m").to_string();
                let previous = payroll::slip(db, &before, &me.employee_id).await?;
                Ok(json!(explain(&current, previous.as_ref())))
            }
            "me.payslip_pdf" => {
                let p: ByPeriod = arg(params)?;
                let month = domain::text::month(payroll::first_day(&p.period)?);
                let slip =
                    payroll::slip(db, &p.period, &me.employee_id).await?.ok_or(HostError::Store(store::StoreError::NotFound))?;
                let e = people::get(db, &me.employee_id).await?;
                let bytes = payslip_pdf::render(
                    &payslip_pdf::Header {
                        period: &month,
                        id: &e.id,
                        name: &e.name,
                        unit: &e.unit,
                        position: &e.position,
                        ptkp: e.ptkp.as_deref().unwrap_or("-"),
                        demo: w.mode == Mode::Demo,
                    },
                    &slip,
                );
                let dir = self.dir().join("slip");
                std::fs::create_dir_all(&dir)?;
                let safe: String = e.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                let path = dir.join(format!("slip-{}-{safe}.pdf", p.period));
                std::fs::write(&path, bytes)?;
                Ok(json!(path))
            }
            "team.overview" => {
                let team: Vec<_> = people::reports_to(db, &me.employee_id).await?;
                let loads = tasks::loads(db).await?;
                let entries = attendance::log(db, today, today, now).await?;
                let ((from, to), _) = metrics::ranges(Span::Month, today);
                let stats = metrics::collect(db, from, to, now).await?;
                let rows: Vec<Value> = team
                    .iter()
                    .map(|e| {
                        let load = loads.get(&e.id).copied().unwrap_or_default();
                        let ot = stats.iter().find(|s| s.employee_id == e.id).map_or(0, |s| s.overtime_minutes);
                        json!({
                            "id": e.id, "name": e.name, "position": e.position,
                            "status": entries.iter().find(|x| x.employee_id == e.id).map_or("libur", |x| x.status.as_str()),
                            "hours": load.hours, "capacity": e.weekly_capacity, "tasks": load.tasks, "overtime_minutes": ot,
                        })
                    })
                    .collect();
                Ok(json!(rows))
            }
            _ => Err(HostError::Forbidden),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ById {
    pub id: i64,
}

#[derive(Deserialize)]
pub(crate) struct ByPeriod {
    pub period: String,
}

/// Perbedaan slip dengan bulan sebelumnya, dari yang paling besar. Semua dihitung kode.
fn explain(now: &Payslip, before: Option<&Payslip>) -> Vec<String> {
    let Some(old) = before else { return vec!["Belum ada slip bulan sebelumnya untuk dibandingkan.".into()] };
    let diff = now.net_pay - old.net_pay;
    let mut out = vec![match diff {
        0 => "Gaji diterima sama dengan bulan sebelumnya.".to_owned(),
        d => format!("Gaji diterima {} {} dari bulan sebelumnya.", if d > 0 { "naik" } else { "turun" }, rupiah(d.abs())),
    }];
    let mut parts = [
        ("Upah pokok", now.base_wage - old.base_wage),
        ("Tunjangan tetap", now.fixed_allowance - old.fixed_allowance),
        ("Upah lembur", now.overtime_pay - old.overtime_pay),
        ("Potongan BPJS", (old.jht + old.jp + old.health) - (now.jht + now.jp + now.health)),
        ("Pajak", old.tax - now.tax),
        ("Potongan lain", old.other_deductions - now.other_deductions),
    ];
    parts.sort_by_key(|(_, d)| std::cmp::Reverse(d.abs()));
    for (name, d) in parts.into_iter().filter(|(_, d)| *d != 0) {
        let effect = if d > 0 { "menambah" } else { "mengurangi" };
        out.push(format!("{name} {effect} gaji diterima sebesar {}.", rupiah(d.abs())));
    }
    if now.tax_final_period {
        out.push("Pajak bulan ini dihitung ulang untuk setahun penuh, jadi jumlahnya bisa jauh berbeda dari bulan biasa.".into());
    }
    out
}
