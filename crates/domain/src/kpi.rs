//! KPI pegawai: 30% kehadiran, 20% ketepatan waktu, 50% tugas selesai tepat waktu.

use serde::{Deserialize, Serialize};

pub const MIN_WORKDAYS: i64 = 10;
pub const MIN_TASKS: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KpiWeights {
    pub attendance: f64,
    pub punctuality: f64,
    pub tasks: f64,
}

impl Default for KpiWeights {
    fn default() -> Self {
        Self { attendance: 0.30, punctuality: 0.20, tasks: 0.50 }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    /// Hari terjadwal, tidak termasuk cuti dan izin yang disetujui.
    pub scheduled_days: i64,
    pub present_days: i64,
    pub on_time_days: i64,
    pub tasks_due: i64,
    pub tasks_on_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Kpi {
    pub attendance: f64,
    pub punctuality: f64,
    pub tasks: f64,
    /// Nilai 0 sampai 100.
    pub score: f64,
}

fn ratio(part: i64, whole: i64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

/// `None` bila datanya terlalu sedikit untuk dinilai dengan adil.
pub fn compute(c: Counts, w: KpiWeights) -> Option<Kpi> {
    if c.scheduled_days < MIN_WORKDAYS || c.tasks_due < MIN_TASKS {
        return None;
    }
    let attendance = ratio(c.present_days, c.scheduled_days);
    let punctuality = ratio(c.on_time_days, c.present_days);
    let tasks = ratio(c.tasks_on_time, c.tasks_due);
    let score = 100.0 * (w.attendance * attendance + w.punctuality * punctuality + w.tasks * tasks);
    Some(Kpi { attendance, punctuality, tasks, score })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_score() {
        let c = Counts { scheduled_days: 20, present_days: 18, on_time_days: 9, tasks_due: 10, tasks_on_time: 5 };
        let k = compute(c, KpiWeights::default()).unwrap();
        assert!((k.score - 62.0).abs() < 1e-9); // 27 + 10 + 25
    }

    #[test]
    fn too_little_data_is_not_ranked() {
        let enough = Counts { scheduled_days: 10, present_days: 10, on_time_days: 10, tasks_due: 5, tasks_on_time: 5 };
        assert_eq!(compute(enough, KpiWeights::default()).unwrap().score, 100.0);
        assert!(compute(Counts { scheduled_days: 9, ..enough }, KpiWeights::default()).is_none());
        assert!(compute(Counts { tasks_due: 4, ..enough }, KpiWeights::default()).is_none());
    }
}
