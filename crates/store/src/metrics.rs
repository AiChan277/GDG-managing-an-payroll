//! Angka performa. Satu fungsi pengumpul dipakai oleh ringkasan, KPI, dan alat agen
//! supaya angka yang sama tidak dihitung dengan dua cara.

use crate::{people, Db, Result};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate};
use domain::kpi::{self, Counts, Kpi, KpiWeights};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::BTreeMap;

/// Pembagi untuk memperkirakan biaya harian dari biaya bulanan.
const WORKDAYS_PER_MONTH: i64 = 22;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Stats {
    pub employee_id: String,
    pub unit: String,
    pub scheduled: i64,
    pub present: i64,
    pub on_time: i64,
    pub absent: i64,
    pub leave_days: i64,
    pub overtime_minutes: i64,
    pub tasks_due: i64,
    pub tasks_on_time: i64,
    pub transfers_in: i64,
    pub active_hours: f64,
    pub cost: i64,
}

impl Stats {
    pub fn kpi(&self) -> Option<Kpi> {
        let counts = Counts {
            scheduled_days: self.scheduled,
            present_days: self.present,
            on_time_days: self.on_time,
            tasks_due: self.tasks_due,
            tasks_on_time: self.tasks_on_time,
        };
        kpi::compute(counts, KpiWeights::default())
    }

    fn add(&mut self, o: &Stats) {
        self.scheduled += o.scheduled;
        self.present += o.present;
        self.on_time += o.on_time;
        self.absent += o.absent;
        self.leave_days += o.leave_days;
        self.overtime_minutes += o.overtime_minutes;
        self.tasks_due += o.tasks_due;
        self.tasks_on_time += o.tasks_on_time;
        self.transfers_in += o.transfers_in;
        self.active_hours += o.active_hours;
        self.cost += o.cost;
    }
}

/// Statistik per pegawai. Shift yang belum mulai tidak dihitung.
pub async fn collect(db: &Db, from: NaiveDate, to: NaiveDate, now: DateTime<Local>) -> Result<Vec<Stats>> {
    let mut map: BTreeMap<String, Stats> = people::all(db)
        .await?
        .into_iter()
        .map(|e| (e.id.clone(), Stats { employee_id: e.id, unit: e.unit, ..Stats::default() }))
        .collect();
    let to_now = to.min(now.date_naive());

    let days = sqlx::query(
        "SELECT sa.employee_id AS id,
            SUM(CASE WHEN l.id IS NULL THEN 1 ELSE 0 END) AS scheduled,
            SUM(CASE WHEN l.id IS NOT NULL THEN 1 ELSE 0 END) AS leave_days,
            SUM(CASE WHEN l.id IS NULL AND a.clock_in IS NOT NULL THEN 1 ELSE 0 END) AS present,
            SUM(CASE WHEN l.id IS NULL AND a.clock_in IS NOT NULL AND a.late=0 THEN 1 ELSE 0 END) AS on_time
         FROM shift_assignment sa JOIN shift s ON s.id=sa.shift_id
         LEFT JOIN attendance a ON a.employee_id=sa.employee_id AND a.date=sa.date
         LEFT JOIN leave_request l ON l.employee_id=sa.employee_id AND l.status='disetujui' AND sa.date BETWEEN l.start AND l.end
         WHERE sa.date BETWEEN ?1 AND ?2 AND (sa.date < ?3 OR s.start <= ?4)
         GROUP BY sa.employee_id",
    )
    .bind(from)
    .bind(to_now)
    .bind(now.date_naive())
    .bind(now.time())
    .fetch_all(db)
    .await?;
    for r in &days {
        if let Some(s) = map.get_mut(r.get::<&str, _>("id")) {
            s.scheduled = r.get("scheduled");
            s.leave_days = r.get("leave_days");
            s.present = r.get("present");
            s.on_time = r.get("on_time");
            s.absent = s.scheduled - s.present;
        }
    }

    let ot =
        sqlx::query("SELECT employee_id AS id, SUM(minutes) AS m FROM overtime WHERE date BETWEEN ? AND ? GROUP BY employee_id")
            .bind(from)
            .bind(to_now)
            .fetch_all(db)
            .await?;
    for r in &ot {
        if let Some(s) = map.get_mut(r.get::<&str, _>("id")) {
            s.overtime_minutes = r.get("m");
        }
    }

    // Tugas dinilai menurut tenggatnya, bukan tanggal selesainya.
    let tasks = sqlx::query(
        "SELECT owner_id AS id, COUNT(*) AS due, SUM(CASE WHEN status='selesai' AND completed_at<=due THEN 1 ELSE 0 END) AS ok
         FROM task WHERE date(due, 'localtime') BETWEEN ?1 AND ?2 AND (due <= ?3 OR status='selesai') GROUP BY owner_id",
    )
    .bind(from)
    .bind(to_now)
    .bind(now.to_utc())
    .fetch_all(db)
    .await?;
    for r in &tasks {
        if let Some(s) = map.get_mut(r.get::<&str, _>("id")) {
            s.tasks_due = r.get("due");
            s.tasks_on_time = r.get("ok");
        }
    }

    let moved = sqlx::query(
        "SELECT to_id AS id, COUNT(*) AS n FROM task_transfer WHERE status='diterima'
         AND date(answered_at, 'localtime') BETWEEN ? AND ? GROUP BY to_id",
    )
    .bind(from)
    .bind(to_now)
    .fetch_all(db)
    .await?;
    for r in &moved {
        if let Some(s) = map.get_mut(r.get::<&str, _>("id")) {
            s.transfers_in = r.get("n");
        }
    }

    for (id, load) in crate::tasks::loads(db).await? {
        if let Some(s) = map.get_mut(&id) {
            s.active_hours = load.hours;
        }
    }

    let costs = sqlx::query(
        "SELECT employee_id AS id, json_extract(data, '$.employer_cost') - json_extract(data, '$.overtime_pay') AS cost,
                json_extract(data, '$.base_wage') + json_extract(data, '$.fixed_allowance') AS wage
         FROM payslip p WHERE period=(SELECT MAX(period) FROM payslip WHERE employee_id=p.employee_id)",
    )
    .fetch_all(db)
    .await?;
    for r in &costs {
        if let Some(s) = map.get_mut(r.get::<&str, _>("id")) {
            let (monthly, wage): (i64, i64) = (r.get("cost"), r.get("wage"));
            s.cost = monthly * (s.present + s.leave_days) / WORKDAYS_PER_MONTH + wage * s.overtime_minutes * 2 / (173 * 60);
        }
    }
    Ok(map.into_values().collect())
}

