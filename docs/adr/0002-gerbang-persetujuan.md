# ADR-0002: Persetujuan dijaga tipe dan basis data

- **Status:** diterima, 23 Desember 2026

## Konteks

Agen tidak boleh mengubah data atau mengirim email tanpa keputusan manusia. Pemeriksaan yang hanya ada di layar atau di perintah untuk model mudah terlewat.

## Keputusan

- Fungsi berisiko di `store` hanya menerima `gate::Approved<A>`. Isiannya privat, jadi hanya `Gate::redeem` yang bisa membuatnya.
- `redeem` memeriksa status, sidik SHA-256 argumen, masa berlaku, dan versi data. Statusnya diganti dengan `UPDATE ... WHERE status='disetujui'`, sehingga satu persetujuan hanya bisa dipakai sekali.
- Argumen yang diubah admin mendapat sidik baru.
- Keputusan yang diambil admin sendiri melewati gerbang yang sama, supaya jejaknya sama.
- Log audit berantai: setiap baris memuat sidik baris sebelumnya.

## Akibat

- Menambah aksi berisiko berarti menambah tipe di `gate::actions`. Lupa meminta persetujuan menjadi galat kompilasi.
- Rantai log tidak bisa mendeteksi orang yang menguasai komputer Host dan membuat ulang seluruh log.
