import { useState } from "react";
import { call, openFile, useData, type AppState, type Entry, type Leave, type Payslip, type Session, type Shift, type Task, type Transfer } from "./api";
import { addDays, fmtDay, fmtLongDay, fmtMoment, fmtMonth, fmtTime, label, num, rupiah } from "./format";
import { SlipTable } from "./pages/Payroll";
import { Area, Button, Dialog, Field, Loading, Select, Status, useAction, useName } from "./ui";

interface Home {
  session: Session;
  today: string;
  attendance: Entry | null;
  shift: Shift | null;
  week: { date: string; shift: Shift }[];
  tasks: Task[];
  done: Task[];
  offers: { offer: Transfer; task: Task }[];
  leaves: Leave[];
  leave_left: number;
  kpi: { attendance: number; punctuality: number; tasks: number; score: number } | null;
}
const DOMAIN = { atasan: "Atasan unit", kantor: "Kantor", operasional: "Operasional" };

export function Staff({ state, onLeave, embedded = false }: { state: AppState; onLeave: () => void; embedded?: boolean }) {
  const { data, error } = useData<Home>("me.home");
  const { busy, run } = useAction();
  const [form, setForm] = useState<"leave" | "correction">();
  if (!data)
    return embedded ? (
      <main>
        <div className="card">
          <Loading error={error} />
        </div>
      </main>
    ) : (
      <div className="staff">
        <main>
          <div className="card">
            <Loading error={error} />
          </div>
        </main>
      </div>
    );
  const a = data.attendance;
  const days = Array.from({ length: 7 }, (_, i) => addDays(data.today, i));
  const me = state.session!;
  const content = (
    <>
      <main>
        <header className="page-head">
          <div className="page-head-title">
            <h1>{me.name}</h1>
            <small>
              {me.unit}, {DOMAIN[me.domain].toLowerCase()}
            </small>
          </div>
          {!embedded && (
            <Button
              kind="quiet"
              onClick={() =>
                void run(async () => {
                  await call("auth.logout");
                  onLeave();
                })
              }
            >
              Keluar
            </Button>
          )}
        </header>

        <div className="page-body">
          <div className="card today">
            <div>
              <p>{fmtLongDay(data.today)}</p>
              <p className="muted">
                {data.shift ? `Shift ${data.shift.name.toLowerCase()} ${data.shift.start.slice(0, 5)}–${data.shift.end.slice(0, 5)}` : "Tidak ada shift hari ini"}
                {a?.clock_in && `. Masuk ${fmtTime(a.clock_in)}`}
                {a?.clock_out && `, pulang ${fmtTime(a.clock_out)}`}
                {a?.status === "terlambat" && " (terlambat)"}
              </p>
            </div>
            {!a?.clock_out && (
              <Button kind="primary" disabled={busy} onClick={() => void run(() => call<string>("me.clock"), (v) => `Presensi ${v} tercatat.`)}>
                {a?.clock_in ? "Presensi pulang" : "Presensi masuk"}
              </Button>
            )}
          </div>

          {data.offers.map((o) => (
            <Offer key={o.offer.id} {...o} />
          ))}

          {me.domain === "atasan" && <Team />}

          {me.domain !== "kantor" && (
            <section className="card" aria-labelledby="jadwal">
              <div className="card-head">
                <div className="card-head-title">
                  <h2 id="jadwal">Jadwal 7 hari</h2>
                </div>
              </div>
              <ul className="chips">
                {days.map((d) => {
                  const s = data.week.find((w) => w.date === d)?.shift;
                  const off = data.leaves.some((l) => l.status === "disetujui" && l.start <= d && l.end >= d);
                  return (
                    <li key={d} className={d === data.today ? "now" : ""}>
                      <strong>{fmtDay(d)}</strong>
                      {off ? "Izin" : s ? s.name : "Libur"}
                    </li>
                  );
                })}
              </ul>
            </section>
          )}

          <section className="card" aria-labelledby="tugas">
            <div className="card-head">
              <div className="card-head-title">
                <h2 id="tugas">Tugas saya</h2>
              </div>
              <small>{num(data.tasks.reduce((n, t) => n + t.hours, 0))} jam tersisa</small>
            </div>
            {data.tasks.length === 0 ? <p className="empty">Tidak ada tugas aktif.</p> : <ul className="list">{data.tasks.map((t) => <TaskRow key={t.id} task={t} />)}</ul>}
          </section>

          <section className="card" aria-labelledby="izin">
            <div className="card-head">
              <div className="card-head-title">
                <h2 id="izin">Izin dan koreksi</h2>
              </div>
              <small>Sisa cuti {data.leave_left} hari</small>
            </div>
            <div className="actions">
              <Button onClick={() => setForm("leave")}>Ajukan izin atau cuti</Button>
              <Button onClick={() => setForm("correction")}>Koreksi presensi</Button>
            </div>
            {data.leaves.length > 0 && (
              <ul className="list" style={{ marginTop: 14 }}>
                {data.leaves.slice(0, 5).map((l) => (
                  <li key={l.id}>
                    <div className="row">
                      <span>
                        {l.kind[0].toUpperCase() + l.kind.slice(1)}, {fmtDay(l.start)}
                        {l.end !== l.start && ` sampai ${fmtDay(l.end)}`}
                      </span>
                      <Status value={l.status} />
                    </div>
                    {l.decision_note && <small>{l.decision_note}</small>}
                  </li>
                ))}
              </ul>
            )}
          </section>

          <section className="card" aria-labelledby="kpi">
            <div className="card-head">
              <div className="card-head-title">
                <h2 id="kpi">KPI bulan lalu</h2>
              </div>
            </div>
            {data.kpi ? (
              <dl className="figures">
                {(
                  [
                    ["Nilai", num(data.kpi.score)],
                    ["Kehadiran", `${num(data.kpi.attendance * 100)}%`],
                    ["Tepat waktu", `${num(data.kpi.punctuality * 100)}%`],
                    ["Tugas tepat waktu", `${num(data.kpi.tasks * 100)}%`],
                  ] as const
                ).map(([k, v]) => (
                  <div key={k}>
                    <dt>{k}</dt>
                    <dd>{v}</dd>
                  </div>
                ))}
              </dl>
            ) : (
              <p className="empty">Datanya belum cukup. KPI dihitung setelah 10 hari kerja dan 5 tugas.</p>
            )}
          </section>

          <Slips />
        </div>
      </main>
      {form === "leave" && <LeaveForm today={data.today} onClose={() => setForm(undefined)} />}
      {form === "correction" && <CorrectionForm today={data.today} onClose={() => setForm(undefined)} />}
    </>
  );
  return embedded ? content : <div className="staff">{content}</div>;
}

