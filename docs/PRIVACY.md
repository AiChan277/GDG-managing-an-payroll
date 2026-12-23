# Privasi dan penilaian dampak

Dokumen ini membantu perusahaan pengguna memenuhi UU 27/2022. Bukan nasihat hukum.

## Data yang diproses

| Data | Tujuan | Yang bisa melihat | Dikirim ke model AI |
|---|---|---|---|
| Nama, unit, jabatan | Operasional | Semua pegawai | Diganti kode |
| Email | Pemberitahuan | Admin | Tidak |
| Upah, potongan, slip | Payroll | Admin dan pemiliknya | Hanya nominal dalam kejanggalan payroll, bila admin menanyakannya |
| Status PTKP | Pajak | Admin | Tidak |
| Presensi, lembur, tugas, KPI | Operasional | Admin, pemiliknya, sebagian untuk atasan | Ya, dengan kode |
| Alasan izin | Keputusan izin | Admin dan pemiliknya | Tidak |

Biometrik, NIK, NPWP, rekening, dan alamat tidak disimpan.

## Kewajiban dan penerapannya

- **Pasal 10, keputusan otomatis.** Agen hanya mengusulkan. Manusia yang memutuskan, dan pegawai bisa menolak tugas.
- **Pasal 34, penilaian dampak.** Isi tabel di bawah sebelum aplikasi dipakai dengan data asli.
- **Pasal 46, pemberitahuan kebocoran paling lambat 3 × 24 jam.** Log audit di halaman Log agen mencatat siapa melakukan apa.

## Templat penilaian dampak

| Pertanyaan | Jawaban perusahaan |
|---|---|
| Siapa penanggung jawab data? | |
| Sumber model AI yang dipilih dan lokasi pemrosesannya | |
| Siapa saja yang punya akses ke komputer Host? | |
| Apakah disk komputer Host dienkripsi? | |
| Berapa lama data pegawai yang keluar disimpan? | |
| Bagaimana pegawai diberi tahu tentang pemakaian agen dan KPI? | |
| Risiko yang tersisa dan tindakannya | |
