use crate::{invalid, people, Db, Result, StoreError};
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use domain::{
    checks::{overtime_findings, payslip_findings, Finding, Overtime, Severity},
    payroll::{compute, Input, Payslip},
    rules::Rules,
    tax::{Ptkp, YearToDate},
};
use gate::{actions::LockPayroll, Approved};
use serde::Serialize;
use sqlx::Row;

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub employee_id: String,
    pub name: String,
    pub unit: String,
    pub slip: Option<Payslip>,
    pub previous_gross: Option<i64>,
    pub findings: Vec<FindingView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FindingView {
    pub severity: Severity,
    pub text: String,
    #[serde(flatten)]
    pub finding: Finding,
}

impl From<Finding> for FindingView {
    fn from(finding: Finding) -> Self {
        Self { severity: finding.severity(), text: finding.describe(), finding }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Draft {
    pub period: String,
    pub status: String,
    pub final_period: bool,
    pub locked_at: Option<DateTime<Utc>>,
    /// Alasan periode tidak bisa dikunci, di luar kejanggalan per pegawai.
    pub blocked: Option<String>,
    pub lines: Vec<Line>,
    pub blocking: usize,
    pub warnings: usize,
}

pub fn first_day(period: &str) -> Result<NaiveDate> {
    format!("{period}-01").parse().map_err(|_| StoreError::Invalid("Periode harus berformat TTTT-BB.".into()))
}

pub async fn is_locked(db: &Db, period: &str) -> Result<bool> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM payroll_period WHERE period=?").bind(period).fetch_optional(db).await?;
    Ok(status.as_deref() == Some("terkunci"))
}

pub async fn slip(db: &Db, period: &str, employee_id: &str) -> Result<Option<Payslip>> {
    let raw: Option<String> = sqlx::query_scalar("SELECT data FROM payslip WHERE period=? AND employee_id=?")
        .bind(period)
        .bind(employee_id)
        .fetch_optional(db)
        .await?;
    Ok(raw.map(|r| serde_json::from_str(&r)).transpose()?)
}

pub async fn slips_of(db: &Db, employee_id: &str) -> Result<Vec<(String, Payslip)>> {
    let rows = sqlx::query("SELECT period, data FROM payslip WHERE employee_id=? ORDER BY period DESC")
        .bind(employee_id)
        .fetch_all(db)
        .await?;
    rows.iter().map(|r| Ok((r.get("period"), serde_json::from_str(r.get("data"))?))).collect()
}

/// Akumulasi Januari sampai bulan sebelumnya. `None` bila ada bulan yang bolong.
async fn year_to_date(db: &Db, employee_id: &str, first: NaiveDate) -> Result<Option<YearToDate>> {
    let rows = sqlx::query("SELECT period, data FROM payslip WHERE employee_id=? AND period>=? AND period<? ORDER BY period")
        .bind(employee_id)
        .bind(format!("{}-01", first.year()))
        .bind(first.format("%Y-%m").to_string())
        .fetch_all(db)
        .await?;
    let Some(start) = rows.first() else { return Ok(None) };
    let started = first_day(start.get("period"))?.month();
    if rows.len() as u32 != first.month() - started {
        return Ok(None);
    }
    let mut ytd = YearToDate { gross: 0, pension: 0, tax: 0, months: rows.len() as i64 };
    for r in &rows {
        let s: Payslip = serde_json::from_str(r.get("data"))?;
        ytd.gross += s.taxable_gross;
        ytd.pension += s.jht + s.jp;
        ytd.tax += s.tax;
    }
    Ok(Some(ytd))
}

async fn overtime_of(db: &Db, employee_id: &str, from: NaiveDate, to: NaiveDate) -> Result<Vec<Overtime>> {
    let rows = sqlx::query(
        "SELECT o.date, o.minutes, a.clock_in IS NOT NULL AS attended FROM overtime o
         LEFT JOIN attendance a ON a.employee_id=o.employee_id AND a.date=o.date
         WHERE o.employee_id=? AND o.date BETWEEN ? AND ? ORDER BY o.date",
    )
    .bind(employee_id)
    .bind(from)
    .bind(to)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(|r| Overtime { date: r.get(0), minutes: r.get(1), attended: r.get(2) }).collect())
}

