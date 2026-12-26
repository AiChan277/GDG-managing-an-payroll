import { useState } from "react";
import { call, useData } from "../api";
import { num } from "../format";
import { Button, Field, Loading, Page, Select, useAction } from "../ui";
import { CompanyDb, type DbConfig } from "./CompanyDb";

type Model =
  | { kind: "off" }
  | { kind: "ollama"; url: string; model: string; max_tokens?: number | null }
  | { kind: "claude"; model: string; max_tokens?: number | null }
  | { kind: "openai_compatible"; url: string; model: string; max_tokens?: number | null };
interface Smtp {
  host: string;
  port: number;
  username: string;
  from: string;
}
interface Data {
  mode: "demo" | "company";
  folder: string;
  model: Model;
  model_remote: boolean;
  model_has_key: boolean;
  smtp: Smtp | null;
  smtp_has_password: boolean;
  weights: { slack: number; simplicity: number; fit: number };
  company_db: DbConfig | null;
}

export function Settings() {
  const { data, error } = useData<Data>("settings.get");
  if (!data)
    return (
      <Page title="Pengaturan">
        <div className="card">
          <Loading error={error} />
        </div>
      </Page>
    );
  const bottom = (
    <>
      <CompanyDb demo={data.mode === "demo"} saved={data.company_db} />
      <Mode mode={data.mode} folder={data.folder} />
    </>
  );
  return (
    <Page title="Pengaturan">
      <ModelForm data={data} />
      <WeightForm data={data} />
      <SmtpForm data={data} />
      {data.mode === "demo" ? <div className="split-even">{bottom}</div> : bottom}
    </Page>
  );
}

const CLAUDE = [
  ["claude-opus-5-6", "Claude Opus 5.6"],
  ["claude-sonnet-5-6", "Claude Sonnet 5.6"],
  ["claude-haiku-5-5", "Claude Haiku 5.5"],
];

function ModelForm({ data }: { data: Data }) {
  const { busy, run } = useAction();
  const [m, setM] = useState<Model>(data.model);
  const [key, setKey] = useState("");
  const [found, setFound] = useState<string[]>();
  const pick = (kind: string) =>
    setM(
      kind === "ollama"
        ? { kind, url: "http://localhost:11434", model: "" }
        : kind === "claude"
          ? { kind, model: CLAUDE[0][0] }
          : kind === "openai_compatible"
            ? { kind, url: "https://", model: "" }
            : { kind: "off" },
    );
  const save = async () => {
    if (await run(() => call("settings.model", { config: m, key: key || null }), "Model disimpan.")) setKey("");
  };
  return (
    <section className="card" aria-labelledby="model">
      <div className="card-head">
        <div className="card-head-title">
          <h2 id="model">Model AI</h2>
          <small>Pilih penyedia model yang menjalankan asisten HRIS Agen</small>
        </div>
      </div>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div className="fields">
          <Select label="Sumber model" value={m.kind} onChange={(e) => pick(e.target.value)}>
            <option value="off">Tanpa model</option>
            <option value="ollama">Ollama di komputer ini</option>
            <option value="claude">Claude, kunci sendiri</option>
            <option value="openai_compatible">Layanan lain berformat OpenAI</option>
          </Select>
          {(m.kind === "ollama" || m.kind === "openai_compatible") && <Field label="Alamat" value={m.url} onChange={(e) => setM({ ...m, url: e.target.value })} required />}
          {m.kind === "claude" && (
            <Select label="Model" value={m.model} onChange={(e) => setM({ ...m, model: e.target.value })}>
              {CLAUDE.map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </Select>
          )}
          {m.kind === "openai_compatible" && <Field label="Nama model" value={m.model} onChange={(e) => setM({ ...m, model: e.target.value })} required />}
          {m.kind === "ollama" &&
            (found?.length ? (
              <Select label="Model terpasang" value={m.model} onChange={(e) => setM({ ...m, model: e.target.value })} required>
                <option value="">Pilih model</option>
                {found.map((f) => (
                  <option key={f}>{f}</option>
                ))}
              </Select>
            ) : (
              <Field label="Nama model" value={m.model} placeholder="qwen3:8b" onChange={(e) => setM({ ...m, model: e.target.value })} required />
            ))}
          {(m.kind === "claude" || m.kind === "openai_compatible") && (
            <Field label="Kunci API" type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={data.model_has_key ? "Sudah tersimpan" : ""} hint="Disimpan di penyimpanan rahasia sistem operasi." required={!data.model_has_key && m.kind === "claude"} />
          )}
          {m.kind !== "off" && (
            <Field
              label="Max token"
              type="number"
              min={256}
              max={128000}
              step={1}
              value={m.max_tokens ?? ""}
              placeholder={m.kind === "claude" ? "16000" : "Bawaan penyedia"}
              hint="Batas maksimum token keluaran per respons (256–128000). Kosongkan untuk nilai bawaan."
              onChange={(e) => {
                const raw = e.target.value.trim();
                const value = raw === "" ? null : Number(raw);
                setM({ ...m, max_tokens: value !== null && Number.isFinite(value) ? value : null });
              }}
            />
          )}
        </div>
        <p className="inset muted">
          {m.kind === "off" && "Agen memakai rencana tetap dan templat. Presensi, payroll, dan persetujuan tetap berjalan penuh."}
          {m.kind === "ollama" && "Data tidak keluar dari komputer ini. Kemampuan memilih alat bergantung pada modelnya."}
          {m.kind === "claude" && "Data dikirim ke Anthropic dengan nama pegawai diganti kode. Claude Opus 5.6 menyimpan data selama 30 hari di sisi penyedia."}
          {m.kind === "openai_compatible" && "Data dikirim ke layanan yang kamu pilih, dengan nama pegawai diganti kode."}
        </p>
        <div className="actions">
          <Button type="submit" kind="primary" disabled={busy}>
            Simpan model
          </Button>
          {m.kind === "ollama" && (
            <Button
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  const list = await call<string[]>("settings.ollama_models", { url: m.url });
                  setFound(list);
                  return list.length;
                }, (n) => (n ? `${n} model ditemukan.` : "Ollama berjalan, tetapi belum ada model. Pasang dengan perintah: ollama pull qwen3:8b"))
              }
            >
              Cari model terpasang
            </Button>
          )}
          {data.model.kind !== "off" && (
            <Button
              disabled={busy}
              onClick={() =>
                void run(() => call<{ seconds: number; tool_called: boolean }>("settings.model_test"), (r) =>
                  r.tool_called ? `Model menjawab dalam ${num(r.seconds)} detik dan memanggil alat dengan benar.` : `Model menjawab dalam ${num(r.seconds)} detik, tetapi tidak memanggil alat. Pilih model lain.`,
                )
              }
            >
              Uji model
            </Button>
          )}
        </div>
      </form>
    </section>
  );
}

