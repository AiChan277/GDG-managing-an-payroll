use crate::{invalid, Db, Result, StoreError};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{sqlite::SqliteRow, Row};

#[derive(Debug, Clone, Serialize)]
pub struct Leave {
    pub id: i64,
    pub employee_id: String,
    pub kind: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Bisa berisi data kesehatan. Tidak pernah dikirim ke model AI.
    pub reason: String,
    pub status: String,
    pub decision_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

fn from_row(r: &SqliteRow) -> Leave {
    Leave {
        id: r.get("id"),
        employee_id: r.get("employee_id"),
        kind: r.get("kind"),
        start: r.get("start"),
        end: r.get("end"),
        reason: r.get("reason"),
        status: r.get("status"),
        decision_note: r.get("decision_note"),
        created_at: r.get("created_at"),
    }
}

pub async fn request(
    db: &Db,
    employee_id: &str,
    kind: &str,
    start: NaiveDate,
    end: NaiveDate,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<i64> {
    if !["sakit", "izin", "cuti"].contains(&kind) {
        return invalid("Jenis izin tidak dikenal.");
    }
    if end < start {
        return invalid("Tanggal selesai harus sama atau setelah tanggal mulai.");
    }
    if (end - start).num_days() > 90 {
        return invalid("Izin paling lama 90 hari per pengajuan.");
    }
    if reason.trim().is_empty() {
        return invalid("Alasan wajib diisi.");
    }
    let clash: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_request WHERE employee_id=? AND status IN ('menunggu','disetujui') AND start<=? AND end>=?",
    )
    .bind(employee_id)
    .bind(end)
    .bind(start)
    .fetch_one(db)
    .await?;
    if clash > 0 {
        return invalid("Sudah ada izin pada tanggal itu.");
    }
    if kind == "cuti" {
        let left = remaining(db, employee_id, start).await?;
        if (end - start).num_days() + 1 > left {
            return invalid(format!("Sisa cuti tinggal {left} hari."));
        }
    }
    let id = sqlx::query("INSERT INTO leave_request (employee_id, kind, start, end, reason, created_at) VALUES (?,?,?,?,?,?)")
        .bind(employee_id)
        .bind(kind)
        .bind(start)
        .bind(end)
        .bind(reason.trim())
        .bind(now)
        .execute(db)
        .await?
        .last_insert_rowid();
    Ok(id)
}

pub async fn get(db: &Db, id: i64) -> Result<Leave> {
    let row = sqlx::query("SELECT * FROM leave_request WHERE id=?").bind(id).fetch_optional(db).await?;
    Ok(from_row(&row.ok_or(StoreError::NotFound)?))
}

/// `None` berarti semua pegawai.
pub async fn list(db: &Db, employee_id: Option<&str>) -> Result<Vec<Leave>> {
    let rows = sqlx::query("SELECT * FROM leave_request WHERE (?1 IS NULL OR employee_id=?1) ORDER BY id DESC LIMIT 200")
        .bind(employee_id)
        .fetch_all(db)
        .await?;
    Ok(rows.iter().map(from_row).collect())
}

pub async fn decide(db: &Db, id: i64, approve: bool, by: &str, note: &str, now: DateTime<Utc>) -> Result<Leave> {
    if !approve && note.trim().is_empty() {
        return invalid("Alasan penolakan wajib diisi.");
    }
    let changed = sqlx::query(
        "UPDATE leave_request SET status=?, decided_by=?, decided_at=?, decision_note=? WHERE id=? AND status='menunggu'",
    )
    .bind(if approve { "disetujui" } else { "ditolak" })
    .bind(by)
    .bind(now)
    .bind(Some(note.trim()).filter(|n| !n.is_empty()))
    .bind(id)
    .execute(db)
    .await?
    .rows_affected();
    if changed == 0 {
        return invalid("Pengajuan ini sudah diputuskan.");
    }
    get(db, id).await
}

pub async fn days_off(db: &Db, employee_id: &str, from: NaiveDate, to: NaiveDate) -> Result<Vec<NaiveDate>> {
    let rows =
        sqlx::query("SELECT start, end FROM leave_request WHERE employee_id=? AND status='disetujui' AND start<=? AND end>=?")
            .bind(employee_id)
            .bind(to)
            .bind(from)
            .fetch_all(db)
            .await?;
    let mut out = Vec::new();
    for r in rows {
        let (a, b): (NaiveDate, NaiveDate) = (r.get(0), r.get(1));
        let mut d = a.max(from);
        while d <= b.min(to) {
            out.push(d);
            d += Duration::days(1);
        }
    }
    Ok(out)
}

/// Sisa cuti tahunan pada tahun `date`.
pub async fn remaining(db: &Db, employee_id: &str, date: NaiveDate) -> Result<i64> {
    let used: Option<f64> = sqlx::query_scalar(
        "SELECT SUM(julianday(end) - julianday(start) + 1) FROM leave_request
         WHERE employee_id=? AND kind='cuti' AND status IN ('disetujui','menunggu') AND strftime('%Y', start)=?",
    )
    .bind(employee_id)
    .bind(date.format("%Y").to_string())
    .fetch_one(db)
    .await?;
    let quota: i64 = sqlx::query_scalar("SELECT leave_quota FROM employee WHERE id=?").bind(employee_id).fetch_one(db).await?;
    Ok(quota - used.unwrap_or(0.0).round() as i64)
}