/// Menghitung draf periode. Periode yang sudah dikunci dibaca dari slip tersimpan.
pub async fn draft(db: &Db, period: &str, today: NaiveDate) -> Result<Draft> {
    let first = first_day(period)?;
    let last = first + Months::new(1) - chrono::Days::new(1);
    let previous = (first - Months::new(1)).format("%Y-%m").to_string();
    let locked_at: Option<Option<DateTime<Utc>>> =
        sqlx::query_scalar("SELECT locked_at FROM payroll_period WHERE period=? AND status='terkunci'")
            .bind(period)
            .fetch_optional(db)
            .await?;
    let final_period = first.month() == 12;
    let mut out = Draft {
        period: period.into(),
        status: if locked_at.is_some() { "terkunci" } else { "draf" }.into(),
        final_period,
        locked_at: locked_at.flatten(),
        blocked: None,
        lines: Vec::new(),
        blocking: 0,
        warnings: 0,
    };
    let locked = out.status == "terkunci";
    let Some(rules) = Rules::for_month(first) else {
        out.blocked = Some(format!("Aturan payroll untuk {period} belum tersedia. Perbarui tabel tarif lebih dulu."));
        return Ok(out);
    };
    if !locked && last >= today {
        out.blocked = Some("Periode ini belum berakhir, jadi angkanya masih bisa berubah.".into());
    }
    let holidays: Vec<NaiveDate> =
        sqlx::query_scalar("SELECT date FROM holiday WHERE date BETWEEN ? AND ?").bind(first).bind(last).fetch_all(db).await?;

    for e in people::all(db).await? {
        let previous_gross = slip(db, &previous, &e.id).await?.map(|s| s.gross_pay);
        let mut line = Line {
            employee_id: e.id.clone(),
            name: e.name.clone(),
            unit: e.unit.clone(),
            slip: None,
            previous_gross,
            findings: Vec::new(),
        };
        if locked {
            line.slip = slip(db, period, &e.id).await?;
            out.lines.push(line);
            continue;
        }
        let overtime = overtime_of(db, &e.id, first, last).await?;
        let mut findings = overtime_findings(&overtime, &holidays, &rules);
        let ytd = if final_period { year_to_date(db, &e.id, first).await? } else { None };
        match e.ptkp.as_deref().map(str::parse::<Ptkp>) {
            Some(Ok(_)) if final_period && ytd.is_none() => findings.push(Finding::MissingYearToDate),
            Some(Ok(ptkp)) => {
                let minutes: Vec<i64> = overtime.iter().map(|o| o.minutes).collect();
                let slip = compute(
                    &Input {
                        base_wage: e.base_wage,
                        fixed_allowance: e.fixed_allowance,
                        ptkp,
                        jkk: e.jkk_bps,
                        overtime_minutes: &minutes,
                        other_deductions: 0,
                        year_to_date: ytd,
                    },
                    &rules,
                );
                findings.extend(payslip_findings(&slip, previous_gross, &rules));
                line.slip = Some(slip);
            }
            _ => findings.push(Finding::MissingTaxStatus),
        }
        line.findings = findings.into_iter().map(Into::into).collect();
        line.findings.sort_by_key(|f| f.severity);
        out.lines.push(line);
    }
    let count = |s| out.lines.iter().flat_map(|l| &l.findings).filter(|f| f.severity == s).count();
    (out.blocking, out.warnings) = (count(Severity::Blocking), count(Severity::Warning));
    Ok(out)
}

/// Sidik seluruh angka draf. Berubah bila presensi, lembur, atau upah berubah.
pub async fn version(db: &Db, period: &str, today: NaiveDate) -> Result<String> {
    let d = draft(db, period, today).await?;
    let slips: Vec<_> = d.lines.iter().map(|l| (&l.employee_id, &l.slip)).collect();
    Ok(gate::fingerprint("payroll", &serde_json::to_value((d.status, slips))?))
}

pub fn check_lockable(d: &Draft) -> Result<()> {
    if d.status == "terkunci" {
        return invalid("Periode ini sudah dikunci.");
    }
    if let Some(why) = &d.blocked {
        return invalid(why.clone());
    }
    if d.blocking > 0 {
        return invalid(format!("Masih ada {} kejanggalan yang harus diperbaiki sebelum dikunci.", d.blocking));
    }
    Ok(())
}

pub async fn lock(db: &Db, approved: Approved<LockPayroll>, by: &str, today: NaiveDate, now: DateTime<Utc>) -> Result<usize> {
    let d = draft(db, &approved.action().period, today).await?;
    check_lockable(&d)?;
    let slips: Vec<_> = d.lines.iter().filter_map(|l| Some((l.employee_id.as_str(), l.slip.as_ref()?))).collect();
    let mut tx = db.begin().await?;
    save(&mut tx, &d.period, by, &slips, now).await?;
    tx.commit().await?;
    Ok(slips.len())
}

pub(crate) async fn save(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    period: &str,
    by: &str,
    slips: &[(&str, &Payslip)],
    now: DateTime<Utc>,
) -> Result<()> {
    let rules = Rules::for_month(first_day(period)?).map(|r| r.version).unwrap_or_default();
    sqlx::query("INSERT INTO payroll_period (period, status, rules_version, locked_by, locked_at) VALUES (?,'terkunci',?,?,?)")
        .bind(period)
        .bind(rules)
        .bind(by)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    for (id, s) in slips {
        sqlx::query("INSERT INTO payslip (period, employee_id, data) VALUES (?,?,?)")
            .bind(period)
            .bind(id)
            .bind(serde_json::to_string(s)?)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn set_ptkp(db: &Db, employee_id: &str, ptkp: &str) -> Result<()> {
    let p: Ptkp = ptkp.parse().map_err(|_| StoreError::Invalid("Status PTKP tidak dikenal. Contoh: TK/0 atau K/2.".into()))?;
    sqlx::query("UPDATE employee SET ptkp=? WHERE id=?").bind(p.to_string()).bind(employee_id).execute(db).await?;
    Ok(())
}
