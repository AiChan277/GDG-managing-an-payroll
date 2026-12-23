# Alat agen

Berkas ini dibuat dari `crates/agent/src/tools.rs`. Perbarui dengan `UPDATE_DOCS=1 cargo test -p agent`.

T0 membaca, T1 membuat draf, T2 mengubah data, T3 sulit dibatalkan. T2 dan T3 selalu menunggu persetujuan admin. Mengunci payroll dan menyimpan pemetaan skema juga lewat gerbang yang sama, tetapi hanya bisa dimulai admin.

| Alat | Tingkat | Kegunaan |
|---|---|---|
| `query_metric` | T0 | Menghitung satu metrik untuk perusahaan, tiap unit, atau tiap pegawai pada rentang tanggal. Hasil diurutkan dari nilai terkecil. kpi_score hanya bermakna per pegawai. |
| `get_attendance` | T0 | Daftar presensi pada satu tanggal, bisa disaring menurut status. |
| `get_schedule` | T0 | Jadwal shift satu unit pada rentang paling lama 14 hari. |
| `get_workload` | T0 | Jam tugas aktif, kapasitas mingguan, dan rata-rata kerumitan tiap pegawai. |
| `get_employee_factors` | T0 | Komponen KPI satu pegawai, perbandingan dengan rata-rata unitnya dan dengan periode sebelumnya, beserta lembur, tugas alihan, dan beban aktif. Pakai ini untuk mencari kemungkinan sebab. |
| `get_leave_impact` | T0 | Tugas dan shift yang terganggu oleh satu pengajuan izin. |
| `run_payroll_checks` | T0 | Kejanggalan pada draf payroll satu bulan. |
| `rank_candidates` | T1 | Mengurutkan pegawai yang bisa menerima satu tugas, termasuk alasan kandidat yang gugur. |
| `assign_task` | T2 | Mengusulkan pengalihan tugas. Perlu persetujuan admin, lalu persetujuan pegawai penerima. |
| `change_shift` | T2 | Mengusulkan perubahan jadwal satu pegawai pada satu hari. shift_id null berarti libur. |
| `correct_attendance` | T2 | Mengusulkan koreksi jam masuk dan pulang. Jangan menebak jam yang tidak diberikan pengguna. |
| `send_email` | T3 | Menyiapkan email ke pegawai. Admin memeriksa isinya sebelum terkirim. Tulis {nama_penerima} untuk nama penerima dan jangan menulis nominal gaji. |
