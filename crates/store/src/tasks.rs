use crate::{invalid, leave, people, schedule, settings, Db, Result, StoreError};
use chrono::{DateTime, Duration, Local, Utc};
use domain::score::{rank, Candidate, Need, Ranked, Weights};
use gate::{actions::AssignTask, Approved};
use serde::Serialize;
use sqlx::{sqlite::SqliteRow, Row};
use std::collections::HashMap;

/// Setelah dua penolakan, keputusan kembali ke admin.
pub const MAX_DECLINES: i64 = 2;

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub owner_id: String,
    pub hours: f64,
    pub complexity: i64,
    pub required_skill: Option<String>,
    pub support_skills: Vec<String>,
    pub due: DateTime<Utc>,
    pub status: String,
    pub progress: String,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Transfer {
    pub id: i64,
    pub task_id: i64,
    pub leave_id: Option<i64>,
    pub from_id: String,
    pub to_id: String,
    pub score: Option<f64>,
    pub handover: String,
    pub status: String,
    pub decline_reason: Option<String>,
    pub run_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub answered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Load {
    pub hours: f64,
    pub avg_complexity: f64,
    pub tasks: i64,
}

fn task_row(r: &SqliteRow) -> Result<Task> {
    Ok(Task {
        id: r.get("id"),
        title: r.get("title"),
        description: r.get("description"),
        owner_id: r.get("owner_id"),
        hours: r.get("hours"),
        complexity: r.get("complexity"),
        required_skill: r.get("required_skill"),
        support_skills: serde_json::from_str(r.get("support_skills"))?,
        due: r.get("due"),
        status: r.get("status"),
        progress: r.get("progress"),
        completed_at: r.get("completed_at"),
    })
}

fn transfer_row(r: &SqliteRow) -> Transfer {
    Transfer {
        id: r.get("id"),
        task_id: r.get("task_id"),
        leave_id: r.get("leave_id"),
        from_id: r.get("from_id"),
        to_id: r.get("to_id"),
        score: r.get("score"),
        handover: r.get("handover"),
        status: r.get("status"),
        decline_reason: r.get("decline_reason"),
        run_id: r.get("run_id"),
        created_at: r.get("created_at"),
        expires_at: r.get("expires_at"),
        answered_at: r.get("answered_at"),
    }
}

pub async fn get(db: &Db, id: i64) -> Result<Task> {
    let row = sqlx::query("SELECT * FROM task WHERE id=?").bind(id).fetch_optional(db).await?;
    task_row(&row.ok_or(StoreError::NotFound)?)
}

pub async fn active(db: &Db, owner: Option<&str>) -> Result<Vec<Task>> {
    let rows = sqlx::query("SELECT * FROM task WHERE status='aktif' AND (?1 IS NULL OR owner_id=?1) ORDER BY due")
        .bind(owner)
        .fetch_all(db)
        .await?;
    rows.iter().map(task_row).collect()
}

pub async fn recent_done(db: &Db, owner: &str, limit: i64) -> Result<Vec<Task>> {
    let rows = sqlx::query("SELECT * FROM task WHERE status='selesai' AND owner_id=? ORDER BY completed_at DESC LIMIT ?")
        .bind(owner)
        .bind(limit)
        .fetch_all(db)
        .await?;
    rows.iter().map(task_row).collect()
}

pub struct NewTask<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub owner_id: &'a str,
    pub hours: f64,
    pub complexity: i64,
    pub required_skill: Option<&'a str>,
    pub support_skills: &'a [String],
    pub due: DateTime<Utc>,
}

pub async fn create(db: &Db, t: &NewTask<'_>) -> Result<i64> {
    if t.title.trim().is_empty() {
        return invalid("Judul tugas wajib diisi.");
    }
    if !(t.hours > 0.0 && t.hours <= 80.0) {
        return invalid("Perkiraan jam harus antara 0 dan 80.");
    }
    if !(1..=5).contains(&t.complexity) {
        return invalid("Kerumitan harus 1 sampai 5.");
    }
    people::get(db, t.owner_id).await?;
    Ok(sqlx::query(
        "INSERT INTO task (title, description, owner_id, hours, complexity, required_skill, support_skills, due) VALUES (?,?,?,?,?,?,?,?)",
    )
    .bind(t.title.trim())
    .bind(t.description.trim())
    .bind(t.owner_id)
    .bind(t.hours)
    .bind(t.complexity)
    .bind(t.required_skill.filter(|s| !s.is_empty()))
    .bind(serde_json::to_string(t.support_skills)?)
    .bind(t.due)
    .execute(db)
    .await?
    .last_insert_rowid())
}

