import { getCurrentWindow } from "@tauri-apps/api/window";
import { useData, type AppState } from "./api";
import { Admin } from "./Admin";
import { Float } from "./Float";
import { Login, Setup } from "./Gate";
import { Manager } from "./Manager";
import { Staff } from "./Staff";
import { Directory, Loading, Notices } from "./ui";

const windowName = getCurrentWindow().label;

export function App() {
  const { data, error, reload } = useData<AppState>("app.state");
  if (!data) return <Loading error={error} />;
  return <Notices>{screen(data, () => void reload())}</Notices>;
}

function screen(state: AppState, refresh: () => void) {
  if (!state.ready) return <Setup onDone={refresh} />;
  if (!state.session) return windowName === "float" ? <p className="empty gate">Masuk sebagai admin di jendela utama untuk bertanya.</p> : <Login state={state} onDone={refresh} />;
  if (windowName === "float") return state.session.role === "admin" ? <Float /> : <p className="empty gate">Tanya agen hanya tersedia untuk admin.</p>;
  return (
    <Directory key={state.session.employee_id}>
      {state.session.role === "admin" ? (
        <Admin state={state} onLeave={refresh} />
      ) : state.session.domain === "atasan" ? (
        <Manager state={state} onLeave={refresh} />
      ) : (
        <Staff state={state} onLeave={refresh} />
      )}
    </Directory>
  );
}
