//! Membaca basis data perusahaan tanpa API. Crate ini tidak punya satu pun kueri yang menulis.

pub mod suggest;

use serde::{Deserialize, Serialize};
use sqlx::{
    mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode},
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    AssertSqlSafe, MySqlPool, PgPool, Row, SqlitePool,
};
use std::{collections::BTreeMap, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mysql,
    Postgres,
    /// Berkas SQLite. Berguna untuk mencoba tanpa server.
    Sqlite,
}

/// Kata sandi tidak ikut di sini karena struktur ini disimpan di basis data aplikasi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub kind: Kind,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    /// Nama basis data, atau lokasi berkas untuk SQLite.
    pub database: String,
    #[serde(default)]
    pub user: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub data_type: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectorError {
    #[error("Tidak bisa terhubung ke basis data. Periksa alamat, nama basis data, dan akunnya. ({0})")]
    Connect(String),
    #[error("Basis data menolak permintaan: {0}")]
    Query(String),
    #[error("Tabel atau kolom \u{201c}{0}\u{201d} tidak ada di basis data.")]
    Unknown(String),
}

pub type Result<T> = std::result::Result<T, ConnectorError>;
pub type RowMap = BTreeMap<String, Option<String>>;

impl From<sqlx::Error> for ConnectorError {
    fn from(e: sqlx::Error) -> Self {
        Self::Query(e.to_string().chars().take(240).collect())
    }
}

pub enum Source {
    Mysql(MySqlPool),
    Postgres(PgPool),
    Sqlite(SqlitePool),
}

impl Source {
    pub async fn connect(c: &Config, password: &str) -> Result<Self> {
        let wait = Duration::from_secs(8);
        let fail = |e: sqlx::Error| ConnectorError::Connect(e.to_string().chars().take(200).collect());
        match c.kind {
            Kind::Mysql => {
                let o = MySqlConnectOptions::new()
                    .host(&c.host)
                    .port(c.port)
                    .database(&c.database)
                    .username(&c.user)
                    .password(password)
                    .ssl_mode(MySqlSslMode::Preferred);
                let pool =
                    MySqlPoolOptions::new().max_connections(2).acquire_timeout(wait).connect_with(o).await.map_err(fail)?;
                Ok(Self::Mysql(pool))
            }
            Kind::Postgres => {
                let o = PgConnectOptions::new()
                    .host(&c.host)
                    .port(c.port)
                    .database(&c.database)
                    .username(&c.user)
                    .password(password)
                    .ssl_mode(PgSslMode::Prefer)
                    // Lapisan kedua bila akunnya ternyata punya hak tulis.
                    .options([("default_transaction_read_only", "on")]);
                let pool = PgPoolOptions::new().max_connections(2).acquire_timeout(wait).connect_with(o).await.map_err(fail)?;
                Ok(Self::Postgres(pool))
            }
            Kind::Sqlite => {
                let o = SqliteConnectOptions::new().filename(&c.database).read_only(true);
                let pool =
                    SqlitePoolOptions::new().max_connections(1).acquire_timeout(wait).connect_with(o).await.map_err(fail)?;
                Ok(Self::Sqlite(pool))
            }
        }
    }

    pub async fn tables(&self) -> Result<Vec<Table>> {
        const MYSQL: &str = "SELECT CAST(table_name AS CHAR), CAST(column_name AS CHAR), CAST(data_type AS CHAR)
            FROM information_schema.columns WHERE table_schema = DATABASE() ORDER BY table_name, ordinal_position";
        const POSTGRES: &str = "SELECT table_name::text, column_name::text, data_type::text FROM information_schema.columns
            WHERE table_schema = 'public' ORDER BY table_name, ordinal_position";
        const SQLITE: &str = "SELECT m.name, c.name, c.type FROM sqlite_master m JOIN pragma_table_info(m.name) c
            WHERE m.type IN ('table','view') AND m.name NOT LIKE 'sqlite_%' ORDER BY m.name, c.cid";
        let rows: Vec<(String, String, String)> = match self {
            Self::Mysql(p) => sqlx::query_as(MYSQL).fetch_all(p).await?,
            Self::Postgres(p) => sqlx::query_as(POSTGRES).fetch_all(p).await?,
            Self::Sqlite(p) => sqlx::query_as(SQLITE).fetch_all(p).await?,
        };
        let mut out: Vec<Table> = Vec::new();
        for (table, name, data_type) in rows {
            if out.last().is_none_or(|t| t.name != table) {
                out.push(Table { name: table, columns: Vec::new() });
            }
            if let Some(t) = out.last_mut() {
                t.columns.push(Column { name, data_type });
            }
        }
        Ok(out)
    }

