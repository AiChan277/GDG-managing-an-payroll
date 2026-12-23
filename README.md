# HRIS Agen

Aplikasi desktop presensi dan payroll untuk usaha dengan pegawai shift. Di dalamnya ada agen AI yang mengurus akibat dari satu izin mendadak: mencari penerima tugas, menunggu persetujuan, lalu menyiapkan pemberitahuan. Setiap perubahan data dan email menunggu keputusan manusia.

Dibuat untuk Tech League GDGoC IPB, kategori Software Development. Nama produk masih sementara.

## Kemampuan

- **Pengalihan tugas.** Izin disetujui, agen memberi skor kandidat, admin memutuskan, pegawai penerima menerima atau menolak.
- **Persetujuan yang dijaga compiler.** Fungsi berisiko hanya menerima tipe yang dibuat setelah persetujuan sah.
- **Payroll Indonesia.** Lembur, BPJS, PPh 21 bulanan, dan hitung ulang Desember, diuji dengan contoh resmi PMK 168/2023.
- **Tanya agen dari mana saja** lewat jendela mengambang, `Ctrl+Shift+Spasi`.
- **Tanpa API.** Membaca MySQL, MariaDB, atau PostgreSQL yang sudah ada, baca saja.
- **Model AI bebas dipilih:** Ollama, Claude, layanan berformat OpenAI, atau tanpa model.

## Mencoba

Jalankan pemasang dari halaman rilis, pilih **Buka mode demo**, lalu ikuti [panduan singkat](docs/PANDUAN.md). Di Windows, pemasang tanpa sertifikat memunculkan peringatan SmartScreen. Pilih **More info**, lalu **Run anyway**.

## Membangun dari sumber

Butuh Rust 1.94.1 ke atas, Node.js 24, dan [prasyarat Tauri](https://v2.tauri.app/start/prerequisites/) untuk sistem operasimu.

```
cd apps/desktop
npm ci
npx tauri dev
```

Untuk membuat pemasang, jalankan `npx tauri build`. Hasilnya ada di `target/release/bundle`.

Folder `target` membutuhkan sekitar 6 GB. Bila drive C: sempit, arahkan `CARGO_HOME` dan `TEMP` ke drive lain.

## Pengujian

```
cargo test --workspace
cd apps/desktop
npx tauri build --debug --no-bundle
npm run e2e
```

Uji ujung ke ujung menjalankan aplikasi sungguhan dan saat ini hanya untuk Windows. Uji MySQL dan PostgreSQL berjalan bila `TEST_MYSQL` dan `TEST_POSTGRES` diisi, seperti di [CI](.github/workflows/ci.yml).

## Dokumen

| Dokumen | Isi |
|---|---|
| [STATUS](docs/STATUS.md) | Yang sudah jadi, yang belum, dan yang belum teruji |
| [ARCHITECTURE](docs/ARCHITECTURE.md) | Susunan crate, alur persetujuan, dan data |
| [ADR](docs/adr/) | Keputusan penting beserta alasannya |
| [PARAMS](docs/PARAMS.md) | Tarif payroll dan dasar hukumnya, dibuat dari kode |
| [AGENT_TOOLS](docs/AGENT_TOOLS.md) | Alat agen dan tingkat risikonya, dibuat dari kode |
| [TRACEABILITY](docs/TRACEABILITY.md) | Kebutuhan, kode, dan bukti uji |
| [PRIVACY](docs/PRIVACY.md) | Data yang diproses dan templat penilaian dampak |
| [UI_TOKENS](docs/UI_TOKENS.md) | Warna, huruf, dan jarak |
| [Laporan fase 1](docs/fase/fase-1-laporan.md), [rencana fase 2](docs/fase/fase-2-rencana.md) | Hasil ukur, temuan, dan langkah sampai pengumpulan |
| [AI_USAGE](AI_USAGE.md) | Deklarasi pemakaian AI |
| [AGENTS](AGENTS.md) | Aturan kerja di repositori |

## Lisensi

Belum ditentukan. Pilih lisensi sebelum repositori dibuka untuk umum.
