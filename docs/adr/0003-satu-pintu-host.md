# ADR-0003: Satu pintu untuk semua layar

- **Status:** diterima, 23 Desember 2026

## Keputusan

- Layar hanya bisa memanggil perintah Tauri `call` dengan nama metode dan parameter.
- Hak akses ada di satu tabel, `crates/host/src/access.rs`. Metode yang tidak terdaftar ditolak.
- Sesi terikat pada nama jendela di Rust. Webview tidak pernah memegang token.
- Metode staf mengambil pemilik data dari sesi, bukan dari parameter.

## Akibat

- Satu pengujian bisa memeriksa semua metode terhadap semua peran.
- Server untuk Klien di jaringan nanti cukup meneruskan panggilan yang sama.
- Tipe TypeScript di `src/api.ts` masih ditulis tangan dan harus dijaga tetap cocok.
