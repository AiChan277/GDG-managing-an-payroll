import { useState } from "react";
import { call } from "../api";
import { Button, Field, Select, useAction } from "../ui";

export interface DbConfig {
  kind: "mysql" | "postgres" | "sqlite";
  host: string;
  port: number;
  database: string;
  user: string;
}
interface Found {
  tables: { name: string; columns: { name: string; data_type: string }[] }[];
  can_write: boolean;
  read_only_sql: string;
  fields: Record<string, { key: string; label: string; required: boolean }[]>;
  suggestions: ({ entity: string; table: string; columns: Record<string, string>; confidence: Record<string, number> } | null)[];
}
type Report = Record<string, { read: number; saved: number; rejected: { row: number; reason: string }[] }>;
const ENTITY: Record<string, string> = { employee: "Data pegawai", attendance: "Data presensi" };

export function CompanyDb({ demo, saved }: { demo: boolean; saved: DbConfig | null }) {
  const { busy, run } = useAction();
  const [c, setC] = useState<DbConfig>(saved ?? { kind: "mysql", host: "localhost", port: 3306, database: "", user: "" });
  const [password, setPassword] = useState("");
  const [found, setFound] = useState<Found>();
  const [report, setReport] = useState<Report>();
  const kind = (k: string) => setC({ ...c, kind: k as DbConfig["kind"], port: k === "postgres" ? 5432 : 3306 });
  return (
    <section className="card stack" aria-labelledby="db">
      <div className="card-head" style={{ marginBottom: 0 }}>
        <div className="card-head-title">
          <h2 id="db">Basis data perusahaan</h2>
          <small>Koneksi baca-saja untuk sinkronisasi pegawai dan presensi</small>
        </div>
      </div>
      {demo ? (
        <p className="inset muted">Tersedia setelah aplikasi disiapkan untuk perusahaan, supaya data asli tidak tercampur dengan data contoh.</p>
      ) : (
        <>
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              void run(async () => setFound(await call<Found>("company_db.connect", { config: c, password })), "Terhubung. Periksa pemetaan kolomnya.");
            }}
          >
            <div className="fields">
              <Select label="Jenis" value={c.kind} onChange={(e) => kind(e.target.value)}>
                <option value="mysql">MySQL atau MariaDB</option>
                <option value="postgres">PostgreSQL</option>
                <option value="sqlite">Berkas SQLite</option>
              </Select>
              {c.kind !== "sqlite" && <Field label="Alamat server" value={c.host} onChange={(e) => setC({ ...c, host: e.target.value })} required />}
              {c.kind !== "sqlite" && <Field label="Port" type="number" value={c.port} onChange={(e) => setC({ ...c, port: Number(e.target.value) })} required />}
              <Field label={c.kind === "sqlite" ? "Lokasi berkas" : "Nama basis data"} value={c.database} onChange={(e) => setC({ ...c, database: e.target.value })} required />
              {c.kind !== "sqlite" && <Field label="Akun" value={c.user} onChange={(e) => setC({ ...c, user: e.target.value })} required autoComplete="off" />}
              {c.kind !== "sqlite" && <Field label="Kata sandi" type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="off" />}
            </div>
            <div className="actions">
              <Button type="submit" disabled={busy}>
                {busy ? "Menghubungkan…" : "Hubungkan"}
              </Button>
              {saved && (
                <Button disabled={busy} onClick={() => void run(async () => setReport(await call<Report>("company_db.sync")), "Data selesai disalin.")}>
                  Salin data sekarang
                </Button>
              )}
            </div>
          </form>
          {found?.can_write && (
            <div className="decision" style={{ marginTop: 16 }}>
              <h3>Akun ini bisa mengubah data</h3>
              <p>Aplikasi tidak pernah menulis ke basis data perusahaan, tetapi akun baca saja lebih aman. Minta pengelola basis data menjalankan perintah ini:</p>
              <pre>{found.read_only_sql}</pre>
            </div>
          )}
          {found && Object.keys(ENTITY).map((e) => <Mapping key={e} entity={e} found={found} />)}
          {report && (
            <div style={{ marginTop: 24 }}>
              {Object.entries(report).map(([e, r]) => (
                <div key={e}>
                  <h3>{ENTITY[e]}</h3>
                  <p>
                    {r.saved} dari {r.read} baris disalin. {r.rejected.length > 0 && `${r.rejected.length} ditolak:`}
                  </p>
                  <ul>
                    {r.rejected.slice(0, 10).map((x) => (
                      <li key={x.row}>
                        Baris {x.row}: {x.reason}
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
              {!Object.keys(report).length && <p>Simpan pemetaan lebih dulu.</p>}
            </div>
          )}
        </>
      )}
    </section>
  );
}

function Mapping({ entity, found }: { entity: string; found: Found }) {
  const { busy, run } = useAction();
  const guess = found.suggestions.find((s) => s?.entity === entity);
  const sure = Object.fromEntries(Object.entries(guess?.columns ?? {}).filter(([k]) => (guess?.confidence[k] ?? 0) >= 70));
  const [table, setTable] = useState(guess?.table ?? "");
  const [columns, setColumns] = useState<Record<string, string>>(sure);
  const [sample, setSample] = useState<Record<string, string | null>[]>();
  const fields = found.fields[entity];
  const options = found.tables.find((t) => t.name === table)?.columns ?? [];
  const body = { table, entity, columns: Object.fromEntries(Object.entries(columns).filter(([, v]) => v)) };
  return (
    <div style={{ marginTop: 24 }}>
      <h3>{ENTITY[entity]}</h3>
      <p className="muted" style={{ marginBottom: 12 }}>
        Kolom yang dikenali sudah dipilihkan. Kolom yang meragukan harus kamu pilih sendiri.
      </p>
      <div className="fields">
        <Select
          label="Tabel"
          value={table}
          onChange={(e) => {
            setTable(e.target.value);
            setColumns({});
            setSample(undefined);
          }}
        >
          <option value="">Lewati data ini</option>
          {found.tables.map((t) => (
            <option key={t.name}>{t.name}</option>
          ))}
        </Select>
        {table &&
          fields.map((f) => (
            <Select key={f.key} label={f.required ? f.label : `${f.label} (opsional)`} value={columns[f.key] ?? ""} onChange={(e) => setColumns({ ...columns, [f.key]: e.target.value })}>
              <option value="">{f.required ? "Pilih kolom" : "Tidak ada"}</option>
              {options.map((c) => (
                <option key={c.name} value={c.name}>
                  {c.name} ({c.data_type})
                </option>
              ))}
            </Select>
          ))}
      </div>
      {table && (
        <div className="actions" style={{ margin: "12px 0" }}>
          <Button disabled={busy} onClick={() => void run(async () => setSample(await call("company_db.sample", body)))}>
            Lihat 5 baris contoh
          </Button>
          <Button kind="decide" disabled={busy || !sample} onClick={() => void run(() => call("company_db.save_mapping", body), "Pemetaan disimpan. Sekarang datanya bisa disalin.")}>
            Setujui pemetaan
          </Button>
          {!sample && <small>Periksa contohnya sebelum menyetujui.</small>}
        </div>
      )}
      {sample && (
        <div className="scroll">
          <table>
            <thead>
              <tr>
                {fields
                  .filter((f) => columns[f.key])
                  .map((f) => (
                    <th key={f.key}>{f.label}</th>
                  ))}
              </tr>
            </thead>
            <tbody>
              {sample.map((r, i) => (
                <tr key={i}>
                  {fields
                    .filter((f) => columns[f.key])
                    .map((f) => (
                      <td key={f.key}>{r[f.key] ?? <span className="muted">kosong</span>}</td>
                    ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
