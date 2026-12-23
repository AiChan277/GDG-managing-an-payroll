use crate::{Db, Result};
use serde::{de::DeserializeOwned, Serialize};

pub async fn get<T: DeserializeOwned>(db: &Db, key: &str) -> Result<Option<T>> {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM setting WHERE key=?").bind(key).fetch_optional(db).await?;
    Ok(raw.map(|r| serde_json::from_str(&r)).transpose()?)
}

pub async fn set<T: Serialize>(db: &Db, key: &str, value: &T) -> Result<()> {
    sqlx::query("INSERT INTO setting (key, value) VALUES (?,?) ON CONFLICT (key) DO UPDATE SET value=excluded.value")
        .bind(key)
        .bind(serde_json::to_string(value)?)
        .execute(db)
        .await?;
    Ok(())
}
