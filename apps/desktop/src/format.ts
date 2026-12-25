const day = new Intl.DateTimeFormat("id-ID", { weekday: "short", day: "numeric", month: "short" });
const long = new Intl.DateTimeFormat("id-ID", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
const time = new Intl.DateTimeFormat("id-ID", { hour: "2-digit", minute: "2-digit" });
const month = new Intl.DateTimeFormat("id-ID", { month: "long", year: "numeric" });

/** Tanggal tanpa jam dibaca sebagai tanggal lokal, bukan UTC. */
export const parseDay = (s: string) => new Date(`${s.slice(0, 10)}T00:00:00`);
export const fmtDay = (s: string) => day.format(parseDay(s));
export const fmtLongDay = (s: string) => long.format(parseDay(s));
export const fmtMonth = (period: string) => month.format(parseDay(`${period}-01`));
export const fmtTime = (s: string | null) => (s ? time.format(new Date(s)) : "");
export const fmtMoment = (s: string) => `${day.format(new Date(s))}, ${time.format(new Date(s))}`;

export const isoDay = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
export const addDays = (s: string, n: number) => {
  const d = parseDay(s);
  d.setDate(d.getDate() + n);
  return isoDay(d);
};
export const addMonths = (period: string, n: number) => {
  const d = parseDay(`${period}-01`);
  d.setMonth(d.getMonth() + n);
  return isoDay(d).slice(0, 7);
};

export const num = (n: number, digits = 1) => n.toLocaleString("id-ID", { maximumFractionDigits: digits });
export const score = (n: number) => n.toLocaleString("id-ID", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
export const place = (unit: string, shift: string | null) => (shift && shift !== unit ? `${unit} ${shift.toLowerCase()}` : unit);
export const rupiah = (n: number) => `${n < 0 ? "-" : ""}Rp${Math.abs(Math.round(n)).toLocaleString("id-ID")}`;
export const shortRupiah = (n: number) => (n >= 1e6 ? `Rp${num(n / 1e6)} jt` : rupiah(n));

const LABELS: Record<string, string> = {
  hadir: "Hadir",
  terlambat: "Terlambat",
  izin: "Izin",
  belum_hadir: "Belum hadir",
  tidak_hadir: "Tidak hadir",
  libur: "Libur",
  menunggu: "Menunggu",
  menunggu_persetujuan: "Menunggu persetujuan",
  menunggu_staf: "Menunggu jawaban staf",
  disetujui: "Disetujui",
  ditolak: "Ditolak",
  dijalankan: "Dijalankan",
  kedaluwarsa: "Kedaluwarsa",
  usang: "Batal, data berubah",
  ditarik: "Ditarik",
  gagal: "Gagal",
  berjalan: "Berjalan",
  selesai: "Selesai",
  dihentikan: "Dihentikan",
  diterima: "Diterima",
  perlu_admin: "Perlu keputusan",
  ditolak_sistem: "Ditolak sistem",
  antre: "Antre",
  terkirim: "Terkirim",
  disimpan: "Disimpan sebagai berkas",
  draf: "Draf",
  terkunci: "Terkunci",
};
export const label = (s: string) => LABELS[s] ?? s;

const WAITING = new Set(["menunggu", "menunggu_persetujuan", "menunggu_staf", "perlu_admin", "belum_hadir", "draf"]);
const BAD = new Set(["gagal", "terlambat", "tidak_hadir", "ditolak", "kedaluwarsa", "usang"]);
export const tone = (s: string) => (WAITING.has(s) ? "wait" : BAD.has(s) ? "bad" : s === "berjalan" ? "agent" : "plain");

export const REJECTION: Record<string, string> = {
  on_leave: "Sedang izin",
  shift_mismatch: "Tidak bertugas sampai tenggat",
  missing_skill: "Keterampilan tidak cocok",
  over_capacity: "Jam kerja melewati kapasitas",
  declined_before: "Sudah menolak",
};
