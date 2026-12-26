//! Data rekaan untuk mode demo. Selalu relatif terhadap hari ini supaya demo tetap masuk akal
//! kapan pun aplikasi dibuka. Semua nama, alamat email, dan upah adalah karangan.

use crate::{attendance::is_late, auth, payroll, people, people::Employee, settings, Db, Result};
use chrono::{DateTime, Datelike, Duration, Local, Months, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use domain::{
    payroll::{compute, Input, Payslip},
    rules::Rules,
    tax::{Ptkp, YearToDate},
};

pub const DEMO_PASSWORD: &str = "demo1234";
pub const DEMO_PIN: &str = "246810";
/// Pegawai yang dipakai tombol "Simulasikan izin mendadak".
pub const DEMO_ABSENTEE: &str = "P-006";

const EKA: usize = 9;
const RANI: usize = 5;
const BIMA: usize = 6;
/// Tim gudang yang harus bertugas hari ini dan besok supaya skenario utama selalu bisa dicoba.
const CORE: std::ops::RangeInclusive<usize> = RANI..=EKA;

struct Person(&'static str, &'static str, &'static str, &'static str, i64, i64, &'static [&'static str]);

#[rustfmt::skip]
const PEOPLE: [Person; 30] = [
    Person("Sari Wulandari", "Kantor", "Admin HR", "K/1", 6_500_000, 500_000, &["administrasi", "pelaporan"]),
    Person("Hendra Gunawan", "Kantor", "Manajer Operasional", "K/2", 11_000_000, 1_500_000, &["pelaporan"]),
    Person("Andi Pratama", "Kantor", "Staf Keuangan", "TK/0", 6_200_000, 400_000, &["pelaporan", "administrasi"]),
    Person("Maya Lestari", "Kantor", "Staf Umum", "TK/1", 5_300_000, 300_000, &["administrasi"]),
    Person("Joko Santoso", "Gudang", "Kepala Gudang", "K/3", 7_800_000, 700_000, &["forklift", "pelaporan"]),
    Person("Rani Puspita", "Gudang", "Staf Gudang", "TK/0", 5_200_000, 300_000, &["stok", "gudang", "pelaporan"]),
    Person("Bima Saputra", "Gudang", "Staf Gudang", "TK/0", 5_500_000, 500_000, &["stok", "gudang", "pelaporan"]),
    Person("Dewi Anggraini", "Gudang", "Staf Gudang", "K/0", 4_900_000, 300_000, &["stok", "gudang"]),
    Person("Citra Maharani", "Gudang", "Staf Gudang", "TK/0", 5_100_000, 300_000, &["stok", "gudang", "pelaporan"]),
    Person("Eka Nugroho", "Gudang", "Staf Gudang Senior", "K/1", 5_800_000, 500_000, &["stok", "gudang", "pelaporan"]),
    Person("Fajar Hidayat", "Gudang", "Operator Forklift", "TK/0", 5_000_000, 400_000, &["forklift", "gudang"]),
    Person("Gilang Ramadhan", "Gudang", "Operator Forklift", "K/2", 5_000_000, 400_000, &["forklift", "gudang"]),
    Person("Indah Permata", "Toko", "Kepala Toko", "K/1", 7_500_000, 700_000, &["layanan", "pelaporan"]),
    Person("Kurnia Dewanti", "Toko", "Pramuniaga", "TK/0", 4_800_000, 250_000, &["layanan", "display"]),
    Person("Lukman Hakim", "Toko", "Pramuniaga", "K/0", 4_800_000, 250_000, &["layanan", "display"]),
    Person("Mira Oktaviani", "Toko", "Pramuniaga", "TK/0", 4_800_000, 250_000, &["layanan"]),
    Person("Nanda Prakoso", "Toko", "Pramuniaga", "TK/2", 4_900_000, 250_000, &["layanan", "display"]),
    Person("Oki Firmansyah", "Toko", "Pramuniaga", "K/1", 4_800_000, 250_000, &["layanan"]),
    Person("Putri Rahayu", "Toko", "Visual Display", "TK/0", 5_200_000, 300_000, &["display"]),
    Person("Qori Azizah", "Toko", "Pramuniaga", "TK/0", 4_800_000, 250_000, &["layanan"]),
    Person("Reza Mahendra", "Toko", "Pramuniaga", "K/0", 4_800_000, 250_000, &["layanan", "display"]),
    Person("Siska Amelia", "Toko", "Pramuniaga", "TK/0", 4_800_000, 250_000, &["layanan"]),
    Person("Teguh Wibowo", "Toko", "Pramuniaga", "K/3", 4_900_000, 250_000, &["layanan"]),
    Person("Umar Faruq", "Kasir", "Kepala Kasir", "K/2", 6_600_000, 600_000, &["kasir", "pelaporan"]),
    Person("Vina Melati", "Kasir", "Kasir", "TK/0", 5_000_000, 300_000, &["kasir"]),
    Person("Wahyu Nugraha", "Kasir", "Kasir", "K/0", 5_000_000, 300_000, &["kasir"]),
    Person("Yuni Kartika", "Kasir", "Kasir", "TK/0", 5_000_000, 300_000, &["kasir"]),
    Person("Zaki Maulana", "Kasir", "Kasir", "TK/0", 5_000_000, 300_000, &["kasir"]),
    Person("Tania Safitri", "Kasir", "Kasir", "K/1", 5_000_000, 300_000, &["kasir"]),
    Person("Bagas Setiawan", "Kasir", "Kasir", "TK/0", 5_000_000, 300_000, &["kasir"]),
];

