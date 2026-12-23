//! Pemeriksaan jadwal shift sebelum disimpan.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct Slot {
    pub date: NaiveDate,
    pub start: NaiveTime,
    /// Lebih kecil dari `start` berarti berakhir keesokan harinya.
    pub end: NaiveTime,
}

/// Istirahat yang tidak dihitung sebagai jam kerja untuk shift lebih dari 4 jam.
pub const BREAK_MIN: i64 = 60;

impl Slot {
    fn bounds(&self) -> (chrono::NaiveDateTime, chrono::NaiveDateTime) {
        let start = self.date.and_time(self.start);
        let end_date = if self.end <= self.start { self.date.succ_opt().unwrap_or(self.date) } else { self.date };
        (start, end_date.and_time(self.end))
    }

    pub fn work_minutes(&self) -> i64 {
        let (a, b) = self.bounds();
        let total = (b - a).num_minutes();
        if total > 4 * 60 {
            total - BREAK_MIN
        } else {
            total
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Conflict {
    Overlap { date: NaiveDate },
    OnLeave { date: NaiveDate },
    OverWeeklyHours { minutes: i64, limit: i64 },
}

/// `week` berisi jadwal satu pegawai dalam satu minggu, termasuk jadwal yang akan ditambahkan.
pub fn conflicts(week: &[Slot], leave_days: &[NaiveDate], weekly_hours: i64) -> Vec<Conflict> {
    let mut sorted: Vec<&Slot> = week.iter().collect();
    sorted.sort_by_key(|s| s.bounds().0);
    let mut out = Vec::new();
    for pair in sorted.windows(2) {
        if pair[1].bounds().0 < pair[0].bounds().1 {
            out.push(Conflict::Overlap { date: pair[1].date });
        }
    }
    for s in &sorted {
        if leave_days.contains(&s.date) {
            out.push(Conflict::OnLeave { date: s.date });
        }
    }
    let minutes: i64 = week.iter().map(Slot::work_minutes).sum();
    let limit = weekly_hours * 60;
    if minutes > limit {
        out.push(Conflict::OverWeeklyHours { minutes, limit });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(day: u32, from: u32, to: u32) -> Slot {
        Slot {
            date: NaiveDate::from_ymd_opt(2027, 1, day).unwrap(),
            start: NaiveTime::from_hms_opt(from, 0, 0).unwrap(),
            end: NaiveTime::from_hms_opt(to, 0, 0).unwrap(),
        }
    }

    #[test]
    fn normal_week_is_clean() {
        let week: Vec<_> = (4..9).map(|d| slot(d, 8, 17)).collect();
        assert!(conflicts(&week, &[], 40).is_empty());
    }

    #[test]
    fn sixth_day_exceeds_forty_hours() {
        let week: Vec<_> = (4..10).map(|d| slot(d, 8, 17)).collect();
        assert_eq!(conflicts(&week, &[], 40), [Conflict::OverWeeklyHours { minutes: 2880, limit: 2400 }]);
    }

    #[test]
    fn night_shift_overlaps_next_morning() {
        let c = conflicts(&[slot(4, 22, 6), slot(5, 5, 13)], &[], 40);
        assert_eq!(c, [Conflict::Overlap { date: NaiveDate::from_ymd_opt(2027, 1, 5).unwrap() }]);
    }

    #[test]
    fn leave_day_is_flagged() {
        let d = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        assert_eq!(conflicts(&[slot(4, 8, 17)], &[d], 40), [Conflict::OnLeave { date: d }]);
    }
}
