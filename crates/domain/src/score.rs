//! Pemilihan penerima tugas: saring dulu, baru beri skor (spesifikasi bagian 7.1).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Weights {
    pub slack: f64,
    pub simplicity: f64,
    pub fit: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self { slack: 0.45, simplicity: 0.30, fit: 0.25 }
    }
}

impl Weights {
    pub fn is_valid(&self) -> bool {
        let all = [self.slack, self.simplicity, self.fit];
        all.iter().all(|w| (0.0..=1.0).contains(w)) && (all.iter().sum::<f64>() - 1.0).abs() < 1e-6
    }
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub employee_id: String,
    pub busy_hours: f64,
    pub capacity_hours: f64,
    /// Rata-rata kerumitan tugas aktif, 1 sampai 5. Tanpa tugas dianggap 1.
    pub avg_complexity: f64,
    pub skills: Vec<String>,
    pub on_leave: bool,
    pub shift_matches: bool,
    pub declined_before: bool,
}

#[derive(Debug, Clone)]
pub struct Need {
    pub hours: f64,
    pub required_skill: Option<String>,
    pub support_skills: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    OnLeave,
    ShiftMismatch,
    MissingSkill,
    OverCapacity,
    DeclinedBefore,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ranked {
    pub employee_id: String,
    pub busy_hours: f64,
    pub capacity_hours: f64,
    pub avg_complexity: f64,
    pub fit: f64,
    pub score: Option<f64>,
    pub rejection: Option<Rejection>,
}

fn reject(c: &Candidate, need: &Need) -> Option<Rejection> {
    if c.on_leave {
        return Some(Rejection::OnLeave);
    }
    if c.declined_before {
        return Some(Rejection::DeclinedBefore);
    }
    if need.required_skill.as_ref().is_some_and(|s| !c.skills.contains(s)) {
        return Some(Rejection::MissingSkill);
    }
    if !c.shift_matches {
        return Some(Rejection::ShiftMismatch);
    }
    if c.busy_hours + need.hours > c.capacity_hours {
        return Some(Rejection::OverCapacity);
    }
    None
}

/// Kandidat terbaik lebih dulu, lalu yang gugur beserta alasannya.
pub fn rank(candidates: &[Candidate], need: &Need, w: Weights) -> Vec<Ranked> {
    let mut out: Vec<Ranked> = candidates
        .iter()
        .map(|c| {
            let owned = need.support_skills.iter().filter(|s| c.skills.contains(s)).count();
            let fit = if need.support_skills.is_empty() { 1.0 } else { owned as f64 / need.support_skills.len() as f64 };
            let rejection = reject(c, need);
            let score = rejection.is_none().then(|| {
                let slack = 1.0 - c.busy_hours / c.capacity_hours;
                let simplicity = 1.0 - (c.avg_complexity - 1.0) / 4.0;
                w.slack * slack + w.simplicity * simplicity + w.fit * fit
            });
            Ranked {
                employee_id: c.employee_id.clone(),
                busy_hours: c.busy_hours,
                capacity_hours: c.capacity_hours,
                avg_complexity: c.avg_complexity,
                fit,
                score,
                rejection,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        let key = |r: &Ranked| r.score.unwrap_or(-1.0);
        key(b).total_cmp(&key(a)).then_with(|| a.employee_id.cmp(&b.employee_id))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: &str, busy: f64, cap: f64, cx: f64, skills: &[&str]) -> Candidate {
        Candidate {
            employee_id: id.into(),
            busy_hours: busy,
            capacity_hours: cap,
            avg_complexity: cx,
            skills: skills.iter().map(|s| s.to_string()).collect(),
            on_leave: false,
            shift_matches: true,
            declined_before: false,
        }
    }

    fn need() -> Need {
        Need { hours: 8.0, required_skill: Some("stok".into()), support_skills: vec!["gudang".into(), "pelaporan".into()] }
    }

    /// Tabel 9 pada spesifikasi.
    #[test]
    fn example_from_spec() {
        let all = ["stok", "gudang", "pelaporan"];
        let list = [
            cand("citra", 22.0, 40.0, 2.4, &all),
            cand("eka", 34.0, 40.0, 3.6, &all),
            cand("dewi", 10.0, 32.0, 1.5, &["stok", "gudang"]),
            cand("bima", 14.0, 40.0, 1.8, &all),
        ];
        let r = rank(&list, &need(), Weights::default());
        let got: Vec<_> = r.iter().map(|x| (x.employee_id.as_str(), x.score.map(|s| (s * 100.0).round() as i64))).collect();
        assert_eq!(got, [("bima", Some(78)), ("dewi", Some(70)), ("citra", Some(65)), ("eka", None)]);
        assert_eq!(r[3].rejection, Some(Rejection::OverCapacity));
    }

    #[test]
    fn filters_explain_themselves() {
        let mut away = cand("a", 0.0, 40.0, 1.0, &["stok"]);
        away.on_leave = true;
        let mut said_no = cand("b", 0.0, 40.0, 1.0, &["stok"]);
        said_no.declined_before = true;
        let mut other_shift = cand("d", 0.0, 40.0, 1.0, &["stok"]);
        other_shift.shift_matches = false;
        let r = rank(&[away, said_no, cand("c", 0.0, 40.0, 1.0, &[]), other_shift], &need(), Weights::default());
        let why: Vec<_> = r.iter().map(|x| x.rejection.unwrap()).collect();
        assert_eq!(why, [Rejection::OnLeave, Rejection::DeclinedBefore, Rejection::MissingSkill, Rejection::ShiftMismatch]);
    }

    #[test]
    fn weights_must_sum_to_one() {
        assert!(Weights::default().is_valid());
        assert!(!Weights { slack: 0.5, simplicity: 0.5, fit: 0.5 }.is_valid());
        assert!(!Weights { slack: 1.5, simplicity: -0.5, fit: 0.0 }.is_valid());
    }
}
