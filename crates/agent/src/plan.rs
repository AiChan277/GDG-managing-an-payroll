//! Jawaban tanpa model AI. Pertanyaan dicocokkan dengan beberapa rencana tetap yang memakai alat
//! yang sama dengan agen, sehingga angka dan jejaknya identik. Yang hilang hanya keluwesannya.

use crate::{mask::Masker, tools, tools::Outcome, Ctx, Result};
use chrono::{Datelike, Duration, Months, NaiveDate};
use serde_json::{json, Value};
use store::runs::{self, NewStep};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    Kpi { lowest: bool },
    Person,
    Late,
    Absent,
    Workload,
    Overtime,
    Payroll,
    Unknown,
}

fn intent(q: &str) -> Intent {
    let has = |words: &[&str]| words.iter().any(|w| q.contains(w));
    if has(&["kpi", "kinerja", "performa"]) {
        if q.contains("p-0") {
            return Intent::Person;
        }
        return Intent::Kpi { lowest: !has(&["tertinggi", "terbaik", "paling baik", "paling tinggi"]) };
    }
    if has(&["payroll", "gaji", "kejanggalan"]) {
        return Intent::Payroll;
    }
    if has(&["lembur"]) {
        return Intent::Overtime;
    }
    if has(&["terlambat", "telat"]) {
        return Intent::Late;
    }
    if has(&["belum hadir", "tidak hadir", "belum datang", "absen", "siapa yang izin"]) {
        return Intent::Absent;
    }
    if has(&["beban", "longgar", "sibuk", "kosong", "tugas"]) {
        return Intent::Workload;
    }
    Intent::Unknown
}

fn period(q: &str, today: NaiveDate) -> (NaiveDate, NaiveDate, &'static str) {
    let month = today.with_day(1).unwrap_or(today);
    let monday = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    if q.contains("hari ini") {
        (today, today, "hari ini")
    } else if q.contains("minggu lalu") {
        (monday - Duration::days(7), monday - Duration::days(1), "minggu lalu")
    } else if q.contains("minggu ini") {
        (monday, today, "minggu ini")
    } else if q.contains("bulan ini") {
        (month, today, "bulan ini")
    } else if q.contains("kuartal") {
        let start = month.with_month((month.month0() / 3) * 3 + 1).unwrap_or(month);
        (start, today, "kuartal ini")
    } else {
        (month - Months::new(1), month - Duration::days(1), "bulan lalu")
    }
}

/// Angka dengan koma desimal, tanpa nol yang tidak perlu.
pub(crate) fn num(v: &Value) -> String {
    v.as_f64().map_or("tidak ada data".into(), |n| {
        let n = (n * 10.0).round() / 10.0;
        n.to_string().replace('.', ",")
    })
}

struct Runner<'a> {
    ctx: &'a Ctx,
    run_id: i64,
    sources: Vec<i64>,
}

impl Runner<'_> {
    async fn call(&mut self, name: &str, args: Value) -> Result<Value> {
        let outcome = tools::run(self.ctx, self.run_id, name, &args).await?;
        let (value, status) = match outcome {
            Outcome::Done(v) => (v, "selesai"),
            Outcome::Refused(why) => (json!(why), "ditolak_sistem"),
            Outcome::Waiting { title, .. } => (json!(title), "menunggu_persetujuan"),
        };
        let tier = tools::tier(name).map(|t| format!("{t:?}"));
        let id = runs::step(
            &self.ctx.db,
            self.run_id,
            NewStep {
                label: tools::label(name),
                tool: Some(name),
                tier: tier.as_deref(),
                args: Some(&args),
                result: Some(&value),
                status,
                approval_id: None,
            },
            self.ctx.utc(),
        )
        .await?;
        if status == "selesai" {
            self.sources.push(id);
        }
        Ok(value)
    }
}

pub async fn answer(ctx: &Ctx, question: &str) -> Result<i64> {
    let run_id = runs::start(&ctx.db, "tanya", question, &ctx.user_id, "Rencana tetap", &json!({}), ctx.utc()).await?;
    let q = Masker::load(&ctx.db).await?.mask(question).to_lowercase();
    let mut r = Runner { ctx, run_id, sources: Vec::new() };
    let result = compose(&mut r, &q).await;
    let sources = r.sources;
    match result {
        Ok(text) => {
            runs::set_status(
                &ctx.db,
                run_id,
                "selesai",
                Some(&json!({"text": text, "sources": sources, "unverified": []})),
                ctx.utc(),
            )
            .await?;
        }
        Err(e) => {
            runs::set_status(&ctx.db, run_id, "gagal", Some(&json!({"text": e.to_string()})), ctx.utc()).await?;
        }
    }
    Ok(run_id)
}

