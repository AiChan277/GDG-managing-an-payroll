import { useState } from "react";
import { call, useData, type Ranked, type Task, type Transfer } from "../api";
import { addDays, fmtMoment, num, score } from "../format";
import { Area, Button, Dialog, Field, Loading, Page, Select, Status, useAction, useName, usePeople } from "../ui";
import { Candidates } from "./Approvals";

interface Data {
  tasks: Task[];
  loads: Record<string, { hours: number; avg_complexity: number; tasks: number }>;
  transfers: Transfer[];
  capacities?: Record<string, number>;
}

export function Tasks({ today, fixedUnit }: { today: string; fixedUnit?: string }) {
  const { data, error } = useData<Data>("task.list");
  const allPeople = [...usePeople().values()];
  const [unit, setUnit] = useState(fixedUnit ?? "");
  const [adding, setAdding] = useState(false);
  const [move, setMove] = useState<Task>();
  const name = useName();
  if (!data)
    return (
      <Page title="Tugas">
        <div className="card">
          <Loading error={error} />
        </div>
      </Page>
    );
  const activeUnit = fixedUnit ?? unit;
  const units = [...new Set(allPeople.map((p) => p.unit))].sort();
  const inUnit = new Set(allPeople.filter((p) => !activeUnit || p.unit === activeUnit).map((p) => p.id));
  const activeTasks = data.tasks.filter((t) => inUnit.has(t.owner_id));
  const cap = (id: string) => data.capacities?.[id] ?? 40;
  const loads = allPeople
    .filter((p) => inUnit.has(p.id))
    .map((p) => ({ ...p, weekly_capacity: cap(p.id), load: data.loads[p.id] ?? { hours: 0, avg_complexity: 0, tasks: 0 } }))
    .sort((a, b) => b.load.hours / b.weekly_capacity - a.load.hours / a.weekly_capacity);
  const open = data.transfers.filter((t) => t.status === "menunggu_staf");
  const history = data.transfers.filter((t) => t.status !== "menunggu_staf").slice(0, 10);

  return (
    <Page
      title="Tugas"
      tools={
        <Button kind="primary" onClick={() => setAdding(true)}>
          Buat tugas
        </Button>
      }
    >
      {(!fixedUnit || open.length > 0) && (
        <section className="card card-tight stack" aria-label="Saringan unit dan tawaran aktif">
          <div className="row">
            <div className="filters">
              {!fixedUnit && (
                <Select label="Unit" value={unit} onChange={(e) => setUnit(e.target.value)}>
                  <option value="">Semua unit</option>
                  {units.map((u) => (
                    <option key={u}>{u}</option>
                  ))}
                </Select>
              )}
            </div>
            <small>{open.length > 0 ? `${open.length} tawaran menunggu jawaban staf` : "Tidak ada tawaran menunggu jawaban"}</small>
          </div>

        {open.length > 0 && (
          <div className="stack">
            {open.map((t) => (
              <div key={t.id} className="decision-inset">
                <div>
                  <small className="wait-text" style={{ fontWeight: 600 }}>
                    Menunggu jawaban staf
                  </small>
                  <p>
                    <strong>{data.tasks.find((x) => x.id === t.task_id)?.title}</strong> ditawarkan ke <strong>{name(t.to_id)}</strong>
                  </p>
                  <small>Batas jawaban {fmtMoment(t.expires_at)}</small>
                </div>
                <span className="pill plain">Menunggu</span>
              </div>
            ))}
          </div>
        )}
        </section>
      )}

      <section className="card" aria-labelledby="aktif">
        <div className="card-head">
          <div className="card-head-title">
            <h2 id="aktif">Tugas aktif</h2>
          </div>
          <small>{activeTasks.length} tugas berjalan</small>
        </div>
        {activeTasks.length === 0 ? (
          <p className="empty">Tidak ada tugas aktif pada unit ini.</p>
        ) : (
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
                {activeTasks.map((t) => (
                  <tr key={t.id}>
                    <td>
                      <strong>{t.title}</strong>
                    </td>
                    <td className="muted">{name(t.owner_id)}</td>
                    <td className="num">{num(t.hours)} jam</td>
                    <td className="num">{t.complexity} / 5</td>
                    <td className={new Date(t.due) < new Date() ? "bad-text" : "muted"}>{fmtMoment(t.due)}</td>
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
        )}
      </section>

      <section className="card" aria-labelledby="beban">
        <div className="card-head">
          <div className="card-head-title">
            <h2 id="beban">Beban per pegawai</h2>
          </div>
          <small>{loads.length} pegawai</small>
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
              {loads.map((p) => {
                const pct = (p.load.hours / p.weekly_capacity) * 100;
                const heavy = pct >= 90;
                return (
                  <tr key={p.id}>
                    <td>
                      <strong>{p.name}</strong>
                    </td>
                    <td className="muted">{p.unit}</td>
                    <td className="num">{p.load.tasks}</td>
                    <td className={heavy ? "num bad-text" : "num"}>
                      {num(p.load.hours)} / {num(p.weekly_capacity)}
                    </td>
                    <td className={heavy ? "num bad-text" : "num"}>{heavy ? <strong>{num(pct, 0)}%</strong> : `${num(pct, 0)}%`}</td>
                    <td className="num">{p.load.tasks ? `${num(p.load.avg_complexity)} / 5` : "-"}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      {history.length > 0 && (
        <section className="card" aria-labelledby="alih">
          <div className="card-head">
            <div className="card-head-title">
              <h2 id="alih">Riwayat pengalihan</h2>
            </div>
          </div>
          <ul className="list">
            {history.map((t) => (
              <li key={t.id}>
                <div className="row">
                  <div>
                    <p>
                      {name(t.from_id)} ke <strong>{name(t.to_id)}</strong>
                    </p>
                    {t.decline_reason && <small>{t.decline_reason}</small>}
                  </div>
                  <Status value={t.status} />
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
      {adding && <NewTask today={today} fixedUnit={fixedUnit} onClose={() => setAdding(false)} />}
      {move && <Move task={move} onClose={() => setMove(undefined)} />}
    </Page>
  );
}

function NewTask({ today, fixedUnit, onClose }: { today: string; fixedUnit?: string; onClose: () => void }) {
  const people = [...usePeople().values()].filter((p) => !fixedUnit || p.unit === fixedUnit);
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
