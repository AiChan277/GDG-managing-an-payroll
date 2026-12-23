use crate::{Db, Result, StoreError};
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqliteRow, Row};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Employee {
    pub id: String,
    pub name: String,
    pub unit: String,
    pub position: String,
    pub work_type: String,
    pub supervisor_id: Option<String>,
    pub email: String,
    pub ptkp: Option<String>,
    pub base_wage: i64,
    pub fixed_allowance: i64,
    pub jkk_bps: i64,
    pub weekly_capacity: f64,
    pub skills: Vec<String>,
    pub leave_quota: i64,
    pub active: bool,
    pub source: String,
}

/// Data pegawai tanpa upah, untuk rekan kerja dan atasan.
#[derive(Debug, Clone, Serialize)]
pub struct PublicProfile {
    pub id: String,
    pub name: String,
    pub unit: String,
    pub position: String,
}

fn from_row(r: &SqliteRow) -> Result<Employee> {
    Ok(Employee {
        id: r.get("id"),
        name: r.get("name"),
        unit: r.get("unit"),
        position: r.get("position"),
        work_type: r.get("work_type"),
        supervisor_id: r.get("supervisor_id"),
        email: r.get("email"),
        ptkp: r.get("ptkp"),
        base_wage: r.get("base_wage"),
        fixed_allowance: r.get("fixed_allowance"),
        jkk_bps: r.get("jkk_bps"),
        weekly_capacity: r.get("weekly_capacity"),
        skills: serde_json::from_str(r.get("skills"))?,
        leave_quota: r.get("leave_quota"),
        active: r.get("active"),
        source: r.get("source"),
    })
}

pub async fn all(db: &Db) -> Result<Vec<Employee>> {
    let rows = sqlx::query("SELECT * FROM employee WHERE active=1 ORDER BY id").fetch_all(db).await?;
    rows.iter().map(from_row).collect()
}

pub async fn get(db: &Db, id: &str) -> Result<Employee> {
    let row = sqlx::query("SELECT * FROM employee WHERE id=?").bind(id).fetch_optional(db).await?;
    from_row(&row.ok_or(StoreError::NotFound)?)
}

pub(crate) async fn get_in(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, id: &str) -> Result<Employee> {
    let row = sqlx::query("SELECT * FROM employee WHERE id=?").bind(id).fetch_optional(&mut **tx).await?;
    from_row(&row.ok_or(StoreError::NotFound)?)
}

pub async fn directory(db: &Db) -> Result<Vec<PublicProfile>> {
    Ok(all(db).await?.into_iter().map(|e| PublicProfile { id: e.id, name: e.name, unit: e.unit, position: e.position }).collect())
}

pub async fn reports_to(db: &Db, supervisor: &str) -> Result<Vec<Employee>> {
    Ok(all(db).await?.into_iter().filter(|e| e.supervisor_id.as_deref() == Some(supervisor)).collect())
}

/// Menambah atau memperbarui pegawai. Dipakai data contoh dan sinkronisasi dari basis data perusahaan.
pub async fn upsert(db: impl sqlx::SqliteExecutor<'_>, e: &Employee) -> Result<()> {
    sqlx::query(
        "INSERT INTO employee (id,name,unit,position,work_type,supervisor_id,email,ptkp,base_wage,fixed_allowance,
         jkk_bps,weekly_capacity,skills,leave_quota,active,source) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT (id) DO UPDATE SET name=excluded.name, unit=excluded.unit, position=excluded.position,
         email=excluded.email, ptkp=excluded.ptkp, base_wage=excluded.base_wage,
         fixed_allowance=excluded.fixed_allowance, active=excluded.active, source=excluded.source",
    )
    .bind(&e.id)
    .bind(&e.name)
    .bind(&e.unit)
    .bind(&e.position)
    .bind(&e.work_type)
    .bind(&e.supervisor_id)
    .bind(&e.email)
    .bind(&e.ptkp)
    .bind(e.base_wage)
    .bind(e.fixed_allowance)
    .bind(e.jkk_bps)
    .bind(e.weekly_capacity)
    .bind(serde_json::to_string(&e.skills)?)
    .bind(e.leave_quota)
    .bind(e.active)
    .bind(&e.source)
    .execute(db)
    .await?;
    Ok(())
}
