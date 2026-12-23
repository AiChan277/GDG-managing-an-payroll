# Laporan fase 1: versi 0.1.0

23 Desember 2026. Diuji di satu laptop: Windows 11, Rust 1.100.0, Tauri 2.13.1, WebView2 159.

## Yang dibuat

Delapan crate Rust, tiga jendela, sembilan halaman admin, satu dasbor staf dengan tiga domain, mode demo, pemasang Windows, dan CI untuk tiga sistem operasi. Rinciannya ada di [TRACEABILITY](../TRACEABILITY.md).

## Hasil uji

| Pemeriksaan | Hasil |
|---|---|
| `cargo test --workspace --exclude hris-desktop` | 90 lulus. Dua di antaranya, MySQL dan PostgreSQL, dilewati di sini dan berjalan di CI |
| `cargo clippy --workspace --all-targets -- -D warnings` | Bersih |
| Uji ujung ke ujung pada berkas rilis | 11 langkah lulus, tiga putaran berturut-turut |
| Contoh resmi PMK 168/2023 | 16 kasus bulanan dan 2 kasus Desember cocok sampai rupiah |
| Kontras warna | Semua teks paling sedikit 4,5 banding 1 |

## Hasil ukur

| Ukuran | Target spesifikasi | Hasil |
|---|---|---|
| Presensi staf muncul di ringkasan | 5 detik | kurang dari 0,1 detik |
| Usulan penerima setelah izin disetujui | 30 detik | kurang dari 0,3 detik, tanpa model AI |
| Pemasang Windows | tidak ditentukan | 7,2 MB |
| Program terpasang | tidak ditentukan | 30 MB |

Target 100 pegawai selama 12 bulan belum diukur. Data demo berisi 30 pegawai selama satu sampai dua bulan.

## Temuan saat pengujian

- Koreksi presensi memakai jam sistem, bukan jam Host. Diperbaiki.
- Hari libur keagamaan tidak bisa dimasukkan, sehingga lembur di hari itu akan dihitung dengan tarif biasa. Ditambahkan halaman hari libur dan ujinya.
- Urutan kunci `serde_json` berubah karena fitur dari pustaka lain. Sidik persetujuan sekarang mengurutkan kuncinya sendiri.
- Data demo membuat Rani tercatat hadir saat izin sakit, dan lembur Eka melewati batas. Diperbaiki.

Yang belum teruji dan belum dibuat ada di [STATUS](../STATUS.md).