function WeightForm({ data }: { data: Data }) {
  const { busy, run } = useAction();
  const [w, setW] = useState({ slack: data.weights.slack * 100, simplicity: data.weights.simplicity * 100, fit: data.weights.fit * 100 });
  const total = w.slack + w.simplicity + w.fit;
  const set = (k: keyof typeof w) => (e: { target: { value: string } }) => setW({ ...w, [k]: Number(e.target.value) });
  return (
    <section className="card" aria-labelledby="bobot">
      <div className="card-head">
        <div className="card-head-title">
          <h2 id="bobot">Bobot penerima tugas</h2>
          <small>Atur prioritas perhitungan agen saat mengusulkan kandidat pengalihan tugas</small>
        </div>
        <span className={total === 100 ? "pill plain" : "pill bad"}>Jumlah {num(total)}% dari 100%</span>
      </div>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          void run(() => call("settings.weights", { slack: w.slack / 100, simplicity: w.simplicity / 100, fit: w.fit / 100 }), "Bobot disimpan.");
        }}
      >
        <div className="fields">
          <Field label="Kelonggaran (%)" type="number" min={0} max={100} value={w.slack} onChange={set("slack")} />
          <Field label="Kesederhanaan (%)" type="number" min={0} max={100} value={w.simplicity} onChange={set("simplicity")} />
          <Field label="Kecocokan (%)" type="number" min={0} max={100} value={w.fit} onChange={set("fit")} />
        </div>
        <div className="actions">
          <Button type="submit" kind="primary" disabled={busy || total !== 100}>
            Simpan bobot
          </Button>
        </div>
      </form>
    </section>
  );
}

function SmtpForm({ data }: { data: Data }) {
  const { busy, run } = useAction();
  const [s, setS] = useState<Smtp>(data.smtp ?? { host: "", port: 587, username: "", from: "" });
  const [password, setPassword] = useState("");
  return (
    <section className="card" aria-labelledby="email">
      <div className="card-head">
        <div className="card-head-title">
          <h2 id="email">Email perusahaan</h2>
          <small>Pengiriman notifikasi shift, slip gaji, dan tawaran tugas</small>
        </div>
        {data.mode === "demo" && <span className="pill agent">Mode demo</span>}
      </div>
      {data.mode === "demo" ? (
        <p className="inset muted">Di mode demo, email yang disetujui disimpan sebagai berkas dan tidak pernah dikirim.</p>
      ) : (
        <form
          className="stack"
          onSubmit={(e) => {
            e.preventDefault();
            void run(() => call("settings.smtp", { config: s, password: password || null }), "Sambungan berhasil dan pengaturan disimpan.");
          }}
        >
          <div className="fields">
            <Field label="Server SMTP" value={s.host} onChange={(e) => setS({ ...s, host: e.target.value })} required />
            <Field label="Port" type="number" value={s.port} onChange={(e) => setS({ ...s, port: Number(e.target.value) })} required />
            <Field label="Nama pengguna" value={s.username} onChange={(e) => setS({ ...s, username: e.target.value })} required autoComplete="off" />
            <Field label="Kata sandi" type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder={data.smtp_has_password ? "Sudah tersimpan" : ""} autoComplete="off" />
            <Field label="Alamat pengirim" type="email" value={s.from} onChange={(e) => setS({ ...s, from: e.target.value })} required />
          </div>
          <div className="actions">
            <Button type="submit" disabled={busy}>
              {busy ? "Menguji…" : "Uji dan simpan"}
            </Button>
          </div>
        </form>
      )}
    </section>
  );
}

function Mode({ mode, folder }: { mode: string; folder: string }) {
  const { busy, run } = useAction();
  return (
    <section className="card stack" aria-labelledby="mode">
      <div className="card-head" style={{ marginBottom: 0 }}>
        <div className="card-head-title">
          <h2 id="mode">Data aplikasi</h2>
          <small>Lokasi folder penyimpanan lokal</small>
        </div>
        {mode === "demo" && <span className="pill agent">Mode demo</span>}
      </div>
      <div className="inset">
        <code>{folder}</code>
      </div>
      {mode === "demo" ? (
        <small>Data mode demo terpisah dari data perusahaan dan aman untuk dicoba.</small>
      ) : (
        <div className="actions">
          <Button disabled={busy} onClick={() => void run(() => call("setup.demo"))}>
            Buka mode demo
          </Button>
          <small>Data perusahaan tetap tersimpan dan tidak tercampur.</small>
        </div>
      )}
    </section>
  );
}
