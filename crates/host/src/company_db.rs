//! Menghubungkan basis data perusahaan: uji sambungan, petakan kolom, lalu salin datanya (alur 5).

use crate::{arg, invalid, Host, HostError, Mode, Result, Session, Workspace};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use connector::{suggest, Config, RowMap, Source};
use gate::{actions::SaveSchemaMapping, Approved};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use store::{people, settings, StoreError};

const ENTITIES: [&str; 2] = ["employee", "attendance"];

impl Host {
    async fn source(&self, w: &Workspace) -> Result<Source> {
        let config: Config = settings::get(&w.db, "company_db")
            .await?
            .ok_or_else(|| HostError::Invalid("Hubungkan basis data perusahaan lebih dulu.".into()))?;
        Ok(Source::connect(&config, &self.secrets().get("company_db").unwrap_or_default()).await?)
    }

    pub(crate) async fn company_db(&self, w: &Workspace, me: &Session, method: &str, params: &Value) -> Result<Value> {
        if w.mode == Mode::Demo {
            return invalid("Basis data perusahaan tidak dicampur dengan data contoh. Pindah ke mode perusahaan dulu.");
        }
        match method {
            "company_db.connect" => {
                #[derive(Deserialize)]
                struct P {
                    config: Config,
                    #[serde(default)]
                    password: String,
                }
                let p: P = arg(params)?;
                let source = Source::connect(&p.config, &p.password).await?;
                let tables = source.tables().await?;
                let can_write = source.can_write().await?;
                self.secrets().set("company_db", &p.password).map_err(HostError::Invalid)?;
                settings::set(&w.db, "company_db", &p.config).await?;
                self.record(w, &me.employee_id, "basis_data_dihubungkan", "pengaturan", &p.config.database).await?;
                let fields: BTreeMap<_, Vec<_>> = ENTITIES
                    .iter()
                    .map(|e| {
                        let list = suggest::fields(e).into_iter().flatten();
                        (*e, list.map(|f| json!({"key": f.key, "label": f.label, "required": f.required})).collect())
                    })
                    .collect();
                Ok(json!({
                    "tables": tables, "can_write": can_write, "fields": fields,
                    "read_only_sql": connector::read_only_account_sql(&p.config),
                    "suggestions": ENTITIES.map(|e| suggest::suggest(e, &tables)),
                }))
            }
            "company_db.sample" => {
                let m: SaveSchemaMapping = arg(params)?;
                Ok(json!(self.source(w).await?.read(&m.table, &m.columns, 5).await?))
            }
            "company_db.save_mapping" => {
                let m: SaveSchemaMapping = arg(params)?;
                if !ENTITIES.contains(&m.entity.as_str()) {
                    return invalid("Jenis data tidak dikenal.");
                }
                let missing = suggest::missing(&m.entity, &m.columns);
                if !missing.is_empty() {
                    return invalid(format!("Kolom wajib belum dipilih: {}.", missing.join(", ")));
                }
                self.source(w).await?.read(&m.table, &m.columns, 1).await?;
                let key = format!("mapping.{}", m.entity);
                let before: Option<Value> = settings::get(&w.db, &key).await?;
                let version = gate::fingerprint("pemetaan", &json!(before));
                let id = self
                    .file(
                        w,
                        me,
                        &m,
                        format!("Simpan pemetaan {} dari tabel {}", m.entity, m.table),
                        json!(before),
                        json!(m),
                        &version,
                    )
                    .await?;
                let by = self.decider(w, me, None).await?;
                let ok: Approved<SaveSchemaMapping> = self.direct(w, &by, id, &version).await?;
                self.settle(w, id, settings::set(&w.db, &key, ok.action()).await).await?;
                Ok(Value::Null)
            }
            "company_db.sync" => {
                let source = self.source(w).await?;
                let mut report = json!({});
                for entity in ENTITIES {
                    let Some(m) = settings::get::<SaveSchemaMapping>(&w.db, &format!("mapping.{entity}")).await? else {
                        continue;
                    };
                    let rows = source.read(&m.table, &m.columns, 100_000).await?;
                    let (mut saved, mut rejected) = (0, Vec::new());
                    for (i, row) in rows.iter().enumerate() {
                        let outcome = if entity == "employee" { employee(w, row).await } else { attendance(w, row).await };
                        match outcome {
                            Ok(()) => saved += 1,
                            Err(StoreError::Invalid(why)) => rejected.push(json!({"row": i + 1, "reason": why})),
                            Err(e) => return Err(e.into()),
                        }
                    }
                    rejected.truncate(100);
                    report[entity] = json!({"read": rows.len(), "saved": saved, "rejected": rejected});
                }
                self.record(w, &me.employee_id, "sinkronisasi", "basis_data_perusahaan", &report.to_string()).await?;
                Ok(report)
            }
            _ => Err(HostError::Forbidden),
        }
    }
}

fn text<'a>(row: &'a RowMap, key: &str) -> Option<&'a str> {
    row.get(key).and_then(Option::as_deref).map(str::trim).filter(|s| !s.is_empty())
}

fn need<'a>(row: &'a RowMap, key: &str, label: &str) -> store::Result<&'a str> {
    text(row, key).ok_or_else(|| StoreError::Invalid(format!("{label} kosong.")))
}

