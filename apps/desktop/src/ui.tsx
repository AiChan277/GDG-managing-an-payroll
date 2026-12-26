import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type FormEvent,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from "react";
import { useData, type Profile } from "./api";
import { label, tone } from "./format";

/* Nama pegawai: data dari Host memakai kode, layar menampilkan namanya. */
const Names = createContext<Map<string, Profile>>(new Map());
export function Directory({ children }: { children: ReactNode }) {
  const { data } = useData<Profile[]>("directory");
  const map = useMemo(() => new Map((data ?? []).map((p) => [p.id, p])), [data]);
  return <Names.Provider value={map}>{children}</Names.Provider>;
}
export const usePeople = () => useContext(Names);
export function useName() {
  const map = usePeople();
  return useCallback((id: string) => map.get(id)?.name ?? id, [map]);
}

/* Pemberitahuan singkat setelah aksi. */
type Notice = { id: number; text: string; bad: boolean };
const Say = createContext<(text: string, bad?: boolean) => void>(() => {});
export function Notices({ children }: { children: ReactNode }) {
  const [list, setList] = useState<Notice[]>([]);
  const next = useRef(0);
  const say = useCallback((text: string, bad = false) => {
    const id = ++next.current;
    setList([{ id, text, bad }]);
    setTimeout(() => setList((l) => l.filter((n) => n.id !== id)), bad ? 9000 : 5000);
  }, []);
  return (
    <Say.Provider value={say}>
      {children}
      <div className="notices" role="status" aria-live="polite">
        {list.map((n) => (
          <p key={n.id} className={n.bad ? "notice bad" : "notice"}>
            {n.text}
          </p>
        ))}
      </div>
    </Say.Provider>
  );
}
export const useSay = () => useContext(Say);

/** Menjalankan aksi, mencegah klik ganda, dan menampilkan hasil atau galatnya. */
export function useAction() {
  const say = useSay();
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const run = useCallback(
    async <T,>(work: () => Promise<T>, done?: string | ((v: T) => string | undefined)) => {
      if (running.current) return undefined;
      running.current = true;
      setBusy(true);
      try {
        const value = await work();
        const text = typeof done === "function" ? done(value) : done;
        if (text) say(text);
        return { value };
      } catch (e) {
        say(String(e), true);
        return undefined;
      } finally {
        running.current = false;
        setBusy(false);
      }
    },
    [say],
  );
  return { busy, run };
}

export function Button({ kind = "plain", ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { kind?: "plain" | "decide" | "primary" | "agent" | "quiet" }) {
  return <button type="button" {...rest} className={`btn ${kind} ${rest.className ?? ""}`} />;
}

export function Status({ value }: { value: string }) {
  return <span className={`status ${tone(value)}`}>{label(value)}</span>;
}

type Labelled = { label: string; hint?: string };
export function Field({ label: text, hint, ...rest }: Labelled & InputHTMLAttributes<HTMLInputElement>) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{text}</label>
      <input id={id} aria-describedby={hint ? `${id}-h` : undefined} {...rest} />
      {hint && <small id={`${id}-h`}>{hint}</small>}
    </div>
  );
}
export function Select({ label: text, hint, children, ...rest }: Labelled & SelectHTMLAttributes<HTMLSelectElement>) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{text}</label>
      <select id={id} {...rest}>
        {children}
      </select>
      {hint && <small>{hint}</small>}
    </div>
  );
}
export function Area({ label: text, hint, ...rest }: Labelled & TextareaHTMLAttributes<HTMLTextAreaElement>) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{text}</label>
      <textarea id={id} rows={3} {...rest} />
      {hint && <small>{hint}</small>}
    </div>
  );
}

/** Dialog bawaan peramban: fokus terkunci di dalamnya dan Esc menutupnya. */
export function Dialog({
  title,
  onClose,
  onSubmit,
  submit,
  busy,
  decide,
  children,
}: {
  title: string;
  onClose: () => void;
  onSubmit?: () => void;
  submit?: string;
  busy?: boolean;
  decide?: boolean;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
  }, []);
  const send = (e: FormEvent) => {
    e.preventDefault();
    onSubmit?.();
  };
  return (
    <dialog ref={ref} aria-labelledby={id} onClose={onClose}>
      <form onSubmit={send}>
        <h2 id={id}>{title}</h2>
        {children}
        <div className="actions end">
          <Button onClick={() => ref.current?.close()}>{onSubmit ? "Batal" : "Tutup"}</Button>
          {onSubmit && (
            <Button type="submit" kind={decide ? "decide" : "primary"} disabled={busy}>
              {submit ?? "Simpan"}
            </Button>
          )}
        </div>
      </form>
    </dialog>
  );
}

export function Page({ title, subtitle, tools, children }: { title: string; subtitle?: string; tools?: ReactNode; children: ReactNode }) {
  return (
    <main id="isi" tabIndex={-1}>
      <header className="page-head">
        <div className="page-head-title">
          <h1>{title}</h1>
          {subtitle && <small>{subtitle}</small>}
        </div>
        {tools && <div className="actions">{tools}</div>}
      </header>
      <div className="page-body">{children}</div>
    </main>
  );
}

export function Loading({ error }: { error?: string }) {
  return error ? (
    <p className="empty bad-text" role="alert">
      {error}
    </p>
  ) : (
    <p className="empty">Memuat…</p>
  );
}

/** Jawaban agen: paragraf, daftar, dan **tebal**. Tidak pernah dirender sebagai HTML. */
export function Prose({ text }: { text: string }) {
  const bold = (s: string) => s.split(/\*\*(.+?)\*\*/g).map((part, i) => (i % 2 ? <strong key={i}>{part}</strong> : part));
  return (
    <div className="prose">
      {text.split(/\n{2,}/).map((block, i) => {
        const lines = block.split("\n");
        const items = lines.filter((l) => /^\s*[-*] /.test(l));
        const intro = lines.filter((l) => !/^\s*[-*] /.test(l));
        return (
          <div key={i}>
            {intro.length > 0 && <p>{bold(intro.join(" "))}</p>}
            {items.length > 0 && (
              <ul>
                {items.map((l, j) => (
                  <li key={j}>{bold(l.replace(/^\s*[-*] /, ""))}</li>
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </div>
  );
}

export function Segmented<T extends string>({ name, value, options, onChange }: { name: string; value: T; options: [T, string][]; onChange: (v: T) => void }) {
  return (
    <fieldset className="segmented">
      <legend className="hidden">{name}</legend>
      {options.map(([v, text]) => (
        <label key={v} className={v === value ? "on" : ""}>
          <input type="radio" name={name} checked={v === value} onChange={() => onChange(v)} />
          {text}
        </label>
      ))}
    </fieldset>
  );
}
