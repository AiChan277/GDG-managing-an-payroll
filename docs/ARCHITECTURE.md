# Arsitektur

Aplikasi adalah satu program. Rust memegang data dan keputusan, webview hanya menampilkan.

```
React (main, staff, float)
   │  perintah Tauri: call(metode, parameter)
   ▼
host ── tabel hak akses, sesi per jendela, antrean email, PDF, rahasia
   ├── agent ───── alur izin, tanya jawab, alat, penyamaran nama
   │     ├── provider ── Ollama, Claude, format OpenAI
   │     └── (T2, T3) ──► gate
   ├── gate ────── persetujuan, sidik argumen, log audit
   ├── store ───── SQLite. Perubahan berisiko meminta gate::Approved
   │     └── domain ── payroll, pajak, KPI, skor, jadwal
   └── connector ─ MySQL, PostgreSQL, SQLite, baca saja
```

## Tanggung jawab crate

| Crate | Isi | Tidak boleh |
|---|---|---|
| `domain` | Hitungan murni | Mengakses berkas, jaringan, atau basis data |
| `gate` | Persetujuan dan log audit | Mengetahui aturan bisnis |
| `store` | Skema dan kueri SQLite, data demo | Menjalankan aksi berisiko tanpa `Approved` |
| `provider` | Format pesan tiap penyedia model | Menjalankan alat |
| `connector` | Membaca basis data perusahaan | Menulis ke basis data itu |
| `agent` | Alur kerja dan alat | Melewati `gate` |
| `host` | Pintu masuk, hak akses, email, PDF | Mempercayai parameter sebagai identitas |
| `hris-desktop` | Jendela, pintasan, baki | Memuat aturan bisnis |

## Alur satu persetujuan

1. Alat T2 atau T3 memanggil `Gate::propose`. Argumen, sidik, bukti, dan versi data disimpan. Tidak ada yang dijalankan.
2. Admin menyetujui, mengubah, atau menolak lewat `approval.decide`.
3. `Gate::redeem` memeriksa ulang semuanya dan menukar persetujuan dengan `Approved<A>`, tepat satu kali.
4. `store` atau `outbox` menjalankan aksinya.
5. Proses agen dilanjutkan dengan hasilnya. Bila data sudah berubah, usulan dibatalkan dan dihitung ulang.

## Data

- Lokasi: folder data lokal aplikasi. `demo.db` dan `perusahaan.db` terpisah dan tidak pernah dicampur.
- Uang disimpan sebagai bilangan bulat rupiah. Waktu disimpan sebagai RFC 3339 dengan zona waktu.
- Kunci API dan kata sandi ada di Credential Manager, Keychain, atau Secret Service, bukan di SQLite.
- Basis data SQLite tidak dienkripsi. Siapa pun yang bisa membuka folder itu bisa membaca gaji, jadi komputer Host perlu enkripsi disk.

## Batas agen

12 langkah, 90 detik waktu kerja, dan 60.000 token per proses. Nilainya ada di `crates/agent/src/lib.rs`.

Keputusan beserta alasannya ada di [`adr/`](adr/). Yang belum selesai ada di [`STATUS.md`](STATUS.md).