/// Menerima 5000000, 5000000.00, dan 5.000.000.
fn money(s: &str) -> Option<i64> {
    let s = s.trim().trim_start_matches("Rp").trim();
    let grouped = s.split('.').count() > 1 && s.split('.').skip(1).all(|p| p.len() == 3);
    let plain = if grouped { s.replace('.', "") } else { s.replace(',', "") };
    plain.parse::<f64>().ok().filter(|n| (0.0..1e12).contains(n)).map(|n| n.round() as i64)
}

async fn employee(w: &Workspace, row: &RowMap) -> store::Result<()> {
    let id = need(row, "id", "Kode pegawai")?;
    let wage = |key| match text(row, key) {
        Some(s) => money(s).ok_or_else(|| StoreError::Invalid(format!("Nominal \u{201c}{s}\u{201d} tidak bisa dibaca."))),
        None => Ok(0),
    };
    let ptkp = text(row, "ptkp").map(|p| p.to_uppercase().replace(' ', "")).filter(|p| p.parse::<domain::tax::Ptkp>().is_ok());
    let known = match people::get(&w.db, id).await {
        Ok(e) => Some(e),
        Err(StoreError::NotFound) => None,
        Err(e) => return Err(e),
    };
    let e = people::Employee {
        id: id.into(),
        name: need(row, "name", "Nama")?.into(),
        unit: need(row, "unit", "Unit")?.into(),
        position: text(row, "position").unwrap_or("Staf").into(),
        work_type: known.as_ref().map_or("shift".into(), |k| k.work_type.clone()),
        supervisor_id: known.as_ref().and_then(|k| k.supervisor_id.clone()),
        email: text(row, "email").unwrap_or_default().into(),
        ptkp,
        base_wage: wage("base_wage")?,
        fixed_allowance: wage("fixed_allowance")?,
        jkk_bps: known.as_ref().map_or(10, |k| k.jkk_bps),
        weekly_capacity: known.as_ref().map_or(40.0, |k| k.weekly_capacity),
        skills: known.map(|k| k.skills).unwrap_or_default(),
        leave_quota: 12,
        active: true,
        source: "perusahaan".into(),
    };
    people::upsert(&w.db, &e).await
}

/// Jam saja, atau tanggal dan jam.
fn moment(date: NaiveDate, s: &str) -> Option<DateTime<Local>> {
    let time = ["%H:%M:%S", "%H:%M"].iter().find_map(|f| NaiveTime::parse_from_str(s, f).ok()).map(|t| date.and_time(t));
    let full = || {
        ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M"]
            .iter()
            .find_map(|f| NaiveDateTime::parse_from_str(s.get(..19).unwrap_or(s), f).ok())
    };
    Local.from_local_datetime(&time.or_else(full)?).earliest()
}

async fn attendance(w: &Workspace, row: &RowMap) -> store::Result<()> {
    let id = need(row, "employee_id", "Kode pegawai")?;
    let raw = need(row, "date", "Tanggal")?;
    let date: NaiveDate = raw
        .get(..10)
        .unwrap_or(raw)
        .parse()
        .map_err(|_| StoreError::Invalid(format!("Tanggal \u{201c}{raw}\u{201d} tidak bisa dibaca.")))?;
    if matches!(people::get(&w.db, id).await, Err(StoreError::NotFound)) {
        return Err(StoreError::Invalid(format!("Pegawai {id} tidak ditemukan.")));
    }
    let time = |key| match text(row, key) {
        Some(s) => {
            moment(date, s).map(Some).ok_or_else(|| StoreError::Invalid(format!("Jam \u{201c}{s}\u{201d} tidak bisa dibaca.")))
        }
        None => Ok(None),
    };
    let Some(start) = time("clock_in")? else { return Ok(()) };
    let end = time("clock_out")?;
    let shift = store::schedule::shift_on(&w.db, id, date).await?;
    let late = shift.is_some_and(|s| store::attendance::is_late(s.start, date, start.fixed_offset()));
    // Data yang sudah dicatat atau dikoreksi di aplikasi tidak ditimpa.
    sqlx::query("INSERT INTO attendance (employee_id, date, clock_in, clock_out, late, source) VALUES (?,?,?,?,?,'perusahaan') ON CONFLICT (employee_id, date) DO NOTHING")
        .bind(id)
        .bind(date)
        .bind(start.fixed_offset())
        .bind(end.map(|t| t.fixed_offset()))
        .bind(late)
        .execute(&w.db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_formats() {
        for (s, n) in [("5000000", 5_000_000), ("5000000.00", 5_000_000), ("5.000.000", 5_000_000), ("Rp 4,800,000", 4_800_000)] {
            assert_eq!(money(s), Some(n), "{s}");
        }
        assert_eq!(money("lima juta"), None);
        assert_eq!(money("-5"), None);
    }

    #[test]
    fn time_formats() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        for s in ["08:05", "08:05:00", "2026-12-01 08:05:00", "2026-12-01T08:05:00.000"] {
            assert_eq!(moment(d, s).unwrap().format("%H:%M").to_string(), "08:05", "{s}");
        }
        assert!(moment(d, "pagi").is_none());
    }
}
