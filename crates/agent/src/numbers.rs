//! Mencocokkan angka di jawaban model dengan angka yang benar-benar dikembalikan alat.

use serde_json::Value;
use std::collections::BTreeSet;

/// Angka dalam teks berbahasa Indonesia: titik untuk ribuan, koma untuk desimal.
pub fn in_text(text: &str) -> Vec<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // P-014 dan A4 adalah kode. Rp6.190.751 tetap angka.
        let currency = i >= 2 && chars[i - 2] == 'R' && chars[i - 1] == 'p';
        let code = i > 0 && !currency && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '-');
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || (matches!(chars[i], '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit)))
        {
            i += 1;
        }
        // 2027-01-06 dan 08:12 adalah tanggal dan jam, bukan angka hasil hitungan.
        let joined = matches!(chars.get(i), Some('-' | ':')) && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if joined {
            while i < chars.len() && (chars[i].is_ascii_digit() || matches!(chars[i], '-' | ':')) {
                i += 1;
            }
            continue;
        }
        if code {
            continue;
        }
        let raw: String = chars[start..i].iter().collect();
        out.extend(parse(&raw));
    }
    out
}

fn parse(raw: &str) -> Option<f64> {
    let groups: Vec<&str> = raw.split('.').collect();
    let thousands = groups.len() > 1 && groups[1..].iter().all(|g| g.split(',').next().is_some_and(|d| d.len() == 3));
    let plain = if thousands || raw.contains(',') { raw.replace('.', "").replace(',', ".") } else { raw.to_owned() };
    plain.parse().ok()
}

fn collect(v: &Value, out: &mut Vec<f64>) {
    match v {
        Value::Number(n) => out.extend(n.as_f64()),
        Value::String(s) => out.extend(in_text(s)),
        Value::Array(a) => {
            out.push(a.len() as f64);
            a.iter().for_each(|x| collect(x, out));
        }
        Value::Object(o) => o.values().for_each(|x| collect(x, out)),
        _ => {}
    }
}

/// Angka di jawaban yang tidak ditemukan di hasil alat maupun pertanyaan.
/// Angka 0 sampai 3 diabaikan karena biasanya hanya hitungan dalam kalimat.
pub fn unverified<'a>(answer: &str, evidence: impl IntoIterator<Item = &'a Value>, question: &str) -> Vec<String> {
    let mut known = in_text(question);
    evidence.into_iter().for_each(|v| collect(v, &mut known));
    let close = |a: f64| known.iter().any(|k| (k - a).abs() < 0.051 || (k.round() - a).abs() < 1e-9);
    let odd: BTreeSet<String> =
        in_text(answer).into_iter().filter(|n| *n > 3.0 && !close(*n)).map(|n| n.to_string().replace('.', ",")).collect();
    odd.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_indonesian_numbers() {
        assert_eq!(in_text("Rp6.190.751 naik 12,5% dari 80, P-014 pada 2027-01-06 pukul 08:12."), [6_190_751.0, 12.5, 80.0]);
        assert_eq!(in_text("skor 0.78"), [0.78]);
    }

    #[test]
    fn invented_numbers_are_caught() {
        let e = [json!({"kpi": 62.4, "rows": [{"v": 79}]})];
        assert!(unverified("KPI 62,4 dan rata-rata 79.", &e, "").is_empty());
        assert!(unverified("KPI sekitar 62.", &e, "").is_empty());
        assert_eq!(unverified("KPI 55 dari 100.", &e, "skala 100"), ["55"]);
    }
}
