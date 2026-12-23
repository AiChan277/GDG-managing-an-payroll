import { useState } from "react";
import { call, useData, type Ranked, type Task, type Transfer } from "../api";
import { addDays, fmtMoment, num, score } from "../format";
import { Area, Button, Dialog, Field, Loading, Page, Select, Status, useAction, useName, usePeople } from "../ui";
import { Candidates } from "./Approvals";

interface Data {
  tasks: Task[];
  loads: Record<string, { hours: number; avg_complexity: number; tasks: number }>;
  transfers: Transfer[];
}

export function Tasks({ today }: { today: string }) {
  const { data, error } = useData<Data>("task.list");
  const staff = useData<{ employees: { id: string; name: string; unit: string; weekly_capacity: number }[] }>("employee.list");
  const [unit, setUnit] = useState("");
  const [adding, setAdding] = useState(false);
  const [move, setMove] = useState<Task>();
  const name = useName();
  if (!data || !staff.data) return <Page title="Tugas"><Loading error={error ?? staff.error} /></Page>;
  const people = staff.data.employees;
  const units = [...new Set(people.map((p) => p.unit))].sort();
  const inUnit = new Set(people.filter((p) => !unit || p.unit === unit).map((p) => p.id));
  const loads = people
    .filter((p) => inUnit.has(p.id))
    .map((p) => ({ ...p, load: data.loads[p.id] ?? { hours: 0, avg_complexity: 0, tasks: 0 } }))
    .sort((a, b) => b.load.hours / b.weekly_capacity - a.load.hours / a.weekly_capacity);
  const open = data.transfers.filter((t) => t.status === "menunggu_staf");
  return (
    <Page
      title="Tugas"
      tools={
        <Button kind="primary" onClick={() => setAdding(true)}>
          Buat tugas
        </Button>
      }
    >
      <div className="filters">
        <Select label="Unit" value={unit} onChange={(e) => setUnit(e.target.value)}>
          <option value="">Semua unit</option>
          {units.map((u) => (
            <option key={u}>{u}</option>
          ))}
        </Select>
      </div>
      {open.length > 0 && (
        <section>
          <div className="section-head">
            <h2>Menunggu jawaban staf</h2>
          </div>
          <ul className="list">
            {open.map((t) => (
              <li key={t.id}>
                <div className="row">
                  <span>
                    {data.tasks.find((x) => x.id === t.task_id)?.title} ditawarkan ke <strong>{name(t.to_id)}</strong>
                  </span>
                  <small>Batas jawaban {fmtMoment(t.expires_at)}</small>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
      <section aria-labelledby="aktif">
        <div className="section-head">
          <h2 id="aktif">Tugas aktif</h2>
        </div>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th>Tugas</th>
                <th>Pemilik</th>
                <th className="num">Jam</th>
                <th className="num">Kerumitan</th>
                <th>Tenggat</th>
                <th>
                  <span className="hidden">Tindakan</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {data.tasks
                .filter((t) => inUnit.has(t.owner_id))
                .map((t) => (
                  <tr key={t.id}>
                    <td>{t.title}</td>
                    <td>{name(t.owner_id)}</td>
                    <td className="num">{num(t.hours)}</td>
                    <td className="num">{t.complexity} / 5</td>
                    <td className={new Date(t.due) < new Date() ? "bad-text" : ""}>{fmtMoment(t.due)}</td>
                    <td>
                      <Button kind="quiet" aria-label={`Alihkan ${t.title}`} onClick={() => setMove(t)}>
                        Alihkan
                      </Button>
                    </td>
                  </tr>
                ))}
            </tbody>
          </table>
        </div>
      </section>
      <section aria-labelledby="beban">
        <div className="section-head">
          <h2 id="beban">Beban per pegawai</h2>
        </div>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th>Pegawai</th>
                <th>Unit</th>
                <th className="num">Tugas</th>
                <th className="num">Jam terisi</th>
                <th className="num">Terpakai</th>
                <th className="num">Rata-rata kerumitan</th>
              </tr>
            </thead>
            <tbody>
              {loads.map((p) => (
                <tr key={p.id}>
                  <td>{p.name}</td>
                  <td>{p.unit}</td>
                  <td className="num">{p.load.tasks}</td>
                  <td className="num">
                    {num(p.load.hours)} / {num(p.weekly_capacity)}
                  </td>
                  <td className="num">{num((p.load.hours / p.weekly_capacity) * 100, 0)}%</td>
                  <td className="num">{p.load.tasks ? num(p.load.avg_complexity) : ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
      {data.transfers.length > open.length && (
        <section aria-labelledby="alih">
          <div className="section-head">
            <h2 id="alih">Riwayat pengalihan</h2>
          </div>
          <ul className="list">
            {data.transfers
              .filter((t) => t.status !== "menunggu_staf")
              .slice(0, 10)
              .map((t) => (
                <li key={t.id}>
                  <div className="row">
                    <span>
                      {name(t.from_id)} ke {name(t.to_id)}
                      {t.decline_reason && `: ${t.decline_reason}`}
                    </span>
                    <Status value={t.status} />
                  </div>
                </li>
              ))}
          </ul>
        </section>
      )}
      {adding && <NewTask today={today} onClose={() => setAdding(false)} />}
      {move && <Move task={move} onClose={() => setMove(undefined)} />}
    </Page>
  );
}

function NewTask({ today, onClose }: { today: string; onClose: () => void }) {
  const people = [...usePeople().values()];
  const { busy, run } = useAction();
  const [f, setF] = useState({ title: "", description: "", owner_id: people[0]?.id ?? "", hours: "4", complexity: "2", required_skill: "", day: addDays(today, 3), time: "16:00" });
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const save = async () => {
    const body = {
      title: f.title,
      description: f.description,
      owner_id: f.owner_id,
      hours: Number(f.hours),
      complexity: Number(f.complexity),
      required_skill: f.required_skill.trim().toLowerCase() || null,
      due: new Date(`${f.day}T${f.time}`).toISOString(),
    };
    if (await run(() => call("task.create", body), "Tugas dibuat.")) onClose();
  };
  return (
    <Dialog title="Buat tugas" submit="Buat tugas" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <Field label="Judul" value={f.title} onChange={set("title")} required autoFocus />
      <Area label="Rincian" value={f.description} onChange={set("description")} />
      <div className="fields">
        <Select label="Pemilik" value={f.owner_id} onChange={set("owner_id")}>
          {people.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}, {p.unit}
            </option>
          ))}
        </Select>
        <Field label="Perkiraan jam" type="number" min={0.5} max={80} step={0.5} value={f.hours} onChange={set("hours")} required />
        <Field label="Kerumitan (1–5)" type="number" min={1} max={5} value={f.complexity} onChange={set("complexity")} required />
        <Field label="Keterampilan wajib" value={f.required_skill} onChange={set("required_skill")} hint="Kosongkan bila siapa pun bisa." />
        <Field label="Tanggal tenggat" type="date" value={f.day} onChange={set("day")} required />
        <Field label="Jam tenggat" type="time" value={f.time} onChange={set("time")} required />
      </div>
    </Dialog>
  );
}

function Move({ task, onClose }: { task: Task; onClose: () => void }) {
  const { data, error } = useData<Ranked[]>("task.candidates", { id: task.id });
  const { busy, run } = useAction();
  const name = useName();
  const [to, setTo] = useState("");
  const [handover, setHandover] = useState(task.progress);
  const fit = (data ?? []).filter((r) => r.score !== null);
  const pick = to || fit[0]?.employee_id || "";
  const save = async () => {
    if (await run(() => call("task.offer", { task_id: task.id, to: pick, handover }), `Tugas ditawarkan ke ${name(pick)}.`)) onClose();
  };
  return (
    <Dialog title={`Alihkan ${task.title}`} submit="Tawarkan tugas" decide busy={busy || !pick} onClose={onClose} onSubmit={() => void save()}>
      {!data ? (
        <Loading error={error} />
      ) : fit.length === 0 ? (
        <p>Tidak ada pegawai yang memenuhi syarat saat ini.</p>
      ) : (
        <>
          <Select label="Penerima" value={pick} onChange={(e) => setTo(e.target.value)} hint="Diurutkan dari skor tertinggi.">
            {fit.map((r) => (
              <option key={r.employee_id} value={r.employee_id}>
                {name(r.employee_id)}, skor {score(r.score!)}
              </option>
            ))}
          </Select>
          <Area label="Catatan serah terima" value={handover} onChange={(e) => setHandover(e.target.value)} />
          <Candidates list={fit.slice(0, 8)} chosen={pick} />
        </>
      )}
    </Dialog>
  );
}
