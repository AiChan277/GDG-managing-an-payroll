import { useState } from "react";
import { call, type AppState } from "./api";
import { Button, Field, useAction } from "./ui";

export function Setup({ onDone }: { onDone: () => void }) {
  const { busy, run } = useAction();
  const [company, setCompany] = useState(false);
  const [f, setF] = useState({ name: "", email: "", username: "admin", password: "", pin: "" });
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const start = async (method: string, params: object) => {
    if (await run(() => call(method, params))) onDone();
  };
  if (!company)
    return (
      <main className="gate">
        <div>
          <h1>Mulai dari mana?</h1>
          <div className="choice">
            <h2>Coba dengan data contoh</h2>
            <p className="muted">30 pegawai rekaan, lengkap dengan presensi, tugas, dan payroll. Tidak ada email yang terkirim.</p>
            <Button kind="primary" disabled={busy} onClick={() => void start("setup.demo", {})}>
              {busy ? "Menyiapkan…" : "Buka mode demo"}
            </Button>
          </div>
          <div className="choice">
            <h2>Siapkan untuk perusahaan</h2>
            <p className="muted">Buat akun admin, lalu hubungkan basis data yang sudah ada.</p>
            <Button onClick={() => setCompany(true)}>Buat akun admin</Button>
          </div>
        </div>
      </main>
    );
  return (
    <main className="gate">
      <div>
        <h1>Akun admin pertama</h1>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void start("setup.company", f);
          }}
        >
          <Field label="Nama lengkap" value={f.name} onChange={set("name")} required autoComplete="name" />
          <Field label="Email" type="email" value={f.email} onChange={set("email")} required autoComplete="email" />
          <Field label="Nama pengguna" value={f.username} onChange={set("username")} required minLength={3} autoComplete="username" />
          <Field label="Kata sandi" type="password" value={f.password} onChange={set("password")} required minLength={8} hint="Paling sedikit 8 karakter." autoComplete="new-password" />
          <Field label="PIN" type="password" inputMode="numeric" value={f.pin} onChange={set("pin")} required pattern="[0-9]{6}" hint="6 angka. Diminta saat mengunci payroll." autoComplete="off" />
          <div className="actions">
            <Button type="submit" kind="primary" disabled={busy}>
              Buat akun
            </Button>
            <Button onClick={() => setCompany(false)}>Kembali</Button>
          </div>
        </form>
      </div>
    </main>
  );
}

export function Login({ state, onDone }: { state: AppState; onDone: () => void }) {
  const { busy, run } = useAction();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const demo = state.mode === "demo";
  const enter = async (u: string, p: string) => {
    if (await run(() => call("auth.login", { username: u, password: p }))) onDone();
  };
  return (
    <main className="gate">
      <div>
        <h1>Masuk</h1>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void enter(username, password);
          }}
        >
          <Field label="Nama pengguna" value={username} onChange={(e) => setUsername(e.target.value)} required autoFocus autoComplete="username" />
          <Field label="Kata sandi" type="password" value={password} onChange={(e) => setPassword(e.target.value)} required autoComplete="current-password" />
          <Button type="submit" kind="primary" disabled={busy}>
            Masuk
          </Button>
        </form>
        {demo && (
          <div className="choice">
            <h2>Akun demo</h2>
            <p className="muted">
              Kata sandi semua akun: {state.demo.password}. PIN admin: {state.demo.pin}.
            </p>
            <div className="actions">
              <Button disabled={busy} onClick={() => void enter("admin", state.demo.password)}>
                Masuk sebagai admin
              </Button>
              <Button disabled={busy} onClick={() => void enter("bima", state.demo.password)}>
                Masuk sebagai Bima (staf)
              </Button>
              <Button disabled={busy} onClick={() => void enter("joko", state.demo.password)}>
                Masuk sebagai Joko (atasan)
              </Button>
            </div>
          </div>
        )}
      </div>
    </main>
  );
}