/// Metrik yang boleh diminta agen. Agen tidak pernah menulis SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    AttendanceRate,
    PunctualityRate,
    TasksOnTimeRate,
    OvertimeHours,
    PayrollCost,
    PresentDays,
    AbsentDays,
    LateDays,
    LeaveDays,
    ActiveTaskHours,
    TransfersReceived,
    KpiScore,
}

impl Metric {
    pub const ALL: [Self; 12] = [
        Self::AttendanceRate,
        Self::PunctualityRate,
        Self::TasksOnTimeRate,
        Self::OvertimeHours,
        Self::PayrollCost,
        Self::PresentDays,
        Self::AbsentDays,
        Self::LateDays,
        Self::LeaveDays,
        Self::ActiveTaskHours,
        Self::TransfersReceived,
        Self::KpiScore,
    ];

    pub fn value(self, s: &Stats) -> Option<f64> {
        let rate = |a: i64, b: i64| (b > 0).then(|| (a as f64 / b as f64 * 1000.0).round() / 10.0);
        match self {
            Self::AttendanceRate => rate(s.present, s.scheduled),
            Self::PunctualityRate => rate(s.on_time, s.present),
            Self::TasksOnTimeRate => rate(s.tasks_on_time, s.tasks_due),
            Self::OvertimeHours => Some((s.overtime_minutes as f64 / 6.0).round() / 10.0),
            Self::PayrollCost => Some(s.cost as f64),
            Self::PresentDays => Some(s.present as f64),
            Self::AbsentDays => Some(s.absent as f64),
            Self::LateDays => Some((s.present - s.on_time) as f64),
            Self::LeaveDays => Some(s.leave_days as f64),
            Self::ActiveTaskHours => Some(s.active_hours),
            Self::TransfersReceived => Some(s.transfers_in as f64),
            Self::KpiScore => s.kpi().map(|k| (k.score * 10.0).round() / 10.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Company,
    Unit,
    Employee,
}

pub fn group(stats: &[Stats], by: Group) -> BTreeMap<String, Stats> {
    let mut out: BTreeMap<String, Stats> = BTreeMap::new();
    for s in stats {
        let key = match by {
            Group::Company => "perusahaan".to_owned(),
            Group::Unit => s.unit.clone(),
            Group::Employee => s.employee_id.clone(),
        };
        out.entry(key).or_default().add(s);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Span {
    Day,
    Week,
    Month,
    Quarter,
}

/// Rentang berjalan dan rentang sebelumnya dengan panjang yang sama, supaya perbandingannya adil.
pub fn ranges(span: Span, today: NaiveDate) -> ((NaiveDate, NaiveDate), (NaiveDate, NaiveDate)) {
    let first = |y: i32, m: u32| NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(today);
    let back = |months: u32, d: NaiveDate| d.checked_sub_months(chrono::Months::new(months)).unwrap_or(d);
    let (start, previous_start) = match span {
        Span::Day => (today, today - Duration::days(1)),
        Span::Week => {
            let monday = crate::schedule::week_of(today).0;
            (monday, monday - Duration::days(7))
        }
        Span::Month => {
            let s = first(today.year(), today.month());
            (s, back(1, s))
        }
        Span::Quarter => {
            let s = first(today.year(), (today.month0() / 3) * 3 + 1);
            (s, back(3, s))
        }
    };
    let length = today - start;
    ((start, today), (previous_start, (previous_start + length).min(start - Duration::days(1))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn comparison_ranges() {
        let t = d(2027, 1, 6);
        assert_eq!(ranges(Span::Day, t), ((t, t), (d(2027, 1, 5), d(2027, 1, 5))));
        assert_eq!(ranges(Span::Week, t), ((d(2027, 1, 4), t), (d(2026, 12, 28), d(2026, 12, 30))));
        assert_eq!(ranges(Span::Month, t), ((d(2027, 1, 1), t), (d(2026, 12, 1), d(2026, 12, 6))));
        assert_eq!(ranges(Span::Quarter, d(2026, 12, 31)), ((d(2026, 10, 1), d(2026, 12, 31)), (d(2026, 7, 1), d(2026, 9, 30))));
        // Maret 31 dibandingkan dengan Februari: tidak boleh melewati akhir bulan.
        assert_eq!(ranges(Span::Month, d(2027, 3, 31)).1, (d(2027, 2, 1), d(2027, 2, 28)));
    }
}
