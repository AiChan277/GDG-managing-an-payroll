use crate::{invalid, Db, Result, StoreError};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use domain::shift::{conflicts, Conflict, Slot};
use gate::{actions::ChangeShift, Approved};
use serde::Serialize;
use sqlx::Row;

#[derive(Debug, Clone, Serialize)]
pub struct Shift {
    pub id: i64,
    pub name: String,
    pub unit: String,
    pub start: NaiveTime,
    pub end: NaiveTime,
    pub min_staff: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Assignment {
    pub employee_id: String,
    pub date: NaiveDate,
    pub shift_id: i64,
}

pub async fn shifts(db: &Db) -> Result<Vec<Shift>> {
    let rows = sqlx::query("SELECT * FROM shift ORDER BY unit, start").fetch_all(db).await?;
    Ok(rows
        .iter()
        .map(|r| Shift {
            id: r.get("id"),
            name: r.get("name"),
            unit: r.get("unit"),
            start: r.get("start"),
            end: r.get("end"),
            min_staff: r.get("min_staff"),
        })
        .collect())
}

pub async fn between(db: &Db, from: NaiveDate, to: NaiveDate) -> Result<Vec<Assignment>> {
    let rows = sqlx::query("SELECT * FROM shift_assignment WHERE date BETWEEN ? AND ? ORDER BY date, employee_id")
        .bind(from)
        .bind(to)
        .fetch_all(db)
        .await?;
    Ok(rows
        .iter()
        .map(|r| Assignment { employee_id: r.get("employee_id"), date: r.get("date"), shift_id: r.get("shift_id") })
        .collect())
}

pub async fn shift_on(db: &Db, employee_id: &str, date: NaiveDate) -> Result<Option<Shift>> {
    let id: Option<i64> = sqlx::query_scalar("SELECT shift_id FROM shift_assignment WHERE employee_id=? AND date=?")
        .bind(employee_id)
        .bind(date)
        .fetch_optional(db)
        .await?;
    Ok(match id {
        Some(id) => shifts(db).await?.into_iter().find(|s| s.id == id),
        None => None,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Holiday {
    pub date: NaiveDate,
    pub name: String,
}

pub async fn holidays(db: &Db) -> Result<Vec<Holiday>> {
    let rows = sqlx::query("SELECT date, name FROM holiday ORDER BY date").fetch_all(db).await?;
    Ok(rows.iter().map(|r| Holiday { date: r.get("date"), name: r.get("name") }).collect())
}

/// Nama kosong berarti hari liburnya dihapus.
pub async fn set_holiday(db: &Db, date: NaiveDate, name: Option<&str>) -> Result<()> {
    if crate::payroll::is_locked(db, &date.format("%Y-%m").to_string()).await? {
        return invalid("Periode payroll tanggal itu sudah dikunci.");
    }
    match name {
        Some(n) if n.trim().is_empty() => return invalid("Nama hari libur wajib diisi."),
        Some(n) => {
            sqlx::query("INSERT INTO holiday (date, name) VALUES (?,?) ON CONFLICT (date) DO UPDATE SET name=excluded.name")
                .bind(date)
                .bind(n.trim())
                .execute(db)
                .await?;
        }
        None => {
            sqlx::query("DELETE FROM holiday WHERE date=?").bind(date).execute(db).await?;
        }
    }
    Ok(())
}

pub fn week_of(date: NaiveDate) -> (NaiveDate, NaiveDate) {
    let monday = date - Duration::days(i64::from(date.weekday().num_days_from_monday()));
    (monday, monday + Duration::days(6))
}

/// Masalah yang muncul bila perubahan ini disimpan.
pub async fn check(db: &Db, change: &ChangeShift) -> Result<Vec<Conflict>> {
    let date: NaiveDate = change.date.parse().map_err(|_| StoreError::Invalid("Tanggal tidak valid.".into()))?;
    let all = shifts(db).await?;
    let (from, to) = week_of(date);
    let mut slots = Vec::new();
    let mut push = |date, shift_id| {
        if let Some(s) = all.iter().find(|s| s.id == shift_id) {
            slots.push(Slot { date, start: s.start, end: s.end });
        }
    };
    for a in between(db, from, to).await? {
        if a.employee_id == change.employee_id && a.date != date {
            push(a.date, a.shift_id);
        }
    }
    if let Some(id) = change.shift_id {
        if !all.iter().any(|s| s.id == id) {
            return invalid("Shift tidak ditemukan.");
        }
        push(date, id);
    }
    let leave = crate::leave::days_off(db, &change.employee_id, from, to).await?;
    Ok(conflicts(&slots, &leave, 40))
}

pub async fn version(db: &Db, change: &ChangeShift) -> Result<String> {
    let current: Option<i64> = sqlx::query_scalar("SELECT shift_id FROM shift_assignment WHERE employee_id=? AND date=?")
        .bind(&change.employee_id)
        .bind(&change.date)
        .fetch_optional(db)
        .await?;
    Ok(format!("shift:{}:{}:{current:?}", change.employee_id, change.date))
}

pub async fn apply(db: &Db, approved: Approved<ChangeShift>) -> Result<()> {
    let c = approved.action();
    match c.shift_id {
        Some(id) => {
            sqlx::query(
                "INSERT INTO shift_assignment (employee_id, date, shift_id) VALUES (?,?,?)
                 ON CONFLICT (employee_id, date) DO UPDATE SET shift_id=excluded.shift_id",
            )
            .bind(&c.employee_id)
            .bind(&c.date)
            .bind(id)
            .execute(db)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM shift_assignment WHERE employee_id=? AND date=?")
                .bind(&c.employee_id)
                .bind(&c.date)
                .execute(db)
                .await?;
        }
    }
    Ok(())
}
