//! Antrean email. Satu persetujuan menghasilkan paling banyak satu email per penerima.

use crate::{invalid, people, Db, Result};
use chrono::{DateTime, Duration, Utc};
use gate::{actions::SendEmail, Approved};
use serde::Serialize;
use sqlx::Row;

pub const MAX_ATTEMPTS: i64 = 3;

#[derive(Debug, Clone, Serialize)]
pub struct Mail {
    pub id: i64,
    pub approval_id: i64,
    pub employee_id: String,
    pub address: String,
    pub subject: String,
    pub body: String,
    /// antre, terkirim, disimpan (SMTP belum diatur), atau gagal
    pub status: String,
    pub attempts: i64,
    pub error: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
}

/// Mengganti `{nama_penerima}` di Host, sehingga nama tidak perlu dikirim ke model AI.
pub fn fill(template: &str, name: &str) -> String {
    template.replace("{nama_penerima}", name)
}

pub async fn enqueue(db: &Db, approved: Approved<SendEmail>, now: DateTime<Utc>) -> Result<Vec<i64>> {
    let mail = approved.action();
    if mail.to.is_empty() {
        return invalid("Penerima email belum dipilih.");
    }
    let mut ids = Vec::new();
    let mut tx = db.begin().await?;
    for to in &mail.to {
        let e = people::get_in(&mut tx, to).await?;
        let id = sqlx::query(
            "INSERT INTO outbox (approval_id, employee_id, address, subject, body, next_try_at) VALUES (?,?,?,?,?,?)",
        )
        .bind(approved.approval_id())
        .bind(&e.id)
        .bind(&e.email)
        .bind(fill(&mail.subject, &e.name))
        .bind(fill(&mail.body, &e.name))
        .bind(now)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
        ids.push(id);
    }
    tx.commit().await?;
    Ok(ids)
}

pub async fn list(db: &Db, limit: i64) -> Result<Vec<Mail>> {
    let rows = sqlx::query("SELECT * FROM outbox ORDER BY id DESC LIMIT ?").bind(limit).fetch_all(db).await?;
    Ok(rows.iter().map(row).collect())
}

pub async fn due(db: &Db, now: DateTime<Utc>) -> Result<Vec<Mail>> {
    let rows = sqlx::query("SELECT * FROM outbox WHERE status='antre' AND next_try_at<=? ORDER BY id LIMIT 20")
        .bind(now)
        .fetch_all(db)
        .await?;
    Ok(rows.iter().map(row).collect())
}

fn row(r: &sqlx::sqlite::SqliteRow) -> Mail {
    Mail {
        id: r.get("id"),
        approval_id: r.get("approval_id"),
        employee_id: r.get("employee_id"),
        address: r.get("address"),
        subject: r.get("subject"),
        body: r.get("body"),
        status: r.get("status"),
        attempts: r.get("attempts"),
        error: r.get("error"),
        sent_at: r.get("sent_at"),
    }
}

pub async fn mark_done(db: &Db, id: i64, status: &str, now: DateTime<Utc>) -> Result<()> {
    sqlx::query("UPDATE outbox SET status=?, sent_at=?, attempts=attempts+1, error=NULL WHERE id=?")
        .bind(status)
        .bind(now)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Mencoba lagi setelah 1, lalu 5 menit. Percobaan ketiga yang gagal menjadi `gagal`.
pub async fn mark_failed(db: &Db, mail: &Mail, error: &str, now: DateTime<Utc>) -> Result<()> {
    let attempts = mail.attempts + 1;
    let status = if attempts >= MAX_ATTEMPTS { "gagal" } else { "antre" };
    let wait = if attempts == 1 { Duration::minutes(1) } else { Duration::minutes(5) };
    sqlx::query("UPDATE outbox SET status=?, attempts=?, error=?, next_try_at=? WHERE id=?")
        .bind(status)
        .bind(attempts)
        .bind(error)
        .bind(now + wait)
        .bind(mail.id)
        .execute(db)
        .await?;
    Ok(())
}