function Offer({ offer, task }: { offer: Transfer; task: Task }) {
  const { busy, run } = useAction();
  const name = useName();
  const [refuse, setRefuse] = useState(false);
  const [reason, setReason] = useState("");
  const answer = (accept: boolean) => run(() => call("me.answer_offer", { id: offer.id, accept, reason }), accept ? "Tugas diterima." : "Penolakan dikirim ke admin.");
  return (
    <article className="decision">
      <h2>Tugas alihan: {task.title}</h2>
      <p>
        Dari {name(offer.from_id)}. Perkiraan {num(task.hours)} jam, kerumitan {task.complexity} dari 5, tenggat {fmtMoment(task.due)}.
      </p>
      {task.description && !offer.handover && <p>{task.description}</p>}
      {offer.handover && (
        <p className="inset-white">
          <strong>Serah terima.</strong> {offer.handover}
        </p>
      )}
      <div className="actions">
        <Button kind="decide" disabled={busy} onClick={() => void answer(true)}>
          Terima tugas
        </Button>
        <Button disabled={busy} onClick={() => setRefuse(true)}>
          Tolak
        </Button>
        <small>Jawab sebelum {fmtMoment(offer.expires_at)}</small>
      </div>
      {refuse && (
        <Dialog title="Tolak tugas alihan" submit="Kirim penolakan" busy={busy} onClose={() => setRefuse(false)} onSubmit={() => void answer(false)}>
          <Area label="Alasan singkat" hint="Membantu admin mencari orang yang tepat." value={reason} onChange={(e) => setReason(e.target.value)} required autoFocus />
        </Dialog>
      )}
    </article>
  );
}

function TaskRow({ task }: { task: Task }) {
  const { busy, run } = useAction();
  const [text, setText] = useState<string>();
  const save = async () => {
    if (await run(() => call("me.task_progress", { id: task.id, progress: text }), "Catatan disimpan.")) setText(undefined);
  };
  return (
    <li>
      <div className="row">
        <h3>{task.title}</h3>
        <span className={new Date(task.due) < new Date() ? "bad-text" : "muted"}>{fmtMoment(task.due)}</span>
      </div>
      {task.progress && <p className="muted">{task.progress}</p>}
      <div className="actions">
        <Button kind="quiet" aria-label={`Selesaikan ${task.title}`} disabled={busy} onClick={() => void run(() => call("me.task_complete", { id: task.id }), "Tugas ditandai selesai.")}>
          Tandai selesai
        </Button>
        <Button kind="quiet" aria-label={`Catat kemajuan ${task.title}`} onClick={() => setText(task.progress)}>
          Catat kemajuan
        </Button>
      </div>
      {text !== undefined && (
        <Dialog title={task.title} submit="Simpan catatan" busy={busy} onClose={() => setText(undefined)} onSubmit={() => void save()}>
          <Area label="Apa yang sudah dan belum dikerjakan" hint="Dipakai sebagai catatan serah terima bila tugas ini dialihkan." value={text} onChange={(e) => setText(e.target.value)} autoFocus />
        </Dialog>
      )}
    </li>
  );
}

