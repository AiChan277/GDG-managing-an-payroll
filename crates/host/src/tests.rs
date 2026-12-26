//! Pengujian lewat pintu yang sama dengan layar, yaitu `Host::call`.

use crate::{access, secrets::Memory, Host, HostError, Need};
use chrono::{DateTime, Duration, Local, TimeZone};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
};

struct Rig {
    host: Arc<Host>,
    dir: PathBuf,
    now: Arc<Mutex<DateTime<Local>>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Rig {
    async fn new(y: i32, m: u32, d: u32) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("hris-uji-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let now = Arc::new(Mutex::new(Local.with_ymd_and_hms(y, m, d, 9, 30, 0).unwrap()));
        let clock = now.clone();
        let host = Host::open(&dir, Box::new(Memory::default()), Arc::new(move || *clock.lock().unwrap())).await.unwrap();
        Self { host, dir, now }
    }

    async fn demo(y: i32, m: u32, d: u32) -> Self {
        let r = Self::new(y, m, d).await;
        r.ok("main", "setup.demo", json!({})).await;
        r.ok("main", "auth.login", json!({"username": "admin", "password": "demo1234"})).await;
        for who in ["bima", "dewi", "joko"] {
            r.ok(who, "auth.login", json!({"username": who, "password": "demo1234"})).await;
        }
        r
    }

    async fn ok(&self, window: &str, method: &str, p: Value) -> Value {
        self.host.call(window, method, p).await.unwrap_or_else(|e| panic!("{method}: {e}"))
    }

    async fn err(&self, window: &str, method: &str, p: Value) -> String {
        match self.host.call(window, method, p).await {
            Err(e) => e.to_string(),
            Ok(v) => panic!("{method} seharusnya gagal: {v}"),
        }
    }

    async fn first_waiting(&self) -> Value {
        self.ok("joko", "approval.list", json!({})).await["waiting"][0].clone()
    }

    async fn start_leave(&self) {
        let id = self.ok("main", "demo.simulate_leave", json!({})).await;
        self.ok("joko", "leave.decide", json!({"id": id, "approve": true})).await;
    }
}

/// UJ-15: setiap metode admin ditolak untuk staf dan untuk yang belum masuk.
#[tokio::test]
async fn every_method_enforces_its_role() {
    let r = Rig::demo(2027, 1, 6).await;
    for (method, need, _) in access::TABLE.iter().filter(|(m, n, _)| *n != Need::Nobody && *m != "auth.logout") {
        let signed_out = r.host.call("kosong", method, json!({})).await;
        let staff = r.host.call("bima", method, json!({})).await;
        assert!(matches!(signed_out, Err(HostError::SignedOut)), "{method}");
        if matches!(need, Need::Admin | Need::Lead) {
            assert!(matches!(staff, Err(HostError::Forbidden)), "{method}");
        }
        if *need == Need::Lead {
            let admin = r.host.call("main", method, json!({})).await;
            assert!(matches!(admin, Err(HostError::Forbidden)), "{method} harus ditolak untuk admin");
        }
    }
    assert!(r.err("main", "db.drop", json!({})).await.contains("tidak dikenal"));
}

#[tokio::test]
async fn lead_sees_the_team_without_wages() {
    let r = Rig::demo(2027, 1, 6).await;
    let team = r.ok("joko", "team.overview", json!({})).await;
    assert_eq!(team.as_array().unwrap().len(), 7);
    let text = team.to_string();
    assert!(!text.contains("wage") && !text.contains("5200000"));
    assert!(!r.ok("bima", "directory", json!({})).await.to_string().contains("wage"));
}

/// Alur 1 dari awal sampai email tersimpan (UJ-01, UJ-05).
#[tokio::test]
async fn full_leave_flow() {
    let r = Rig::demo(2027, 1, 6).await;
    r.start_leave().await;
    let a = r.first_waiting().await;
    assert_eq!((a["tool"].as_str(), a["args"]["to"].as_str()), (Some("assign_task"), Some("P-007")));
    r.ok("joko", "approval.decide", json!({"id": a["id"], "approve": true})).await;

    let home = r.ok("bima", "me.home", json!({})).await;
    let offer = &home["offers"][0]["offer"];
    assert!(offer["handover"].as_str().unwrap().contains("Rak 5"));
    r.err("dewi", "me.answer_offer", json!({"id": offer["id"], "accept": true})).await;
    r.ok("bima", "me.answer_offer", json!({"id": offer["id"], "accept": true})).await;

    let mail = r.first_waiting().await;
    assert_eq!(mail["tool"], "send_email");
    assert!(!r.dir.join("email").exists(), "tidak ada email sebelum disetujui");
    r.ok("joko", "approval.decide", json!({"id": mail["id"], "approve": true})).await;
    let sent = r.ok("main", "mail.list", json!({})).await;
    assert!(sent.as_array().unwrap().iter().all(|m| m["status"] == "disimpan"));
    assert_eq!(std::fs::read_dir(r.dir.join("email")).unwrap().count(), 2);

    let run = r.ok("main", "agent.runs", json!({})).await[0].clone();
    assert_eq!(run["status"], "selesai");
    assert_eq!(r.ok("main", "audit.list", json!({})).await["intact"], true);
    r.err("joko", "approval.decide", json!({"id": mail["id"], "approve": true})).await;
}

#[tokio::test]
async fn admin_can_pick_someone_else() {
    let r = Rig::demo(2027, 1, 6).await;
    r.start_leave().await;
    let a = r.first_waiting().await;
    let mut edited = a["args"].clone();
    edited["to"] = json!("P-009");
    let mut forged = edited.clone();
    forged["task_id"] = json!(3);
    r.err("joko", "approval.decide", json!({"id": a["id"], "approve": true, "edited": forged})).await;
    r.ok("joko", "approval.decide", json!({"id": a["id"], "approve": true, "edited": edited})).await;
    let t = r.ok("joko", "task.list", json!({})).await["transfers"][0].clone();
    assert_eq!((t["to_id"].as_str(), t["status"].as_str()), (Some("P-009"), Some("menunggu_staf")));
}

#[tokio::test]
async fn stopping_a_run_withdraws_its_proposals() {
    let r = Rig::demo(2027, 1, 6).await;
    r.start_leave().await;
    let a = r.first_waiting().await;
    r.ok("main", "agent.stop", json!({"id": a["run_id"]})).await;
    r.err("joko", "approval.decide", json!({"id": a["id"], "approve": true})).await;
    assert!(r.first_waiting().await.is_null());
}

#[tokio::test]
async fn proposals_and_offers_expire() {
    let r = Rig::demo(2027, 1, 6).await;
    r.start_leave().await;
    *r.now.lock().unwrap() += Duration::hours(25);
    r.host.tick().await.unwrap();
    assert!(r.first_waiting().await.is_null());
    assert_eq!(r.ok("main", "agent.runs", json!({})).await[0]["status"], "selesai");
}

/// UJ-10 dan UJ-11: perbaiki kejanggalan, kunci dengan PIN, lalu slip terbit untuk pemiliknya.
#[tokio::test]
async fn payroll_from_draft_to_payslip() {
    let r = Rig::demo(2027, 1, 8).await;
    let period = "2026-12";
    let lock = |pin: &str| json!({"period": period, "pin": pin});
    assert!(r.err("main", "payroll.lock", lock("246810")).await.contains("kejanggalan"));

    let draft = r.ok("main", "payroll.draft", json!({"period": period})).await;
    let orphan = draft["lines"].as_array().unwrap().iter().find(|l| l["employee_id"] == "P-014").unwrap();
    let date = orphan["findings"][0]["date"].clone();
    r.ok(
        "main",
        "attendance.correct",
        json!({"employee_id": "P-014", "date": date, "clock_in": "13:00", "clock_out": "23:59", "note": "Mesin presensi mati"}),
    )
    .await;
    r.ok("main", "payroll.set_ptkp", json!({"employee_id": "P-016", "ptkp": "TK/0"})).await;

    assert!(r.err("main", "payroll.lock", lock("111111")).await.contains("PIN salah"));
    assert_eq!(r.ok("main", "payroll.lock", lock("246810")).await, 30);
    r.err("main", "payroll.lock", lock("246810")).await;
    assert!(r
        .err("main", "attendance.correct", json!({"employee_id": "P-014", "date": date, "clock_in": "13:00", "note": "ubah"}))
        .await
        .contains("dikunci"));

    let slips = r.ok("bima", "me.payslips", json!({})).await;
    assert_eq!(slips[0]["period"], period);
    assert_eq!(slips[0]["slip"]["tax_final_period"], true);
    let why = r.ok("bima", "me.payslip_explain", json!({"period": period})).await;
    assert!(why.as_array().unwrap().len() >= 2);
    let path = r.ok("bima", "me.payslip_pdf", json!({"period": period})).await;
    let bytes = std::fs::read(path.as_str().unwrap()).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    if let Some(copy) = std::env::var_os("HRIS_SLIP_COPY") {
        std::fs::write(copy, &bytes).unwrap();
    }
    assert!(path.as_str().unwrap().contains("P-007"));
    r.err("bima", "me.payslip_pdf", json!({"period": "../../x"})).await;
}

#[tokio::test]
async fn staff_correction_waits_for_admin() {
    let r = Rig::demo(2027, 1, 6).await;
    let day = "2027-01-06";
    r.err("bima", "me.request_correction", json!({"date": day, "clock_in": "08:00", "note": ""})).await;
    r.err("bima", "me.request_correction", json!({"date": "2027-01-09", "clock_in": "08:00", "note": "x"})).await;
    r.ok("bima", "me.request_correction", json!({"date": day, "clock_in": "08:00", "note": "Lupa presensi"})).await;
    assert!(r.ok("bima", "me.home", json!({})).await["attendance"]["clock_in"].is_null());
    let a = r.first_waiting().await;
    assert_eq!(a["proposed_by"], "P-007");
    r.ok("joko", "approval.decide", json!({"id": a["id"], "approve": true})).await;
    assert_eq!(r.ok("bima", "me.home", json!({})).await["attendance"]["status"], "hadir");
}

/// UJ-16: bentrok ditunjukkan dulu, disimpan hanya setelah dikonfirmasi.
#[tokio::test]
async fn shift_conflicts_need_confirmation() {
    let r = Rig::demo(2027, 1, 6).await;
    let week = r.ok("joko", "schedule.week", json!({"date": "2027-01-06"})).await;
    let days: Vec<_> = week["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["employee_id"] == "P-007")
        .map(|a| a["date"].clone())
        .collect();
    let free = (4..=10).map(|d| json!(format!("2027-01-{d:02}"))).find(|d| !days.contains(d)).unwrap();
    let change = json!({"employee_id": "P-007", "date": free, "shift_id": 2});
    let first = r.ok("joko", "schedule.change", json!({"change": change})).await;
    assert_eq!((first["saved"].as_bool(), first["conflicts"][0]["kind"].as_str()), (Some(false), Some("over_weekly_hours")));
    assert_eq!(r.ok("joko", "schedule.change", json!({"change": change, "confirm": true})).await["saved"], true);
    r.err("joko", "schedule.change", json!({"change": {"employee_id": "P-007", "date": free, "shift_id": 5}, "confirm": true}))
        .await;
}

#[tokio::test]
async fn lead_unit_scoping_and_supervisor_approval_logs() {
    let r = Rig::demo(2027, 1, 6).await;
    r.ok("hendra", "auth.login", json!({"username": "hendra", "password": "demo1234"})).await;
    r.ok("indah", "auth.login", json!({"username": "indah", "password": "demo1234"})).await;

    r.start_leave().await;
    let a = r.first_waiting().await;
    assert!(r.ok("indah", "approval.list", json!({})).await["waiting"].as_array().unwrap().is_empty());
    assert!(r.ok("hendra", "approval.list", json!({})).await["waiting"].as_array().unwrap().is_empty());
    r.err("indah", "approval.decide", json!({"id": a["id"], "approve": true})).await;
    r.err("hendra", "approval.decide", json!({"id": a["id"], "approve": true})).await;

    r.ok("joko", "approval.decide", json!({"id": a["id"], "approve": true})).await;

    let hendra_recent = r.ok("hendra", "approval.list", json!({})).await["recent"].as_array().unwrap().clone();
    assert!(hendra_recent.iter().any(|x| x["id"] == a["id"]), "supervisor harus melihat log persetujuan kepala unit");
    let indah_recent = r.ok("indah", "approval.list", json!({})).await["recent"].as_array().unwrap().clone();
    assert!(!indah_recent.iter().any(|x| x["id"] == a["id"]), "kepala unit lain tidak boleh melihat log Gudang");

    let hendra_tasks = r.ok("hendra", "task.list", json!({})).await["tasks"].as_array().unwrap().clone();
    let joko_tasks = r.ok("joko", "task.list", json!({})).await["tasks"].as_array().unwrap().clone();
    assert!(!joko_tasks.is_empty());
    assert!(hendra_tasks.iter().all(|t| t["owner_id"] != "P-006" && t["owner_id"] != "P-007"));
    r.err("indah", "schedule.change", json!({"change": {"employee_id": "P-007", "date": "2027-01-06", "shift_id": 2}})).await;
}

/// Lembur di hari libur belum didukung, jadi harus menahan penguncian, bukan dihitung dengan tarif biasa.
#[tokio::test]
async fn new_holiday_blocks_overtime_on_that_day() {
    let r = Rig::demo(2027, 1, 8).await;
    let period = json!({"period": "2026-12"});
    let day = "2026-12-09";
    r.ok("main", "overtime.save", json!({"employee_id": "P-003", "date": day, "minutes": 60, "reason": "uji"})).await;
    let before = r.ok("main", "payroll.draft", period.clone()).await["blocking"].as_i64().unwrap();
    r.err("main", "holiday.save", json!({"date": day, "name": " "})).await;
    r.ok("main", "holiday.save", json!({"date": day, "name": "Libur uji"})).await;
    assert!(r.ok("main", "payroll.draft", period.clone()).await["blocking"].as_i64().unwrap() > before);
    r.ok("main", "holiday.delete", json!({"date": day})).await;
    assert_eq!(r.ok("main", "payroll.draft", period).await["blocking"], before);
    assert!(r.err("main", "holiday.save", json!({"date": "2026-11-05", "name": "x"})).await.contains("dikunci"));
}

#[tokio::test]
async fn questions_work_without_a_model() {
    let r = Rig::demo(2027, 1, 6).await;
    let id = r.ok("float", "agent.ask", json!({"question": "Siapa yang KPI-nya paling rendah bulan lalu, dan kenapa?"})).await;
    let run = r.ok("main", "agent.run", json!({"id": id})).await;
    let text = run["run"]["answer"]["text"].as_str().unwrap();
    assert!(text.contains("Eka Nugroho") && !text.contains("P-010"), "{text}");
}

#[tokio::test]
async fn repeated_wrong_passwords_are_blocked() {
    let r = Rig::demo(2027, 1, 6).await;
    for _ in 0..5 {
        r.err("x", "auth.login", json!({"username": "bima", "password": "salah"})).await;
    }
    assert!(r.err("x", "auth.login", json!({"username": "bima", "password": "demo1234"})).await.contains("Terlalu banyak"));
    *r.now.lock().unwrap() += Duration::minutes(6);
    r.ok("x", "auth.login", json!({"username": "bima", "password": "demo1234"})).await;
}

#[tokio::test]
async fn summary_matches_the_metric_tool() {
    let r = Rig::demo(2027, 1, 6).await;
    let s = r.ok("main", "summary", json!({"span": "month"})).await;
    assert_eq!(s["metrics"].as_array().unwrap().len(), 5);
    let counts = &s["attendance"];
    let total: i64 = ["hadir", "terlambat", "izin", "belum_hadir"].iter().map(|k| counts[*k].as_i64().unwrap()).sum();
    assert_eq!(total as usize, s["entries"].as_array().unwrap().len());
    for span in ["day", "week", "quarter"] {
        r.ok("main", "summary", json!({"span": span})).await;
    }
}

/// Alur 5 dengan berkas SQLite sebagai basis data perusahaan (UJ-12).
#[tokio::test]
async fn company_database_is_mapped_and_copied() {
    use sqlx::Connection;
    let r = Rig::new(2027, 1, 6).await;
    let file = r.dir.join("lama.db");
    let mut c =
        sqlx::SqliteConnection::connect_with(&sqlx::sqlite::SqliteConnectOptions::new().filename(&file).create_if_missing(true))
            .await
            .unwrap();
    for s in [
        "CREATE TABLE karyawan (nip TEXT, nama_lengkap TEXT, divisi TEXT, gaji_pokok TEXT, status_ptkp TEXT)",
        "INSERT INTO karyawan VALUES ('K-1','Ayu Contoh','Gudang','5.000.000','tk/0'),('K-2','Budi Contoh','Toko','lima juta',NULL),('K-3','','Toko','1','K/0')",
        "CREATE TABLE absensi (nip TEXT, tanggal TEXT, jam_masuk TEXT, jam_pulang TEXT)",
        "INSERT INTO absensi VALUES ('K-1','2027-01-05','08:01','17:05'),('K-9','2027-01-05','08:00','17:00')",
    ] {
        sqlx::query(s).execute(&mut c).await.unwrap();
    }
    c.close().await.unwrap();

    let weak = json!({"name": "Admin", "email": "a@contoh.invalid", "username": "admin", "password": "pendek", "pin": "123456"});
    r.err("main", "setup.company", weak.clone()).await;
    let mut good = weak;
    good["password"] = json!("kata-sandi-uji");
    r.ok("main", "setup.company", good).await;
    r.ok("main", "auth.login", json!({"username": "admin", "password": "kata-sandi-uji"})).await;

    let config = json!({"kind": "sqlite", "database": file});
    let found = r.ok("main", "company_db.connect", json!({"config": config, "password": ""})).await;
    assert_eq!(found["can_write"], false);
    for s in found["suggestions"].as_array().unwrap() {
        let m = json!({"table": s["table"], "entity": s["entity"], "columns": s["columns"]});
        assert!(!r.ok("main", "company_db.sample", m.clone()).await.as_array().unwrap().is_empty());
        r.ok("main", "company_db.save_mapping", m).await;
    }
    let report = r.ok("main", "company_db.sync", json!({})).await;
    assert_eq!(
        (report["employee"]["saved"].as_i64(), report["employee"]["rejected"].as_array().map(Vec::len)),
        (Some(1), Some(2))
    );
    assert_eq!(
        (report["attendance"]["saved"].as_i64(), report["attendance"]["rejected"].as_array().map(Vec::len)),
        (Some(1), Some(1))
    );
    let again = r.ok("main", "company_db.sync", json!({})).await;
    assert_eq!(again["employee"]["saved"], 1);
}

#[tokio::test]
async fn demo_and_company_data_stay_apart() {
    let r = Rig::demo(2027, 1, 6).await;
    let config = json!({"config": {"kind": "sqlite", "database": "x"}});
    assert!(r.err("main", "company_db.connect", config).await.contains("data contoh"));
    let again = Host::open(&r.dir, Box::new(Memory::default()), Arc::new(Local::now)).await.unwrap();
    let state = again.call("main", "app.state", json!({})).await.unwrap();
    assert_eq!((state["mode"].as_str(), state["session"].is_null()), (Some("demo"), true));
}