    /// Hak tulis yang dimiliki akun. Dipakai untuk memberi peringatan, bukan untuk menulis.
    pub async fn can_write(&self) -> Result<bool> {
        Ok(match self {
            Self::Mysql(p) => {
                let grants: Vec<String> = sqlx::query_scalar("SHOW GRANTS").fetch_all(p).await?;
                grants.iter().any(|g| grants_write(g))
            }
            Self::Postgres(p) => {
                sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM information_schema.table_privileges
                     WHERE table_schema='public' AND grantee IN (current_user, 'PUBLIC') AND privilege_type IN ('INSERT','UPDATE','DELETE'))",
                )
                .fetch_one(p)
                .await?
            }
            // Berkas selalu dibuka baca saja.
            Self::Sqlite(_) => false,
        })
    }

    /// Membaca kolom yang dipetakan. Nama tabel dan kolom dicocokkan dengan skema sebelum dipakai.
    pub async fn read(&self, table: &str, columns: &BTreeMap<String, String>, limit: i64) -> Result<Vec<RowMap>> {
        let schema = self.tables().await?;
        let found = schema.iter().find(|t| t.name == table).ok_or_else(|| ConnectorError::Unknown(table.into()))?;
        if let Some(missing) = columns.values().find(|c| !found.columns.iter().any(|x| x.name == **c)) {
            return Err(ConnectorError::Unknown(missing.clone()));
        }
        if columns.is_empty() {
            return Ok(Vec::new());
        }
        let list: Vec<String> = columns.values().map(|c| self.as_text(c)).collect();
        let sql = format!("SELECT {} FROM {} LIMIT {}", list.join(", "), self.quote(table), limit.clamp(1, 100_000));
        let keys: Vec<&String> = columns.keys().collect();
        macro_rules! fetch {
            ($pool:expr) => {
                sqlx::query(AssertSqlSafe(sql))
                    .fetch_all($pool)
                    .await?
                    .iter()
                    .map(|r| keys.iter().enumerate().map(|(i, k)| ((*k).clone(), r.get::<Option<String>, _>(i))).collect())
                    .collect()
            };
        }
        Ok(match self {
            Self::Mysql(p) => fetch!(p),
            Self::Postgres(p) => fetch!(p),
            Self::Sqlite(p) => fetch!(p),
        })
    }

    fn quote(&self, name: &str) -> String {
        match self {
            Self::Mysql(_) => format!("`{}`", name.replace('`', "``")),
            _ => format!("\"{}\"", name.replace('"', "\"\"")),
        }
    }

    fn as_text(&self, column: &str) -> String {
        let c = self.quote(column);
        match self {
            Self::Mysql(_) => format!("CAST({c} AS CHAR)"),
            _ => format!("CAST({c} AS TEXT)"),
        }
    }
}

fn grants_write(grant: &str) -> bool {
    let what = grant.to_uppercase();
    let what = what.split(" ON ").next().unwrap_or_default().to_owned();
    ["ALL PRIVILEGES", "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE"].iter().any(|w| what.contains(w))
}

/// Perintah siap salin untuk membuat akun baca saja.
pub fn read_only_account_sql(c: &Config) -> String {
    let db = &c.database;
    match c.kind {
        Kind::Mysql => format!("CREATE USER 'hris_baca'@'%' IDENTIFIED BY 'ganti-kata-sandi-ini';\nGRANT SELECT ON `{db}`.* TO 'hris_baca'@'%';"),
        Kind::Postgres => format!(
            "CREATE ROLE hris_baca LOGIN PASSWORD 'ganti-kata-sandi-ini';\nGRANT CONNECT ON DATABASE \"{db}\" TO hris_baca;\nGRANT USAGE ON SCHEMA public TO hris_baca;\nGRANT SELECT ON ALL TABLES IN SCHEMA public TO hris_baca;"
        ),
        Kind::Sqlite => "-- Berkas SQLite selalu dibuka baca saja.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_grants_are_detected() {
        assert!(!grants_write("GRANT USAGE ON *.* TO `baca`@`%`"));
        assert!(!grants_write("GRANT SELECT ON `hr_update`.* TO `baca`@`%`"));
        assert!(grants_write("GRANT SELECT, INSERT ON `hr`.* TO `x`@`%`"));
        assert!(grants_write("GRANT ALL PRIVILEGES ON `hr`.* TO `root`@`%`"));
    }
}
