//! Rekomendasi hari ini. Kode yang menemukan dan mengurutkan, supaya hasilnya sama setiap dibuka.

use crate::{Ctx, Result};
use chrono::{Datelike, Duration, Months};
use serde::Serialize;
use store::{attendance, leave, metrics, payroll, people, schedule, tasks};

#[derive(Debug, Clone, Serialize)]
pub struct Advice {
    pub title: String,
    pub reason: String,
    /// Data yang menjadi dasar rekomendasi.
    pub source: String,
    /// Halaman yang dibuka tombolnya.
    pub page: &'static str,
    pub action: &'static str,
}

pub const MAX: usize = 5;

pub async fn today(ctx: &Ctx) -> Result<Vec<Advice>> {
    collect(ctx, None, true).await
}

pub async fn today_for_admin(ctx: &Ctx) -> Result<Vec<Advice>> {
    collect(ctx, None, false).await
}

pub async fn today_for_unit(ctx: &Ctx, unit: &str) -> Result<Vec<Advice>> {
    collect(ctx, Some(unit), true).await
}

async fn collect(ctx: &Ctx, unit: Option<&str>, team_items: bool) -> Result<Vec<Advice>> {
    let (db, now) = (&ctx.db, ctx.now);
    let day = now.date_naive();
    let mut out = Vec::new();
    let names = people::all(db).await?;
    let name = |id: &str| names.iter().find(|e| e.id == id).map_or(id.to_owned(), |e| e.name.clone());
    let in_scope = |id: &str| unit.is_none_or(|u| names.iter().any(|e| e.id == id && e.unit == u));

    if team_items {
        for l in leave::list(db, None).await?.into_iter().filter(|l| l.status == "menunggu" && in_scope(&l.employee_id)) {
            let impact = crate::leave_flow::impact(ctx, &l).await?;
            let short = impact.shifts.iter().filter(|s| s.short).count();
            out.push(Advice {
                title: format!("{} mengajukan {}", name(&l.employee_id), l.kind),
                reason: match (impact.tasks.len(), short) {
                    (0, 0) => "Tidak ada tugas atau shift yang terganggu.".into(),
                    (t, 0) => format!("{t} tugas jatuh tempo selama izin."),
                    (t, s) => format!("{t} tugas jatuh tempo selama izin, dan {s} shift akan kekurangan orang."),
                },
                source: "Pengajuan izin, tugas, dan jadwal".into(),
                page: "persetujuan",
                action: "Tinjau izin",
            });
        }

        let shifts = schedule::shifts(db).await?;
        let entries = attendance::log(db, day, day, now).await?;
        for s in shifts.iter().filter(|s| unit.is_none_or(|u| s.unit == u)) {
            let mine: Vec<_> = entries.iter().filter(|e| e.unit == s.unit && e.shift.as_deref() == Some(&s.name)).collect();
            let present = mine.iter().filter(|e| e.clock_in.is_some()).count() as i64;
            let started = now.naive_local() > day.and_time(s.start) + Duration::minutes(30) && now.time() < s.end;
            if started && !mine.is_empty() && present < s.min_staff {
                out.push(Advice {
                    title: format!("Shift {} {} kekurangan orang", s.name.to_lowercase(), s.unit),
                    reason: format!("Baru {present} orang hadir dari kebutuhan {}.", s.min_staff),
                    source: "Presensi hari ini".into(),
                    page: "shift",
                    action: "Buka jadwal",
                });
            }
        }

        let overdue: Vec<_> =
            tasks::active(db, None).await?.into_iter().filter(|t| t.due < ctx.utc() && in_scope(&t.owner_id)).collect();
        if !overdue.is_empty() {
            out.push(Advice {
                title: format!("{} tugas melewati tenggat", overdue.len()),
                reason: format!("Yang paling lama: \u{201c}{}\u{201d} milik {}.", overdue[0].title, name(&overdue[0].owner_id)),
                source: "Tugas aktif".into(),
                page: "tugas",
                action: "Lihat tugas",
            });
        }
    }

    if unit.is_none() {
        let month = day.with_day(1).unwrap_or(day) - Months::new(1);
        let period = month.format("%Y-%m").to_string();
        let draft = payroll::draft(db, &period, day).await?;
        if draft.status != "terkunci" && draft.blocked.is_none() {
            out.push(Advice {
                title: format!("Payroll {} belum dikunci", domain::text::month(month)),
                reason: match (draft.blocking, draft.warnings) {
                    (0, 0) => "Tidak ada kejanggalan. Siap ditinjau dan dikunci.".into(),
                    (0, w) => format!("{w} peringatan perlu dibaca sebelum dikunci."),
                    (b, w) => format!("{b} kejanggalan harus diperbaiki dan {w} peringatan perlu dibaca."),
                },
                source: "Draf payroll".into(),
                page: "payroll",
                action: "Periksa payroll",
            });
        }
    }

    if team_items {
        let (monday, sunday) = schedule::week_of(day - Duration::days(7));
        let last_week = metrics::collect(db, monday, sunday, now).await?;
        if let Some(top) = last_week
            .iter()
            .filter(|s| in_scope(&s.employee_id))
            .max_by_key(|s| s.overtime_minutes)
            .filter(|s| s.overtime_minutes >= 14 * 60)
        {
            out.push(Advice {
                title: format!(
                    "Lembur {} {} batas",
                    name(&top.employee_id),
                    if top.overtime_minutes > 18 * 60 { "melewati" } else { "mendekati" }
                ),
                reason: format!(
                    "{} jam minggu lalu, batasnya 18 jam. Kurangi penugasan baru minggu ini.",
                    top.overtime_minutes / 60
                ),
                source: "Catatan lembur".into(),
                page: "tugas",
                action: "Lihat beban",
            });
        }
    }

    out.truncate(MAX);
    Ok(out)
}
