//! Agen: menyusun rencana, memanggil alat, lalu berhenti di gerbang persetujuan.
//!
//! - [`chat`] menjawab pertanyaan admin dengan model AI.
//! - [`plan`] menjawab pertanyaan yang sama dengan rencana tetap bila model tidak tersedia.
//! - [`leave_flow`] mengurus pengalihan tugas saat pegawai izin (alur 1).

pub mod chat;
pub mod leave_flow;
pub mod mask;
pub mod numbers;
pub mod plan;
pub mod recommend;
pub mod tools;

use chrono::{DateTime, Local, Utc};
use gate::Gate;
use provider::Model;
use store::Db;

pub const MAX_STEPS: usize = 12;
pub const MAX_SECONDS: u64 = 90;
pub const MAX_TOKENS: i64 = 60_000;

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error(transparent)]
    Store(#[from] store::StoreError),
    #[error(transparent)]
    Gate(#[from] gate::GateError),
    #[error(transparent)]
    Model(#[from] provider::ModelError),
    #[error("Data agen tidak bisa dibaca: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<sqlx::Error> for AgentError {
    fn from(e: sqlx::Error) -> Self {
        Self::Store(e.into())
    }
}

pub type Result<T> = std::result::Result<T, AgentError>;

/// Semua yang dibutuhkan agen untuk bekerja atas nama satu pengguna.
#[derive(Clone)]
pub struct Ctx {
    pub db: Db,
    pub gate: Gate,
    pub model: Option<Model>,
    pub model_label: String,
    pub user_id: String,
    pub now: DateTime<Local>,
}

impl Ctx {
    pub fn utc(&self) -> DateTime<Utc> {
        self.now.to_utc()
    }
}
