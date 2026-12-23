//! Jejak kerja agen: setiap proses dan setiap langkahnya.

use crate::{Db, Result, StoreError};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{sqlite::SqliteRow, Row};

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub user_id: String,
    pub model: String,
    /// berjalan, menunggu_persetujuan, menunggu_staf, selesai, gagal, atau dihentikan
    pub status: String,
    #[serde(skip)]
    pub state: Value,
    pub answer: Option<Value>,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub id: i64,
    pub run_id: i64,
    pub label: String,
    pub tool: Option<String>,
    pub tier: Option<String>,
    pub args: Option<Value>,
    pub result: Option<Value>,
    pub status: String,
    pub approval_id: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct NewStep<'a> {
    pub label: &'a str,
    pub tool: Option<&'a str>,
    pub tier: Option<&'a str>,
    pub args: Option<&'a Value>,
    pub result: Option<&'a Value>,
    pub status: &'a str,
    pub approval_id: Option<i64>,
}

fn json(r: &SqliteRow, c: &str) -> Result<Option<Value>> {
    Ok(r.get::<Option<&str>, _>(c).map(serde_json::from_str).transpose()?)
}

fn run_row(r: &SqliteRow) -> Result<Run> {
    Ok(Run {
        id: r.get("id"),
        kind: r.get("kind"),
        title: r.get("title"),
        user_id: r.get("user_id"),
        model: r.get("model"),
        status: r.get("status"),
        state: json(r, "state")?.unwrap_or_default(),
        answer: json(r, "answer")?,
        tokens_in: r.get("tokens_in"),
        tokens_out: r.get("tokens_out"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    })
}

pub async fn start(db: &Db, kind: &str, title: &str, user: &str, model: &str, state: &Value, now: DateTime<Utc>) -> Result<i64> {
    Ok(sqlx::query(
        "INSERT INTO agent_run (kind, title, user_id, model, status, state, created_at, updated_at) VALUES (?,?,?,?,'berjalan',?,?,?)",
    )
    .bind(kind)
    .bind(title)
    .bind(user)
    .bind(model)
    .bind(state.to_string())
    .bind(now)
    .bind(now)
    .execute(db)
    .await?
    .last_insert_rowid())
}

pub async fn step(db: &Db, run_id: i64, s: NewStep<'_>, now: DateTime<Utc>) -> Result<i64> {
    let id = sqlx::query(
        "INSERT INTO agent_step (run_id, label, tool, tier, args, result, status, approval_id, created_at) VALUES (?,?,?,?,?,?,?,?,?)",
    )
    .bind(run_id)
    .bind(s.label)
    .bind(s.tool)
    .bind(s.tier)
    .bind(s.args.map(Value::to_string))
    .bind(s.result.map(Value::to_string))
    .bind(s.status)
    .bind(s.approval_id)
    .bind(now)
    .execute(db)
    .await?
    .last_insert_rowid();
    sqlx::query("UPDATE agent_run SET updated_at=? WHERE id=?").bind(now).bind(run_id).execute(db).await?;
    Ok(id)
}

pub async fn finish_step(db: &Db, id: i64, status: &str, result: Option<&Value>) -> Result<()> {
    sqlx::query("UPDATE agent_step SET status=?, result=COALESCE(?, result) WHERE id=?")
        .bind(status)
        .bind(result.map(Value::to_string))
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn step_for_approval(db: &Db, approval_id: i64) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar("SELECT id FROM agent_step WHERE approval_id=? ORDER BY id DESC LIMIT 1")
        .bind(approval_id)
        .fetch_optional(db)
        .await?)
}

pub async fn set_status(db: &Db, id: i64, status: &str, answer: Option<&Value>, now: DateTime<Utc>) -> Result<()> {
    // Proses yang sudah dihentikan pengguna tidak boleh hidup kembali.
    sqlx::query("UPDATE agent_run SET status=?, answer=COALESCE(?, answer), updated_at=? WHERE id=? AND status<>'dihentikan'")
        .bind(status)
        .bind(answer.map(Value::to_string))
        .bind(now)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn save_state(db: &Db, id: i64, state: &Value) -> Result<()> {
    sqlx::query("UPDATE agent_run SET state=? WHERE id=?").bind(state.to_string()).bind(id).execute(db).await?;
    Ok(())
}

pub async fn add_tokens(db: &Db, id: i64, input: i64, output: i64) -> Result<()> {
    sqlx::query("UPDATE agent_run SET tokens_in=tokens_in+?, tokens_out=tokens_out+? WHERE id=?")
        .bind(input)
        .bind(output)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn get(db: &Db, id: i64) -> Result<Run> {
    let row = sqlx::query("SELECT * FROM agent_run WHERE id=?").bind(id).fetch_optional(db).await?;
    run_row(&row.ok_or(StoreError::NotFound)?)
}

pub async fn list(db: &Db, limit: i64) -> Result<Vec<Run>> {
    let rows = sqlx::query("SELECT * FROM agent_run ORDER BY id DESC LIMIT ?").bind(limit).fetch_all(db).await?;
    rows.iter().map(run_row).collect()
}

pub async fn steps(db: &Db, run_id: i64) -> Result<Vec<Step>> {
    let rows = sqlx::query("SELECT * FROM agent_step WHERE run_id=? ORDER BY id").bind(run_id).fetch_all(db).await?;
    rows.iter()
        .map(|r| {
            Ok(Step {
                id: r.get("id"),
                run_id: r.get("run_id"),
                label: r.get("label"),
                tool: r.get("tool"),
                tier: r.get("tier"),
                args: json(r, "args")?,
                result: json(r, "result")?,
                status: r.get("status"),
                approval_id: r.get("approval_id"),
                created_at: r.get("created_at"),
            })
        })
        .collect()
}
