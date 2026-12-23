//! PPh Pasal 21 pegawai tetap: TER bulanan dan hitung ulang masa pajak terakhir.

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// Status PTKP, misalnya TK/0 atau K/2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Ptkp {
    married: bool,
    dependents: u8,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("status PTKP tidak dikenal: {0}")]
pub struct BadPtkp(String);

impl FromStr for Ptkp {
    type Err = BadPtkp;
    fn from_str(s: &str) -> Result<Self, BadPtkp> {
        let bad = || BadPtkp(s.to_owned());
        let (kind, n) = s.split_once('/').ok_or_else(bad)?;
        let dependents: u8 = n.parse().map_err(|_| bad())?;
        let married = match kind {
            "K" => true,
            "TK" => false,
            _ => return Err(bad()),
        };
        if dependents > 3 {
            return Err(bad());
        }
        Ok(Self { married, dependents })
    }
}

impl TryFrom<String> for Ptkp {
    type Error = BadPtkp;
    fn try_from(s: String) -> Result<Self, BadPtkp> {
        s.parse()
    }
}

impl From<Ptkp> for String {
    fn from(p: Ptkp) -> Self {
        p.to_string()
    }
}

impl fmt::Display for Ptkp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", if self.married { "K" } else { "TK" }, self.dependents)
    }
}

impl Ptkp {
    pub fn annual(self) -> i64 {
        54_000_000 + 4_500_000 * (i64::from(self.married) + i64::from(self.dependents))
    }

    pub fn category(self) -> Category {
        match (self.married, self.dependents) {
            (false, 0 | 1) | (true, 0) => Category::A,
            (true, 3) => Category::C,
            _ => Category::B,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    A,
    B,
    C,
}

const INF: i64 = i64::MAX;

#[rustfmt::skip]
const TER_A: &[(i64, i64)] = &[
    (5_400_000, 0), (5_650_000, 25), (5_950_000, 50), (6_300_000, 75), (6_750_000, 100), (7_500_000, 125),
    (8_550_000, 150), (9_650_000, 175), (10_050_000, 200), (10_350_000, 225), (10_700_000, 250), (11_050_000, 300),
    (11_600_000, 350), (12_500_000, 400), (13_750_000, 500), (15_100_000, 600), (16_950_000, 700), (19_750_000, 800),
    (24_150_000, 900), (26_450_000, 1000), (28_000_000, 1100), (30_050_000, 1200), (32_400_000, 1300), (35_400_000, 1400),
    (39_100_000, 1500), (43_850_000, 1600), (47_800_000, 1700), (51_400_000, 1800), (56_300_000, 1900), (62_200_000, 2000),
    (68_600_000, 2100), (77_500_000, 2200), (89_000_000, 2300), (103_000_000, 2400), (125_000_000, 2500), (157_000_000, 2600),
    (206_000_000, 2700), (337_000_000, 2800), (454_000_000, 2900), (550_000_000, 3000), (695_000_000, 3100), (910_000_000, 3200),
    (1_400_000_000, 3300), (INF, 3400),
];
#[rustfmt::skip]
const TER_B: &[(i64, i64)] = &[
    (6_200_000, 0), (6_500_000, 25), (6_850_000, 50), (7_300_000, 75), (9_200_000, 100), (10_750_000, 150),
    (11_250_000, 200), (11_600_000, 250), (12_600_000, 300), (13_600_000, 400), (14_950_000, 500), (16_400_000, 600),
    (18_450_000, 700), (21_850_000, 800), (26_000_000, 900), (27_700_000, 1000), (29_350_000, 1100), (31_450_000, 1200),
    (33_950_000, 1300), (37_100_000, 1400), (41_100_000, 1500), (45_800_000, 1600), (49_500_000, 1700), (53_800_000, 1800),
    (58_500_000, 1900), (64_000_000, 2000), (71_000_000, 2100), (80_000_000, 2200), (93_000_000, 2300), (109_000_000, 2400),
    (129_000_000, 2500), (163_000_000, 2600), (211_000_000, 2700), (374_000_000, 2800), (459_000_000, 2900), (555_000_000, 3000),
    (704_000_000, 3100), (957_000_000, 3200), (1_405_000_000, 3300), (INF, 3400),
];
#[rustfmt::skip]
const TER_C: &[(i64, i64)] = &[
    (6_600_000, 0), (6_950_000, 25), (7_350_000, 50), (7_800_000, 75), (8_850_000, 100), (9_800_000, 125),
    (10_950_000, 150), (11_200_000, 175), (12_050_000, 200), (12_950_000, 300), (14_150_000, 400), (15_550_000, 500),
    (17_050_000, 600), (19_500_000, 700), (22_700_000, 800), (26_600_000, 900), (28_100_000, 1000), (30_100_000, 1100),
    (32_600_000, 1200), (35_400_000, 1300), (38_900_000, 1400), (43_000_000, 1500), (47_400_000, 1600), (51_200_000, 1700),
    (55_800_000, 1800), (60_400_000, 1900), (66_700_000, 2000), (74_500_000, 2100), (83_200_000, 2200), (95_600_000, 2300),
    (110_000_000, 2400), (134_000_000, 2500), (169_000_000, 2600), (221_000_000, 2700), (390_000_000, 2800), (463_000_000, 2900),
    (561_000_000, 3000), (709_000_000, 3100), (965_000_000, 3200), (1_419_000_000, 3300), (INF, 3400),
];

impl Category {
    pub const ALL: [Self; 3] = [Self::A, Self::B, Self::C];

    pub fn table(self) -> &'static [(i64, i64)] {
        match self {
            Self::A => TER_A,
            Self::B => TER_B,
            Self::C => TER_C,
        }
    }

    /// Tarif efektif dalam basis poin.
    pub fn rate(self, gross: i64) -> i64 {
        self.table().iter().find(|(upper, _)| gross <= *upper).map_or(3400, |(_, bps)| *bps)
    }
}

/// PPh 21 untuk masa pajak selain masa terakhir.
pub fn monthly(ptkp: Ptkp, gross: i64) -> i64 {
    gross.max(0) * ptkp.category().rate(gross) / 10_000
}

/// Data setahun untuk masa pajak terakhir (Desember atau bulan pegawai berhenti).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearToDate {
    /// Bruto Januari sampai bulan sebelum masa terakhir.
    pub gross: i64,
    /// Iuran JHT dan JP yang dibayar pegawai pada bulan-bulan itu.
    pub pension: i64,
    pub tax: i64,
    pub months: i64,
}

