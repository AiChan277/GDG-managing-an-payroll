import { useState } from "react";
import { call, showWindow, useData, type Entry } from "../api";
import type { PageId } from "../Admin";
import { fmtDay, fmtTime, num, place, shortRupiah } from "../format";
import { Button, Loading, Page, Segmented, Status, useAction } from "../ui";

type Span = "day" | "week" | "month" | "quarter";
interface Data {
  from: string;
  to: string;
  previous_from: string;
  previous_to: string;
  metrics: { metric: string; value: number | null; previous: number | null }[];
  attendance: Record<string, number>;
  entries: Entry[];
  advice: { title: string; reason: string; source: string; page: PageId; action: string }[];
  updated: string;
}

const METRIC: Record<string, { name: string; unit: "%" | "jam" | "Rp"; goodUp: boolean | null }> = {
  attendance_rate: { name: "Kehadiran", unit: "%", goodUp: true },
  punctuality_rate: { name: "Tepat waktu", unit: "%", goodUp: true },
  tasks_on_time_rate: { name: "Tugas tepat waktu", unit: "%", goodUp: true },
  overtime_hours: { name: "Lembur", unit: "jam", goodUp: null },
  payroll_cost: { name: "Perkiraan biaya upah", unit: "Rp", goodUp: null },
};
const show = (v: number | null, unit: string) => (v === null ? "Belum ada" : unit === "%" ? `${num(v)}%` : unit === "Rp" ? shortRupiah(v) : `${num(v)} jam`);

function change(value: number | null, previous: number | null, unit: string) {
  if (value === null || previous === null) return "Tidak ada pembanding";
  const d = value - previous;
  if (Math.abs(d) < 0.05) return "Sama dengan sebelumnya";
  const size = unit === "%" ? `${num(Math.abs(d))} poin` : unit === "Rp" ? shortRupiah(Math.abs(d)) : `${num(Math.abs(d))} jam`;
  return `${d > 0 ? "Naik" : "Turun"} ${size}`;
}

export function Summary({ demo, go }: { demo: boolean; go: (p: PageId) => void }) {
  const [span, setSpan] = useState<Span>("week");
  const { data, error } = useData<Data>("summary", { span });
  const { busy, run } = useAction();
  const pick = (
    <Segmented<Span>
      name="Cakupan performa"
      value={span}
      onChange={setSpan}
      options={[
        ["day", "Hari"],
        ["week", "Minggu"],
        ["month", "Bulan"],
        ["quarter", "Kuartal"],
      ]}
    />
  );
  if (!data)
    return (
      <Page title="Ringkasan" tools={pick}>
        <div className="card">
          <Loading error={error} />
        </div>
      </Page>
    );
  const attention = data.entries.filter((e) => e.status !== "hadir");
  const range = data.from === data.to ? fmtDay(data.to) : `${fmtDay(data.from)} sampai ${fmtDay(data.to)}`;
  const before = data.previous_from === data.previous_to ? fmtDay(data.previous_to) : `${fmtDay(data.previous_from)} sampai ${fmtDay(data.previous_to)}`;
  const totalScheduled = data.entries.length;

  return (
    <Page title="Ringkasan" tools={pick}>
      {demo && (
        <div className="card card-tight demo-bar">
          <div className="demo-bar-text">
            <span className="pill agent">Mode demo</span>
            <p>Coba alur utamanya: buat Rani izin mendadak, setujui, lalu jawab tugasnya sebagai Bima.</p>
          </div>
          <div className="actions">
            <Button
              kind="primary"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  await call("demo.simulate_leave");
                  go("persetujuan");
                }, "Rani mengajukan izin sakit untuk hari ini dan besok.")
              }
            >
              Simulasikan izin mendadak
            </Button>
            <Button onClick={() => void run(() => showWindow("staff", "bima"))}>Buka jendela Bima</Button>
          </div>
        </div>
      )}

      <section className="card" aria-labelledby="performa">
        <div className="card-head">
          <div className="card-head-title">
            <h2 id="performa">Performa perusahaan</h2>
            <small>
              {range}, dibandingkan dengan {before}
            </small>
          </div>
        </div>
        <dl className="figures">
          {data.metrics.map((m) => {
            const info = METRIC[m.metric];
            return (
              <div key={m.metric}>
                <dt>{info.name}</dt>
                <dd>
                  {show(m.value, info.unit)}
                  <small>{change(m.value, m.previous, info.unit)}</small>
                </dd>
              </div>
            );
          })}
        </dl>
      </section>

      <div className="split">
        <section className="card" aria-labelledby="hadir">
          <div className="card-head">
            <div className="card-head-title">
              <h2 id="hadir">Presensi hari ini</h2>
              <small>
                Diperbarui {fmtTime(data.updated)}
                {totalScheduled > 0 ? ` · Total ${totalScheduled} pegawai terjadwal` : ""}
              </small>
            </div>
            <Button kind="quiet" onClick={() => go("presensi")}>
              Buka log presensi
            </Button>
          </div>
          <dl className="inset tally-grid">
            {(["hadir", "terlambat", "izin", "belum_hadir"] as const).map((k) => (
              <div key={k}>
                <dt>{{ hadir: "Hadir tepat waktu", terlambat: "Terlambat", izin: "Izin atau cuti", belum_hadir: "Belum hadir" }[k]}</dt>
                <dd className={k === "terlambat" && data.attendance[k] > 0 ? "bad-text" : k === "belum_hadir" && data.attendance[k] > 0 ? "wait-text" : undefined}>
                  {data.attendance[k]}
                </dd>
              </div>
            ))}
          </dl>
          {attention.length > 0 && (
            <div className="stack">
              <h3>Perlu dilihat</h3>
              <div className="scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Pegawai</th>
                      <th>Unit dan shift</th>
                      <th>Status</th>
                      <th className="num">Masuk</th>
                    </tr>
                  </thead>
                  <tbody>
                    {attention.map((e) => (
                      <tr key={e.employee_id}>
                        <td>{e.name}</td>
                        <td className="muted">{place(e.unit, e.shift)}</td>
                        <td>
                          <Status value={e.status} />
                        </td>
                        <td className="num">{fmtTime(e.clock_in) || "-"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </section>

        <section className="card" aria-labelledby="saran">
          <div className="card-head">
            <div className="card-head-title">
              <h2 id="saran">Rekomendasi agen hari ini</h2>
              <small>Temuan otomatis dari data presensi dan payroll</small>
            </div>
            <span className="pill agent">Agen HR</span>
          </div>
          {data.advice.length === 0 ? (
            <p className="empty">Tidak ada yang perlu ditindaklanjuti hari ini.</p>
          ) : (
            <ul className="list">
              {data.advice.map((a) => (
                <li key={a.title}>
                  <h3>{a.title}</h3>
                  <p className="muted">{a.reason}</p>
                  <div className="row">
                    <small>Sumber: {a.source.toLowerCase()}</small>
                    <Button kind="agent" onClick={() => go(a.page)}>
                      {a.action}
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </Page>
  );
}
