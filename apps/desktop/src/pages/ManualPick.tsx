import { useState } from "react";
import { call } from "../api";
import { Button, Dialog, Select, useAction, usePeople } from "../ui";

/** Tugas yang tidak bisa diselesaikan agen dan kembali ke admin. */
export function ManualPick({ runId, taskId, title, note }: { runId: number; taskId: number; title: string; note: string }) {
  const people = [...usePeople().values()];
  const { busy, run } = useAction();
  const [open, setOpen] = useState(false);
  const [to, setTo] = useState(people[0]?.id ?? "");
  const save = async () => {
    if (await run(() => call("task.offer", { task_id: taskId, to, run_id: runId }), "Tugas ditawarkan ke pegawai.")) setOpen(false);
  };
  return (
    <div className="decision" style={{ marginTop: 16 }}>
      <h3>{title}</h3>
      <p>{note}</p>
      <div className="actions">
        <Button kind="decide" onClick={() => setOpen(true)}>
          Pilih penerima
        </Button>
      </div>
      {open && (
        <Dialog title={`Penerima untuk ${title}`} submit="Tawarkan tugas" decide busy={busy} onClose={() => setOpen(false)} onSubmit={() => void save()}>
          <Select label="Penerima" value={to} onChange={(e) => setTo(e.target.value)}>
            {people.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}, {p.unit}
              </option>
            ))}
          </Select>
        </Dialog>
      )}
    </div>
  );
}