fn keys(v: &Value, take: usize) -> Vec<String> {
    v["rows"].as_array().into_iter().flatten().take(take).filter_map(|r| r["employee_id"].as_str().map(str::to_owned)).collect()
}

async fn compose(r: &mut Runner<'_>, q: &str) -> Result<String> {
    let today = r.ctx.now.date_naive();
    let (from, to, when) = period(q, today);
    match intent(q) {
        Intent::Kpi { lowest } => {
            let m = r.call("query_metric", json!({"metric": "kpi_score", "group": "employee", "from": from, "to": to})).await?;
            let rows = m["rows"].as_array().cloned().unwrap_or_default();
            let pick = if lowest { rows.first() } else { rows.last() };
            let Some(id) = pick.and_then(|p| p["key"].as_str()) else {
                return Ok(format!("Data {when} belum cukup untuk menilai KPI. Setiap pegawai perlu paling sedikit 10 hari kerja dan 5 tugas."));
            };
            let f = r.call("get_employee_factors", json!({"employee_id": id, "from": from, "to": to})).await?;
            let word = if lowest { "terendah" } else { "tertinggi" };
            Ok(describe(&f, &format!("KPI {word} {when} adalah {id}, yaitu {}.", num(&f["current"]["kpi"])), lowest))
        }
        Intent::Person => {
            let at = q.find("p-0").unwrap_or(0);
            let id = q[at..].chars().take(5).collect::<String>().to_uppercase();
            let f = r.call("get_employee_factors", json!({"employee_id": id, "from": from, "to": to})).await?;
            if f.is_string() {
                return Ok("Pegawai itu tidak ditemukan.".into());
            }
            Ok(describe(&f, &format!("KPI {id} {when} adalah {}.", num(&f["current"]["kpi"])), true))
        }
        Intent::Late | Intent::Absent => {
            let late = intent(q) == Intent::Late;
            let (status, word) = if late { ("terlambat", "terlambat") } else { ("belum_hadir", "belum hadir") };
            let v = r.call("get_attendance", json!({"date": today, "status": status})).await?;
            let ids = keys(&v, 30);
            Ok(if ids.is_empty() { format!("Tidak ada pegawai yang {word} hari ini.") } else { format!("{} pegawai {word} hari ini: {}.", ids.len(), ids.join(", ")) })
        }
        Intent::Workload => {
            let v = r.call("get_workload", json!({})).await?;
            let rows = v["rows"].as_array().cloned().unwrap_or_default();
            let line = |x: &Value| format!("{} ({} dari {} jam)", x["employee_id"].as_str().unwrap_or_default(), num(&x["active_hours"]), num(&x["capacity_hours"]));
            let light: Vec<_> = rows.iter().take(3).map(line).collect();
            let heavy: Vec<_> = rows.iter().rev().take(3).map(line).collect();
            Ok(format!("**Paling longgar.** {}.\n\n**Paling padat.** {}.", light.join(", "), heavy.join(", ")))
        }
        Intent::Overtime => {
            let v = r.call("query_metric", json!({"metric": "overtime_hours", "group": "employee", "from": from, "to": to})).await?;
            let top: Vec<_> = v["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .filter(|x| x["value"].as_f64().unwrap_or(0.0) > 0.0)
                .take(5)
                .map(|x| format!("{} ({} jam)", x["key"].as_str().unwrap_or_default(), num(&x["value"])))
                .collect();
            Ok(if top.is_empty() { format!("Tidak ada lembur {when}.") } else { format!("Lembur terbanyak {when}: {}.", top.join(", ")) })
        }
        Intent::Payroll => {
            let month = today.with_day(1).unwrap_or(today) - Months::new(1);
            let v = r.call("run_payroll_checks", json!({"period": month.format("%Y-%m").to_string()})).await?;
            if let Some(why) = v["blocked"].as_str() {
                return Ok(why.to_owned());
            }
            let list: Vec<_> = v["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| format!("- {}: {}", f["employee_id"].as_str().unwrap_or_default(), f["text"].as_str().unwrap_or_default()))
                .collect();
            Ok(if list.is_empty() {
                format!("Payroll {} tidak memiliki kejanggalan.", domain::text::month(month))
            } else {
                format!("Payroll {} memiliki {} kejanggalan. {} di antaranya harus diperbaiki sebelum dikunci.\n\n{}", domain::text::month(month), list.len(), num(&v["blocking"]), list.join("\n"))
            })
        }
        Intent::Unknown => Ok("Model AI belum aktif, jadi agen hanya bisa menjawab beberapa jenis pertanyaan. Coba tanyakan:\n\n\
            - Siapa yang KPI-nya paling rendah bulan lalu, dan kenapa?\n- Siapa yang belum hadir hari ini?\n- Siapa yang paling longgar?\n\
            - Siapa yang lemburnya paling banyak minggu lalu?\n- Apa kejanggalan payroll bulan lalu?\n\nUntuk pertanyaan bebas, pilih model AI di Pengaturan."
            .into()),
    }
}

/// Tiga bagian tetap: data, kemungkinan sebab, dan yang tidak diketahui.
fn describe(f: &Value, opening: &str, explain: bool) -> String {
    let (me, unit, before) = (&f["current"], &f["unit_average"], &f["previous"]);
    let n = |v: &Value| v.as_f64();
    let mut data = format!("{opening} Rata-rata rekan seunitnya {}.", num(&unit["kpi"]));
    if n(&me["tasks_on_time_rate"]).is_some() {
        data.push_str(&format!(
            " Tugas selesai tepat waktu {}%, rekan seunit {}%.",
            num(&me["tasks_on_time_rate"]),
            num(&unit["tasks_on_time_rate"])
        ));
    }
    if n(&me["punctuality_rate"]).is_some() {
        data.push_str(&format!(
            " Datang tepat waktu {}%, rekan seunit {}%.",
            num(&me["punctuality_rate"]),
            num(&unit["punctuality_rate"])
        ));
    }
    if n(&before["kpi"]).is_some() {
        data.push_str(&format!(" Pada periode sebelumnya KPI-nya {}.", num(&before["kpi"])));
    }
    if !explain {
        return format!("**Yang ditunjukkan data.** {data}");
    }
    let mut why = Vec::new();
    let above = |key: &str| matches!((n(&me[key]), n(&unit[key])), (Some(a), Some(b)) if a > b + 0.9);
    if above("transfers_received") {
        why.push(format!("menerima {} tugas alihan, lebih banyak dari rekan seunitnya", num(&me["transfers_received"])));
    }
    if above("overtime_hours") {
        why.push(format!(
            "lembur {} jam, sedangkan rata-rata rekan seunitnya {} jam",
            num(&me["overtime_hours"]),
            num(&unit["overtime_hours"])
        ));
    }
    let (hours, cap) = (n(&f["active_now"]["hours"]).unwrap_or(0.0), n(&f["active_now"]["capacity_hours"]).unwrap_or(1.0));
    if hours / cap > 0.75 {
        why.push(format!(
            "beban aktif saat ini {} dari {} jam",
            num(&f["active_now"]["hours"]),
            num(&f["active_now"]["capacity_hours"])
        ));
    }
    if n(&f["active_now"]["avg_complexity"]).unwrap_or(0.0) >= 3.5 {
        why.push(format!("rata-rata kerumitan tugasnya {} dari 5", num(&f["active_now"]["avg_complexity"])));
    }
    let why = if why.is_empty() {
        "Tidak ada faktor yang menonjol di data presensi, lembur, dan tugas.".to_owned()
    } else {
        format!(
            "Pegawai ini {}. Hal itu kemungkinan ikut memengaruhi, tetapi data ini tidak membuktikan sebabnya.",
            why.join("; ")
        )
    };
    format!(
        "**Yang ditunjukkan data.** {data}\n\n**Kemungkinan sebab.** {why}\n\n**Yang tidak diketahui.** Kondisi pribadi, kendala alat kerja, dan kejelasan instruksi tidak tercatat di data. Ajak bicara pegawainya sebelum mengambil kesimpulan."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intents() {
        for (q, want) in [
            ("siapa yang kpi-nya paling rendah bulan lalu, dan kenapa?", Intent::Kpi { lowest: true }),
            ("siapa kpi tertinggi?", Intent::Kpi { lowest: false }),
            ("kenapa kinerja p-010 turun?", Intent::Person),
            ("siapa yang telat hari ini", Intent::Late),
            ("ada kejanggalan gaji?", Intent::Payroll),
            ("siapa paling longgar", Intent::Workload),
            ("cuaca besok", Intent::Unknown),
        ] {
            assert_eq!(intent(q), want, "{q}");
        }
    }

    #[test]
    fn periods() {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        let t = d(2027, 1, 6);
        assert_eq!(period("minggu lalu", t), (d(2026, 12, 28), d(2027, 1, 3), "minggu lalu"));
        assert_eq!(period("tanpa keterangan", t), (d(2026, 12, 1), d(2026, 12, 31), "bulan lalu"));
        assert_eq!(period("kuartal ini", d(2026, 12, 23)).0, d(2026, 10, 1));
    }
}
