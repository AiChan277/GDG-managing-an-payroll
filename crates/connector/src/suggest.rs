//! Usulan pemetaan dari nama kolom saja. Isi data tidak dibaca di sini.

use crate::Table;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub required: bool,
    names: &'static [&'static str],
}

const fn f(key: &'static str, label: &'static str, required: bool, names: &'static [&'static str]) -> Field {
    Field { key, label, required, names }
}

const EMPLOYEE: &[Field] = &[
    f(
        "id",
        "Kode pegawai",
        true,
        &["employee_id", "id_pegawai", "id_karyawan", "nik_karyawan", "nip", "emp_id", "kode_pegawai", "kode_karyawan", "id"],
    ),
    f("name", "Nama", true, &["nama_lengkap", "full_name", "nama_pegawai", "nama_karyawan", "employee_name", "nama", "name"]),
    f("unit", "Unit", true, &["unit", "unit_kerja", "divisi", "departemen", "department", "bagian", "division", "dept"]),
    f("position", "Jabatan", false, &["jabatan", "position", "posisi", "job_title", "title"]),
    f("email", "Email", false, &["email", "email_kantor", "surel", "email_address"]),
    f("ptkp", "Status PTKP", false, &["ptkp", "status_ptkp", "tax_status", "status_pajak"]),
    f("base_wage", "Upah pokok", true, &["gaji_pokok", "upah_pokok", "base_salary", "basic_salary", "gapok", "gaji", "salary"]),
    f("fixed_allowance", "Tunjangan tetap", false, &["tunjangan_tetap", "fixed_allowance", "tunjangan", "allowance"]),
];

const ATTENDANCE: &[Field] = &[
    f(
        "employee_id",
        "Kode pegawai",
        true,
        &["employee_id", "id_pegawai", "id_karyawan", "nip", "emp_id", "pegawai_id", "karyawan_id"],
    ),
    f("date", "Tanggal", true, &["tanggal", "date", "tgl", "work_date", "attendance_date"]),
    f("clock_in", "Jam masuk", true, &["jam_masuk", "clock_in", "check_in", "masuk", "time_in", "waktu_masuk"]),
    f(
        "clock_out",
        "Jam pulang",
        false,
        &["jam_pulang", "clock_out", "check_out", "pulang", "jam_keluar", "time_out", "waktu_pulang"],
    ),
];

pub fn fields(entity: &str) -> Option<&'static [Field]> {
    match entity {
        "employee" => Some(EMPLOYEE),
        "attendance" => Some(ATTENDANCE),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Suggestion {
    pub entity: String,
    pub table: String,
    pub columns: BTreeMap<String, String>,
    /// 0 sampai 100 per kolom. Di bawah 70 harus dipilih sendiri oleh admin.
    pub confidence: BTreeMap<String, u8>,
}

fn normal(s: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in s.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push('_');
        }
        out.extend(if c.is_alphanumeric() { c.to_lowercase().collect::<Vec<_>>() } else { vec!['_'] });
        before = c;
    }
    out
}

fn score(column: &str, field: &Field) -> u8 {
    let c = normal(column);
    match field.names.iter().position(|n| *n == c) {
        Some(i) => 98 - (i as u8).min(8) * 2,
        None if field.names.iter().any(|n| n.len() > 3 && (c.starts_with(n) || c.ends_with(n))) => 60,
        None => 0,
    }
}

/// Tabel dengan kecocokan terbaik untuk satu entitas.
pub fn suggest(entity: &str, tables: &[Table]) -> Option<Suggestion> {
    let fields = fields(entity)?;
    let mut best: Option<(u32, Suggestion)> = None;
    for t in tables {
        let mut s =
            Suggestion { entity: entity.into(), table: t.name.clone(), columns: BTreeMap::new(), confidence: BTreeMap::new() };
        let mut total = 0u32;
        for f in fields {
            let free = t.columns.iter().filter(|c| !s.columns.values().any(|used| *used == c.name));
            let Some((points, column)) = free.map(|c| (score(&c.name, f), &c.name)).filter(|x| x.0 > 0).max_by_key(|x| x.0)
            else {
                continue;
            };
            total += u32::from(points) * if f.required { 2 } else { 1 };
            s.columns.insert(f.key.into(), column.clone());
            s.confidence.insert(f.key.into(), points);
        }
        if total > 0 && best.as_ref().is_none_or(|(b, _)| total > *b) {
            best = Some((total, s));
        }
    }
    best.map(|(_, s)| s)
}

pub fn missing(entity: &str, columns: &BTreeMap<String, String>) -> Vec<&'static str> {
    fields(entity).into_iter().flatten().filter(|f| f.required && !columns.contains_key(f.key)).map(|f| f.label).collect()
}
