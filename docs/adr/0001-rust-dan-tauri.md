# ADR-0001: Rust dan Tauri 2

- **Status:** diterima, 23 Desember 2026
- **Menggantikan:** K-03 di spesifikasi v0.1 (Electron)

## Konteks

Aplikasi harus berjalan di Windows, Ubuntu, dan macOS. Usulan awalnya UI Rust, backend C++ untuk Windows, dan Python untuk Ollama.

## Keputusan

- Jendela dan inti memakai Tauri 2 dan Rust. Isi layar memakai React dan TypeScript.
- Tidak ada C++. Backend khusus Windows harus ditulis ulang untuk dua sistem lain.
- Tidak ada Python di aplikasi. Ollama dipanggil langsung lewat HTTP.

## Akibat

- Satu kode untuk tiga sistem operasi, tetapi tampilannya bergantung pada tiga mesin webview.
- Pintasan global dan jendela selalu di atas tidak bisa diandalkan di Wayland. Ikon baki dan `--float` menjadi jalan cadangan.
