import { useState } from "react";
import { call, useData, type Run, type Step } from "../api";
import { Steps } from "../Float";
import { fmtMoment, num } from "../format";
import { Button, Loading, Page, Prose, Segmented, Status, useAction, useName } from "../ui";
import { ManualPick } from "./ManualPick";

type Tab = "proses" | "email" | "audit";

export function Logs() {
  const [tab, setTab] = useState<Tab>("proses");
  return (
    <Page
      title="Log agen"
      tools={
        <Segmented<Tab>
          name="Jenis log"
          value={tab}
          onChange={setTab}
          options={[
            ["proses", "Proses"],
            ["email", "Email"],
            ["audit", "Audit"],
          ]}
        />
      }
    >
      {tab === "proses" ? <Runs /> : tab === "email" ? <Mails /> : <Audit />}
    </Page>
  );
}

function Runs() {
  const { data, error } = useData<Run[]>("agent.runs");
  const [id, setId] = useState<number>();
  if (!data) return <Loading error={error} />;
  if (!data.length) return <p className="empty">Agen belum pernah bekerja. Tanyakan sesuatu lewat tombol Tanya agen.</p>;
  const current = id ?? data[0].id;
  return (
    <div className="runs">
      <div>
        {data.map((r) => (
          <button key={r.id} type="button" className="pickable" aria-pressed={r.id === current} onClick={() => setId(r.id)}>
            <strong>{r.title}</strong>
            <span>
              <Status value={r.status} /> <small>{fmtMoment(r.created_at)}</small>
            </span>
          </button>
        ))}
      </div>
      <RunDetail key={current} id={current} />
    </div>
  );
}

function RunDetail({ id }: { id: number }) {
  const { data, error } = useData<{ run: Run; steps: Step[] }>("agent.run", { id });
  const { busy, run } = useAction();
  if (!data) return <Loading error={error} />;
  const r = data.run;
  const live = !["selesai", "gagal", "dihentikan"].includes(r.status);
  const stuck = data.steps.filter((s) => s.status === "perlu_admin");
  return (
    <section>
      <div className="section-head">
        <h2>{r.title}</h2>
        {live && (
          <Button disabled={busy} onClick={() => void run(() => call("agent.stop", { id }), "Agen dihentikan.")}>
            Hentikan agen
          </Button>
        )}
      </div>
      {r.answer && <Prose text={r.answer.text} />}
      {!!r.answer?.unverified?.length && <p className="bad-text">Angka yang tidak ditemukan di data: {r.answer.unverified.join(", ")}.</p>}
      {stuck.map((s) => (
        <ManualPick key={s.id} runId={id} taskId={s.result.task_id} title={s.result.tugas} note={s.result.catatan} />
      ))}
      <div style={{ marginTop: 16 }}>
        <Steps steps={data.steps} open />
      </div>
      <p className="empty">
        <small>
          {r.model}
          {r.tokens_in + r.tokens_out > 0 && `, ${num(r.tokens_in)} token masuk, ${num(r.tokens_out)} token keluar`}
        </small>
      </p>
    </section>
  );
}

interface Mail {
  id: number;
  employee_id: string;
  address: string;
  subject: string;
  body: string;
  status: string;
  attempts: number;
  error: string | null;
  sent_at: string | null;
}

function Mails() {
  const { data, error } = useData<Mail[]>("mail.list");
  const name = useName();
  if (!data) return <Loading error={error} />;
  if (!data.length) return <p className="empty">Belum ada email. Email hanya dibuat setelah kamu menyetujui isinya.</p>;
  return (
    <ul className="list">
      {data.map((m) => (
        <li key={m.id}>
          <div className="row">
            <h3>{m.subject}</h3>
            <Status value={m.status} />
          </div>
          <p>
            Kepada {name(m.employee_id)} ({m.address}){m.sent_at && `, ${fmtMoment(m.sent_at)}`}
          </p>
          {m.error && (
            <p className="bad-text">
              Percobaan ke-{m.attempts}: {m.error}
            </p>
          )}
          <details>
            <summary>Lihat isi</summary>
            <div className="mail">{m.body}</div>
          </details>
        </li>
      ))}
    </ul>
  );
}

function Audit() {
  const { data, error } = useData<{ entries: { id: number; at: string; actor: string; action: string; object: string; detail: string }[]; intact: boolean; broken_at: number | null }>("audit.list");
  const name = useName();
  if (!data) return <Loading error={error} />;
  return (
    <>
      <p className={data.intact ? "empty" : "bad-text"}>{data.intact ? "Rantai log utuh. Tidak ada baris yang diubah atau dihapus." : `Rantai log rusak mulai baris ${data.broken_at}. Ada baris yang diubah atau dihapus.`}</p>
      <div className="scroll">
        <table>
          <thead>
            <tr>
              <th>Waktu</th>
              <th>Pelaku</th>
              <th>Kejadian</th>
              <th>Objek</th>
              <th>Keterangan</th>
            </tr>
          </thead>
          <tbody>
            {data.entries.map((e) => (
              <tr key={e.id}>
                <td>{fmtMoment(e.at)}</td>
                <td>{name(e.actor)}</td>
                <td>{e.action.replace(/_/g, " ")}</td>
                <td>{name(e.object)}</td>
                <td>{e.detail}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