const NO_TAX_STATUS: usize = 15;
const OVERTIME_NO_ATTENDANCE: usize = 13;
const HEAVY_OVERTIME: usize = 24;
const NOT_YET_TODAY: [usize; 4] = [RANI, BIMA, 19, 27];
const LATE_TODAY: [usize; 2] = [16, 26];

fn id(i: usize) -> String {
    format!("P-{:03}", i + 1)
}

/// Pengacak kecil yang hasilnya selalu sama untuk masukan yang sama.
fn dice(a: usize, b: i64, sides: u64) -> u64 {
    let mut x = (a as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xD1B5_4A32_D192_ED03);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    x % sides
}

fn local(date: NaiveDate, time: NaiveTime) -> DateTime<Local> {
    let naive = date.and_time(time);
    Local.from_local_datetime(&naive).earliest().unwrap_or_else(|| Utc.from_utc_datetime(&naive).with_timezone(&Local))
}

fn hm(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default()
}

fn days_off(i: usize, today: NaiveDate) -> [Weekday; 2] {
    if CORE.contains(&i) {
        return [(today + Duration::days(3)).weekday(), (today + Duration::days(4)).weekday()];
    }
    if PEOPLE[i].1 == "Kantor" {
        return [Weekday::Sat, Weekday::Sun];
    }
    let first = Weekday::try_from((i % 7) as u8).unwrap_or(Weekday::Sun);
    [first, first.succ()]
}

pub async fn is_empty(db: &Db) -> Result<bool> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employee").fetch_one(db).await?;
    Ok(n == 0)
}

