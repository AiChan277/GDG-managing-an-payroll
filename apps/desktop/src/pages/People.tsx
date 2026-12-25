import { useId, useMemo, useState } from "react";
import { call, useData, type Employee } from "../api";
import { num, rupiah } from "../format";
import { Button, Dialog, Field, Loading, Page, Select, useAction } from "../ui";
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

interface UnitGroup {
  unit: string;
  members: Employee[];
  leaders: Employee[];
  leaderIds: Set<string>;
  externalLeader: Employee | null;
  inUnitReports: Map<string, number>;
  otherUnitReports: Map<string, number>;
}

function groupByUnit(employees: Employee[]): UnitGroup[] {
  const byId = new Map(employees.map((e) => [e.id, e]));
  const buckets = new Map<string, Employee[]>();
  for (const e of employees) {
    const key = e.unit.trim() || "Tanpa unit";
    const list = buckets.get(key);
    if (list) list.push(e);
    else buckets.set(key, [e]);
  }

  return [...buckets.entries()]
    .sort(([a], [b]) => a.localeCompare(b, "id"))
    .map(([unit, list]) => {
      const memberIds = new Set(list.map((e) => e.id));
      const inUnitReports = new Map<string, number>();
      const otherUnitReports = new Map<string, number>();

      for (const m of list) {
        if (m.supervisor_id && m.supervisor_id !== m.id && memberIds.has(m.supervisor_id)) {
          inUnitReports.set(m.supervisor_id, (inUnitReports.get(m.supervisor_id) ?? 0) + 1);
        }
      }
      for (const e of employees) {
        if (!memberIds.has(e.id) && e.supervisor_id && memberIds.has(e.supervisor_id)) {
          otherUnitReports.set(e.supervisor_id, (otherUnitReports.get(e.supervisor_id) ?? 0) + 1);
        }
      }

      let leaders = list.filter((m) => (inUnitReports.get(m.id) ?? 0) > 0 && (!m.supervisor_id || !memberIds.has(m.supervisor_id)));
      if (leaders.length === 0) {
        const max = Math.max(0, ...list.map((m) => inUnitReports.get(m.id) ?? 0));
        if (max > 0) leaders = list.filter((m) => (inUnitReports.get(m.id) ?? 0) === max);
      }
      leaders.sort((a, b) => (inUnitReports.get(b.id) ?? 0) - (inUnitReports.get(a.id) ?? 0) || a.id.localeCompare(b.id, "id"));

      const leaderIds = new Set(leaders.map((l) => l.id));

      let externalLeader: Employee | null = null;
      if (leaders.length === 0) {
        const extCounts = new Map<string, number>();
        for (const m of list) {
          if (m.supervisor_id && !memberIds.has(m.supervisor_id) && byId.has(m.supervisor_id)) {
            extCounts.set(m.supervisor_id, (extCounts.get(m.supervisor_id) ?? 0) + 1);
          }
        }
        const ranked = [...extCounts.entries()].sort((a, b) => b[1] - a[1]);
        if (ranked.length > 0 && (ranked.length === 1 || ranked[0][1] > ranked[1][1])) {
          externalLeader = byId.get(ranked[0][0]) ?? null;
        }
      }

      const rank = (m: Employee) => (leaderIds.has(m.id) ? 0 : (inUnitReports.get(m.id) ?? 0) > 0 ? 1 : 2);
      const members = [...list].sort(
        (a, b) => rank(a) - rank(b) || (inUnitReports.get(b.id) ?? 0) - (inUnitReports.get(a.id) ?? 0) || a.id.localeCompare(b.id, "id"),
      );

      return { unit, members, leaders, leaderIds, externalLeader, inUnitReports, otherUnitReports };
    });
}

function roleDetail(e: Employee, group: UnitGroup, byId: Map<string, Employee>): string | null {
  const inUnit = group.inUnitReports.get(e.id) ?? 0;
  const otherUnits = group.otherUnitReports.get(e.id) ?? 0;
  const supervisor = e.supervisor_id ? byId.get(e.supervisor_id) : undefined;

  if (group.leaderIds.has(e.id)) {
    const parts = [`Membawahi ${inUnit} anggota`];
    if (otherUnits > 0) parts.push(`${otherUnits} pemimpin unit lain`);
    return parts.join(", ");
  }
  if (inUnit > 0) {
    return supervisor ? `Membawahi ${inUnit} anggota, atasan ${supervisor.name}` : `Membawahi ${inUnit} anggota`;
  }
  if (supervisor) {
    const soleLeader = group.leaders.length === 1 ? group.leaders[0].id : group.externalLeader?.id;
    if (supervisor.id !== soleLeader) return `Atasan: ${supervisor.name}`;
    return null;
  }
  return "Atasan belum diatur";
}

