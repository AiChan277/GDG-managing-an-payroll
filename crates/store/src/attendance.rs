use crate::{invalid, schedule, Db, Result, StoreError};
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveTime, TimeZone};
use gate::{actions::CorrectAttendance, Approved};
use serde::Serialize;
use sqlx::Row;

/// Toleransi sebelum dianggap terlambat.
pub const GRACE_MIN: i64 = 10;

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub employee_id: String,
    pub name: String,
    pub unit: String,
    pub date: NaiveDate,
    pub shift: Option<String>,
    pub shift_start: Option<NaiveTime>,
    pub clock_in: Option<DateTime<FixedOffset>>,
    pub clock_out: Option<DateTime<FixedOffset>>,
    /// hadir, terlambat, izin, belum_hadir, tidak_hadir, atau libur
    pub status: String,
    pub source: Option<String>,
    pub note: Option<String>,
    pub overtime_minutes: i64,
}

pub fn is_late(shift_start: NaiveTime, date: NaiveDate, clock_in: DateTime<FixedOffset>) -> bool {
    (clock_in.naive_local() - date.and_time(shift_start)).num_minutes() > GRACE_MIN
}

/// Presensi semua pegawai yang terjadwal atau tercatat hadir pada rentang tanggal.
pub async fn log(db: &Db, from: NaiveDate, to: NaiveDate, now: DateTime<Local>) -> Result<Vec<Entry>> {
    let rows = sqlx::query(
        "WITH days AS (
            SELECT employee_id, date FROM shift_assignment WHERE date BETWEEN ?1 AND ?2
            UNION SELECT employee_id, date FROM attendance WHERE date BETWEEN ?1 AND ?2)
         SELECT d.employee_id, d.date, e.name, e.unit, s.name AS shift, s.start AS shift_start,
                a.clock_in, a.clock_out, a.late, a.source, a.note, COALESCE(o.minutes, 0) AS overtime,
                EXISTS (SELECT 1 FROM leave_request l WHERE l.employee_id=d.employee_id AND l.status='disetujui'
                        AND d.date BETWEEN l.start AND l.end) AS on_leave
         FROM days d JOIN employee e ON e.id=d.employee_id
         LEFT JOIN shift_assignment sa ON sa.employee_id=d.employee_id AND sa.date=d.date
         LEFT JOIN shift s ON s.id=sa.shift_id
         LEFT JOIN attendance a ON a.employee_id=d.employee_id AND a.date=d.date
         LEFT JOIN overtime o ON o.employee_id=d.employee_id AND o.date=d.date
         WHERE e.active=1 ORDER BY d.date DESC, e.unit, e.name",
    )
    .bind(from)
    .bind(to)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let date: NaiveDate = r.get("date");
            let clock_in: Option<DateTime<FixedOffset>> = r.get("clock_in");
            let start: Option<NaiveTime> = r.get("shift_start");
            let status = if clock_in.is_some() {
                if r.get::<Option<bool>, _>("late").unwrap_or(false) {
                    "terlambat"
                } else {
                    "hadir"
                }
            } else if r.get::<bool, _>("on_leave") {
                "izin"
            } else if date >= now.date_naive() {
                "belum_hadir"
            } else {
                "tidak_hadir"
            };
            Entry {
                employee_id: r.get("employee_id"),
                name: r.get("name"),
                unit: r.get("unit"),
                date,
                shift: r.get("shift"),
                shift_start: start,
                clock_in,
                clock_out: r.get("clock_out"),
                status: status.into(),
                source: r.get("source"),
                note: r.get("note"),
                overtime_minutes: r.get("overtime"),
            }
        })
        .collect())
}

