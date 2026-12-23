//! Log audit berantai: setiap baris memuat sidik baris sebelumnya.

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};

#[derive(Debug, Clone, Serialize)]
pub struct AuditEntry {
    pub id: i64,
    pub at: String,
    pub actor: String,
    pub action: String,
    pub object: String,
    pub detail: String,
}

/// Baris pertama yang tidak cocok dengan rantainya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Broken {
    pub id: i64,
}

fn link(prev: &str, at: &str, actor: &str, action: &str, object: &str, detail: &str) -> String {
    let mut h = Sha256::new();
    for part in [prev, at, actor, action, object, detail] {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub async fn append(
    tx: &mut Transaction<'_, Sqlite>,
    at: DateTime<Utc>,
    actor: &str,
    action: &str,
    object: &str,
    detail: &str,
) -> Result<(), sqlx::Error> {
    let prev: String = sqlx::query_scalar("SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1")
        .fetch_optional(&mut **tx)
        .await?
        .unwrap_or_default();
    let at = at.to_rfc3339_opts(SecondsFormat::Millis, true);
    sqlx::query("INSERT INTO audit_log (at, actor, action, object, detail, prev_hash, hash) VALUES (?,?,?,?,?,?,?)")
        .bind(&at)
        .bind(actor)
        .bind(action)
        .bind(object)
        .bind(detail)
        .bind(&prev)
        .bind(link(&prev, &at, actor, action, object, detail))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Memeriksa seluruh rantai. Tidak bisa mendeteksi pemilik komputer yang membuat ulang seluruh log.
pub async fn verify(pool: &SqlitePool) -> Result<Result<i64, Broken>, sqlx::Error> {
    let rows = sqlx::query("SELECT * FROM audit_log ORDER BY id").fetch_all(pool).await?;
    let mut prev = String::new();
    for r in &rows {
        let hash: String = r.get("hash");
        let expected = link(&prev, r.get("at"), r.get("actor"), r.get("action"), r.get("object"), r.get("detail"));
        if r.get::<&str, _>("prev_hash") != prev || hash != expected {
            return Ok(Err(Broken { id: r.get("id") }));
        }
        prev = hash;
    }
    Ok(Ok(rows.len() as i64))
}
