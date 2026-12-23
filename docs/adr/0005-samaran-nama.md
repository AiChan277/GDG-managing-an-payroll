# ADR-0005: Model hanya melihat kode pegawai

- **Status:** diterima, 23 Desember 2026

## Konteks

UU 27/2022 memasukkan data keuangan pribadi sebagai data spesifik. Model bisa berada di luar perusahaan.

## Keputusan

- Nama di pertanyaan diganti kode seperti `P-014` sebelum dikirim. Hasil alat memakai kode sejak awal. Nama dipasang kembali di Host.
- NIK, NPWP, rekening, dan alamat tidak disimpan aplikasi, jadi tidak bisa terkirim.
- Alasan izin tidak pernah masuk ke alat agen karena bisa berisi data kesehatan.
- Aturan ini berlaku juga untuk model lokal.

## Akibat

- Nama depan yang dipakai dua orang tidak disamarkan otomatis, karena menebak bisa salah orang. Pengguna perlu menulis nama lengkap.
- Judul dan rincian tugas ditulis bebas oleh pengguna dan bisa memuat nama orang luar.
- Kode masih bisa dikaitkan kembali oleh perusahaan, jadi tetap diperlakukan sebagai data pribadi.
