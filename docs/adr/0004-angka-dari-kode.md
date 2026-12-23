# ADR-0004: Semua angka berasal dari kode

- **Status:** diterima, 23 Desember 2026

## Keputusan

- Payroll, KPI, dan skor penerima tugas dihitung di crate `domain`. Model AI hanya menjelaskan.
- Agen tidak menulis SQL. Alat `query_metric` menerima nama metrik dari daftar tetap.
- Angka di jawaban model dicocokkan dengan hasil alat. Yang tidak ditemukan ditandai di layar.
- Kasus payroll yang belum didukung menolak penguncian, bukan menebak.

## Akibat

- Pertanyaan di luar daftar metrik tidak bisa dijawab.
- Alur izin dan beberapa pertanyaan tetap berjalan tanpa model AI.
