import { useEffect, useState } from "react";
import { call, hideWindow, useData, type Run, type Step } from "./api";

import { Button, Prose, Status, useAction } from "./ui";

const SAMPLES = [
  "Siapa yang KPI-nya paling rendah bulan lalu, dan kenapa?",
  "Siapa yang paling longgar sekarang?",
  "Siapa yang belum hadir hari ini?",
  "Apa kejanggalan payroll bulan lalu?",
];

export function Float() {
  const { busy, run } = useAction();
  const [question, setQuestion] = useState("");
  const [id, setId] = useState<number>();
  useEffect(() => {
    const close = (e: KeyboardEvent) => e.key === "Escape" && void hideWindow();
    addEventListener("keydown", close);
    return () => removeEventListener("keydown", close);
  }, []);
  const ask = async (q: string) => {
    setQuestion(q);
    const r = await run(() => call<number>("agent.ask", { question: q }));
    if (r) setId(r.value);
  };
  return (
    <main className="float">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (question.trim()) void ask(question);
        }}
      >
        <label htmlFor="q" className="hidden">
          Pertanyaan untuk agen
        </label>
        <textarea
          id="q"
          rows={2}
          autoFocus
          placeholder="Tanya tentang presensi, beban kerja, KPI, atau payroll"
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              e.currentTarget.form?.requestSubmit();
            }
          }}
        />
        <div className="row">
          <small>Enter untuk mengirim, Esc untuk menutup</small>
          <Button type="submit" kind="primary" disabled={busy || !question.trim()}>
            Tanya
          </Button>
        </div>
      </form>
      <div className="answer" aria-live="polite">
        {id ? (
          <Answer key={id} id={id} />
        ) : (
          <div className="samples">
            <p className="muted">Contoh pertanyaan</p>
            {SAMPLES.map((s) => (
              <Button key={s} kind="quiet" onClick={() => void ask(s)}>
                {s}
              </Button>
            ))}
          </div>
        )}
      </div>
    </main>
  );
}

function Answer({ id }: { id: number }) {
  const { data, error } = useData<{ run: Run; steps: Step[] }>("agent.run", { id });
  const { busy, run } = useAction();
  if (!data) return <p className={error ? "bad-text" : "muted"}>{error ?? "Menyusun rencana…"}</p>;
  const { run: r, steps } = data;
  const active = r.status === "berjalan" || r.status.startsWith("menunggu");
  return (
    <>
      <div className="row">
        <Status value={r.status} />
        <small>{r.model}</small>
      </div>
      {r.answer && <Prose text={r.answer.text} />}
      {!!r.answer?.unverified?.length && (
        <p className="bad-text">Angka ini tidak ditemukan di data: {r.answer.unverified.join(", ")}. Periksa langkahnya sebelum dipakai.</p>
      )}
      {r.status === "menunggu_persetujuan" && <p>Ada usulan yang menunggu keputusanmu. Buka halaman Persetujuan di jendela utama.</p>}
      <Steps steps={steps} open={active} />
      {active && (
        <Button disabled={busy} onClick={() => void run(() => call("agent.stop", { id }), "Agen dihentikan.")}>
          Hentikan agen
        </Button>
      )}
    </>
  );
}

export function Steps({ steps, open }: { steps: Step[]; open?: boolean }) {
  if (!steps.length) return null;
  const list = (
    <ol className="steps">
      {steps.map((s) => (
        <li key={s.id}>
          <span>{s.label}</span>
          <span>
            <Status value={s.status} />
          </span>
          {(s.args || s.result) && (
            <details>
              <summary>{s.tool ? `${s.tool} (${s.tier})` : "Rincian"}</summary>
              <pre>{[s.args && JSON.stringify(s.args, null, 1), s.result && (typeof s.result === "string" ? s.result : JSON.stringify(s.result, null, 1))].filter(Boolean).join("\n\n")}</pre>
            </details>
          )}
        </li>
      ))}
    </ol>
  );
  return open ? list : <details><summary>Lihat {steps.length} langkah agen</summary>{list}</details>;
}

