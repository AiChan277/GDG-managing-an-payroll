//! Pemeriksaan pra-payroll. Aturan tetap yang menemukan kejanggalan, AI hanya menjelaskannya.

use crate::{payroll::Payslip, rules::Rules};
use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Periode tidak boleh dikunci sampai diperbaiki.
    Blocking,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Finding {
    MissingTaxStatus,
    OvertimeWithoutAttendance { date: NaiveDate, minutes: i64 },
    OvertimeOnRestDay { date: NaiveDate },
    OvertimeOverDailyLimit { date: NaiveDate, minutes: i64 },
    OvertimeOverWeeklyLimit { week: u32, minutes: i64 },
    DeductionOverLimit { deductions: i64, limit: i64 },
    WageChanged { previous: i64, current: i64 },
    MissingYearToDate,
}

impl Finding {
    pub fn severity(&self) -> Severity {
        match self {
            Self::WageChanged { .. } | Self::OvertimeOverDailyLimit { .. } | Self::OvertimeOverWeeklyLimit { .. } => {
                Severity::Warning
            }
            _ => Severity::Blocking,
        }
    }

    pub fn describe(&self) -> String {
        use crate::{rules::rupiah, text::long_date};
        match self {
            Self::MissingTaxStatus => "Status PTKP belum diisi, jadi pajak tidak bisa dihitung.".into(),
            Self::OvertimeWithoutAttendance { date, minutes } => {
                format!("Lembur {minutes} menit pada {} tanpa catatan presensi.", long_date(*date))
            }
            Self::OvertimeOnRestDay { date } => {
                format!("Lembur pada hari libur {}. Tarif hari libur belum didukung.", long_date(*date))
            }
            Self::OvertimeOverDailyLimit { date, minutes } => {
                format!("Lembur {minutes} menit pada {} melewati batas 4 jam sehari.", long_date(*date))
            }
            Self::OvertimeOverWeeklyLimit { week, minutes } => {
                format!("Lembur {minutes} menit pada minggu ke-{week} melewati batas 18 jam seminggu.")
            }
            Self::DeductionOverLimit { deductions, limit } => {
                format!("Potongan {} melewati batas 50% upah ({}).", rupiah(*deductions), rupiah(*limit))
            }
            Self::WageChanged { previous, current } => {
                format!("Upah kotor berubah dari {} menjadi {}.", rupiah(*previous), rupiah(*current))
            }
            Self::MissingYearToDate => {
                "Data gaji Januari sampai bulan lalu belum lengkap, jadi pajak masa terakhir tidak bisa dihitung.".into()
            }
        }
    }
}

pub struct Overtime {
    pub date: NaiveDate,
    pub minutes: i64,
    pub attended: bool,
}

pub fn overtime_findings(entries: &[Overtime], holidays: &[NaiveDate], rules: &Rules) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut weeks: BTreeMap<u32, i64> = BTreeMap::new();
    for e in entries {
        *weeks.entry(e.date.iso_week().week()).or_default() += e.minutes;
        if !e.attended {
            out.push(Finding::OvertimeWithoutAttendance { date: e.date, minutes: e.minutes });
        }
        if e.date.weekday() == Weekday::Sun || holidays.contains(&e.date) {
            out.push(Finding::OvertimeOnRestDay { date: e.date });
        }
        if e.minutes > rules.overtime_max_day_min {
            out.push(Finding::OvertimeOverDailyLimit { date: e.date, minutes: e.minutes });
        }
    }
    for (week, minutes) in weeks {
        if minutes > rules.overtime_max_week_min {
            out.push(Finding::OvertimeOverWeeklyLimit { week, minutes });
        }
    }
    out
}

pub fn payslip_findings(slip: &Payslip, previous_gross: Option<i64>, rules: &Rules) -> Vec<Finding> {
    let mut out = Vec::new();
    let limit = slip.gross_pay * rules.max_deduction / 10_000;
    if slip.total_deductions > limit {
        out.push(Finding::DeductionOverLimit { deductions: slip.total_deductions, limit });
    }
    if let Some(previous) = previous_gross.filter(|p| *p > 0) {
        if (slip.gross_pay - previous).abs() * 10_000 > previous * rules.wage_change_alert {
            out.push(Finding::WageChanged { previous, current: slip.gross_pay });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, day).unwrap()
    }

    #[test]
    fn overtime_rules() {
        let r = Rules::for_month(d(1)).unwrap();
        let o = |day, minutes, attended| Overtime { date: d(day), minutes, attended };
        // 1 November 2026 adalah hari Minggu.
        let f = overtime_findings(&[o(1, 60, true), o(2, 300, true), o(3, 60, false)], &[], &r);
        assert_eq!(
            f,
            [
                Finding::OvertimeOnRestDay { date: d(1) },
                Finding::OvertimeOverDailyLimit { date: d(2), minutes: 300 },
                Finding::OvertimeWithoutAttendance { date: d(3), minutes: 60 },
            ]
        );
        let week: Vec<_> = (2..7).map(|day| o(day, 230, true)).collect();
        assert_eq!(overtime_findings(&week, &[], &r), [Finding::OvertimeOverWeeklyLimit { week: 45, minutes: 1150 }]);
        assert_eq!(overtime_findings(&[o(4, 60, true)], &[d(4)], &r), [Finding::OvertimeOnRestDay { date: d(4) }]);
    }
}
