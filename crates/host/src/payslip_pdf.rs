//! Slip gaji satu halaman A4. Memakai font bawaan PDF, jadi hasilnya sama di semua sistem operasi.

use domain::{payroll::Payslip, rules::rupiah};
use pdf_writer::{types::TextRenderingMode, Content, Finish, Name, Pdf, Rect, Ref, Str};

const LEFT: f32 = 56.0;
const RIGHT: f32 = 539.0;

/// Mengubah teks ke WinAnsi. Huruf di luar tabel diganti tanda tanya.
fn win_ansi(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c {
            ' '..='~' => c as u8,
            '\u{2013}' => 0x96,
            '\u{a0}'..='\u{ff}' => c as u32 as u8,
            _ => b'?',
        })
        .collect()
}

/// Lebar Helvetica untuk angka, titik, dan huruf yang dipakai di kolom nominal.
fn width(s: &str, size: f32) -> f32 {
    let units: u32 = s
        .chars()
        .map(|c| match c {
            '.' | ',' | ' ' => 278,
            '-' => 333,
            'R' => 722,
            _ => 556,
        })
        .sum();
    units as f32 / 1000.0 * size
}

struct Sheet {
    content: Content,
    y: f32,
}

impl Sheet {
    fn text(&mut self, x: f32, size: f32, bold: bool, s: &str) {
        self.content.begin_text();
        self.content.set_text_rendering_mode(TextRenderingMode::Fill);
        self.content.set_font(Name(if bold { b"B" } else { b"R" }), size);
        self.content.set_text_matrix([1.0, 0.0, 0.0, 1.0, x, self.y]);
        self.content.show(Str(&win_ansi(s)));
        self.content.end_text();
    }

    fn rule(&mut self) {
        self.content.set_line_width(0.6);
        self.content.move_to(LEFT, self.y);
        self.content.line_to(RIGHT, self.y);
        self.content.stroke();
    }

    fn row(&mut self, label: &str, amount: i64, bold: bool) {
        self.text(LEFT, 10.0, bold, label);
        let value = rupiah(amount);
        self.text(RIGHT - width(&value, 10.0), 10.0, bold, &value);
        self.y -= 17.0;
    }

    fn heading(&mut self, s: &str) {
        self.y -= 10.0;
        self.text(LEFT, 11.0, true, s);
        self.y -= 6.0;
        self.rule();
        self.y -= 15.0;
    }
}

pub struct Header<'a> {
    pub period: &'a str,
    pub id: &'a str,
    pub name: &'a str,
    pub unit: &'a str,
    pub position: &'a str,
    pub ptkp: &'a str,
    pub demo: bool,
}

pub fn render(h: &Header<'_>, s: &Payslip) -> Vec<u8> {
    let mut p = Sheet { content: Content::new(), y: 780.0 };
    p.text(LEFT, 18.0, true, "Slip gaji");
    p.y -= 20.0;
    p.text(LEFT, 11.0, false, &format!("Periode {}", h.period));
    if h.demo {
        p.text(400.0, 9.0, false, "Contoh dari mode demo");
    }
    p.y -= 28.0;
    for (label, value) in
        [("Nama", h.name), ("Kode pegawai", h.id), ("Unit", h.unit), ("Jabatan", h.position), ("Status PTKP", h.ptkp)]
    {
        p.text(LEFT, 10.0, false, label);
        p.text(170.0, 10.0, false, value);
        p.y -= 16.0;
    }
    p.heading("Pendapatan");
    p.row("Upah pokok", s.base_wage, false);
    p.row("Tunjangan tetap", s.fixed_allowance, false);
    let (hours, minutes) = (s.overtime_minutes / 60, s.overtime_minutes % 60);
    p.row(&format!("Upah lembur ({hours} jam {minutes} menit)"), s.overtime_pay, false);
    p.row("Jumlah pendapatan", s.gross_pay, true);
    p.heading("Potongan");
    p.row("Jaminan Hari Tua", s.jht, false);
    p.row("Jaminan Pensiun", s.jp, false);
    p.row("BPJS Kesehatan", s.health, false);
    let tax = if s.tax_final_period { "PPh 21 (hitung ulang setahun)" } else { "PPh 21" };
    p.row(tax, s.tax, false);
    if s.other_deductions != 0 {
        p.row("Potongan lain", s.other_deductions, false);
    }
    p.row("Jumlah potongan", s.total_deductions, true);
    p.y -= 6.0;
    p.rule();
    p.y -= 20.0;
    p.row("Gaji diterima", s.net_pay, true);
    p.heading("Dibayar perusahaan, tidak mengurangi gaji");
    p.row("Kecelakaan Kerja dan Kehilangan Pekerjaan", s.employer_jkk_jkp, false);
    p.row("Jaminan Kematian", s.employer_jkm, false);
    p.row("BPJS Kesehatan", s.employer_health, false);
    p.row("Jaminan Hari Tua", s.employer_jht, false);
    p.row("Jaminan Pensiun", s.employer_jp, false);
    if s.tax < 0 {
        p.y -= 8.0;
        p.text(LEFT, 9.0, false, "Pajak negatif berarti kelebihan potong yang dikembalikan kepada pegawai.");
    }

    let (catalog, pages, page, regular, bold, content) =
        (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5), Ref::new(6));
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(pages);
    pdf.pages(pages).kids([page]).count(1);
    let mut one = pdf.page(page);
    one.media_box(Rect::new(0.0, 0.0, 595.0, 842.0)).parent(pages).contents(content);
    one.resources().fonts().pair(Name(b"R"), regular).pair(Name(b"B"), bold);
    one.finish();
    for (id, font) in [(regular, &b"Helvetica"[..]), (bold, &b"Helvetica-Bold"[..])] {
        pdf.type1_font(id).base_font(Name(font)).encoding_predefined(Name(b"WinAnsiEncoding"));
    }
    pdf.stream(content, &p.content.finish());
    pdf.finish()
}
