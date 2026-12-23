//! Hitungan gaji satu pegawai untuk satu periode.

use crate::{
    rules::{Bps, Rules},
    tax::{self, Ptkp, YearToDate},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct Input<'a> {
    pub base_wage: i64,
    pub fixed_allowance: i64,
    pub ptkp: Ptkp,
    /// Tarif JKK menurut risiko kerja, di luar porsi JKP.
    pub jkk: Bps,
    /// Menit lembur per hari kerja.
    pub overtime_minutes: &'a [i64],
    pub other_deductions: i64,
    /// Diisi hanya untuk masa pajak terakhir.
    pub year_to_date: Option<YearToDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payslip {
    pub base_wage: i64,
    pub fixed_allowance: i64,
    pub overtime_minutes: i64,
    pub overtime_pay: i64,
    pub gross_pay: i64,
    pub jht: i64,
    pub jp: i64,
    pub health: i64,
    pub tax: i64,
    pub other_deductions: i64,
    pub total_deductions: i64,
    pub net_pay: i64,
    pub taxable_gross: i64,
    pub tax_final_period: bool,
    pub employer_jkk_jkp: i64,
    pub employer_jkm: i64,
    pub employer_health: i64,
    pub employer_jht: i64,
    pub employer_jp: i64,
    pub employer_cost: i64,
}

fn share(amount: i64, bps: Bps) -> i64 {
    (amount * bps + 5_000) / 10_000
}

/// Jam pertama 1,5 kali dan jam berikutnya 2 kali upah per jam, dihitung per hari.
pub fn overtime_pay(monthly_wage: i64, minutes_per_day: &[i64], rules: &Rules) -> i64 {
    let half_minutes: i64 = minutes_per_day.iter().map(|m| 3 * (*m).min(60) + 4 * (*m - 60).max(0)).sum();
    let divisor = 2 * 60 * rules.overtime_divisor;
    (monthly_wage * half_minutes + divisor / 2) / divisor
}

pub fn compute(input: &Input<'_>, rules: &Rules) -> Payslip {
    let wage = input.base_wage + input.fixed_allowance;
    let overtime = overtime_pay(wage, input.overtime_minutes, rules);
    let gross_pay = wage + overtime;

    let jht = share(wage, rules.jht_employee);
    let jp = share(wage.min(rules.jp_wage_cap), rules.jp_employee);
    let health = share(wage.min(rules.health_wage_cap), rules.health_employee);

    let employer_jkk_jkp = share(wage, input.jkk + rules.jkp_recomposition);
    let employer_jkm = share(wage, rules.jkm_employer);
    let employer_health = share(wage.min(rules.health_wage_cap), rules.health_employer);
    let employer_jht = share(wage, rules.jht_employer);
    let employer_jp = share(wage.min(rules.jp_wage_cap), rules.jp_employer);

    let taxable_gross = gross_pay + employer_jkk_jkp + employer_jkm + employer_health;
    let tax = match input.year_to_date {
        Some(ytd) => tax::final_period(input.ptkp, ytd, taxable_gross, jht + jp),
        None => tax::monthly(input.ptkp, taxable_gross),
    };
    let total_deductions = jht + jp + health + tax + input.other_deductions;
    Payslip {
        base_wage: input.base_wage,
        fixed_allowance: input.fixed_allowance,
        overtime_minutes: input.overtime_minutes.iter().sum(),
        overtime_pay: overtime,
        gross_pay,
        jht,
        jp,
        health,
        tax,
        other_deductions: input.other_deductions,
        total_deductions,
        net_pay: gross_pay - total_deductions,
        taxable_gross,
        tax_final_period: input.year_to_date.is_some(),
        employer_jkk_jkp,
        employer_jkm,
        employer_health,
        employer_jht,
        employer_jp,
        employer_cost: gross_pay + employer_jkk_jkp + employer_jkm + employer_health + employer_jht + employer_jp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn rules() -> Rules {
        Rules::for_month(NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()).unwrap()
    }

    /// Tabel 13 pada spesifikasi (UJ-10).
    #[test]
    fn worked_example_from_spec() {
        let input = Input {
            base_wage: 5_500_000,
            fixed_allowance: 500_000,
            ptkp: "TK/0".parse().unwrap(),
            jkk: 10,
            overtime_minutes: &[180],
            other_deductions: 0,
            year_to_date: None,
        };
        let s = compute(&input, &rules());
        assert_eq!(s.overtime_pay, 190_751);
        assert_eq!(s.gross_pay, 6_190_751);
        assert_eq!((s.employer_jkk_jkp, s.employer_jkm, s.employer_health), (14_400, 18_000, 240_000));
        assert_eq!(s.taxable_gross, 6_463_151);
        assert_eq!(s.tax, 64_631);
        assert_eq!((s.jht, s.jp, s.health), (120_000, 60_000, 60_000));
        assert_eq!(s.net_pay, 5_886_120);
    }

    #[test]
    fn contribution_caps_apply() {
        let input = Input {
            base_wage: 20_000_000,
            fixed_allowance: 0,
            ptkp: "TK/0".parse().unwrap(),
            jkk: 10,
            overtime_minutes: &[],
            other_deductions: 0,
            year_to_date: None,
        };
        let s = compute(&input, &rules());
        assert_eq!(s.jht, 400_000);
        assert_eq!(s.jp, 110_863);
        assert_eq!(s.health, 120_000);
        assert_eq!((s.employer_jp, s.employer_health), (221_726, 480_000));
    }

    #[test]
    fn overtime_is_counted_per_day() {
        let r = rules();
        // Dua hari masing-masing satu jam: dua kali tarif jam pertama.
        assert_eq!(overtime_pay(1_730_000, &[60, 60], &r), 30_000);
        // Satu hari dua jam: 1,5 + 2 kali.
        assert_eq!(overtime_pay(1_730_000, &[120], &r), 35_000);
        assert_eq!(overtime_pay(1_730_000, &[], &r), 0);
    }
}
