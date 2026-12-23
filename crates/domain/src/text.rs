//! Penulisan tanggal dalam bahasa Indonesia untuk teks yang dibuat Host.

use chrono::{Datelike, NaiveDate};

const MONTHS: [&str; 12] =
    ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];

pub fn long_date(d: NaiveDate) -> String {
    format!("{} {}", d.day(), month(d))
}

pub fn month(d: NaiveDate) -> String {
    format!("{} {}", MONTHS[d.month0() as usize], d.year())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indonesian_dates() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 10).unwrap();
        assert_eq!((long_date(d), month(d)), ("10 November 2026".into(), "November 2026".into()));
    }
}
