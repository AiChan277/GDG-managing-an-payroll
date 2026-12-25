import { useState } from "react";
import { call, useData, type Shift } from "../api";
import { addDays, fmtDay, num } from "../format";
import { Button, Dialog, Field, Loading, Page, Select, useAction, usePeople } from "../ui";

interface Week {
  from: string;
  to: string;
  shifts: Shift[];
  assignments: { employee_id: string; date: string; shift_id: number }[];
  leaves: { employee_id: string; date: string }[];
}
interface Conflict {
  kind: "overlap" | "on_leave" | "over_weekly_hours";
  date?: string;
  minutes?: number;
  limit?: number;
}
type Change = { employee_id: string; date: string; shift_id: number | null };

const explain = (c: Conflict) =>
  c.kind === "over_weekly_hours"
    ? `Jam kerja minggu ini menjadi ${num(c.minutes! / 60)} jam, melewati ${num(c.limit! / 60)} jam.`
    : c.kind === "on_leave"
      ? `Pegawai sedang izin pada ${fmtDay(c.date!)}.`
      : `Shift pada ${fmtDay(c.date!)} bertabrakan dengan shift sebelumnya.`;

export function Schedule({ today }: { today: string }) {
  const [date, setDate] = useState(today);
  const [unit, setUnit] = useState("Gudang");
  const [ask, setAsk] = useState<{ change: Change; conflicts: Conflict[] }>();
  const [adding, setAdding] = useState(false);
  const [holidays, setHolidays] = useState(false);
  const { data, error } = useData<Week>("schedule.week", { date });
  const people = [...usePeople().values()];
  const { busy, run } = useAction();
  const units = [...new Set(people.map((p) => p.unit))].sort();
  const current = units.includes(unit) ? unit : (units[0] ?? "");
  const staff = people.filter((p) => p.unit === current);
  const days = data ? Array.from({ length: 7 }, (_, i) => addDays(data.from, i)) : [];
  const shifts = data?.shifts.filter((s) => s.unit === current) ?? [];

  const save = async (change: Change, confirm = false) => {
    const r = await run(
      () => call<{ saved: boolean; conflicts: Conflict[] }>("schedule.change", { change, confirm }),
      (v) => (v.saved ? "Jadwal disimpan." : undefined),
    );
    if (r && !r.value.saved) setAsk({ change, conflicts: r.value.conflicts });
    else if (r) setAsk(undefined);
  };

  return (
    <Page
      title="Shift"
      tools={
        <>
          <Button onClick={() => setHolidays(true)}>Hari libur</Button>
          <Button kind="primary" onClick={() => setAdding(true)}>
            Tambah shift
          </Button>
        </>
      }
    >
      <section className="card card-tight" aria-label="Kontrol unit dan minggu">
        <div className="row">
          <div className="filters">
            <Select label="Unit" value={current} onChange={(e) => setUnit(e.target.value)}>
              {units.map((u) => (
                <option key={u}>{u}</option>
              ))}
            </Select>
            {data && (
              <small style={{ paddingBottom: 8 }}>
                {fmtDay(data.from)} sampai {fmtDay(data.to)}
              </small>
            )}
          </div>
          <div className="actions">
            <Button onClick={() => setDate(addDays(date, -7))}>Minggu sebelumnya</Button>
            <Button kind={date === today ? "primary" : "plain"} onClick={() => setDate(today)}>
              Minggu ini
            </Button>
            <Button onClick={() => setDate(addDays(date, 7))}>Minggu berikutnya</Button>
          </div>
        </div>
      </section>

      {!data ? (
        <div className="card">
          <Loading error={error} />
        </div>
      ) : shifts.length === 0 ? (
        <div className="card">
          <p className="empty">Unit ini belum punya shift. Tambahkan shift lebih dulu.</p>
        </div>
      ) : (
        <>
          <section className="card" aria-labelledby="jadwal-shift">
            <div className="card-head">
              <div className="card-head-title">
                <h2 id="jadwal-shift">Jadwal shift mingguan</h2>
                <small>
                  Unit {current} · {staff.length} pegawai
                </small>
              </div>
            </div>
            <div className="scroll">
              <table className="week">
                <thead>
                  <tr>
                    <th>Pegawai</th>
                    {days.map((d) => (
                      <th key={d} aria-current={d === today ? "date" : undefined}>
                        {fmtDay(d)}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {staff.map((p) => (
                    <tr key={p.id}>
                      <td>
                        <strong>{p.name}</strong>
                      </td>
                      {days.map((d) => {
                        const mine = data.assignments.find((a) => a.employee_id === p.id && a.date === d);
                        if (data.leaves.some((l) => l.employee_id === p.id && l.date === d))
                          return (
                            <td key={d}>
                              <span className="leave">Izin</span>
                            </td>
                          );
                        return (
                          <td key={d}>
                            <select
                              aria-label={`Shift ${p.name} ${fmtDay(d)}`}
                              className={mine ? "" : "off"}
                              disabled={busy}
                              value={mine?.shift_id ?? ""}
                              onChange={(e) => void save({ employee_id: p.id, date: d, shift_id: e.target.value ? Number(e.target.value) : null })}
                            >
                              <option value="">Libur</option>
                              {shifts.map((s) => (
                                <option key={s.id} value={s.id}>
                                  {s.name}
                                </option>
                              ))}
                            </select>
                          </td>
                        );
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>

          <section className="card" aria-labelledby="kecukupan-staf">
            <div className="card-head">
              <div className="card-head-title">
                <h2 id="kecukupan-staf">Kecukupan staf per shift</h2>
              </div>
            </div>
            {shifts.map((s) => (
              <div key={s.id} className="staffing-group">
                <small>
                  {s.name} {s.start.slice(0, 5)}–{s.end.slice(0, 5)}, minimal {s.min_staff} orang per hari
                </small>
                <div className="staffing-grid">
                  {days.map((d) => {
                    const away = new Set(data.leaves.filter((l) => l.date === d).map((l) => l.employee_id));
                    const n = data.assignments.filter((a) => a.date === d && a.shift_id === s.id && !away.has(a.employee_id)).length;
                    const short = n < s.min_staff;
                    return (
                      <div key={d} className={short ? "staffing-tile short" : "staffing-tile"}>
                        <small>{fmtDay(d)}</small>
                        <strong>
                          {n} orang{short && ", kurang"}
                        </strong>
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </section>
        </>
      )}
      {ask && (
        <Dialog title="Jadwal ini bermasalah" submit="Tetap simpan" decide busy={busy} onClose={() => setAsk(undefined)} onSubmit={() => void save(ask.change, true)}>
          <ul>
            {ask.conflicts.map((c, i) => (
              <li key={i}>{explain(c)}</li>
            ))}
          </ul>
        </Dialog>
      )}
      {holidays && <Holidays today={today} onClose={() => setHolidays(false)} />}
      {adding && <NewShift unit={current} onClose={() => setAdding(false)} />}
    </Page>
  );
}

function Holidays({ today, onClose }: { today: string; onClose: () => void }) {
  const { data, error } = useData<{ date: string; name: string }[]>("holiday.list");
  const { busy, run } = useAction();
  const [date, setDate] = useState(today);
  const [name, setName] = useState("");
  const save = async () => {
    if (await run(() => call("holiday.save", { date, name }), "Hari libur disimpan.")) setName("");
  };
  return (
    <Dialog title="Hari libur" submit="Tambah hari libur" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <p>Masukkan semua libur resmi dan cuti bersama. Lembur di hari libur punya tarif berbeda dan akan menahan penguncian payroll.</p>
      {!data ? (
        <Loading error={error} />
      ) : (
        <ul className="list">
          {data.map((h) => (
            <li key={h.date}>
              <div className="row">
                <span>
                  {fmtDay(h.date)} {h.date.slice(0, 4)}, {h.name}
                </span>
                <Button kind="quiet" disabled={busy} aria-label={`Hapus ${h.name} ${h.date}`} onClick={() => void run(() => call("holiday.delete", { date: h.date }), "Hari libur dihapus.")}>
                  Hapus
                </Button>
              </div>
            </li>
          ))}
        </ul>
      )}
      <div className="fields">
        <Field label="Tanggal" type="date" value={date} onChange={(e) => setDate(e.target.value)} required />
        <Field label="Nama hari libur" value={name} onChange={(e) => setName(e.target.value)} required />
      </div>
    </Dialog>
  );
}

function NewShift({ unit, onClose }: { unit: string; onClose: () => void }) {
  const { busy, run } = useAction();
  const [f, setF] = useState({ name: "", unit, start: "08:00", end: "17:00", min_staff: "2" });
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const save = async () => {
    const body = { ...f, start: `${f.start}:00`, end: `${f.end}:00`, min_staff: Number(f.min_staff) };
    if (await run(() => call("shift.create", body), "Shift ditambahkan.")) onClose();
  };
  return (
    <Dialog title="Tambah shift" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <div className="fields">
        <Field label="Nama shift" value={f.name} onChange={set("name")} required />
        <Field label="Unit" value={f.unit} onChange={set("unit")} required />
        <Field label="Mulai" type="time" value={f.start} onChange={set("start")} required />
        <Field label="Selesai" type="time" value={f.end} onChange={set("end")} required />
        <Field label="Minimal orang" type="number" min={0} value={f.min_staff} onChange={set("min_staff")} required />
      </div>
    </Dialog>
  );
}
