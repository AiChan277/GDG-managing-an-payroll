# ADR-0006: Slip gaji dengan pdf-writer

- **Status:** diterima, 23 Desember 2026
- **Menggantikan:** pilihan Typst di rancangan arsitektur v0.1

## Keputusan

Slip gaji ditulis langsung dengan `pdf-writer` dan font bawaan PDF. Tata letaknya satu halaman tetap, sehingga mesin tata letak penuh tidak diperlukan.

## Akibat

- Dependensi dan waktu kompilasi jauh lebih kecil, dan hasilnya sama di semua sistem operasi.
- Huruf di luar Latin-1 pada nama pegawai menjadi tanda tanya. Bila dibutuhkan, tanamkan font sendiri.
