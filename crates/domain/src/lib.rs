//! Aturan bisnis murni: tidak ada akses berkas, jaringan, atau basis data.
//! Semua angka yang dilihat pengguna berasal dari crate ini, bukan dari model AI.

pub mod checks;
pub mod kpi;
pub mod payroll;
pub mod rules;
pub mod score;
pub mod shift;
pub mod tax;
pub mod text;
