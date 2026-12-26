import { useState } from "react";
import { call, useData, type Approval, type AppState, type Leave } from "./api";
import { Approvals } from "./pages/Approvals";
import { Schedule } from "./pages/Schedule";
import { Tasks } from "./pages/Tasks";
import { Staff } from "./Staff";
import { Button, useAction } from "./ui";

export type ManagerPageId = "beranda" | "persetujuan" | "shift" | "tugas";
const PAGES: [ManagerPageId, string][] = [
  ["beranda", "Tim & Saya"],
  ["persetujuan", "Persetujuan"],
  ["shift", "Shift"],
  ["tugas", "Tugas"],
];

export function Manager({ state, onLeave }: { state: AppState; onLeave: () => void }) {
  const [page, setPage] = useState<ManagerPageId>("beranda");
  const { run } = useAction();
  const approvals = useData<{ waiting: Approval[] }>("approval.list");
  const leaves = useData<{ leave: Leave }[]>("leave.list");
  const waiting =
    (approvals.data?.waiting.length ?? 0) + (leaves.data?.filter((l) => l.leave.status === "menunggu").length ?? 0);
  const go = (p: ManagerPageId) => {
    setPage(p);
    scrollTo(0, 0);
  };
  const me = state.session!;
  const today = state.today;
  const view = {
    beranda: <Staff state={state} onLeave={onLeave} embedded />,
    persetujuan: <Approvals />,
    shift: <Schedule today={today} fixedUnit={me.unit} />,
    tugas: <Tasks today={today} fixedUnit={me.unit} />,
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
            <p>{me.name}</p>
            <small>
              Atasan {me.unit}
              {state.mode === "demo" ? ", mode demo" : ""}
            </small>
          </div>
        </div>
        <nav aria-label="Halaman">
          {PAGES.map(([id, text]) => (
            <button key={id} type="button" aria-current={page === id ? "page" : undefined} onClick={() => go(id)}>
              {text}
              {id === "persetujuan" && !!waiting && (
                <span className="count">
                  {waiting}
                  <span className="hidden"> menunggu</span>
                </span>
              )}
            </button>
          ))}
        </nav>
        <div className="foot">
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
