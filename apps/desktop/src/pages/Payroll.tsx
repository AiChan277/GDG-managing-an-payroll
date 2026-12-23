import { useState } from "react";
import { call, useData, type Payslip } from "../api";
import { addMonths, fmtMonth, num, rupiah } from "../format";
import { Button, Dialog, Field, Loading, Page, Select, Status, useAction } from "../ui";
import { Fix } from "./Attendance";

interface Finding {
  severity: "blocking" | "warning";
  text: string;
  kind: string;
  date?: string;
}
interface Line {
  employee_id: string;
  name: string;
  unit: string;
  slip: Payslip | null;
  previous_gross: number | null;
  findings: Finding[];
}
interface Draft {
  period: string;
  status: string;
  final_period: boolean;
  blocked: string | null;
  lines: Line[];
  blocking: number;
  warnings: number;
}

export const PTKP = ["TK/0", "TK/1", "TK/2", "TK/3", "K/0", "K/1", "K/2", "K/3"];

export function Payroll({ today }: { today: string }) {
  const [period, setPeriod] = useState(addMonths(today.slice(0, 7), -1));
  const { data, error } = useData<Draft>("payroll.draft", { period });
  const [fix, setFix] = useState<{ line: Line; date: string }>();
  const [tax, setTax] = useState<Line>();
  const [detail, setDetail] = useState<Line>();
  const [locking, setLocking] = useState(false);
  const months = Array.from({ length: 12 }, (_, i) => addMonths(today.slice(0, 7), -i));
  const total = (f: (s: Payslip) => number) => (data?.lines ?? []).reduce((n, l) => n + (l.slip ? f(l.slip) : 0), 0);
  const issues = (data?.lines ?? []).flatMap((l) => l.findings.map((f) => ({ l, f }))).sort((a, b) => a.f.severity.localeCompare(b.f.severity));
  const ready = data && data.status === "draf" && !data.blocked && data.blocking === 0;
  return (
    <Page
      title="Cek payroll"
      tools={
        ready && (
          <Button kind="decide" onClick={() => setLocking(true)}>
            Kunci dan terbitkan slip
          </Button>
        )
      }
    >
      <div className="filters">
        <Select label="Periode" value={period} onChange={(e) => setPeriod(e.target.value)}>
          {months.map((m) => (
            <option key={m} value={m}>
              {fmtMonth(m)}
            </option>
          ))}
        </Select>
        {data && (
          <p>
            Status: <Status value={data.status} />
          </p>
        )}
      </div>
      {!data ? (
        <Loading error={error} />
      ) : (
        <>
          {data.blocked && <p className="empty">{data.blocked}</p>}
          {data.final_period && data.status === "draf" && <p className="empty">Desember adalah masa pajak terakhir. PPh 21 dihitung ulang untuk setahun, jadi jumlahnya bisa berbeda jauh atau negatif.</p>}
          {issues.length > 0 && (
            <section aria-labelledby="kejanggalan">
              <div className="section-head">
                <h2 id="kejanggalan">Kejanggalan</h2>
                <small>
                  {data.blocking} harus diperbaiki, {data.warnings} perlu dibaca
                </small>
              </div>
              <ul className="list">
                {issues.map(({ l, f }, i) => (
                  <li key={i}>
                    <div className="row">
                      <div>
                        <h3>{l.name}</h3>
                        <p>{f.text}</p>
                      </div>
                      <div className="actions">
                        <span className={f.severity === "blocking" ? "status wait" : "muted"}>{f.severity === "blocking" ? "Harus diperbaiki" : "Peringatan"}</span>
                        {f.kind === "overtime_without_attendance" && <Button onClick={() => setFix({ line: l, date: f.date! })}>Koreksi presensi</Button>}
                        {f.kind === "missing_tax_status" && <Button onClick={() => setTax(l)}>Isi status PTKP</Button>}
                      </div>
                    </div>
                  </li>
                ))}
              </ul>
            </section>
          )}
          {data.lines.length > 0 && (
            <section aria-labelledby="rincian">
              <div className="section-head">
                <h2 id="rincian">Rincian per pegawai</h2>
                <small>
                  Total diterima {rupiah(total((s) => s.net_pay))}, biaya perusahaan {rupiah(total((s) => s.employer_cost))}
                </small>
              </div>
              <div className="scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Pegawai</th>
                      <th>Unit</th>
                      <th className="num">Upah tetap</th>
                      <th className="num">Lembur</th>
                      <th className="num">BPJS</th>
                      <th className="num">PPh 21</th>
                      <th className="num">Diterima</th>
                      <th>
                        <span className="hidden">Tindakan</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.lines.map((l) => (
                      <tr key={l.employee_id}>
                        <td>{l.name}</td>
                        <td>{l.unit}</td>
                        {l.slip ? (
                          <>
                            <td className="num">{rupiah(l.slip.base_wage + l.slip.fixed_allowance)}</td>
                            <td className="num">{rupiah(l.slip.overtime_pay)}</td>
                            <td className="num">{rupiah(l.slip.jht + l.slip.jp + l.slip.health)}</td>
                            <td className="num">{rupiah(l.slip.tax)}</td>
                            <td className="num">
                              <strong>{rupiah(l.slip.net_pay)}</strong>
                            </td>
                          </>
                        ) : (
                          <td colSpan={5} className="muted">
                            Belum bisa dihitung
                          </td>
                        )}
                        <td>
                          {l.slip && (
                            <Button kind="quiet" aria-label={`Rincian ${l.name}`} onClick={() => setDetail(l)}>
                              Rincian
                            </Button>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>
          )}
        </>
      )}
      {fix && <Fix entry={{ employee_id: fix.line.employee_id, name: fix.line.name, date: fix.date, clock_in: null, clock_out: null }} onClose={() => setFix(undefined)} />}
      {tax && <TaxStatus line={tax} onClose={() => setTax(undefined)} />}
      {detail && (
        <Dialog title={`${detail.name}, ${fmtMonth(period)}`} onClose={() => setDetail(undefined)}>
          <SlipTable slip={detail.slip!} />
        </Dialog>
      )}
      {locking && data && <Lock period={period} people={data.lines.length} total={total((s) => s.net_pay)} onClose={() => setLocking(false)} />}
    </Page>
  );
}

export function SlipTable({ slip: s }: { slip: Payslip }) {
  const rows: [string, number, boolean?][] = [
    ["Upah pokok", s.base_wage],
    ["Tunjangan tetap", s.fixed_allowance],
    [`Lembur ${num(s.overtime_minutes / 60)} jam`, s.overtime_pay],
    ["Jumlah pendapatan", s.gross_pay, true],
    ["Jaminan Hari Tua", -s.jht],
    ["Jaminan Pensiun", -s.jp],
    ["BPJS Kesehatan", -s.health],
    [s.tax_final_period ? "PPh 21, hitung ulang setahun" : "PPh 21", -s.tax],
    ...(s.other_deductions ? ([["Potongan lain", -s.other_deductions]] as [string, number][]) : []),
    ["Gaji diterima", s.net_pay, true],
  ];
  return (
    <table>
      <tbody>
        {rows.map(([k, v, strong]) => (
          <tr key={k}>
            <td>{strong ? <strong>{k}</strong> : k}</td>
            <td className="num">{strong ? <strong>{rupiah(v)}</strong> : rupiah(v)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function TaxStatus({ line, onClose }: { line: Line; onClose: () => void }) {
  const { busy, run } = useAction();
  const [ptkp, setPtkp] = useState("TK/0");
  const save = async () => {
    if (await run(() => call("payroll.set_ptkp", { employee_id: line.employee_id, ptkp }), "Status PTKP disimpan.")) onClose();
  };
  return (
    <Dialog title={`Status PTKP ${line.name}`} busy={busy} onClose={onClose} onSubmit={() => void save()}>
      <Select label="Status" value={ptkp} onChange={(e) => setPtkp(e.target.value)} hint="TK berarti tidak kawin, K berarti kawin. Angka di belakangnya adalah jumlah tanggungan.">
        {PTKP.map((p) => (
          <option key={p}>{p}</option>
        ))}
      </Select>
    </Dialog>
  );
}

function Lock({ period, people, total, onClose }: { period: string; people: number; total: number; onClose: () => void }) {
  const { busy, run } = useAction();
  const [pin, setPin] = useState("");
  const lock = async () => {
    if (await run(() => call("payroll.lock", { period, pin }), `Payroll ${fmtMonth(period)} dikunci dan slip diterbitkan.`)) onClose();
  };
  return (
    <Dialog title={`Kunci payroll ${fmtMonth(period)}`} submit="Kunci dan terbitkan" decide busy={busy} onClose={onClose} onSubmit={() => void lock()}>
      <p>
        {people} slip gaji akan terbit dengan total {rupiah(total)}. Setelah dikunci, angkanya tidak bisa diubah lagi.
      </p>
      <Field label="PIN admin" type="password" inputMode="numeric" autoComplete="off" value={pin} onChange={(e) => setPin(e.target.value)} required autoFocus />
    </Dialog>
  );
}
