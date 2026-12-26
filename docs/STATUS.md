# Status

Diperbarui 23 Desember 2026, versi 0.1.0. Perbarui berkas ini setiap kali kemampuan aplikasi berubah.

## Sudah berjalan

- Alur 1, pengalihan tugas saat izin, dari pengajuan sampai email. Diuji di aplikasi sungguhan.
- Alur 2, email dengan persetujuan. Di mode demo disimpan sebagai berkas.
- Alur 3, KPI terendah dan kemungkinan sebabnya, dari jendela mengambang.
- Alur 4, cek payroll sampai slip PDF, termasuk hitung ulang Desember.
- Alur 5, membaca basis data perusahaan. Teruji penuh dengan berkas SQLite.
- Halaman admin, staf, dan atasan (Persetujuan, Shift, dan Tugas kini di sisi atasan per unit). Mode demo dengan 30 pegawai rekaan.

## Belum teruji

| Hal | Kenapa | Cara membuktikan |
|---|---|---|
| Ubuntu dan macOS | Tidak ada perangkatnya | Jalankan CI, lalu coba pemasangnya secara manual |
| Model AI asli | Belum ada model Ollama atau kunci API. Format pesannya diuji dengan server tiruan | `ollama pull qwen3:8b`, lalu **Uji model** di Pengaturan |
| MySQL dan PostgreSQL asli | Tidak ada servernya di komputer pengembangan | CI menyediakan keduanya |
| Pengiriman SMTP | Belum ada akun email | Isi SMTP di mode perusahaan |
| Pintasan `Ctrl+Shift+Spasi` dari aplikasi lain | Pendaftarannya berhasil, penekanannya belum diuji otomatis | Coba manual |
| Tabel TER lengkap | Dicocokkan dengan 16 contoh PMK 168/2023, bukan dengan lampiran PP 58/2023. Satu baris kategori C berbeda antarsumber | Cocokkan `docs/PARAMS.md` dengan lampiran resminya |

## Belum dibuat

| Kebutuhan | Keadaan sekarang |
|---|---|
| R-24 Klien di komputer lain | Staf memakai jendela kedua di komputer yang sama. Semua panggilan sudah lewat satu pintu, jadi tinggal ditambah server HTTPS |
| R-22 Model bawaan aplikasi | Butuh gerbang di server dan anggaran. Tanpa itu, juri memakai rencana tetap atau kunci sendiri |
| R-21 Impor CSV dan Excel | Belum ada |
| Pemetaan skema dengan model AI | Memakai aturan nama kolom |
| Ringkasan otomatis pukul 07.00 | Rekomendasi dihitung setiap halaman dibuka |
| 30 skenario evaluasi untuk model asli | Ada 12 uji alur dengan model tiruan |

## Batas payroll

Kasus berikut menolak penguncian, bukan ditebak: lembur di hari libur, status PTKP kosong, data gaji setahun yang bolong, bulan yang belum berakhir, dan bulan setelah Februari 2027 sampai batas upah JP yang baru dimasukkan.

Kasus berikut **belum dikenali** oleh aplikasi dan harus dihitung di luar: THR, pegawai yang berhenti di tengah tahun, pegawai asing yang baru menetap, dan potongan pinjaman. Hari libur bawaan mode demo hanya lima tanggal tetap, dan mode perusahaan mulai kosong. Masukkan semua libur resmi lewat **Cek payroll, Hari libur** sebelum mengunci payroll. Tanpa itu, lembur di hari libur dihitung dengan tarif biasa.

## Perbedaan dari spesifikasi v0.2

- Slip PDF memakai `pdf-writer`, bukan Typst. Lihat [ADR-0006](adr/0006-pdf-writer.md).
- Uji ujung ke ujung memakai Playwright lewat WebView2, bukan WebdriverIO, dan hanya berjalan di Windows.
- Komponen layar memakai elemen HTML bawaan, bukan Radix UI.
- PPh 21 masa terakhir sudah dihitung. Spesifikasi menundanya.
