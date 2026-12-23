use connector::{suggest, Config, ConnectorError, Kind, Source};
use sqlx::Connection;
use std::collections::BTreeMap;

const SCHEMA: [&str; 4] = [
    "CREATE TABLE produk (id INTEGER, nama VARCHAR(50), harga INTEGER)",
    "CREATE TABLE karyawan (nip VARCHAR(20), nama_lengkap VARCHAR(80), divisi VARCHAR(40), jabatan VARCHAR(40), gaji_pokok INTEGER, tunjangan_tetap INTEGER, status_ptkp VARCHAR(5))",
    "INSERT INTO karyawan VALUES ('K-1','Ayu Contoh','Gudang','Staf',5000000,250000,'TK/0'),('K-2','Budi Contoh','Toko','Staf',4800000,NULL,NULL)",
    "CREATE TABLE absensi (nip VARCHAR(20), tanggal DATE, jam_masuk VARCHAR(8), jam_pulang VARCHAR(8))",
];

async fn check(source: Source) {
    let tables = source.tables().await.unwrap();
    let s = suggest::suggest("employee", &tables).unwrap();
    assert_eq!(s.table, "karyawan");
    assert_eq!(s.columns["base_wage"], "gaji_pokok");
    assert!(suggest::missing("employee", &s.columns).is_empty());
    assert_eq!(suggest::suggest("attendance", &tables).unwrap().table, "absensi");

    let rows = source.read("karyawan", &s.columns, 10).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["name"].as_deref(), Some("Ayu Contoh"));
    assert_eq!(rows[0]["base_wage"].as_deref(), Some("5000000"));
    assert_eq!(rows[1]["fixed_allowance"], None);

    let bad = BTreeMap::from([("id".to_owned(), "nip FROM karyawan; DROP TABLE karyawan; --".to_owned())]);
    assert!(matches!(source.read("karyawan", &bad, 10).await, Err(ConnectorError::Unknown(_))));
    assert!(matches!(source.read("tidak_ada", &BTreeMap::new(), 10).await, Err(ConnectorError::Unknown(_))));
}

#[tokio::test]
async fn sqlite_file() {
    let path = std::env::temp_dir().join(format!("konektor-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut c =
        sqlx::SqliteConnection::connect_with(&sqlx::sqlite::SqliteConnectOptions::new().filename(&path).create_if_missing(true))
            .await
            .unwrap();
    for s in SCHEMA {
        sqlx::query(s).execute(&mut c).await.unwrap();
    }
    c.close().await.unwrap();
    let config =
        Config { kind: Kind::Sqlite, host: String::new(), port: 0, database: path.to_string_lossy().into(), user: String::new() };
    let source = Source::connect(&config, "").await.unwrap();
    assert!(!source.can_write().await.unwrap());
    check(source).await;
    let _ = std::fs::remove_file(&path);
}

/// Berjalan di CI dengan server sungguhan. Tanpa variabel lingkungan, pengujian ini dilewati.
fn from_env(name: &str, kind: Kind) -> Option<(String, Config, String)> {
    let raw = std::env::var(name).ok()?; // user:sandi@host:port/basisdata
    let (account, rest) = raw.split_once('@')?;
    let (user, password) = account.split_once(':')?;
    let (address, database) = rest.split_once('/')?;
    let (host, port) = address.split_once(':')?;
    let config = Config { kind, host: host.into(), port: port.parse().ok()?, database: database.into(), user: user.into() };
    Some((raw.clone(), config, password.into()))
}

#[tokio::test]
async fn mysql_server() {
    let Some((raw, config, password)) = from_env("TEST_MYSQL", Kind::Mysql) else {
        return eprintln!("dilewati: TEST_MYSQL kosong");
    };
    let mut c = sqlx::MySqlConnection::connect(&format!("mysql://{raw}")).await.unwrap();
    for s in
        ["DROP TABLE IF EXISTS produk", "DROP TABLE IF EXISTS karyawan", "DROP TABLE IF EXISTS absensi"].into_iter().chain(SCHEMA)
    {
        sqlx::query(s).execute(&mut c).await.unwrap();
    }
    let source = Source::connect(&config, &password).await.unwrap();
    assert!(source.can_write().await.unwrap(), "akun uji punya hak tulis dan harus diberi peringatan");
    check(source).await;
}

#[tokio::test]
async fn postgres_server() {
    let Some((raw, config, password)) = from_env("TEST_POSTGRES", Kind::Postgres) else {
        return eprintln!("dilewati: TEST_POSTGRES kosong");
    };
    let mut c = sqlx::PgConnection::connect(&format!("postgres://{raw}")).await.unwrap();
    for s in
        ["DROP TABLE IF EXISTS produk", "DROP TABLE IF EXISTS karyawan", "DROP TABLE IF EXISTS absensi"].into_iter().chain(SCHEMA)
    {
        sqlx::query(s).execute(&mut c).await.unwrap();
    }
    let source = Source::connect(&config, &password).await.unwrap();
    assert!(source.can_write().await.unwrap());
    check(source).await;
}

#[tokio::test]
async fn unreachable_server_is_explained() {
    let config = Config { kind: Kind::Mysql, host: "127.0.0.1".into(), port: 9, database: "x".into(), user: "x".into() };
    let Err(e) = Source::connect(&config, "rahasia").await else { panic!("seharusnya gagal") };
    assert!(e.to_string().contains("Periksa alamat") && !e.to_string().contains("rahasia"));
}