function Team() {
  const { data, error } = useData<{ id: string; name: string; position: string; status: string; hours: number; capacity: number; tasks: number; overtime_minutes: number }[]>("team.overview");
  return (
    <section className="card" aria-labelledby="tim">
      <div className="card-head">
        <div className="card-head-title">
          <h2 id="tim">Tim saya hari ini</h2>
        </div>
      </div>
      {!data ? (
        <Loading error={error} />
      ) : (
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th>Anggota</th>
                <th>Presensi</th>
                <th className="num">Beban</th>
                <th className="num">Lembur bulan ini</th>
              </tr>
            </thead>
            <tbody>
              {data.map((m) => (
                <tr key={m.id}>
                  <td>
                    <strong>{m.name}</strong>
                  </td>
                  <td>
                    <Status value={m.status} />
                  </td>
                  <td className="num">
                    {num(m.hours)} / {num(m.capacity)} jam
                  </td>
                  <td className="num">{num(m.overtime_minutes / 60)} jam</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

function Slips() {
  const { data, error } = useData<{ period: string; slip: Payslip }[]>("me.payslips");
  const { busy, run } = useAction();
  const [open, setOpen] = useState<string>();
  const why = useData<string[]>("me.payslip_explain", { period: open ?? data?.[0]?.period ?? "0000-00" });
  const current = data?.find((d) => d.period === open);
  return (
    <section className="card" aria-labelledby="slip">
      <div className="card-head">
        <div className="card-head-title">
          <h2 id="slip">Slip gaji</h2>
        </div>
      </div>
      {!data ? (
        <Loading error={error} />
      ) : data.length === 0 ? (
        <p className="empty">Slip muncul setelah admin mengunci payroll.</p>
      ) : (
        <ul className="list">
          {data.slice(0, 6).map((d) => (
            <li key={d.period}>
              <div className="row">
                <span>
                  {fmtMonth(d.period)}, <strong>{rupiah(d.slip.net_pay)}</strong>
                </span>
                <span className="actions">
                  <Button kind="quiet" aria-label={`Rincian slip ${fmtMonth(d.period)}`} onClick={() => setOpen(d.period)}>
                    Rincian
                  </Button>
                  <Button kind="quiet" aria-label={`Buka PDF slip ${fmtMonth(d.period)}`} disabled={busy} onClick={() => void run(() => openFile("me.payslip_pdf", { period: d.period }))}>
                    Buka PDF
                  </Button>
                </span>
              </div>
            </li>
          ))}
        </ul>
      )}
      {current && (
        <Dialog title={`Slip ${fmtMonth(current.period)}`} onClose={() => setOpen(undefined)}>
          {why.data && (
            <ul>
              {why.data.map((w) => (
                <li key={w}>{w}</li>
              ))}
            </ul>
          )}
          <SlipTable slip={current.slip} />
        </Dialog>
      )}
    </section>
  );
}

function LeaveForm({ today, onClose }: { today: string; onClose: () => void }) {
  const { busy, run } = useAction();
  const [f, setF] = useState({ kind: "izin", start: today, end: today, reason: "" });
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const save = async () => {
    if (await run(() => call("me.request_leave", f), "Pengajuan dikirim ke admin.")) onClose();
  };
  return (
    <Dialog title="Ajukan izin atau cuti" submit="Kirim pengajuan" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <Select label="Jenis" value={f.kind} onChange={set("kind")}>
        {["sakit", "izin", "cuti"].map((k) => (
          <option key={k} value={k}>
            {k === "izin" ? label("izin") : k[0].toUpperCase() + k.slice(1)}
          </option>
        ))}
      </Select>
      <div className="fields">
        <Field label="Mulai" type="date" value={f.start} onChange={(e) => setF({ ...f, start: e.target.value, end: f.end < e.target.value ? e.target.value : f.end })} required />
        <Field label="Selesai" type="date" min={f.start} value={f.end} onChange={set("end")} required />
      </div>
      <Area label="Alasan" hint="Hanya dibaca admin. Tidak dikirim ke model AI." value={f.reason} onChange={set("reason")} required />
    </Dialog>
  );
}

function CorrectionForm({ today, onClose }: { today: string; onClose: () => void }) {
  const { busy, run } = useAction();
  const [f, setF] = useState({ date: today, clock_in: "", clock_out: "", note: "" });
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const save = async () => {
    if (await run(() => call("me.request_correction", f), "Permintaan koreksi dikirim ke admin.")) onClose();
  };
  return (
    <Dialog title="Koreksi presensi" submit="Kirim permintaan" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <Field label="Tanggal" type="date" max={today} value={f.date} onChange={set("date")} required />
      <div className="fields">
        <Field label="Jam masuk" type="time" value={f.clock_in} onChange={set("clock_in")} required />
        <Field label="Jam pulang" type="time" value={f.clock_out} onChange={set("clock_out")} />
      </div>
      <Area label="Alasan" value={f.note} onChange={set("note")} required />
    </Dialog>
  );
}
