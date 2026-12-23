//! Semua aksi yang butuh persetujuan. Menambah aksi berisiko berarti menambah tipe di sini.

use crate::{Action, Tier};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Menawarkan tugas ke pegawai lain. Tugas baru berpindah setelah pegawai itu menerima.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignTask {
    pub task_id: i64,
    pub from: String,
    pub to: String,
    pub score: Option<f64>,
    pub handover: String,
}
impl Action for AssignTask {
    const TOOL: &'static str = "assign_task";
    const TIER: Tier = Tier::T2;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeShift {
    pub employee_id: String,
    pub date: String,
    /// `None` berarti jadwal hari itu dikosongkan.
    pub shift_id: Option<i64>,
}
impl Action for ChangeShift {
    const TOOL: &'static str = "change_shift";
    const TIER: Tier = Tier::T2;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectAttendance {
    pub employee_id: String,
    pub date: String,
    pub clock_in: Option<String>,
    pub clock_out: Option<String>,
    pub note: String,
}
impl Action for CorrectAttendance {
    const TOOL: &'static str = "correct_attendance";
    const TIER: Tier = Tier::T2;
}

/// Pasangan kolom kita ke kolom di basis data perusahaan, per entitas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveSchemaMapping {
    pub table: String,
    pub entity: String,
    pub columns: BTreeMap<String, String>,
}
impl Action for SaveSchemaMapping {
    const TOOL: &'static str = "save_schema_mapping";
    const TIER: Tier = Tier::T2;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendEmail {
    pub to: Vec<String>,
    pub subject: String,
    pub body: String,
}
impl Action for SendEmail {
    const TOOL: &'static str = "send_email";
    const TIER: Tier = Tier::T3;
}

/// Mengunci periode sekaligus menerbitkan slip gaji.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockPayroll {
    pub period: String,
}
impl Action for LockPayroll {
    const TOOL: &'static str = "lock_payroll";
    const TIER: Tier = Tier::T3;
    const NEEDS_PIN: bool = true;
}
