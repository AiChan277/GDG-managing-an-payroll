import { useMemo, useState } from "react";
import { call, openFile, useData, type Entry } from "../api";
import { fmtDay, fmtTime, label, place } from "../format";
import { Area, Button, Dialog, Field, Loading, Page, Select, Status, useAction } from "../ui";

export function Attendance({ today }: { today: string }) {
  const [from, setFrom] = useState(today);
  const [to, setTo] = useState(today);
  const [unit, setUnit] = useState("");
  const [status, setStatus] = useState("");
  const [fix, setFix] = useState<Entry>();
  const [extra, setExtra] = useState<Entry>();
  const { data, error } = useData<Entry[]>("attendance.log", { from, to });
  const { busy, run } = useAction();
  const units = useMemo(() => [...new Set((data ?? []).map((e) => e.unit))].sort(), [data]);
  const rows = (data ?? []).filter((e) => (!unit || e.unit === unit) && (!status || e.status === status));
  return (
    <Page
      title="Log presensi"
      tools={
        <Button disabled={busy} onClick={() => void run(() => openFile("attendance.export", { from, to }), (p) => `Tersimpan di ${p}`)}>
          Ekspor CSV
        </Button>
      }
    >
      <section className="card card-tight" aria-label="Saringan presensi">
        <div className="filter-grid">
          <Field label="Dari" type="date" value={from} max={to} onChange={(e) => e.target.value && setFrom(e.target.value)} />
          <Field label="Sampai" type="date" value={to} min={from} max={today} onChange={(e) => e.target.value && setTo(e.target.value)} />
          <Select label="Unit" value={unit} onChange={(e) => setUnit(e.target.value)}>
            <option value="">Semua unit</option>
            {units.map((u) => (
              <option key={u}>{u}</option>
            ))}
          </Select>
          <Select label="Status" value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">Semua status</option>
            {["hadir", "terlambat", "izin", "belum_hadir", "tidak_hadir"].map((s) => (
              <option key={s} value={s}>
                {label(s)}
              </option>
            ))}
          </Select>
        </div>
      </section>

      <section className="card" aria-labelledby="daftar-presensi">
        <div className="card-head">
          <div className="card-head-title">
            <h2 id="daftar-presensi">Daftar log presensi</h2>
          </div>
          {data && <small>Menampilkan {rows.length} catatan</small>}
        </div>
        {!data ? (
          <Loading error={error} />
        ) : rows.length === 0 ? (
          <p className="empty">Tidak ada presensi yang cocok dengan saringan ini.</p>
        ) : (
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>Tanggal</th>
                  <th>Pegawai</th>
                  <th>Unit dan shift</th>
                  <th>Status</th>
                  <th className="num">Masuk</th>
                  <th className="num">Pulang</th>
                  <th className="num">Lembur</th>
                  <th>Catatan</th>
                  <th>
                    <span className="hidden">Tindakan</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((e) => (
                  <tr key={e.employee_id + e.date}>
                    <td className="muted">{fmtDay(e.date)}</td>
                    <td>
                      <strong>{e.name}</strong>
                    </td>
                    <td className="muted">{place(e.unit, e.shift)}</td>
                    <td>
                      <Status value={e.status} />
                    </td>
                    <td className="num">{fmtTime(e.clock_in) || "-"}</td>
                    <td className="num">{fmtTime(e.clock_out) || "-"}</td>
                    <td className="num">{e.overtime_minutes > 0 ? `${e.overtime_minutes} mnt` : "-"}</td>
                    <td className="muted">{e.source === "koreksi" ? `Koreksi: ${e.note}` : e.note || "-"}</td>
                    <td>
                      <div className="actions" style={{ flexWrap: "nowrap" }}>
                        <Button kind="quiet" aria-label={`Koreksi presensi ${e.name} ${fmtDay(e.date)}`} onClick={() => setFix(e)}>
                          Koreksi
                        </Button>
                        <Button kind="quiet" aria-label={`Catat lembur ${e.name} ${fmtDay(e.date)}`} onClick={() => setExtra(e)}>
                          Lembur
                        </Button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
      {fix && <Fix entry={fix} onClose={() => setFix(undefined)} />}
      {extra && <Overtime entry={extra} onClose={() => setExtra(undefined)} />}
    </Page>
  );
}

const clock = (s: string | null) => fmtTime(s).replace(".", ":");

export function Fix({ entry, onClose }: { entry: Pick<Entry, "employee_id" | "name" | "date" | "clock_in" | "clock_out">; onClose: () => void }) {
  const { busy, run } = useAction();
  const [start, setStart] = useState(clock(entry.clock_in));
  const [end, setEnd] = useState(clock(entry.clock_out));
  const [note, setNote] = useState("");
  const save = async () => {
    const body = { employee_id: entry.employee_id, date: entry.date, clock_in: start || null, clock_out: end || null, note };
    if (await run(() => call("attendance.correct", body), "Presensi dikoreksi.")) onClose();
  };
  return (
    <Dialog title={`Koreksi presensi ${entry.name}, ${fmtDay(entry.date)}`} submit="Simpan koreksi" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <div className="fields">
        <Field label="Jam masuk" type="time" value={start} onChange={(e) => setStart(e.target.value)} required />
        <Field label="Jam pulang" type="time" value={end} onChange={(e) => setEnd(e.target.value)} />
      </div>
      <Area label="Alasan" hint="Tercatat di log audit." value={note} onChange={(e) => setNote(e.target.value)} required />
    </Dialog>
  );
}

function Overtime({ entry, onClose }: { entry: Entry; onClose: () => void }) {
  const { busy, run } = useAction();
  const [minutes, setMinutes] = useState(String(entry.overtime_minutes || 60));
  const [reason, setReason] = useState("");
  const save = async () => {
    const body = { employee_id: entry.employee_id, date: entry.date, minutes: Number(minutes), reason };
    if (await run(() => call("overtime.save", body), "Lembur dicatat.")) onClose();
  };
  return (
    <Dialog title={`Lembur ${entry.name}, ${fmtDay(entry.date)}`} submit="Simpan lembur" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <Field label="Lama lembur (menit)" type="number" min={0} max={600} step={15} value={minutes} onChange={(e) => setMinutes(e.target.value)} required hint="Lebih dari 240 menit akan diberi peringatan saat cek payroll." />
      <Area label="Alasan" value={reason} onChange={(e) => setReason(e.target.value)} required />
    </Dialog>
  );
}
