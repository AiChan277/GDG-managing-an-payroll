use crate::{Host, Result};
use std::path::PathBuf;
use store::attendance::Entry;

/// Sel yang diawali tanda rumus bisa dijalankan oleh Excel, jadi diberi kutip tunggal.
fn cell(s: &str) -> String {
    let safe = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_owned() };
    if safe.contains([',', '"', '\n']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

pub fn attendance_csv(host: &Host, entries: &[Entry], name: &str) -> Result<PathBuf> {
    let mut out = String::from("\u{feff}Tanggal,Kode,Nama,Unit,Shift,Status,Masuk,Pulang,Lembur (menit),Catatan\r\n");
    for e in entries {
        let time =
            |t: &Option<chrono::DateTime<chrono::FixedOffset>>| t.map(|t| t.format("%H:%M").to_string()).unwrap_or_default();
        let row = [
            e.date.to_string(),
            e.employee_id.clone(),
            e.name.clone(),
            e.unit.clone(),
            e.shift.clone().unwrap_or_default(),
            e.status.clone(),
            time(&e.clock_in),
            time(&e.clock_out),
            e.overtime_minutes.to_string(),
            e.note.clone().unwrap_or_default(),
        ];
        out.push_str(&row.iter().map(|c| cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    let dir = host.dir().join("ekspor");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, out)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn formulas_are_neutralised() {
        assert_eq!(super::cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(super::cell("Lupa, maaf"), "\"Lupa, maaf\"");
        assert_eq!(super::cell("biasa"), "biasa");
    }
}