/// Presensi memakai jam komputer Host, bukan jam komputer staf.
pub async fn clock(db: &Db, employee_id: &str, now: DateTime<Local>) -> Result<&'static str> {
    let date = now.date_naive();
    let at = now.fixed_offset();
    let row = sqlx::query("SELECT clock_in, clock_out FROM attendance WHERE employee_id=? AND date=?")
        .bind(employee_id)
        .bind(date)
        .fetch_optional(db)
        .await?;
    let clocked_in = row.as_ref().and_then(|r| r.get::<Option<DateTime<FixedOffset>>, _>("clock_in"));
    let clocked_out = row.as_ref().and_then(|r| r.get::<Option<DateTime<FixedOffset>>, _>("clock_out"));
    if clocked_out.is_some() {
        return invalid("Presensi masuk dan pulang hari ini sudah tercatat.");
    }
    if let Some(start) = clocked_in {
        if (at - start).num_minutes() < 1 {
            return invalid("Presensi masuk baru saja tercatat. Tunggu satu menit untuk presensi pulang.");
        }
        sqlx::query("UPDATE attendance SET clock_out=? WHERE employee_id=? AND date=?")
            .bind(at)
            .bind(employee_id)
            .bind(date)
            .execute(db)
            .await?;
        return Ok("pulang");
    }
    let shift = schedule::shift_on(db, employee_id, date).await?;
    let late = shift.is_some_and(|s| is_late(s.start, date, at));
    sqlx::query("INSERT INTO attendance (employee_id, date, clock_in, late, source) VALUES (?,?,?,?,'aplikasi')")
        .bind(employee_id)
        .bind(date)
        .bind(at)
        .bind(late)
        .execute(db)
        .await?;
    Ok("masuk")
}

fn at_local(date: NaiveDate, hhmm: &str) -> Result<DateTime<FixedOffset>> {
    let time = NaiveTime::parse_from_str(hhmm, "%H:%M").map_err(|_| StoreError::Invalid("Jam harus berformat JJ:MM.".into()))?;
    Local
        .from_local_datetime(&date.and_time(time))
        .single()
        .map(|t| t.fixed_offset())
        .ok_or_else(|| StoreError::Invalid("Jam tidak valid.".into()))
}

/// Memeriksa isi koreksi sebelum diusulkan.
pub fn validate(c: &CorrectAttendance, today: NaiveDate) -> Result<()> {
    let date: NaiveDate = c.date.parse().map_err(|_| StoreError::Invalid("Tanggal tidak valid.".into()))?;
    if date > today {
        return invalid("Presensi hari yang akan datang tidak bisa dikoreksi.");
    }
    if c.note.trim().is_empty() {
        return invalid("Alasan koreksi wajib diisi.");
    }
    let start = c.clock_in.as_deref().map(|t| at_local(date, t)).transpose()?;
    let end = c.clock_out.as_deref().map(|t| at_local(date, t)).transpose()?;
    match (start, end) {
        (None, _) => invalid("Jam masuk wajib diisi."),
        (Some(a), Some(b)) if b <= a => invalid("Jam pulang harus setelah jam masuk."),
        _ => Ok(()),
    }
}

pub async fn version(db: &Db, c: &CorrectAttendance) -> Result<String> {
    let row = sqlx::query("SELECT clock_in, clock_out FROM attendance WHERE employee_id=? AND date=?")
        .bind(&c.employee_id)
        .bind(&c.date)
        .fetch_optional(db)
        .await?;
    let now = row.map(|r| (r.get::<Option<String>, _>(0), r.get::<Option<String>, _>(1)));
    Ok(format!("presensi:{}:{}:{now:?}", c.employee_id, c.date))
}

pub async fn correct(db: &Db, approved: Approved<CorrectAttendance>, today: NaiveDate) -> Result<()> {
    let c = approved.action();
    validate(c, today)?;
    let date: NaiveDate = c.date.parse().map_err(|_| StoreError::Invalid("Tanggal tidak valid.".into()))?;
    if crate::payroll::is_locked(db, &c.date[..7]).await? {
        return invalid("Periode payroll tanggal itu sudah dikunci.");
    }
    let start = c.clock_in.as_deref().map(|t| at_local(date, t)).transpose()?;
    let end = c.clock_out.as_deref().map(|t| at_local(date, t)).transpose()?;
    let shift = schedule::shift_on(db, &c.employee_id, date).await?;
    let late = matches!((&shift, start), (Some(s), Some(t)) if is_late(s.start, date, t));
    sqlx::query(
        "INSERT INTO attendance (employee_id, date, clock_in, clock_out, late, source, note) VALUES (?,?,?,?,?,'koreksi',?)
         ON CONFLICT (employee_id, date) DO UPDATE SET clock_in=excluded.clock_in, clock_out=excluded.clock_out,
         late=excluded.late, source='koreksi', note=excluded.note",
    )
    .bind(&c.employee_id)
    .bind(date)
    .bind(start)
    .bind(end)
    .bind(late)
    .bind(c.note.trim())
    .execute(db)
    .await?;
    Ok(())
}