pub async fn demo(db: &Db, now: DateTime<Local>) -> Result<()> {
    let today = now.date_naive();
    let this_month = today.with_day(1).unwrap_or(today);
    let open_month = this_month - Months::new(1);
    let password = auth::hash(DEMO_PASSWORD)?;
    let pin = auth::hash(DEMO_PIN)?;

    let mut tx = db.begin().await?;
    for (i, p) in PEOPLE.iter().enumerate() {
        let first = p.0.split(' ').next().unwrap_or(p.0).to_lowercase();
        people::upsert(
            &mut *tx,
            &Employee {
                id: id(i),
                name: p.0.into(),
                unit: p.1.into(),
                position: p.2.into(),
                work_type: if p.1 == "Kantor" { "kantor" } else { "shift" }.into(),
                supervisor_id: None,
                email: format!("{first}@contoh.invalid"),
                ptkp: (i != NO_TAX_STATUS).then(|| p.3.to_owned()),
                base_wage: p.4,
                fixed_allowance: p.5,
                jkk_bps: if p.1 == "Gudang" { 40 } else { 10 },
                weekly_capacity: if i == 7 { 32.0 } else { 40.0 },
                skills: p.6.iter().map(|s| s.to_string()).collect(),
                leave_quota: 12,
                active: true,
                source: "demo".into(),
            },
        )
        .await?;
        let (user, role, pin) = if i == 0 { ("admin".to_owned(), "admin", Some(&pin)) } else { (first, "staf", None) };
        sqlx::query("INSERT INTO user_account (employee_id, username, role, password_hash, pin_hash) VALUES (?,?,?,?,?)")
            .bind(id(i))
            .bind(user)
            .bind(role)
            .bind(&password)
            .bind(pin)
            .execute(&mut *tx)
            .await?;
    }
    // Atasan baru bisa ditautkan setelah semua pegawai ada.
    for (unit, lead) in [("Kantor", 1), ("Gudang", 4), ("Toko", 12), ("Kasir", 23)] {
        sqlx::query("UPDATE employee SET supervisor_id=CASE WHEN id=?1 THEN CASE WHEN ?1='P-002' THEN NULL ELSE 'P-002' END ELSE ?1 END WHERE unit=?2")
            .bind(id(lead))
            .bind(unit)
            .execute(&mut *tx)
            .await?;
    }

    let shifts = [
        (1, "Pagi", "Kantor", hm(8, 0), hm(17, 0), 2),
        (2, "Pagi", "Gudang", hm(8, 0), hm(17, 0), 3),
        (3, "Pagi", "Toko", hm(8, 0), hm(17, 0), 3),
        (4, "Siang", "Toko", hm(13, 0), hm(22, 0), 3),
        (5, "Pagi", "Kasir", hm(8, 0), hm(17, 0), 2),
        (6, "Siang", "Kasir", hm(13, 0), hm(22, 0), 1),
        (7, "Siang", "Kantor", hm(13, 0), hm(22, 0), 0),
    ];
    for s in shifts {
        sqlx::query("INSERT INTO shift (id, name, unit, start, end, min_staff) VALUES (?,?,?,?,?,?)")
            .bind(s.0)
            .bind(s.1)
            .bind(s.2)
            .bind(s.3)
            .bind(s.4)
            .bind(s.5)
            .execute(&mut *tx)
            .await?;
    }
    let mut holidays = Vec::new();
    for year in [open_month.year(), open_month.year() + 1] {
        for (m, d, name) in [
            (1, 1, "Tahun Baru"),
            (5, 1, "Hari Buruh"),
            (6, 1, "Hari Lahir Pancasila"),
            (8, 17, "Hari Kemerdekaan"),
            (12, 25, "Natal"),
        ] {
            if let Some(date) = NaiveDate::from_ymd_opt(year, m, d) {
                sqlx::query("INSERT INTO holiday (date, name) VALUES (?,?)").bind(date).bind(name).execute(&mut *tx).await?;
                holidays.push(date);
            }
        }
    }

    let last_week = crate::schedule::week_of(today - Duration::days(7));
    for (i, person) in PEOPLE.iter().enumerate() {
        let off = days_off(i, today);
        let shift = match person.1 {
            "Kantor" => &shifts[0],
            "Gudang" => &shifts[1],
            "Toko" => &shifts[2 + i % 2],
            _ => &shifts[4 + usize::from(i % 3 == 0)],
        };
        let mut skipped_attendance = false;
        let mut long_days = 0;
        let mut day = open_month;
        while day <= today + Duration::days(14) {
            let working = !off.contains(&day.weekday()) && !(person.1 == "Kantor" && holidays.contains(&day));
            if working {
                sqlx::query("INSERT INTO shift_assignment (employee_id, date, shift_id) VALUES (?,?,?)")
                    .bind(id(i))
                    .bind(day)
                    .bind(shift.0)
                    .execute(&mut *tx)
                    .await?;
            }
            let n = day.num_days_from_ce() as i64;
            let past = day < today;
            let started = day == today && now.time() > shift.3 && !NOT_YET_TODAY.contains(&i);
            let rest_day = day.weekday() == Weekday::Sun || holidays.contains(&day);
            if working && (past || started) {
                let late = match (day == today, i == EKA) {
                    (true, _) => LATE_TODAY.contains(&i),
                    (_, true) => dice(i, n, 4) == 0,
                    _ => dice(i, n, 14) == 0,
                };
                let absent = past && !CORE.contains(&i) && dice(i, n + 7, 45) == 0;
                let in_last_week = (last_week.0..=last_week.1).contains(&day);
                let overtime = if rest_day || !past || absent {
                    0
                } else if i == EKA {
                    if in_last_week {
                        // Empat hari, 16 jam: mendekati batas 18 jam tanpa melewatinya.
                        long_days += 1;
                        if long_days <= 4 {
                            240
                        } else {
                            0
                        }
                    } else {
                        60 * (dice(i, n + 3, 4) == 0) as i64
                    }
                } else if i == HEAVY_OVERTIME {
                    if day.day() <= 12 {
                        180
                    } else {
                        0
                    }
                } else {
                    [0, 0, 0, 0, 0, 0, 0, 0, 60, 120][dice(i, n + 3, 10) as usize]
                };
                let orphan = i == OVERTIME_NO_ATTENDANCE && !skipped_attendance && !rest_day && day.day() >= 10 && past;
                if orphan {
                    skipped_attendance = true;
                }
                let minutes = if orphan { 120 } else { overtime };
                if minutes > 0 {
                    sqlx::query("INSERT INTO overtime (employee_id, date, minutes, reason) VALUES (?,?,?,?)")
                        .bind(id(i))
                        .bind(day)
                        .bind(minutes)
                        .bind("Permintaan atasan")
                        .execute(&mut *tx)
                        .await?;
                }
                if !absent && !orphan {
                    let shift_start = local(day, shift.3);
                    let mut clock_in = if late {
                        shift_start + Duration::minutes(14 + dice(i, n + 1, 25) as i64)
                    } else {
                        shift_start - Duration::minutes(1 + dice(i, n + 1, 15) as i64)
                    };
                    if day == today {
                        clock_in = clock_in.min(now);
                    }
                    let clock_out = past.then(|| local(day, shift.4) + Duration::minutes(minutes + dice(i, n + 2, 8) as i64));
                    let at = clock_in.fixed_offset();
                    sqlx::query("INSERT INTO attendance (employee_id, date, clock_in, clock_out, late, source) VALUES (?,?,?,?,?,'aplikasi')")
                        .bind(id(i))
                        .bind(day)
                        .bind(at)
                        .bind(clock_out.map(|t| t.fixed_offset()))
                        .bind(is_late(shift.3, day, at))
                        .execute(&mut *tx)
                        .await?;
                }
            }
            day += Duration::days(1);
        }
    }

    seed_tasks(&mut tx, now, open_month).await?;
    seed_payslips(&mut tx, open_month, now.to_utc()).await?;
    tx.commit().await?;
    settings::set(db, "demo", &true).await?;
    Ok(())
}

