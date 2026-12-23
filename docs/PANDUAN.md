# Panduan singkat

## Mencoba mode demo

1. Buka aplikasi, pilih **Buka mode demo**, lalu **Masuk sebagai admin**.
2. Di Ringkasan, tekan **Simulasikan izin mendadak**. Di halaman Persetujuan terlihat tugas dan shift yang terganggu.
3. Tekan **Setujui izin**. Agen memberi skor kandidat dan mengusulkan Bima. Buka **Bandingkan kandidat** untuk melihat alasannya.
4. Tekan **Setujui**, lalu di Ringkasan tekan **Buka jendela Bima** dan terima tugasnya.
5. Kembali ke Persetujuan. Periksa isi email, lalu setujui. Di mode demo email hanya disimpan sebagai berkas.
6. Buka **Log agen** untuk melihat semua langkahnya.

Kata sandi semua akun demo `demo1234`. PIN admin `246810`.

## Bertanya ke agen

Tekan `Ctrl+Shift+Spasi` dari aplikasi mana pun, atau pilih **Tanya agen** di ikon baki. Tanpa model AI, agen menjawab pertanyaan tentang KPI, presensi, beban kerja, lembur, dan payroll.

Di Ubuntu dengan Wayland pintasan itu bisa tidak berfungsi. Buat pintasan sendiri di Pengaturan yang menjalankan `hris-desktop --float`, dan pilih **Always on Top** dari menu jendelanya.

## Mengunci payroll

1. Buka **Cek payroll**. Perbaiki semua yang bertanda **Harus diperbaiki**.
2. Tekan **Kunci dan terbitkan slip**, lalu masukkan PIN.
3. Slip langsung muncul di halaman tiap pegawai. Setelah dikunci, angkanya tidak bisa diubah.

## Memakai model AI

- **Ollama:** jalankan `ollama pull qwen3:8b`, lalu di Pengaturan pilih Ollama, **Cari model terpasang**, simpan, dan **Uji model**.
- **Claude atau layanan lain:** tempelkan kunci API di Pengaturan. Kunci disimpan di penyimpanan rahasia sistem operasi.

## Memakai data perusahaan

1. Saat pertama dibuka, pilih **Buat akun admin**.
2. Di Pengaturan, isi alamat basis data. Pakai akun baca saja.
3. Periksa pemetaan kolom dan contoh datanya, setujui, lalu **Salin data sekarang**.
4. Di halaman Pegawai, lengkapi keterampilan dan status PTKP, lalu buat akun untuk tiap pegawai.
