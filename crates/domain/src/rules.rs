//! Tarif payroll beserta tanggal berlaku dan dasar hukumnya.
//! `docs/PARAMS.md` dibuat dari tabel ini dan dicocokkan oleh pengujian.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Basis poin: 1% = 100.
pub type Bps = i64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    pub version: String,
    pub jht_employee: Bps,
    pub jht_employer: Bps,
    pub jp_employee: Bps,
    pub jp_employer: Bps,
    pub jp_wage_cap: i64,
    pub health_employee: Bps,
    pub health_employer: Bps,
    pub health_wage_cap: i64,
    pub jkm_employer: Bps,
    /// Porsi JKP hasil rekomposisi JKK, dibayar perusahaan.
    pub jkp_recomposition: Bps,
    pub overtime_divisor: i64,
    pub overtime_max_day_min: i64,
    pub overtime_max_week_min: i64,
    pub work_week_hours: i64,
    pub max_deduction: Bps,
    pub wage_change_alert: Bps,
}

const JP_CAPS: &[((i32, u32), i64)] = &[((2025, 3), 10_547_400), ((2026, 3), 11_086_300)];

impl Rules {
    /// Aturan yang berlaku pada bulan tertentu.
    /// `None` bila batas upah Jaminan Pensiun untuk bulan itu belum ada di tabel.
    pub fn for_month(first_day: NaiveDate) -> Option<Self> {
        use chrono::Datelike;
        let key = (first_day.year(), first_day.month());
        let (since, cap) = JP_CAPS.iter().rev().find(|(from, _)| *from <= key)?;
        // Batas JP diperbarui setiap Maret. Angka lama tidak boleh dipakai diam-diam setelahnya.
        if key >= (since.0 + 1, 3) {
            return None;
        }
        Some(Self {
            version: format!("{}-{:02}", since.0, since.1),
            jht_employee: 200,
            jht_employer: 370,
            jp_employee: 100,
            jp_employer: 200,
            jp_wage_cap: *cap,
            health_employee: 100,
            health_employer: 400,
            health_wage_cap: 12_000_000,
            jkm_employer: 30,
            jkp_recomposition: 14,
            overtime_divisor: 173,
            overtime_max_day_min: 4 * 60,
            overtime_max_week_min: 18 * 60,
            work_week_hours: 40,
            max_deduction: 5_000,
            wage_change_alert: 2_000,
        })
    }
}

fn pct(b: Bps) -> String {
    let (whole, frac) = (b / 100, b % 100);
    match frac {
        0 => format!("{whole}%"),
        f if f % 10 == 0 => format!("{whole},{}%", f / 10),
        f => format!("{whole},{f:02}%"),
    }
}

pub fn rupiah(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("{}Rp{out}", if n < 0 { "-" } else { "" })
}

/// Isi `docs/PARAMS.md`.
pub fn params_markdown() -> String {
    let r = Rules::for_month(NaiveDate::from_ymd_opt(2026, 12, 1).expect("tanggal tetap")).expect("aturan 2026 tersedia");
    let rows = [
        ("JHT pegawai", pct(r.jht_employee), "PP 46/2015"),
        ("JHT perusahaan", pct(r.jht_employer), "PP 46/2015"),
        ("JP pegawai", pct(r.jp_employee), "PP 45/2015"),
        ("JP perusahaan", pct(r.jp_employer), "PP 45/2015"),
        ("Batas upah JP", rupiah(r.jp_wage_cap), "BPJS Ketenagakerjaan, sejak Maret 2026"),
        ("BPJS Kesehatan pegawai", pct(r.health_employee), "Perpres 59/2024"),
        ("BPJS Kesehatan perusahaan", pct(r.health_employer), "Perpres 59/2024"),
        ("Batas upah BPJS Kesehatan", rupiah(r.health_wage_cap), "Perpres 59/2024"),
        ("JKM perusahaan", pct(r.jkm_employer), "PP 44/2015"),
        ("JKP dari rekomposisi JKK", pct(r.jkp_recomposition), "PP 6/2025"),
        ("Pembagi upah lembur per jam", format!("1/{}", r.overtime_divisor), "PP 35/2021"),
        ("Lembur paling lama sehari", format!("{} jam", r.overtime_max_day_min / 60), "PP 35/2021"),
        ("Lembur paling lama seminggu", format!("{} jam", r.overtime_max_week_min / 60), "PP 35/2021"),
        ("Jam kerja seminggu", format!("{} jam", r.work_week_hours), "PP 35/2021"),
        ("Potongan paling banyak", pct(r.max_deduction), "PP 36/2021 Pasal 65"),
        ("Batas peringatan perubahan upah", pct(r.wage_change_alert), "Keputusan tim"),
    ];
    let mut out = String::from(
        "# Parameter payroll\n\nBerkas ini dibuat dari `crates/domain/src/rules.rs` dan `tax.rs`. Jangan diubah manual.\n\
         Perbarui dengan `UPDATE_DOCS=1 cargo test -p domain`.\n\n## Tarif dan batas\n\n| Parameter | Nilai | Dasar |\n|---|---|---|\n",
    );
    for (name, value, basis) in rows {
        out.push_str(&format!("| {name} | {value} | {basis} |\n"));
    }
    out.push_str("\n## Tarif efektif bulanan PPh 21\n\nDasar: PP 58/2023. Setiap baris berlaku sampai batas atasnya.\n");
    for cat in crate::tax::Category::ALL {
        out.push_str(&format!("\n### Kategori {cat:?}\n\n| Bruto sampai | Tarif |\n|---:|---:|\n"));
        for (upper, bps) in cat.table() {
            let bound = if *upper == i64::MAX { "tanpa batas".into() } else { rupiah(*upper) };
            out.push_str(&format!("| {bound} | {} |\n", pct(*bps)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(y: i32, m: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, 1).unwrap()
    }

    #[test]
    fn pension_cap_changes_in_march() {
        assert_eq!(Rules::for_month(month(2026, 2)).unwrap().jp_wage_cap, 10_547_400);
        assert_eq!(Rules::for_month(month(2026, 3)).unwrap().jp_wage_cap, 11_086_300);
        assert_eq!(Rules::for_month(month(2027, 2)).unwrap().jp_wage_cap, 11_086_300);
    }

    #[test]
    fn unknown_months_are_refused_instead_of_guessed() {
        assert!(Rules::for_month(month(2027, 3)).is_none());
        assert!(Rules::for_month(month(2024, 12)).is_none());
    }

    #[test]
    fn params_doc_matches_code() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/PARAMS.md");
        let expected = params_markdown();
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::write(path, &expected).unwrap();
        }
        let actual = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert_eq!(actual, expected, "jalankan UPDATE_DOCS=1 cargo test -p domain");
    }
}
