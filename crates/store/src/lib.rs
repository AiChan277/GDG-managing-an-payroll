//! Basis data aplikasi (SQLite). Semua perubahan data berisiko di crate ini meminta `gate::Approved`.

pub mod attendance;
pub mod auth;
pub mod leave;
pub mod metrics;
pub mod outbox;
pub mod payroll;
pub mod people;
pub mod runs;
pub mod schedule;
pub mod seed;
pub mod settings;
pub mod tasks;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use std::path::Path;

pub use sqlx::SqlitePool as Db;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}")]
    Invalid(String),
    #[error("Data tidak ditemukan.")]
    NotFound,
    #[error("Data tersimpan tidak bisa dibaca: {0}")]
    Corrupt(#[from] serde_json::Error),
    #[error("Basis data aplikasi bermasalah: {0}")]
    Db(#[from] sqlx::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub(crate) fn invalid<T>(why: impl Into<String>) -> Result<T> {
    Err(StoreError::Invalid(why.into()))
}

const SCHEMA_VERSION: i64 = 1;

pub async fn open(path: &Path) -> Result<Db> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    let db = SqlitePoolOptions::new().max_connections(4).connect_with(options).await?;
    migrate(&db).await?;
    Ok(db)
}

/// Untuk pengujian.
pub async fn open_memory() -> Result<Db> {
    let options = SqliteConnectOptions::new().in_memory(true).foreign_keys(true);
    // Satu koneksi: setiap koneksi `:memory:` adalah basis data yang berbeda.
    let db = SqlitePoolOptions::new().max_connections(1).idle_timeout(None).max_lifetime(None).connect_with(options).await?;
    migrate(&db).await?;
    Ok(db)
}

async fn migrate(db: &Db) -> Result<()> {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version").fetch_one(db).await?;
    if version > SCHEMA_VERSION {
        return invalid("Basis data dibuat oleh versi aplikasi yang lebih baru.");
    }
    if version == 0 {
        let mut tx = db.begin().await?;
        for statement in include_str!("schema.sql").split(";\n").filter(|s| !s.trim().is_empty()) {
            sqlx::query(statement).execute(&mut *tx).await?;
        }
        sqlx::query("PRAGMA user_version = 1").execute(&mut *tx).await?;
        tx.commit().await?;
    }
    Ok(())
}
