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
  if (!data)
    return (
      <div className="card">
        <Loading error={error} />
      </div>
    );
  if (!data.length)
    return (
      <div className="card">
        <p className="empty">Agen belum pernah bekerja. Tanyakan sesuatu lewat tombol Tanya agen.</p>
      </div>
    );
  const current = id ?? data[0].id;
  return (
    <div className="runs">
      <section className="card" aria-labelledby="daftar-proses">
        <div className="card-head">
          <div className="card-head-title">
            <h2 id="daftar-proses">Daftar proses agen</h2>
          </div>
          <small>{data.length} proses</small>
        </div>
        <div className="run-list">
          {data.map((r) => (
            <button key={r.id} type="button" className="pickable" aria-pressed={r.id === current} onClick={() => setId(r.id)}>
              <strong>{r.title}</strong>
              <span className="pickable-meta">
                <Status value={r.status} />
                <small>{fmtMoment(r.created_at)}</small>
              </span>
            </button>
          ))}
        </div>
      </section>
      <RunDetail key={current} id={current} />
    </div>
  );
}

function RunDetail({ id }: { id: number }) {
  const { data, error } = useData<{ run: Run; steps: Step[] }>("agent.run", { id });
  const { busy, run } = useAction();
  if (!data)
    return (
      <div className="card">
        <Loading error={error} />
      </div>
    );
  const r = data.run;
  const live = !["selesai", "gagal", "dihentikan"].includes(r.status);
  const stuck = data.steps.filter((s) => s.status === "perlu_admin");
  return (
    <div className="card-stack">
      <section className="card stack">
        <div className="card-head" style={{ marginBottom: 0 }}>
          <div className="card-head-title">
            <h2>{r.title}</h2>
            <small>Ringkasan dan jawaban proses agen</small>
          </div>
          <div className="actions">
            <Status value={r.status} />
            {live && (
              <Button disabled={busy} onClick={() => void run(() => call("agent.stop", { id }), "Agen dihentikan.")}>
                Hentikan agen
              </Button>
            )}
          </div>
        </div>
        {r.answer && (
          <div className="inset">
            <Prose text={r.answer.text} />
          </div>
        )}
        {!!r.answer?.unverified?.length && <p className="bad-text">Angka yang tidak ditemukan di data: {r.answer.unverified.join(", ")}.</p>}
        {stuck.map((s) => (
          <ManualPick key={s.id} runId={id} taskId={s.result.task_id} title={s.result.tugas} note={s.result.catatan} />
        ))}
        <small>
          Model: {r.model}
          {r.tokens_in + r.tokens_out > 0 && ` · ${num(r.tokens_in)} token masuk, ${num(r.tokens_out)} token keluar`}
        </small>
      </section>

      {data.steps.length > 0 && (
        <section className="card" aria-labelledby="langkah-agen">
          <div className="card-head">
            <div className="card-head-title">
              <h2 id="langkah-agen">Langkah agen</h2>
            </div>
            <small>{data.steps.length} langkah</small>
          </div>
          <Steps steps={data.steps} open />
        </section>
      )}
    </div>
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
  if (!data)
    return (
      <div className="card">
        <Loading error={error} />
      </div>
    );
  if (!data.length)
    return (
      <div className="card">
        <p className="empty">Belum ada email. Email hanya dibuat setelah kamu menyetujui isinya.</p>
      </div>
    );
  return (
    <section className="card" aria-labelledby="daftar-email">
      <div className="card-head">
        <div className="card-head-title">
          <h2 id="daftar-email">Riwayat email</h2>
        </div>
        <small>{data.length} email</small>
      </div>
      <ul className="list">
        {data.map((m) => (
          <li key={m.id}>
            <div className="row">
              <h3>{m.subject}</h3>
              <Status value={m.status} />
            </div>
            <p className="muted">
              Kepada {name(m.employee_id)} ({m.address}){m.sent_at && `, ${fmtMoment(m.sent_at)}`}
            </p>
            {m.error && (
              <p className="bad-text">
                Percobaan ke-{m.attempts}: {m.error}
              </p>
            )}
            <details>
              <summary>Lihat isi</summary>
              <div className="mail" style={{ marginTop: 8 }}>
                {m.body}
              </div>
            </details>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Audit() {
  const { data, error } = useData<{ entries: { id: number; at: string; actor: string; action: string; object: string; detail: string }[]; intact: boolean; broken_at: number | null }>("audit.list");
  const name = useName();
  if (!data)
    return (
      <div className="card">
        <Loading error={error} />
      </div>
    );
  return (
    <>
      <section className="card card-tight" aria-label="Status keutuhan log audit">
        <div className="row">
          <p className={data.intact ? "" : "bad-text"}>
            {data.intact ? "Rantai log utuh. Tidak ada baris yang diubah atau dihapus." : `Rantai log rusak mulai baris ${data.broken_at}. Ada baris yang diubah atau dihapus.`}
          </p>
          <span className={data.intact ? "pill agent" : "pill bad"}>{data.intact ? "Terverifikasi" : "Rusak"}</span>
        </div>
      </section>
      <section className="card" aria-labelledby="riwayat-audit">
        <div className="card-head">
          <div className="card-head-title">
            <h2 id="riwayat-audit">Catatan log audit</h2>
          </div>
          <small>{data.entries.length} baris</small>
        </div>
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
                  <td className="muted">{fmtMoment(e.at)}</td>
                  <td>
                    <strong>{name(e.actor)}</strong>
                  </td>
                  <td>{e.action.replace(/_/g, " ")}</td>
                  <td>{name(e.object)}</td>
                  <td className="muted">{e.detail}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
}
