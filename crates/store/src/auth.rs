use crate::{invalid, Db, Result, StoreError};
use argon2::{
    password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier},
    Argon2,
};
use serde::Serialize;
use sqlx::Row;

#[derive(Debug, Clone, Serialize)]
pub struct Account {
    pub employee_id: String,
    pub username: String,
    pub role: String,
}

pub fn hash(secret: &str) -> Result<String> {
    Argon2::default()
        .hash_password(secret.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| StoreError::Invalid(format!("Kata sandi tidak bisa diproses: {e}")))
}

fn matches(secret: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| Argon2::default().verify_password(secret.as_bytes(), &h).is_ok())
}

pub async fn login(db: &Db, username: &str, password: &str) -> Result<Account> {
    let row =
        sqlx::query("SELECT u.* FROM user_account u JOIN employee e ON e.id=u.employee_id WHERE u.username=? AND e.active=1")
            .bind(username.trim().to_lowercase())
            .fetch_optional(db)
            .await?;
    match row {
        Some(r) if matches(password, r.get("password_hash")) => {
            Ok(Account { employee_id: r.get("employee_id"), username: r.get("username"), role: r.get("role") })
        }
        // Pesan yang sama untuk kedua kasus supaya nama pengguna tidak bisa ditebak.
        _ => invalid("Nama pengguna atau kata sandi salah."),
    }
}

pub async fn verify_pin(db: &Db, employee_id: &str, pin: &str) -> Result<bool> {
    let stored: Option<Option<String>> =
        sqlx::query_scalar("SELECT pin_hash FROM user_account WHERE employee_id=?").bind(employee_id).fetch_optional(db).await?;
    Ok(stored.flatten().is_some_and(|h| matches(pin, &h)))
}

pub async fn create(
    db: &Db,
    employee_id: &str,
    username: &str,
    role: &str,
    password_hash: &str,
    pin_hash: Option<&str>,
) -> Result<()> {
    sqlx::query("INSERT INTO user_account (employee_id, username, role, password_hash, pin_hash) VALUES (?,?,?,?,?)")
        .bind(employee_id)
        .bind(username)
        .bind(role)
        .bind(password_hash)
        .bind(pin_hash)
        .execute(db)
        .await?;
    Ok(())
}