export function People() {
  const { data, error } = useData<{ employees: Employee[]; accounts: { employee_id: string; username: string; role: string }[] }>("employee.list");
  const [selectedUnit, setSelectedUnit] = useState("");
  const [edit, setEdit] = useState<Employee>();
  const [account, setAccount] = useState<Employee>();
  const [leaderGroup, setLeaderGroup] = useState<UnitGroup>();

  const employees = data?.employees ?? [];
  const byId = useMemo(() => new Map(employees.map((e) => [e.id, e])), [employees]);
  const groups = useMemo(() => groupByUnit(employees), [employees]);
  const units = useMemo(() => groups.map((g) => g.unit), [groups]);

  if (!data)
    return (
      <Page title="Pegawai">
        <div className="card">
          <Loading error={error} />
        </div>
      </Page>
    );

  const user = new Map(data.accounts.map((a) => [a.employee_id, a.username]));
  const activeUnit = selectedUnit && groups.some((g) => g.unit === selectedUnit) ? selectedUnit : "";
  const visible = activeUnit ? groups.filter((g) => g.unit === activeUnit) : groups;

  return (
    <Page
      title="Pegawai"
      tools={
        <Button kind="primary" onClick={() => setEdit(BLANK)}>
          Tambah pegawai
        </Button>
      }
    >
      {employees.length === 0 ? (
        <div className="card">
          <p className="empty">Belum ada data pegawai. Tambahkan pegawai pertama untuk mulai membentuk tim.</p>
        </div>
      ) : (
        <>
          <section className="card card-tight" aria-label="Saringan tim atau unit">
            <div className="unit-tabs" role="group" aria-label="Saring menurut tim atau unit">
              <button type="button" className="unit-tab" aria-pressed={activeUnit === ""} onClick={() => setSelectedUnit("")}>
                Semua tim <span className="tab-count">{employees.length}</span>
              </button>
              {groups.map((g) => (
                <button key={g.unit} type="button" className="unit-tab" aria-pressed={activeUnit === g.unit} onClick={() => setSelectedUnit(g.unit)}>
                  {g.unit} <span className="tab-count">{g.members.length}</span>
                </button>
              ))}
            </div>
          </section>

          {visible.map((g) => {
            const headingId = `unit-${g.unit.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
            const primaryLeader = g.leaders[0] ?? g.externalLeader;
            return (
              <section key={g.unit} className="card unit-group" aria-labelledby={headingId}>
                <div className="unit-card-head">
                  <div className="unit-title">
                    <h2 id={headingId}>{g.unit}</h2>
                    <small>{g.members.length} pegawai</small>
                  </div>
                  <div className="actions">
                    {g.members.length >= 2 && (
                      <Button onClick={() => setLeaderGroup(g)}>Atur pemimpin</Button>
                    )}
                    <Button onClick={() => setEdit({ ...BLANK, unit: g.unit, supervisor_id: primaryLeader?.id ?? null })}>
                      Tambah ke {g.unit}
                    </Button>
                  </div>
                </div>
                <div className="inset unit-lead">
                  <span className="lead-kicker">Pemimpin tim</span>
                  {g.leaders.length > 0 ? (
                    <div className="lead-list">
                      {g.leaders.map((l) => {
                        const boss = l.supervisor_id ? byId.get(l.supervisor_id) : undefined;
                        return (
                          <span key={l.id} className="lead-item">
                            <strong>{l.name}</strong>
                            {l.position && <span className="muted">, {l.position}</span>}
                            <small> ({l.id})</small>
                            {boss && <small> · Melapor ke {boss.name}</small>}
                          </span>
                        );
                      })}
                    </div>
                  ) : g.externalLeader ? (
                    <span className="lead-item">
                      <strong>{g.externalLeader.name}</strong>
                      <span className="muted">
                        {g.externalLeader.position ? `, ${g.externalLeader.position}` : ""} (unit {g.externalLeader.unit})
                      </span>
                    </span>
                  ) : (
                    <span className="muted">Belum ditentukan</span>
                  )}
                </div>

                <div className="scroll">
                  <table className="unit-table">
                    <thead>
                      <tr>
                        <th>Pegawai</th>
                        <th>Jabatan</th>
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
                      {g.members.map((e) => {
                        const isLead = g.leaderIds.has(e.id);
                        const detail = roleDetail(e, g, byId);
                        return (
                          <tr key={e.id} className={isLead ? "lead-row" : undefined}>
                            <td>
                              <div className="person-cell">
                                <div className="person-name">
                                  {isLead ? <strong>{e.name}</strong> : e.name}
                                  {isLead && <span className="lead-tag">Pemimpin tim</span>}
                                </div>
                                <small>{e.id}</small>
                              </div>
                            </td>
                            <td>
                              {e.position || "-"}
                              {detail && (
                                <>
                                  <br />
                                  <small>{detail}</small>
                                </>
                              )}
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
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              </section>
            );
          })}
        </>
      )}

      {edit && <Edit employee={edit} all={employees} units={units} onClose={() => setEdit(undefined)} />}
      {account && <Account employee={account} onClose={() => setAccount(undefined)} />}
      {leaderGroup && <SetLeader group={leaderGroup} all={employees} onClose={() => setLeaderGroup(undefined)} />}
    </Page>
  );
}

function Edit({ employee, all, units, onClose }: { employee: Employee; all: Employee[]; units: string[]; onClose: () => void }) {
  const { busy, run } = useAction();
  const unitListId = useId();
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
        <Field label="Unit" list={unitListId} value={e.unit} onChange={text("unit")} required />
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
                {o.name}, {o.unit}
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
      <datalist id={unitListId}>
        {units.map((u) => (
          <option key={u} value={u} />
        ))}
      </datalist>
      <Field label="Keterampilan" value={skills} onChange={(x) => setSkills(x.target.value)} hint="Pisahkan dengan koma. Dipakai agen untuk mencari penerima tugas." />
    </Dialog>
  );
}

function SetLeader({ group, all, onClose }: { group: UnitGroup; all: Employee[]; onClose: () => void }) {
  const { busy, run } = useAction();
  const currentLead = group.leaders[0];
  const [leaderId, setLeaderId] = useState(currentLead?.id ?? group.members[0]?.id ?? "");
  const [bossId, setBossId] = useState(currentLead?.supervisor_id ?? group.externalLeader?.id ?? "");
  const memberIds = new Set(group.members.map((m) => m.id));
  const externalPeople = all.filter((o) => !memberIds.has(o.id));

  const save = async () => {
    const chosen = group.members.find((m) => m.id === leaderId);
    if (!chosen) return;
    const nextBoss = bossId || null;
    const oldLeaderIds = group.leaderIds;

    const updates: Employee[] = [];
    if (chosen.supervisor_id !== nextBoss) {
      updates.push({ ...chosen, supervisor_id: nextBoss });
    }
    for (const m of group.members) {
      if (m.id === chosen.id) continue;
      const shouldFollow = oldLeaderIds.size === 0 || !m.supervisor_id || oldLeaderIds.has(m.supervisor_id) || oldLeaderIds.has(m.id);
      if (shouldFollow && m.supervisor_id !== chosen.id) {
        updates.push({ ...m, supervisor_id: chosen.id });
      }
    }

    if (updates.length === 0) {
      onClose();
      return;
    }

    const ok = await run(async () => {
      for (const emp of updates) {
        await call("employee.save", emp);
      }
    }, `Pemimpin tim ${group.unit} diperbarui.`);
    if (ok) onClose();
  };

  return (
    <Dialog title={`Pemimpin tim ${group.unit}`} submit="Simpan pemimpin" busy={busy || !leaderId} onClose={onClose} onSubmit={() => void save()}>
      <p className="muted">
        Anggota tim {group.unit} yang belum punya atasan atau melapor ke pemimpin sebelumnya akan diarahkan ke pemimpin yang dipilih.
      </p>
      <Select label="Pemimpin tim" value={leaderId} onChange={(e) => setLeaderId(e.target.value)}>
        {group.members.map((m) => (
          <option key={m.id} value={m.id}>
            {m.name}
            {m.position ? `, ${m.position}` : ""} ({m.id})
          </option>
        ))}
      </Select>
      <Select
        label="Atasan dari pemimpin tim"
        value={bossId}
        onChange={(e) => setBossId(e.target.value)}
        hint="Kosongkan bila pemimpin tim ini berada di tingkat paling atas."
      >
        <option value="">Tidak ada</option>
        {externalPeople.map((o) => (
          <option key={o.id} value={o.id}>
            {o.name}, {o.unit}
          </option>
        ))}
      </Select>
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