/// PPh 21 masa pajak terakhir. Hasil negatif berarti kelebihan potong yang harus dikembalikan.
///
/// Hanya untuk pegawai yang kewajiban pajaknya sudah ada sejak awal tahun, sehingga
/// penghasilan tidak disetahunkan (contoh I.1 dan I.2.1.1 lampiran PMK 168/2023).
pub fn final_period(ptkp: Ptkp, ytd: YearToDate, gross: i64, pension: i64) -> i64 {
    let gross_year = ytd.gross + gross;
    let months = ytd.months + 1;
    let occupational = (gross_year * 5 / 100).min(500_000 * months);
    let net = gross_year - occupational - ytd.pension - pension;
    let taxable = (net - ptkp.annual()).max(0) / 1_000 * 1_000;
    progressive(taxable) - ytd.tax
}

fn progressive(taxable: i64) -> i64 {
    const LAYERS: [(i64, i64); 5] = [(60_000_000, 5), (250_000_000, 15), (500_000_000, 25), (5_000_000_000, 30), (INF, 35)];
    let mut lower = 0;
    let mut tax = 0;
    for (upper, percent) in LAYERS {
        if taxable <= lower {
            break;
        }
        tax += (taxable.min(upper) - lower) * percent / 100;
        lower = upper;
    }
    tax
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Ptkp {
        s.parse().unwrap()
    }

    #[test]
    fn tables_are_complete_and_increasing() {
        assert_eq!(Category::ALL.map(|c| c.table().len()), [44, 40, 41]);
        for c in Category::ALL {
            assert!(c.table().windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "{c:?}");
        }
    }

    /// Angka dari contoh di lampiran PMK 168/2023.
    #[test]
    fn official_monthly_examples() {
        let cases = [
            ("K/0", 30_080_000, 3_910_400),
            ("K/0", 35_080_000, 4_911_200),
            ("K/0", 50_080_000, 9_014_400),
            ("TK/0", 15_500_000, 1_085_000),
            ("TK/0", 17_500_000, 1_400_000),
            ("TK/0", 22_500_000, 2_025_000),
            ("TK/0", 4_000_000, 0),
            ("TK/0", 6_000_000, 45_000),
            ("TK/0", 7_000_000, 87_500),
            ("TK/0", 8_000_000, 120_000),
            ("K/2", 6_800_000, 34_000),
            ("K/1", 6_300_000, 15_750),
            ("K/1", 8_945_000, 89_450),
            ("K/1", 10_545_000, 158_175),
            ("K/1", 17_090_000, 1_196_300),
            ("K/1", 20_034_000, 1_602_720),
        ];
        for (status, gross, tax) in cases {
            assert_eq!(monthly(p(status), gross), tax, "{status} {gross}");
        }
    }

    /// Tuan A, contoh I.1. Zakat digabung ke iuran karena sama-sama mengurangi bruto.
    #[test]
    fn official_december_underpaid() {
        let ytd = YearToDate { gross: 360_880_000, pension: 11 * 300_000, tax: 50_120_000, months: 11 };
        assert_eq!(final_period(p("K/0"), ytd, 90_080_000, 300_000), 14_595_000);
    }

    /// Tuan B, contoh I.2.1.1: mulai bekerja September, pajaknya lebih dipotong.
    #[test]
    fn official_december_overpaid() {
        let ytd = YearToDate { gross: 46_500_000, pension: 300_000, tax: 3_255_000, months: 3 };
        assert_eq!(final_period(p("TK/0"), ytd, 15_500_000, 100_000), -2_975_000);
    }

    #[test]
    fn categories_follow_ptkp() {
        use Category::*;
        for (s, c) in [("TK/0", A), ("TK/1", A), ("K/0", A), ("TK/2", B), ("TK/3", B), ("K/1", B), ("K/2", B), ("K/3", C)] {
            assert_eq!(p(s).category(), c, "{s}");
        }
        assert!("K/4".parse::<Ptkp>().is_err());
        assert!("".parse::<Ptkp>().is_err());
    }
}
