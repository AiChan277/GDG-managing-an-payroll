import { useState } from "react";
import { call, showWindow, useData, type AppState } from "./api";
import { Attendance } from "./pages/Attendance";
import { Approvals } from "./pages/Approvals";
import { Logs } from "./pages/Logs";
import { Payroll } from "./pages/Payroll";
import { People } from "./pages/People";
import { Schedule } from "./pages/Schedule";
import { Settings } from "./pages/Settings";
import { Summary } from "./pages/Summary";
import { Tasks } from "./pages/Tasks";
import { Button, useAction } from "./ui";

export type PageId = "ringkasan" | "persetujuan" | "presensi" | "payroll" | "shift" | "tugas" | "pegawai" | "agen" | "pengaturan";
const PAGES: [PageId, string][] = [
  ["ringkasan", "Ringkasan"],
  ["persetujuan", "Persetujuan"],
  ["presensi", "Log presensi"],
  ["payroll", "Cek payroll"],
  ["shift", "Shift"],
  ["tugas", "Tugas"],
  ["pegawai", "Pegawai"],
  ["agen", "Log agen"],
  ["pengaturan", "Pengaturan"],
];

export function Admin({ state, onLeave }: { state: AppState; onLeave: () => void }) {
  const [page, setPage] = useState<PageId>("ringkasan");
  const { run } = useAction();
  const { data } = useData<{ waiting: number }>("summary", { span: "day" });
  const go = (p: PageId) => {
    setPage(p);
    scrollTo(0, 0);
  };
  const today = state.today;
  const view = {
    ringkasan: <Summary demo={state.mode === "demo"} go={go} />,
    persetujuan: <Approvals />,
    presensi: <Attendance today={today} />,
    payroll: <Payroll today={today} />,
    shift: <Schedule today={today} />,
    tugas: <Tasks today={today} />,
    pegawai: <People />,
    agen: <Logs />,
    pengaturan: <Settings />,
  }[page];
  return (
    <div className="shell">
      <aside className="side">
        <div className="who">
          <div className="brand">
            <span className="brand-mark" aria-hidden="true">
              H
            </span>
            <span className="brand-name">HRIS Agen</span>
          </div>
          <div className="who-meta">
            <p>{state.session!.name}</p>
            <small>{state.mode === "demo" ? "Admin HR, mode demo" : "Admin HR"}</small>
          </div>
        </div>
        <nav aria-label="Halaman">
          {PAGES.map(([id, text]) => (
            <button key={id} type="button" aria-current={page === id ? "page" : undefined} onClick={() => go(id)}>
              {text}
              {id === "persetujuan" && !!data?.waiting && (
                <span className="count">
                  {data.waiting}
                  <span className="hidden"> menunggu</span>
                </span>
              )}
            </button>
          ))}
        </nav>
        <div className="foot">
          <Button kind="agent" onClick={() => void run(() => showWindow("float"))}>
            Tanya agen
          </Button>
          <small>Ctrl + Shift + Spasi</small>
          <Button
            kind="quiet"
            className="logout"
            onClick={() =>
              void run(async () => {
                await call("auth.logout");
                onLeave();
              })
            }
          >
            Keluar
          </Button>
        </div>
      </aside>
      {view}
    </div>
  );
}
