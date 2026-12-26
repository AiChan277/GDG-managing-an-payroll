# Matriks keterlacakan

Mengikuti ISO/IEC/IEEE 29148. Nomor kebutuhan berasal dari spesifikasi v0.2. "E2E" adalah `apps/desktop/e2e/run.mjs`.

| Kebutuhan | Kode | Bukti uji | Status |
|---|---|---|---|
| R-01 Log presensi hari ini | `store::attendance`, `Summary.tsx` | `clocking_in_and_out`, E2E presensi 5 detik | Selesai |
| R-02 Performa per hari sampai kuartal | `store::metrics` | `comparison_ranges`, `summary_matches_the_metric_tool` | Selesai |
| R-03 Rekomendasi harian | `agent::recommend` | `recommendations_are_few_and_explained` | Selesai |
| R-04 Log presensi dan koreksi | `store::attendance`, `Attendance.tsx` | `staff_correction_waits_for_admin`, `formulas_are_neutralised` | Selesai |
| R-05 Cek payroll | `domain::checks`, `store::payroll` | `payroll_draft_has_fixable_problems` | Selesai |
| R-06 Slip gaji PDF | `host::payslip_pdf` | `payroll_from_draft_to_payslip` | Selesai |
| R-07 Shift dan penugasan | `store::schedule`, `host::lead`, `Schedule.tsx` | `shift_conflicts_need_confirmation`, `lead_unit_scoping_and_supervisor_approval_logs` | Selesai |
| R-08 Pusat persetujuan | `gate`, `host::lead`, `Approvals.tsx` | 11 uji `gate`, `lead_unit_scoping_and_supervisor_approval_logs` | Selesai |
| R-09 Log aktivitas agen | `store::runs`, `gate::audit` | `audit_chain_detects_edits_and_deletions`, E2E | Selesai |
| R-10 Pengalihan tugas | `agent::leave_flow` | UJ-01 sampai UJ-04 di `flows.rs` | Selesai |
| R-11 Email setelah disetujui | `store::outbox`, `host::mailer` | `full_leave_flow`, `changing_content_after_approval_is_refused` | Selesai, SMTP asli belum diuji |
| R-12 Jendela mengambang | `hris-desktop`, `Float.tsx` | E2E tanya agen | Windows selesai |
| R-13 Tanya data perusahaan | `agent::plan`, `agent::chat` | `lowest_kpi_without_model`, uji `chat_*` | Selesai, model asli belum diuji |
| R-14 Rencana bertahap dan tombol henti | `store::runs`, `Float.tsx` | `chat_stops_at_step_limit_and_when_cancelled` | Selesai |
| R-15 Gerbang persetujuan | `gate` | UJ-04, UJ-06, uji kompilasi E0451 | Selesai |
| R-16 Dasbor menurut domain | `host::access`, `Staff.tsx` | `every_method_enforces_its_role`, `lead_sees_the_team_without_wages` | Selesai |
| R-17 Terima atau tolak tugas | `store::tasks` | `two_declines_return_to_admin`, E2E | Selesai |
| R-18 Presensi, izin, koreksi staf | `host::staff` | `leave_rules`, `staff_correction_waits_for_admin` | Selesai |
| R-19 Hubungkan MySQL/MariaDB | `connector` | `mysql_server` di CI | Kode selesai, uji server menunggu CI |
| R-20 Pemetaan skema | `connector::suggest` | `company_database_is_mapped_and_copied` | Selesai dengan aturan, belum memakai model |
| R-21 PostgreSQL, CSV | `connector` | `postgres_server` di CI | PostgreSQL seperti R-19, impor CSV belum |
| R-22 Tiga sumber model | `provider` | 7 uji format | Ollama dan kunci sendiri. Model bawaan belum |
| R-23 Penyamaran data | `agent::mask` | `hides_and_restores_names`, `chat_pauses_for_approval_and_resumes` | Selesai |
| R-24 Klien di jaringan | | | Belum |
| R-25 Mode demo | `store::seed` | `demo.rs` pada 6 tanggal, E2E | Selesai |
| F-01 Dampak izin | `leave_flow::impact` | E2E | Selesai |
| F-02 Catatan serah terima | `leave_flow` | `leave_flow_until_email` | Selesai |
| F-03 Pemeriksaan pra-payroll | `domain::checks` | `overtime_rules` | Selesai |
| F-04 Peringatan beban | `agent::recommend` | `recommendations_are_few_and_explained` | Selesai untuk lembur |
| F-05 Penjelasan slip | `host::staff::explain` | `payroll_from_draft_to_payslip`, E2E | Selesai |
