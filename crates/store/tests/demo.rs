use chrono::{DateTime, Local, NaiveDate, TimeZone};
use domain::score::Rejection;
use store::{metrics::*, *};

fn at(y: i32, m: u32, d: u32, h: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(y, m, d, h, 30, 0).unwrap()
}

async fn demo(now: DateTime<Local>) -> Db {
    let db = open_memory().await.unwrap();
    seed::demo(&db, now).await.unwrap();
    db
}

/// Tanggal yang mungkin dipakai saat pengembangan, penjurian, dan final, termasuk akhir pekan.
const DATES: [(i32, u32, u32); 6] = [(2026, 12, 23), (2026, 12, 27), (2027, 1, 1), (2027, 1, 6), (2027, 1, 17), (2027, 2, 28)];

#[tokio::test]
async fn main_scenario_ranks_the_same_on_every_demo_date() {
    for (y, m, d) in DATES {
        let now = at(y, m, d, 9);
        let db = demo(now).await;
        let task = tasks::active(&db, Some(seed::DEMO_ABSENTEE)).await.unwrap().remove(0);
        assert_eq!(task.title, "Stok opname gudang B");
        let ranked = tasks::candidates(&db, &task, None, now).await.unwrap();
        let top: Vec<_> = ranked.iter().filter_map(|r| Some((r.employee_id.as_str(), (r.score? * 100.0).round()))).collect();
        assert_eq!(top, [("P-007", 78.0), ("P-008", 70.0), ("P-009", 65.0)], "{y}-{m}-{d}");
        let eka = ranked.iter().find(|r| r.employee_id == "P-010").unwrap();
        assert_eq!(eka.rejection, Some(Rejection::OverCapacity));
    }
}

#[tokio::test]
async fn lowest_kpi_is_the_same_employee() {
    for (y, m, d) in DATES {
        let now = at(y, m, d, 9);
        let db = demo(now).await;
        let first = now.date_naive().format("%Y-%m-01").to_string().parse::<NaiveDate>().unwrap();
        let (from, to) = (first - chrono::Months::new(1), first - chrono::Days::new(1));
        let stats = collect(&db, from, to, now).await.unwrap();
        let lowest =
            stats.iter().filter_map(|s| Some((s.kpi()?.score, &s.employee_id))).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        assert_eq!(lowest.1, "P-010", "{y}-{m}-{d}");
        assert_eq!(stats.iter().find(|s| s.employee_id == "P-010").unwrap().transfers_in, 3);
    }
}

#[tokio::test]
async fn payroll_draft_has_fixable_problems() {
    // Januari 2027 memeriksa Desember 2026, yaitu masa pajak terakhir.
    for (now, period, last) in [(at(2026, 12, 23, 9), "2026-11", false), (at(2027, 1, 8, 9), "2026-12", true)] {
        let db = demo(now).await;
        let d = payroll::draft(&db, period, now.date_naive()).await.unwrap();
        assert_eq!((d.blocked.as_deref(), d.final_period), (None, last));
        let blocking: Vec<_> = d
            .lines
            .iter()
            .flat_map(|l| l.findings.iter().map(move |f| (l.employee_id.as_str(), f)))
            .filter(|(_, f)| f.severity == domain::checks::Severity::Blocking)
            .map(|(id, f)| (id, serde_json::to_value(&f.finding).unwrap()["kind"].as_str().unwrap().to_owned()))
            .collect();
        assert_eq!(
            blocking,
            [("P-014", "overtime_without_attendance".to_owned()), ("P-016", "missing_tax_status".to_owned())],
            "{period}"
        );
        assert!(d.warnings >= 1);
        assert!(payroll::check_lockable(&d).is_err());
        assert_eq!(d.lines.iter().filter(|l| l.slip.is_some()).count(), 29);
    }
}

#[tokio::test]
async fn running_month_and_unknown_rules_cannot_be_locked() {
    let now = at(2026, 12, 23, 9);
    let db = demo(now).await;
    let running = payroll::draft(&db, "2026-12", now.date_naive()).await.unwrap();
    assert!(running.blocked.unwrap().contains("belum berakhir"));
    let future = payroll::draft(&db, "2027-03", now.date_naive()).await.unwrap();
    assert!(future.blocked.unwrap().contains("belum tersedia"));
}

/// UJ-14: presensi staf langsung terlihat di log hari ini.
#[tokio::test]
async fn clocking_in_and_out() {
    let now = at(2027, 1, 6, 8);
    let db = demo(now).await;
    let today = now.date_naive();
    let status = |list: Vec<attendance::Entry>| list.into_iter().find(|e| e.employee_id == "P-007").unwrap().status;
    assert_eq!(status(attendance::log(&db, today, today, now).await.unwrap()), "belum_hadir");
    assert_eq!(attendance::clock(&db, "P-007", now).await.unwrap(), "masuk");
    assert_eq!(status(attendance::log(&db, today, today, now).await.unwrap()), "terlambat");
    assert!(attendance::clock(&db, "P-007", now).await.is_err(), "klik ganda tidak boleh menjadi presensi pulang");
    assert_eq!(attendance::clock(&db, "P-007", now + chrono::Duration::hours(8)).await.unwrap(), "pulang");
    assert!(attendance::clock(&db, "P-007", now + chrono::Duration::hours(9)).await.is_err());
}

#[tokio::test]
async fn leave_rules() {
    let now = at(2027, 1, 6, 8);
    let db = demo(now).await;
    let d = |n| now.date_naive() + chrono::Duration::days(n);
    let utc = now.to_utc();
    assert!(leave::request(&db, "P-007", "cuti", d(3), d(1), "x", utc).await.is_err());
    assert!(leave::request(&db, "P-007", "cuti", d(1), d(20), "x", utc).await.is_err(), "melebihi kuota");
    let id = leave::request(&db, "P-007", "cuti", d(1), d(3), "Acara keluarga", utc).await.unwrap();
    assert!(leave::request(&db, "P-007", "izin", d(3), d(4), "x", utc).await.is_err(), "tumpang tindih");
    assert_eq!(leave::remaining(&db, "P-007", d(1)).await.unwrap(), 9);
    assert!(leave::decide(&db, id, false, "P-001", " ", utc).await.is_err());
    leave::decide(&db, id, true, "P-001", "", utc).await.unwrap();
    assert_eq!(leave::days_off(&db, "P-007", d(0), d(10)).await.unwrap(), [d(1), d(2), d(3)]);
    assert!(leave::decide(&db, id, false, "P-001", "berubah pikiran", utc).await.is_err());
}

#[tokio::test]
async fn login_and_pin() {
    let db = demo(at(2027, 1, 6, 8)).await;
    assert_eq!(auth::login(&db, " Admin ", seed::DEMO_PASSWORD).await.unwrap().role, "admin");
    assert_eq!(auth::login(&db, "bima", seed::DEMO_PASSWORD).await.unwrap().employee_id, "P-007");
    assert!(auth::login(&db, "bima", "salah").await.is_err());
    assert!(auth::login(&db, "tidak-ada", seed::DEMO_PASSWORD).await.is_err());
    assert!(auth::verify_pin(&db, "P-001", seed::DEMO_PIN).await.unwrap());
    assert!(!auth::verify_pin(&db, "P-001", "000000").await.unwrap());
    assert!(!auth::verify_pin(&db, "P-007", seed::DEMO_PIN).await.unwrap());
}
