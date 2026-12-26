//! Gerbang persetujuan.
//!
//! Aksi berisiko (T2 dan T3) hanya bisa dijalankan dengan nilai [`Approved`]. Isian tipe itu
//! privat, jadi satu-satunya cara membuatnya adalah [`Gate::redeem`], yang memeriksa keputusan
//! manusia, sidik argumen, masa berlaku, dan perubahan data. Melewatinya gagal saat kompilasi:
//!
//! ```compile_fail,E0451
//! let palsu = gate::Approved { action: gate::actions::LockPayroll { period: "2026-11".into() }, approval_id: 1 };
//! ```

pub mod actions;
mod audit;

pub use audit::{append as audit, verify as verify_audit, AuditEntry, Broken};

use chrono::{DateTime, Duration, Utc};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

/// Tingkat risiko alat (spesifikasi bagian 6.2). T4 sengaja tidak ada: aksi terlarang tidak punya alat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    T0,
    T1,
    T2,
    T3,
}

pub trait Action: Serialize + DeserializeOwned + Send + Sync {
    const TOOL: &'static str;
    const TIER: Tier;
    /// Aksi yang juga meminta PIN admin.
    const NEEDS_PIN: bool = false;
}

/// Bukti bahwa manusia sudah menyetujui aksi ini, dengan argumen persis seperti ini.
#[derive(Debug)]
#[must_use = "aksi yang disetujui harus dijalankan"]
pub struct Approved<A> {
    action: A,
    approval_id: i64,
}

impl<A> Approved<A> {
    pub fn action(&self) -> &A {
        &self.action
    }
    pub fn approval_id(&self) -> i64 {
        self.approval_id
    }
}

