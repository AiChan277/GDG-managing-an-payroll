import { useState } from "react";
import { call, useData, type Employee } from "../api";
import { num, rupiah } from "../format";
import { Button, Dialog, Field, Loading, Page, Select, useAction, useName } from "../ui";
import { PTKP } from "./Payroll";

const BLANK: Employee = {
  id: "",
  name: "",
  unit: "",
  position: "",
  work_type: "shift",
  supervisor_id: null,
  email: "",
  ptkp: "TK/0",
  base_wage: 0,
  fixed_allowance: 0,
  jkk_bps: 10,
  weekly_capacity: 40,
  skills: [],
  leave_quota: 12,
  active: true,
  source: "aplikasi",
};

export function People() {
  const { data, error } = useData<{ employees: Employee[]; accounts: { employee_id: string; username: string; role: string }[] }>("employee.list");
  const [edit, setEdit] = useState<Employee>();
  const [account, setAccount] = useState<Employee>();
  if (!data) return <Page title="Pegawai"><Loading error={error} /></Page>;
  const user = new Map(data.accounts.map((a) => [a.employee_id, a.username]));
  return (
    <Page
      title="Pegawai"
      tools={
        <Button kind="primary" onClick={() => setEdit(BLANK)}>
          Tambah pegawai
        </Button>
      }
    >
      <div className="scroll">
        <table>
          <thead>
            <tr>
              <th>Pegawai</th>
              <th>Unit dan jabatan</th>
              <th>Keterampilan</th>
              <th>PTKP</th>
              <th className="num">Upah tetap</th>
              <th className="num">Jam/minggu</th>
              <th>Akun</th>
              <th>
                <span className="hidden">Tindakan</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {data.employees.map((e) => (
              <tr key={e.id}>
                <td>
                  {e.name}
                  <br />
                  <small>{e.id}</small>
                </td>
                <td>
                  {e.unit}
                  <br />
                  <small>{e.position}</small>
                </td>
                <td>{e.skills.join(", ")}</td>
                <td>{e.ptkp ?? <span className="status wait">Belum diisi</span>}</td>
                <td className="num">{rupiah(e.base_wage + e.fixed_allowance)}</td>
                <td className="num">{num(e.weekly_capacity)}</td>
                <td>
                  {user.get(e.id) ?? (
                    <Button kind="quiet" aria-label={`Buat akun ${e.name}`} onClick={() => setAccount(e)}>
                      Buat akun
                    </Button>
                  )}
                </td>
                <td>
                  <Button kind="quiet" aria-label={`Ubah ${e.name}`} onClick={() => setEdit(e)}>
                    Ubah
                  </Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {edit && <Edit employee={edit} all={data.employees} onClose={() => setEdit(undefined)} />}
      {account && <Account employee={account} onClose={() => setAccount(undefined)} />}
    </Page>
  );
}

function Edit({ employee, all, onClose }: { employee: Employee; all: Employee[]; onClose: () => void }) {
  const { busy, run } = useAction();
  const name = useName();
  const [e, setE] = useState(employee);
  const [skills, setSkills] = useState(employee.skills.join(", "));
  const isNew = !employee.id;
  const text = (k: keyof Employee) => (x: { target: { value: string } }) => setE({ ...e, [k]: x.target.value });
  const number = (k: keyof Employee) => (x: { target: { value: string } }) => setE({ ...e, [k]: Number(x.target.value) });
  const save = async () => {
    const body = { ...e, skills: skills.split(",").map((s) => s.trim().toLowerCase()).filter(Boolean) };
    if (await run(() => call("employee.save", body), "Data pegawai disimpan.")) onClose();
  };
  return (
    <Dialog title={isNew ? "Tambah pegawai" : `Ubah ${employee.name}`} busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <div className="fields">
        <Field label="Kode pegawai" value={e.id} onChange={text("id")} required readOnly={!isNew} />
        <Field label="Nama" value={e.name} onChange={text("name")} required />
        <Field label="Unit" value={e.unit} onChange={text("unit")} required />
        <Field label="Jabatan" value={e.position} onChange={text("position")} />
        <Field label="Email" type="email" value={e.email} onChange={text("email")} />
        <Select label="Jenis kerja" value={e.work_type} onChange={text("work_type")}>
          <option value="shift">Shift</option>
          <option value="kantor">Kantor</option>
        </Select>
        <Select label="Atasan" value={e.supervisor_id ?? ""} onChange={(x) => setE({ ...e, supervisor_id: x.target.value || null })}>
          <option value="">Tidak ada</option>
          {all
            .filter((o) => o.id !== e.id)
            .map((o) => (
              <option key={o.id} value={o.id}>
                {name(o.id)}
              </option>
            ))}
        </Select>
        <Select label="Status PTKP" value={e.ptkp ?? ""} onChange={(x) => setE({ ...e, ptkp: x.target.value || null })}>
          <option value="">Belum diisi</option>
          {PTKP.map((p) => (
            <option key={p}>{p}</option>
          ))}
        </Select>
        <Field label="Upah pokok (Rp)" type="number" min={0} value={e.base_wage} onChange={number("base_wage")} required />
        <Field label="Tunjangan tetap (Rp)" type="number" min={0} value={e.fixed_allowance} onChange={number("fixed_allowance")} required />
        <Select label="Risiko kerja (JKK)" value={e.jkk_bps} onChange={number("jkk_bps")}>
          <option value={10}>Sangat rendah, 0,10%</option>
          <option value={40}>Rendah, 0,40%</option>
          <option value={75}>Sedang, 0,75%</option>
          <option value={113}>Tinggi, 1,13%</option>
          <option value={160}>Sangat tinggi, 1,60%</option>
        </Select>
        <Field label="Kapasitas jam per minggu" type="number" min={1} max={40} value={e.weekly_capacity} onChange={number("weekly_capacity")} required />
      </div>
      <Field label="Keterampilan" value={skills} onChange={(x) => setSkills(x.target.value)} hint="Pisahkan dengan koma. Dipakai agen untuk mencari penerima tugas." />
    </Dialog>
  );
}

function Account({ employee, onClose }: { employee: Employee; onClose: () => void }) {
  const { busy, run } = useAction();
  const [username, setUsername] = useState(employee.name.split(" ")[0].toLowerCase());
  const [password, setPassword] = useState("");
  const save = async () => {
    if (await run(() => call("account.create", { employee_id: employee.id, username, password }), "Akun dibuat. Sampaikan kata sandinya secara langsung.")) onClose();
  };
  return (
    <Dialog title={`Buat akun ${employee.name}`} submit="Buat akun" busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <Field label="Nama pengguna" value={username} onChange={(e) => setUsername(e.target.value)} required minLength={3} autoComplete="off" />
      <Field label="Kata sandi awal" type="password" value={password} onChange={(e) => setPassword(e.target.value)} required minLength={8} hint="Paling sedikit 8 karakter." autoComplete="new-password" />
    </Dialog>
  );
}
