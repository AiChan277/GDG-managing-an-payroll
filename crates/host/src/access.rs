//! Satu-satunya tabel hak akses. Layar boleh menyembunyikan tombol, tetapi keputusannya ada di sini.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Bisa dipanggil sebelum masuk.
    Nobody,
    /// Semua yang sudah masuk, dan hanya untuk datanya sendiri.
    SignedIn,
    /// Pegawai yang punya bawahan, hanya untuk unitnya, tanpa data gaji.
    Lead,
    Admin,
}

use Need::*;

/// Nama metode, syarat, dan apakah metode mengubah data.
pub const TABLE: &[(&str, Need, bool)] = &[
    ("app.state", Nobody, false),
    ("setup.demo", Nobody, false),
    ("setup.company", Nobody, false),
    ("auth.login", Nobody, false),
    ("auth.logout", SignedIn, false),
    ("directory", SignedIn, false),
    ("me.home", SignedIn, false),
    ("me.clock", SignedIn, true),
    ("me.request_leave", SignedIn, true),
    ("me.request_correction", SignedIn, true),
    ("me.answer_offer", SignedIn, true),
    ("me.task_progress", SignedIn, true),
    ("me.task_complete", SignedIn, true),
    ("me.payslips", SignedIn, false),
    ("me.payslip_explain", SignedIn, false),
    ("me.payslip_pdf", SignedIn, false),
    ("team.overview", Lead, false),
    ("summary", Admin, false),
    ("attendance.log", Admin, false),
    ("attendance.correct", Admin, true),
    ("attendance.export", Admin, false),
    ("leave.list", Admin, false),
    ("leave.impact", Admin, false),
    ("leave.decide", Admin, true),
    ("approval.list", Admin, false),
    ("approval.decide", Admin, true),
    ("agent.ask", Admin, true),
    ("agent.runs", Admin, false),
    ("agent.run", Admin, false),
    ("agent.stop", Admin, true),
    ("audit.list", Admin, false),
    ("payroll.draft", Admin, false),
    ("payroll.set_ptkp", Admin, true),
    ("payroll.lock", Admin, true),
    ("schedule.week", Admin, false),
    ("schedule.check", Admin, false),
    ("schedule.change", Admin, true),
    ("task.list", Admin, false),
    ("task.create", Admin, true),
    ("task.candidates", Admin, false),
    ("task.offer", Admin, true),
    ("mail.list", Admin, false),
    ("settings.get", Admin, false),
    ("settings.model", Admin, true),
    ("settings.model_test", Admin, false),
    ("settings.ollama_models", Admin, false),
    ("settings.smtp", Admin, true),
    ("settings.weights", Admin, true),
    ("company_db.connect", Admin, true),
    ("company_db.sample", Admin, false),
    ("company_db.save_mapping", Admin, true),
    ("company_db.sync", Admin, true),
    ("employee.list", Admin, false),
    ("employee.save", Admin, true),
    ("account.create", Admin, true),
    ("shift.create", Admin, true),
    ("holiday.list", Admin, false),
    ("holiday.save", Admin, true),
    ("holiday.delete", Admin, true),
    ("overtime.save", Admin, true),
    ("demo.simulate_leave", Admin, true),
];

pub fn required(method: &str) -> Option<Need> {
    TABLE.iter().find(|(m, ..)| *m == method).map(|(_, n, _)| *n)
}

pub fn writes(method: &str) -> bool {
    TABLE.iter().any(|(m, _, w)| *m == method && *w)
}