struct T<'a>(usize, &'a str, &'a str, f64, i64, Option<&'a str>, &'a [&'a str], i64, &'a str);

async fn seed_tasks(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, now: DateTime<Local>, open_month: NaiveDate) -> Result<()> {
    let today = now.date_naive();
    let stock: &[&str] = &["gudang", "pelaporan"];
    #[rustfmt::skip]
    let core = [
        T(RANI, "Stok opname gudang B", "Hitung stok fisik rak 1 sampai 9 dan cocokkan dengan sistem.", 8.0, 3, Some("stok"), stock, 1,
          "Rak 1 sampai 4 sudah dihitung dan cocok. Rak 5 sampai 9 belum dihitung."),
        T(RANI, "Laporan barang rusak bulanan", "Kumpulkan foto dan jumlah barang rusak.", 3.0, 2, Some("stok"), stock, 6, ""),
        T(BIMA, "Label ulang rak A", "", 3.0, 2, Some("stok"), stock, 3, ""),
        T(BIMA, "Cek suhu ruang dingin", "", 3.0, 2, None, &[], 2, ""),
        T(BIMA, "Terima kiriman pemasok", "", 3.0, 2, Some("stok"), stock, 4, ""),
        T(BIMA, "Perbarui kartu stok", "", 3.0, 2, Some("stok"), stock, 5, ""),
        T(BIMA, "Rapikan area bongkar muat", "", 2.0, 1, None, &[], 5, ""),
        T(7, "Kemas pesanan grosir", "", 5.0, 1, None, &[], 2, ""),
        T(7, "Periksa tanggal kedaluwarsa", "", 5.0, 2, Some("stok"), stock, 4, ""),
        T(8, "Rekap retur pemasok", "", 4.0, 2, Some("stok"), stock, 3, ""),
        T(8, "Susun jadwal kirim cabang", "", 4.0, 2, None, &[], 4, ""),
        T(8, "Hitung kebutuhan palet", "", 5.0, 3, None, &[], 5, ""),
        T(8, "Audit rak C", "", 5.0, 3, Some("stok"), stock, 6, ""),
        T(8, "Dokumentasi barang masuk", "", 4.0, 2, Some("stok"), stock, 7, ""),
        T(EKA, "Migrasi kode barang", "", 7.0, 4, Some("stok"), stock, 3, ""),
        T(EKA, "Investigasi selisih stok", "", 7.0, 4, Some("stok"), stock, 2, ""),
        T(EKA, "Latih staf baru", "", 7.0, 3, None, &[], 6, ""),
        T(EKA, "Negosiasi jadwal bongkar", "", 7.0, 4, None, &[], 4, ""),
        T(EKA, "Laporan akhir pekan gudang", "", 6.0, 3, Some("stok"), stock, 5, ""),
    ];
    for t in core {
        add_task(tx, t.0, t.1, t.2, t.3, t.4, t.5, t.6, local(today + Duration::days(t.7), hm(16, 0)), None, t.8).await?;
    }
    let titles = |unit: &str| -> [&'static str; 4] {
        match unit {
            "Gudang" => ["Bongkar muat pagi", "Susun palet", "Cek ban forklift", "Kirim barang ke toko"],
            "Toko" => ["Isi ulang rak depan", "Ganti display promo", "Cek label harga", "Tangani keluhan pelanggan"],
            "Kasir" => ["Rekap kas harian", "Tukar uang kecil", "Cek mesin EDC", "Serahkan setoran"],
            _ => ["Arsip dokumen", "Susun laporan mingguan", "Periksa tagihan", "Jadwalkan rapat"],
        }
    };
    for (i, person) in PEOPLE.iter().enumerate() {
        let names = titles(person.1);
        if !CORE.contains(&i) {
            for k in 0..1 + dice(i, 1, 4) as i64 {
                let hours = 3.0 + dice(i, 10 + k, 5) as f64;
                let cx = 1 + dice(i, 20 + k, 4) as i64;
                let due = local(today + Duration::days(1 + k * 2), hm(16, 0));
                add_task(tx, i, names[k as usize % 4], "", hours, cx, None, &[], due, None, "").await?;
            }
        }
        // Riwayat tugas selesai: delapan pada bulan lalu, lalu satu setiap tiga hari pada bulan ini.
        let mut dues: Vec<NaiveDate> = (0..8).map(|k| open_month + Duration::days(2 + k * 3)).collect();
        let mut d = open_month + Months::new(1);
        while d < today {
            dues.push(d);
            d += Duration::days(3);
        }
        for (k, due) in dues.into_iter().enumerate() {
            let late = if i == EKA { k % 2 == 0 } else { (k + i) % 8 == 0 || (i % 5 == 0 && (k + i) % 8 == 3) };
            let due_at = local(due, hm(16, 0));
            let done = due_at + if late { Duration::hours(20) } else { -Duration::hours(3) };
            let done = done.min(now);
            add_task(tx, i, names[k % 4], "", 4.0, 2, None, &[], due_at, Some(done), "").await?;
        }
    }
    // Eka menerima tiga tugas alihan bulan lalu.
    for k in 0..3 {
        let at = local(open_month + Duration::days(5 + k * 6), hm(10, 0)).to_utc();
        let task_id: i64 =
            sqlx::query_scalar("SELECT id FROM task WHERE owner_id=? AND status='selesai' ORDER BY id LIMIT 1 OFFSET ?")
                .bind(id(EKA))
                .bind(k)
                .fetch_one(&mut **tx)
                .await?;
        sqlx::query(
            "INSERT INTO task_transfer (task_id, from_id, to_id, score, handover, status, created_at, expires_at, answered_at)
             VALUES (?,?,?,0.6,'','diterima',?,?,?)",
        )
        .bind(task_id)
        .bind(id(10))
        .bind(id(EKA))
        .bind(at)
        .bind(at + Duration::hours(8))
        .bind(at)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn add_task(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    owner: usize,
    title: &str,
    description: &str,
    hours: f64,
    complexity: i64,
    required: Option<&str>,
    support: &[&str],
    due: DateTime<Local>,
    done: Option<DateTime<Local>>,
    progress: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO task (title, description, owner_id, hours, complexity, required_skill, support_skills, due, status, completed_at, progress)
         VALUES (?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(title)
    .bind(description)
    .bind(id(owner))
    .bind(hours)
    .bind(complexity)
    .bind(required)
    .bind(serde_json::to_string(support)?)
    .bind(due.to_utc())
    .bind(if done.is_some() { "selesai" } else { "aktif" })
    .bind(done.map(|d| d.to_utc()))
    .bind(progress)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Slip gaji Januari sampai dua bulan lalu, sehingga bulan lalu siap diperiksa dan dikunci.
async fn seed_payslips(tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>, open_month: NaiveDate, now: DateTime<Utc>) -> Result<()> {
    let mut month = open_month.with_month(1).unwrap_or(open_month);
    while month < open_month {
        let Some(rules) = Rules::for_month(month) else {
            month = month + Months::new(1);
            continue;
        };
        let mut slips: Vec<(String, Payslip)> = Vec::new();
        for (i, p) in PEOPLE.iter().enumerate() {
            let ptkp: Ptkp = p.3.parse().map_err(|e| crate::StoreError::Invalid(format!("{e}")))?;
            let overtime = [60 * dice(i, i64::from(month.month()), 3) as i64, 60];
            let input = Input {
                base_wage: p.4,
                fixed_allowance: p.5,
                ptkp,
                jkk: if p.1 == "Gudang" { 40 } else { 10 },
                overtime_minutes: &overtime,
                other_deductions: 0,
                year_to_date: None::<YearToDate>,
            };
            slips.push((id(i), compute(&input, &rules)));
        }
        let refs: Vec<_> = slips.iter().map(|(i, s)| (i.as_str(), s)).collect();
        payroll::save(tx, &month.format("%Y-%m").to_string(), "P-001", &refs, now).await?;
        month = month + Months::new(1);
    }
    Ok(())
}