pub async fn complete(db: &Db, id: i64, owner: &str, now: DateTime<Utc>) -> Result<()> {
    let n = sqlx::query("UPDATE task SET status='selesai', completed_at=? WHERE id=? AND owner_id=? AND status='aktif'")
        .bind(now)
        .bind(id)
        .bind(owner)
        .execute(db)
        .await?
        .rows_affected();
    if n == 0 {
        invalid("Tugas ini bukan milikmu atau sudah selesai.")
    } else {
        Ok(())
    }
}

pub async fn set_progress(db: &Db, id: i64, owner: &str, progress: &str) -> Result<()> {
    let n = sqlx::query("UPDATE task SET progress=? WHERE id=? AND owner_id=? AND status='aktif'")
        .bind(progress.trim())
        .bind(id)
        .bind(owner)
        .execute(db)
        .await?
        .rows_affected();
    if n == 0 {
        invalid("Tugas ini bukan milikmu atau sudah selesai.")
    } else {
        Ok(())
    }
}

pub async fn loads(db: &Db) -> Result<HashMap<String, Load>> {
    let rows = sqlx::query(
        "SELECT owner_id, SUM(hours) AS hours, AVG(complexity) AS cx, COUNT(*) AS n FROM task WHERE status='aktif' GROUP BY owner_id",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| (r.get("owner_id"), Load { hours: r.get("hours"), avg_complexity: r.get("cx"), tasks: r.get("n") }))
        .collect())
}

pub async fn weights(db: &Db) -> Result<Weights> {
    Ok(settings::get(db, "score_weights").await?.unwrap_or_default())
}

/// Semua kandidat untuk satu tugas, termasuk yang gugur beserta alasannya.
pub async fn candidates(db: &Db, task: &Task, leave_id: Option<i64>, now: DateTime<Local>) -> Result<Vec<Ranked>> {
    let today = now.date_naive();
    let due = task.due.with_timezone(&Local).date_naive().max(today);
    // Tugas dengan tenggat jauh cukup dicocokkan dengan jadwal dua minggu ke depan.
    let until = due.min(today + Duration::days(14));
    let loads = loads(db).await?;
    let on_shift: Vec<String> = schedule::between(db, today, until).await?.into_iter().map(|a| a.employee_id).collect();
    let declined: Vec<String> = sqlx::query_scalar(
        "SELECT to_id FROM task_transfer WHERE task_id=? AND leave_id IS ? AND status IN ('ditolak','kedaluwarsa')",
    )
    .bind(task.id)
    .bind(leave_id)
    .fetch_all(db)
    .await?;
    let mut list = Vec::new();
    for e in people::all(db).await? {
        if e.id == task.owner_id {
            continue;
        }
        let load = loads.get(&e.id).copied().unwrap_or(Load { hours: 0.0, avg_complexity: 1.0, tasks: 0 });
        let away = leave::days_off(db, &e.id, today, until).await?;
        list.push(Candidate {
            busy_hours: load.hours,
            capacity_hours: e.weekly_capacity,
            avg_complexity: load.avg_complexity,
            on_leave: !away.is_empty(),
            shift_matches: on_shift.contains(&e.id),
            declined_before: declined.contains(&e.id),
            skills: e.skills,
            employee_id: e.id,
        });
    }
    let need =
        Need { hours: task.hours, required_skill: task.required_skill.clone(), support_skills: task.support_skills.clone() };
    Ok(rank(&list, &need, weights(db).await?))
}

/// Berubah bila pemilik tugas atau beban penerima berubah setelah diusulkan.
pub async fn version(db: &Db, a: &AssignTask) -> Result<String> {
    let t = get(db, a.task_id).await?;
    let load = loads(db).await?.get(&a.to).copied().unwrap_or_default();
    let open: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task_transfer WHERE task_id=? AND status='menunggu_staf'")
        .bind(a.task_id)
        .fetch_one(db)
        .await?;
    Ok(format!("tugas:{}:{}:{}:{}:{:.1}:{open}", t.id, t.owner_id, t.status, a.to, load.hours))
}

