# Panduan kerja di repositori ini

Berlaku untuk anggota tim dan asisten AI.

## Aturan yang tidak boleh dilanggar

1. Aksi yang mengubah data berisiko atau keluar dari aplikasi harus menerima `gate::Approved<A>`.
2. Angka payroll, KPI, dan skor dihitung di `domain`, bukan oleh model AI.
3. Metode baru di `host` harus didaftarkan di `access.rs` dengan syarat hak aksesnya.
4. Metode staf mengambil pemilik data dari sesi, bukan dari parameter.
5. `connector` tidak boleh menulis ke basis data perusahaan.
6. Alasan izin, email, dan PTKP tidak boleh masuk ke hasil alat agen.
7. Tarif payroll baru harus punya tanggal berlaku, dasar hukum, dan contoh hitungan sebagai uji.

## Sebelum menggabungkan perubahan

- `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`
- `npm run build` di `apps/desktop`
- Perbarui `docs/STATUS.md` dan `docs/TRACEABILITY.md` bila kemampuan aplikasi berubah.
- Keputusan yang sulit dibatalkan dicatat sebagai ADR baru di `docs/adr/`.

`docs/PARAMS.md` dan `docs/AGENT_TOOLS.md` dibuat dari kode. Perbarui dengan `UPDATE_DOCS=1 cargo test -p domain -p agent`.