/// Pengguna yang mengambil keputusan. Dibuat oleh `host` dari sesi yang sudah masuk.
#[derive(Debug, Clone)]
pub struct Decider {
    pub user_id: String,
    pub is_admin: bool,
    pub is_lead: bool,
    pub pin_verified: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum GateError {
    #[error("Persetujuan tidak ditemukan.")]
    NotFound,
    #[error("Hanya admin atau atasan yang boleh memutuskan usulan ini.")]
    NotAllowed,
    #[error("Aksi ini membutuhkan PIN admin.")]
    PinRequired,
    #[error("Usulan ini sudah {0}.")]
    WrongStatus(String),
    #[error("Usulan sudah kedaluwarsa. Buat usulan baru.")]
    Expired,
    #[error("Data sudah berubah sejak diusulkan. Buat usulan baru.")]
    Stale,
    #[error("Isi usulan tidak cocok dengan yang disetujui.")]
    Tampered,
    #[error("Alasan penolakan wajib diisi.")]
    ReasonRequired,
    #[error("Isi usulan tidak valid: {0}")]
    BadArguments(#[from] serde_json::Error),
    #[error("Basis data aplikasi bermasalah: {0}")]
    Db(#[from] sqlx::Error),
}

pub type Result<T> = std::result::Result<T, GateError>;

/// Usulan yang akan dilihat admin.
#[derive(Debug, Clone)]
pub struct Proposal<'a, A> {
    pub action: &'a A,
    pub title: String,
    pub reason: String,
    pub before: Value,
    pub after: Value,
    pub evidence: Value,
    /// Penanda versi data yang menjadi dasar usulan.
    pub data_version: String,
    pub run_id: Option<i64>,
    pub proposed_by: String,
    pub expires_at: DateTime<Utc>,
}

pub fn default_expiry(now: DateTime<Utc>) -> DateTime<Utc> {
    now + Duration::hours(24)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Approval {
    pub id: i64,
    pub tool: String,
    pub tier: String,
    pub needs_pin: bool,
    pub title: String,
    pub reason: String,
    pub args: Value,
    pub before: Value,
    pub after: Value,
    pub evidence: Value,
    pub status: String,
    pub run_id: Option<i64>,
    pub proposed_by: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub decided_by: Option<String>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decision_note: Option<String>,
}

/// JSON dengan kunci terurut. Urutan bawaan `serde_json` bergantung pada fitur crate lain.
fn canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                canonical(&map[k], out);
            }
            out.push('}');
        }
        Value::Array(list) => {
            out.push('[');
            for (i, x) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(x, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// SHA-256 dari nama alat dan argumennya.
pub fn fingerprint(tool: &str, args: &Value) -> String {
    let mut h = Sha256::new();
    h.update(tool.as_bytes());
    h.update([0]);
    let mut text = String::new();
    canonical(args, &mut text);
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone)]
pub struct Gate {
    pool: SqlitePool,
}

impl Gate {
    pub async fn open(pool: SqlitePool) -> std::result::Result<Self, sqlx::Error> {
        for statement in include_str!("../migrations/0001_gate.sql").split(";\n") {
            if !statement.trim().is_empty() {
                sqlx::query(sqlx::AssertSqlSafe(statement)).execute(&pool).await?;
            }
        }
        Ok(Self { pool })
    }

    pub async fn propose<A: Action>(&self, p: Proposal<'_, A>, now: DateTime<Utc>) -> Result<i64> {
        let args = serde_json::to_value(p.action)?;
        let mut tx = self.pool.begin().await?;
        let id = sqlx::query(
            "INSERT INTO approval (tool, tier, needs_pin, title, reason, args, fingerprint, before, after, evidence,
             data_version, run_id, proposed_by, status, created_at, expires_at)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,'menunggu',?,?)",
        )
        .bind(A::TOOL)
        .bind(format!("{:?}", A::TIER))
        .bind(A::NEEDS_PIN)
        .bind(&p.title)
        .bind(&p.reason)
        .bind(args.to_string())
        .bind(fingerprint(A::TOOL, &args))
        .bind(p.before.to_string())
        .bind(p.after.to_string())
        .bind(p.evidence.to_string())
        .bind(&p.data_version)
        .bind(p.run_id)
        .bind(&p.proposed_by)
        .bind(now)
        .bind(p.expires_at)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
        audit(&mut tx, now, &p.proposed_by, "usulan_dibuat", &format!("approval:{id}"), &p.title).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Admin atau atasan menyetujui. `edited` berisi argumen yang diubah beserta versi data barunya.
    pub async fn approve<A: Action>(&self, id: i64, by: &Decider, edited: Option<(&A, &str)>, now: DateTime<Utc>) -> Result<()> {
        if !by.is_admin && !by.is_lead {
            return Err(GateError::NotAllowed);
        }
        if A::NEEDS_PIN && (!by.is_admin || !by.pin_verified) {
            return Err(GateError::PinRequired);
        }
        let current = self.get(id).await?;
        if current.tool != A::TOOL {
            return Err(GateError::Tampered);
        }
        let args = edited.map(|(a, _)| serde_json::to_value(a)).transpose()?.unwrap_or(current.args);
        let mut tx = self.pool.begin().await?;
        let changed = sqlx::query(
            "UPDATE approval SET status='disetujui', args=?, fingerprint=?, data_version=COALESCE(?, data_version),
             decided_by=?, decided_at=?, decision_note=? WHERE id=? AND status='menunggu' AND expires_at > ?",
        )
        .bind(args.to_string())
        .bind(fingerprint(A::TOOL, &args))
        .bind(edited.map(|(_, version)| version))
        .bind(&by.user_id)
        .bind(now)
        .bind(edited.map(|_| if by.is_admin { "diubah admin sebelum disetujui" } else { "diubah atasan sebelum disetujui" }))
        .bind(id)
        .bind(now)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if changed == 0 {
            drop(tx);
            return Err(self.why_not(id, "menunggu", now).await?);
        }
        let note = if edited.is_some() { "disetujui dengan perubahan" } else { "disetujui" };
        audit(&mut tx, now, &by.user_id, "usulan_disetujui", &format!("approval:{id}"), note).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn reject(&self, id: i64, by: &Decider, reason: &str, now: DateTime<Utc>) -> Result<()> {
        if !by.is_admin && !by.is_lead {
            return Err(GateError::NotAllowed);
        }
        if reason.trim().is_empty() {
            return Err(GateError::ReasonRequired);
        }
        let mut tx = self.pool.begin().await?;
        let changed = sqlx::query(
            "UPDATE approval SET status='ditolak', decided_by=?, decided_at=?, decision_note=? WHERE id=? AND status='menunggu'",
        )
        .bind(&by.user_id)
        .bind(now)
        .bind(reason.trim())
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if changed == 0 {
            drop(tx);
            return Err(self.why_not(id, "menunggu", now).await?);
        }
        audit(&mut tx, now, &by.user_id, "usulan_ditolak", &format!("approval:{id}"), reason.trim()).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Menukar persetujuan dengan izin menjalankan aksi, tepat satu kali.
    ///
    /// `current_version` dihitung ulang oleh pemanggil sesaat sebelum aksi dijalankan.
    pub async fn redeem<A: Action>(&self, id: i64, current_version: &str, now: DateTime<Utc>) -> Result<Approved<A>> {
        let row = sqlx::query("SELECT tool, args, fingerprint, data_version, status, expires_at FROM approval WHERE id=?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(GateError::NotFound)?;
        let status: String = row.get("status");
        if status != "disetujui" {
            return Err(GateError::WrongStatus(status));
        }
        let args: Value = serde_json::from_str(row.get::<&str, _>("args"))?;
        let tool: &str = row.get("tool");
        if tool != A::TOOL || fingerprint(tool, &args) != row.get::<&str, _>("fingerprint") {
            self.close(id, "gagal", "sidik tidak cocok", now).await?;
            return Err(GateError::Tampered);
        }
        if row.get::<DateTime<Utc>, _>("expires_at") <= now {
            self.close(id, "kedaluwarsa", "melewati batas waktu", now).await?;
            return Err(GateError::Expired);
        }
        if row.get::<&str, _>("data_version") != current_version {
            self.close(id, "usang", "data berubah setelah diusulkan", now).await?;
            return Err(GateError::Stale);
        }
        let action: A = serde_json::from_value(args)?;
        // Syarat status di WHERE menjamin hanya satu pemanggil yang berhasil.
        let won = sqlx::query("UPDATE approval SET status='dijalankan' WHERE id=? AND status='disetujui'")
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if won == 0 {
            return Err(GateError::WrongStatus("dijalankan".into()));
        }
        let mut tx = self.pool.begin().await?;
        audit(&mut tx, now, "sistem", "aksi_dijalankan", &format!("approval:{id}"), A::TOOL).await?;
        tx.commit().await?;
        Ok(Approved { action, approval_id: id })
    }

    /// Mencatat bahwa aksi yang sudah ditukar ternyata gagal dijalankan.
    pub async fn mark_failed(&self, id: i64, why: &str, now: DateTime<Utc>) -> Result<()> {
        self.close(id, "gagal", why, now).await
    }

    /// Menutup usulan yang tidak lagi relevan, misalnya karena izinnya dibatalkan.
    pub async fn withdraw(&self, id: i64, why: &str, now: DateTime<Utc>) -> Result<()> {
        self.close(id, "ditarik", why, now).await
    }

    pub async fn expire_due(&self, now: DateTime<Utc>) -> Result<Vec<i64>> {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM approval WHERE status='menunggu' AND expires_at <= ?")
            .bind(now)
            .fetch_all(&self.pool)
            .await?;
        for id in &ids {
            self.close(*id, "kedaluwarsa", "melewati batas waktu", now).await?;
        }
        Ok(ids)
    }

    pub async fn get(&self, id: i64) -> Result<Approval> {
        let row = sqlx::query("SELECT * FROM approval WHERE id=?").bind(id).fetch_optional(&self.pool).await?;
        from_row(&row.ok_or(GateError::NotFound)?)
    }

    pub async fn list(&self, only_waiting: bool, limit: i64) -> Result<Vec<Approval>> {
        let rows = sqlx::query("SELECT * FROM approval WHERE (?1 = 0 OR status='menunggu') ORDER BY id DESC LIMIT ?2")
            .bind(only_waiting)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(from_row).collect()
    }

    async fn close(&self, id: i64, status: &str, why: &str, now: DateTime<Utc>) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE approval SET status=?, decision_note=COALESCE(decision_note, ?) WHERE id=?")
            .bind(status)
            .bind(why)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(&mut tx, now, "sistem", &format!("usulan_{status}"), &format!("approval:{id}"), why).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn why_not(&self, id: i64, wanted: &str, now: DateTime<Utc>) -> Result<GateError> {
        let a = self.get(id).await?;
        if a.status == wanted && a.expires_at <= now {
            self.close(id, "kedaluwarsa", "melewati batas waktu", now).await?;
            return Ok(GateError::Expired);
        }
        Ok(GateError::WrongStatus(a.status))
    }
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<Approval> {
    let json = |c: &str| serde_json::from_str::<Value>(r.get::<&str, _>(c));
    Ok(Approval {
        id: r.get("id"),
        tool: r.get("tool"),
        tier: r.get("tier"),
        needs_pin: r.get("needs_pin"),
        title: r.get("title"),
        reason: r.get("reason"),
        args: json("args")?,
        before: json("before")?,
        after: json("after")?,
        evidence: json("evidence")?,
        status: r.get("status"),
        run_id: r.get("run_id"),
        proposed_by: r.get("proposed_by"),
        created_at: r.get("created_at"),
        expires_at: r.get("expires_at"),
        decided_by: r.get("decided_by"),
        decided_at: r.get("decided_at"),
        decision_note: r.get("decision_note"),
    })
}