/// Menawarkan tugas ke penerima. Pemilik tugas belum berubah sampai penerima setuju.
pub async fn offer(
    db: &Db,
    approved: Approved<AssignTask>,
    leave_id: Option<i64>,
    run_id: Option<i64>,
    now: DateTime<Utc>,
) -> Result<Transfer> {
    let a = approved.action();
    let task = get(db, a.task_id).await?;
    if a.to == task.owner_id {
        return invalid("Penerima sudah memiliki tugas ini.");
    }
    people::get(db, &a.to).await?;
    let half_left = (task.due - now) / 2;
    let expires = now + half_left.clamp(Duration::hours(1), Duration::hours(24));
    let id = sqlx::query(
        "INSERT INTO task_transfer (task_id, leave_id, from_id, to_id, score, handover, status, run_id, created_at, expires_at)
         VALUES (?,?,?,?,?,?,'menunggu_staf',?,?,?)",
    )
    .bind(a.task_id)
    .bind(leave_id)
    .bind(&task.owner_id)
    .bind(&a.to)
    .bind(a.score)
    .bind(&a.handover)
    .bind(run_id)
    .bind(now)
    .bind(expires)
    .execute(db)
    .await?
    .last_insert_rowid();
    transfer(db, id).await
}

pub async fn transfer(db: &Db, id: i64) -> Result<Transfer> {
    let row = sqlx::query("SELECT * FROM task_transfer WHERE id=?").bind(id).fetch_optional(db).await?;
    Ok(transfer_row(&row.ok_or(StoreError::NotFound)?))
}

pub async fn transfers(db: &Db, to: Option<&str>, only_open: bool) -> Result<Vec<Transfer>> {
    let rows = sqlx::query(
        "SELECT * FROM task_transfer WHERE (?1 IS NULL OR to_id=?1) AND (?2=0 OR status='menunggu_staf') ORDER BY id DESC LIMIT 100",
    )
    .bind(to)
    .bind(only_open)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(transfer_row).collect())
}

pub async fn answer(db: &Db, id: i64, employee_id: &str, accept: bool, reason: &str, now: DateTime<Utc>) -> Result<Transfer> {
    if !accept && reason.trim().is_empty() {
        return invalid("Tuliskan alasan singkat supaya admin bisa mencari orang yang tepat.");
    }
    let t = transfer(db, id).await?;
    if t.to_id != employee_id {
        return Err(StoreError::NotFound);
    }
    let mut tx = db.begin().await?;
    let n = sqlx::query(
        "UPDATE task_transfer SET status=?, decline_reason=?, answered_at=? WHERE id=? AND status='menunggu_staf' AND expires_at > ?",
    )
    .bind(if accept { "diterima" } else { "ditolak" })
    .bind(Some(reason.trim()).filter(|r| !accept && !r.is_empty()))
    .bind(now)
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        return invalid("Tawaran ini sudah dijawab atau kedaluwarsa.");
    }
    if accept {
        let moved = sqlx::query("UPDATE task SET owner_id=?, progress=? WHERE id=? AND owner_id=? AND status='aktif'")
            .bind(&t.to_id)
            .bind(&t.handover)
            .bind(t.task_id)
            .bind(&t.from_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if moved == 0 {
            return invalid("Tugas ini sudah selesai atau sudah dipindahkan.");
        }
    }
    tx.commit().await?;
    transfer(db, id).await
}

/// Menandai tawaran yang tidak dijawab sampai batas waktunya.
pub async fn expire_offers(db: &Db, now: DateTime<Utc>) -> Result<Vec<Transfer>> {
    let rows = sqlx::query(
        "UPDATE task_transfer SET status='kedaluwarsa', answered_at=?1 WHERE status='menunggu_staf' AND expires_at<=?1 RETURNING *",
    )
    .bind(now)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(transfer_row).collect())
}

pub async fn declines(db: &Db, task_id: i64, leave_id: Option<i64>) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COUNT(*) FROM task_transfer WHERE task_id=? AND leave_id IS ? AND status IN ('ditolak','kedaluwarsa')",
    )
    .bind(task_id)
    .bind(leave_id)
    .fetch_one(db)
    .await?)
}
