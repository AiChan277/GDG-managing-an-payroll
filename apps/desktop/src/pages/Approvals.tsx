import { useState } from "react";
import { call, useData, type Approval, type Impact, type Leave, type Ranked } from "../api";
import { fmtDay, fmtMoment, num, REJECTION, score } from "../format";
import { Area, Button, Dialog, Field, Loading, Page, Select, Status, useAction, useName, usePeople } from "../ui";

type Decide = (body: object, done?: string) => Promise<void>;

export function Approvals() {
  const { data, error } = useData<{ waiting: Approval[]; recent: Approval[] }>("approval.list");
  const leaves = useData<{ leave: Leave; impact: Impact | null }[]>("leave.list");
  const name = useName();
  if (!data || !leaves.data)
    return (
      <Page title="Persetujuan">
        <div className="card">
          <Loading error={error ?? leaves.error} />
        </div>
      </Page>
    );
  const waiting = leaves.data.filter((l) => l.leave.status === "menunggu");
  const past = data.recent.filter((a) => a.status !== "menunggu");
  const pendingTotal = waiting.length + data.waiting.length;

  return (
    <Page title="Persetujuan" subtitle={pendingTotal > 0 ? `${pendingTotal} item menunggu keputusanmu` : "Semua keputusan sudah ditangani"}>
      {pendingTotal === 0 && (
        <div className="card">
          <p className="empty">Tidak ada yang menunggu keputusanmu.</p>
        </div>
      )}

      {waiting.length > 0 && (
        <section className="card-stack" aria-labelledby="izin">
          <h2 id="izin" className="hidden">
            Pengajuan izin
          </h2>
          {waiting.map((l) => (
            <LeaveCard key={l.leave.id} leave={l.leave} impact={l.impact} />
          ))}
        </section>
      )}

      {data.waiting.length > 0 && (
        <section className="card-stack" aria-labelledby="usulan">
          <h2 id="usulan" className="hidden">
            Usulan perubahan
          </h2>
          {data.waiting.map((a) => (
            <ApprovalCard key={a.id} a={a} />
          ))}
        </section>
      )}

      {past.length > 0 && (
        <section className="card" aria-labelledby="riwayat">
          <div className="card-head">
            <div className="card-head-title">
              <h2 id="riwayat">Sudah diputuskan</h2>
            </div>
            <small>{past.length} keputusan terakhir</small>
          </div>
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>Usulan</th>
                  <th>Keputusan</th>
                  <th>Oleh</th>
                  <th>Catatan</th>
                </tr>
              </thead>
              <tbody>
                {past.map((a) => (
                  <tr key={a.id}>
                    <td>{a.title}</td>
                    <td>
                      <Status value={a.status} />
                    </td>
                    <td>
                      {a.decided_by ? name(a.decided_by) : "Sistem"}
                      {a.decided_at && (
                        <>
                          <br />
                          <small>{fmtMoment(a.decided_at)}</small>
                        </>
                      )}
                    </td>
                    <td className="muted">{a.decision_note}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}
    </Page>
  );
}

function LeaveCard({ leave, impact }: { leave: Leave; impact: Impact | null }) {
  const name = useName();
  const { busy, run } = useAction();
  const [refusing, setRefusing] = useState(false);
  const [note, setNote] = useState("");
  const short = impact?.shifts.filter((s) => s.short) ?? [];
  const decide = (approve: boolean) =>
    run(() => call("leave.decide", { id: leave.id, approve, note }), approve ? "Izin disetujui. Agen memeriksa tugas yang terganggu." : "Izin ditolak.");
  return (
    <article className="decision">
      <div className="decision-meta">
        <span className="pill plain">Menunggu keputusan</span>
        <small>
          {fmtDay(leave.start)}
          {leave.end !== leave.start && ` sampai ${fmtDay(leave.end)}`}
        </small>
      </div>
      <div>
        <h3>
          {name(leave.employee_id)} mengajukan {leave.kind}
        </h3>
        <p className="muted">Alasan: {leave.reason}</p>
      </div>
      {impact && (
        <div className="inset-white stack">
          <p>
            <strong>Dampaknya.</strong>{" "}
            {impact.tasks.length === 0 ? "Tidak ada tugas yang jatuh tempo selama izin." : `${impact.tasks.length} tugas jatuh tempo selama izin.`}{" "}
            {short.length > 0 ? `${short.length} shift akan kekurangan orang.` : impact.shifts.length > 0 ? "Jumlah orang di shift tetap cukup." : ""}
          </p>
          {impact.tasks.length > 0 && (
            <ul>
              {impact.tasks.map((t) => (
                <li key={t.id} className="muted">
                  {t.title}, {num(t.hours)} jam, tenggat {fmtMoment(t.due)}. {t.best ? `Calon penerima: ${name(t.best.employee_id)}.` : "Belum ada calon penerima."}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      <div className="actions">
        <Button kind="decide" disabled={busy} onClick={() => void decide(true)}>
          Setujui izin
        </Button>
        <Button disabled={busy} onClick={() => setRefusing(true)}>
          Tolak
        </Button>
      </div>
      {refusing && (
        <Dialog title="Tolak pengajuan izin" submit="Tolak izin" busy={busy} onClose={() => setRefusing(false)} onSubmit={() => void decide(false)}>
          <Area label="Alasan untuk pegawai" value={note} onChange={(e) => setNote(e.target.value)} required autoFocus />
        </Dialog>
      )}
    </article>
  );
}

const flat = (v: any): [string, string][] =>
  v && typeof v === "object" && !Array.isArray(v) ? Object.entries(v).map(([k, x]) => [k, x === null ? "kosong" : String(x)]) : [];

function ApprovalCard({ a }: { a: Approval }) {
  const name = useName();
  const { busy, run } = useAction();
  const [open, setOpen] = useState<"edit" | "reject">();
  const [reason, setReason] = useState("");
  const decide: Decide = async (body, done) => {
    const r = await run(
      () => call<{ status: string }>("approval.decide", { id: a.id, ...body }),
      (v) => (v.status === "usang" ? "Data berubah sejak diusulkan. Usulan ini dibatalkan dan dihitung ulang." : done),
    );
    if (r) setOpen(undefined);
  };
  const before = flat(a.before);
  const after = flat(a.after);
  const isMail = a.tool === "send_email";
  const isTask = a.tool === "assign_task";
  return (
    <article className="decision-card-white">
      <div className="decision-meta">
        <span className={a.proposed_by === "agen" ? "pill agent" : "pill wait"}>
          {a.proposed_by === "agen" ? "Usulan agen" : `Diajukan ${name(a.proposed_by)}`}
        </span>
        <small>Berlaku sampai {fmtMoment(a.expires_at)}</small>
      </div>
      <div>
        <h3>{a.title}</h3>
        <p className="muted">{a.reason}</p>
      </div>
      {(!isMail && after.length > 0) || isTask ? (
        <div className="inset stack">
          {!isMail && after.length > 0 && (
            <dl className="change">
              {after.map(([k, v]) => (
                <div key={k}>
                  <dt>{k[0].toUpperCase() + k.slice(1)}</dt>
                  <dd>
                    {name(before.find(([x]) => x === k)?.[1] ?? "kosong")} menjadi <strong>{name(v)}</strong>
                  </dd>
                </div>
              ))}
            </dl>
          )}
          {isTask && (
            <p>
              <strong>Catatan serah terima.</strong> {a.args.handover}
            </p>
          )}
        </div>
      ) : null}
      {isTask && <Candidates list={a.evidence} chosen={a.args.to} />}
      {isMail && (
        <div className="mail">
          <p>
            <strong>Kepada:</strong> {a.args.to.map(name).join(", ")}
          </p>
          <p>
            <strong>Subjek:</strong> {a.args.subject}
          </p>
          <br />
          {a.args.body}
        </div>
      )}
      {Array.isArray(a.evidence?.bentrok) && a.evidence.bentrok.length > 0 && <p className="bad-text">Perubahan ini menimbulkan {a.evidence.bentrok.length} bentrok jadwal.</p>}
      <div className="actions">
        <Button kind="decide" disabled={busy} onClick={() => void decide({ approve: true }, isMail ? "Email masuk antrean kirim." : isTask ? "Tugas ditawarkan ke pegawai." : "Perubahan disimpan.")}>
          {isMail ? "Setujui dan kirim" : "Setujui"}
        </Button>
        {(isMail || isTask) && (
          <Button disabled={busy} onClick={() => setOpen("edit")}>
            {isTask ? "Pilih orang lain" : "Ubah isi"}
          </Button>
        )}
        <Button disabled={busy} onClick={() => setOpen("reject")}>
          Tolak
        </Button>
      </div>
      {open === "reject" && (
        <Dialog title="Tolak usulan" submit="Tolak usulan" busy={busy} onClose={() => setOpen(undefined)} onSubmit={() => void decide({ approve: false, reason }, "Usulan ditolak.")}>
          <Area label="Alasan" hint="Disimpan di log dan dibaca agen." value={reason} onChange={(e) => setReason(e.target.value)} required autoFocus />
        </Dialog>
      )}
      {open === "edit" && isTask && <EditTask a={a} busy={busy} decide={decide} onClose={() => setOpen(undefined)} />}
      {open === "edit" && isMail && <EditMail a={a} busy={busy} decide={decide} onClose={() => setOpen(undefined)} />}
    </article>
  );
}

export function Candidates({ list, chosen }: { list: Ranked[]; chosen?: string }) {
  const name = useName();
  if (!Array.isArray(list) || !list.length) return null;
  return (
    <details>
      <summary>Bandingkan {list.length} kandidat</summary>
      <div className="scroll" style={{ marginTop: 10 }}>
        <table>
          <thead>
            <tr>
              <th>Pegawai</th>
              <th className="num">Jam terisi</th>
              <th className="num">Kerumitan</th>
              <th className="num">Kecocokan</th>
              <th className="num">Skor</th>
              <th>Keterangan</th>
            </tr>
          </thead>
          <tbody>
            {list.map((c) => (
              <tr key={c.employee_id}>
                <td>{c.employee_id === chosen ? <strong>{name(c.employee_id)}</strong> : name(c.employee_id)}</td>
                <td className="num">
                  {num(c.busy_hours)} / {num(c.capacity_hours)}
                </td>
                <td className="num">{num(c.avg_complexity)}</td>
                <td className="num">{num(c.fit * 100, 0)}%</td>
                <td className="num">{c.score === null ? "" : score(c.score)}</td>
                <td>
                  <span className={`pill ${c.rejection ? "bad" : c.employee_id === chosen ? "agent" : "plain"}`}>
                    {c.rejection ? REJECTION[c.rejection] : c.employee_id === chosen ? "Diusulkan" : "Memenuhi syarat"}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}

function EditTask({ a, busy, decide, onClose }: { a: Approval; busy: boolean; decide: Decide; onClose: () => void }) {
  const people = usePeople();
  const ranked: Ranked[] = Array.isArray(a.evidence) ? a.evidence : [];
  const fit = ranked.filter((r) => r.score !== null).map((r) => r.employee_id);
  const others = [...people.values()].filter((p) => !fit.includes(p.id) && p.id !== a.args.from);
  const [to, setTo] = useState<string>(fit.find((f) => f !== a.args.to) ?? a.args.to);
  const [handover, setHandover] = useState<string>(a.args.handover);
  const risky = !fit.includes(to);
  return (
    <Dialog
      title="Pilih penerima tugas"
      submit="Tawarkan tugas"
      decide
      busy={busy}
      onClose={onClose}
      onSubmit={() => void decide({ approve: true, edited: { ...a.args, to, handover, score: ranked.find((r) => r.employee_id === to)?.score ?? null } }, "Tugas ditawarkan ke pegawai.")}
    >
      <Select label="Penerima" value={to} onChange={(e) => setTo(e.target.value)} hint={risky ? "Pegawai ini tidak lolos saringan. Tugas tetap bisa ditawarkan." : undefined}>
        <optgroup label="Memenuhi syarat">
          {fit.map((id) => (
            <option key={id} value={id}>
              {people.get(id)?.name ?? id}
            </option>
          ))}
        </optgroup>
        <optgroup label="Pegawai lain">
          {others.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}, {p.unit}
            </option>
          ))}
        </optgroup>
      </Select>
      <Area label="Catatan serah terima" value={handover} onChange={(e) => setHandover(e.target.value)} />
    </Dialog>
  );
}

function EditMail({ a, busy, decide, onClose }: { a: Approval; busy: boolean; decide: Decide; onClose: () => void }) {
  const [subject, setSubject] = useState<string>(a.args.subject);
  const [body, setBody] = useState<string>(a.args.body);
  return (
    <Dialog title="Ubah isi email" submit="Setujui dan kirim" decide busy={busy} onClose={onClose} onSubmit={() => void decide({ approve: true, edited: { ...a.args, subject, body } }, "Email masuk antrean kirim.")}>
      <Field label="Subjek" value={subject} onChange={(e) => setSubject(e.target.value)} required />
      <Area label="Isi" rows={10} hint="{nama_penerima} diganti nama masing-masing penerima." value={body} onChange={(e) => setBody(e.target.value)} required />
    </Dialog>
  );
}
