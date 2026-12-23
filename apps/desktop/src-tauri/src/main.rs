#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Jendela, pintasan, dan ikon baki. Semua keputusan dan data ada di crate `host`.

use host::{secrets::Keyring, Host};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;

const SHORTCUT: &str = "Ctrl+Shift+Space";

type Shared<'a> = State<'a, Arc<Host>>;

/// Satu-satunya jalan dari layar ke data. Sesi ditentukan oleh nama jendela, bukan oleh isi permintaan.
#[tauri::command]
async fn call(window: WebviewWindow, host: Shared<'_>, method: String, params: Value) -> Result<Value, String> {
    host.call(window.label(), &method, params).await.map_err(|e| e.to_string())
}

/// Membuat berkas lewat Host lalu membukanya. Layar tidak pernah menentukan lokasi berkas.
#[tauri::command]
async fn open_file(
    app: AppHandle,
    window: WebviewWindow,
    host: Shared<'_>,
    method: String,
    params: Value,
) -> Result<String, String> {
    if !["me.payslip_pdf", "attendance.export"].contains(&method.as_str()) {
        return Err("Berkas ini tidak bisa dibuka.".into());
    }
    let path = host.call(window.label(), &method, params).await.map_err(|e| e.to_string())?;
    let path = path.as_str().ok_or("Berkas tidak dibuat.")?.to_owned();
    app.opener()
        .open_path(&path, None::<&str>)
        .map_err(|e| format!("Berkas tersimpan di {path}, tetapi tidak bisa dibuka: {e}"))?;
    Ok(path)
}

#[tauri::command]
async fn show_window(app: AppHandle, host: Shared<'_>, name: String, user: Option<String>) -> Result<(), String> {
    match name.as_str() {
        "float" => float(&app).map_err(|e| e.to_string()),
        "staff" => {
            if let Some(user) = user {
                host.demo_session("staff", &user).await.map_err(|e| e.to_string())?;
            }
            let w = window(&app, "staff", "HRIS: staf", 460.0, 760.0).map_err(|e| e.to_string())?;
            let _ = w.emit("changed", ());
            Ok(())
        }
        _ => Err("Jendela tidak dikenal.".into()),
    }
}

#[tauri::command]
fn hide_window(window: WebviewWindow) {
    if window.label() == "float" {
        let _ = window.hide();
    }
}

fn focus(w: &WebviewWindow) -> tauri::Result<()> {
    w.show()?;
    w.unminimize()?;
    w.set_focus()
}

fn window(app: &AppHandle, label: &str, title: &str, width: f64, height: f64) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window(label) {
        focus(&w)?;
        return Ok(w);
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(400.0, 480.0)
        .build()
}

fn float(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("float") {
        return focus(&w);
    }
    WebviewWindowBuilder::new(app, "float", WebviewUrl::App("index.html".into()))
        .title("Tanya agen")
        .inner_size(480.0, 560.0)
        .min_inner_size(360.0, 320.0)
        .always_on_top(true)
        .skip_taskbar(true)
        .build()
        .map(|_| ())
}

fn toggle_float(app: &AppHandle) {
    let visible = app.get_webview_window("float").filter(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false));
    let _ = match visible {
        Some(w) => w.hide(),
        None => float(app),
    };
}

fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match std::env::var_os("HRIS_DATA_DIR") {
        Some(dir) => Ok(dir.into()),
        None => app.path().app_local_data_dir(),
    }
}

fn main() {
    let mut builder = tauri::Builder::default();
    // Pengujian memakai folder data sendiri dan tidak boleh diteruskan ke aplikasi yang sedang dibuka.
    if std::env::var_os("HRIS_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == "--float") {
                let _ = float(app);
            } else if let Some(w) = app.get_webview_window("main") {
                let _ = focus(&w);
            }
        }));
    }
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_float(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![call, open_file, show_window, hide_window])
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = data_dir(&handle)?;
            let host = tauri::async_runtime::block_on(Host::open(
                &dir,
                Box::new(Keyring::new("id.ambazzing.hris")),
                Arc::new(chrono::Local::now),
            ))
            .map_err(|e| e.to_string())?;

            let mut changes = host.changes();
            let emitter = handle.clone();
            tauri::async_runtime::spawn(async move {
                // Pesan yang terlewat tidak masalah: satu pemberitahuan cukup untuk memuat ulang.
                while !matches!(changes.recv().await, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                    let _ = emitter.emit("changed", ());
                }
            });
            let ticking = host.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    if let Err(e) = ticking.tick().await {
                        eprintln!("pekerjaan berkala gagal: {e}");
                    }
                    tokio::time::sleep(Duration::from_secs(20)).await;
                }
            });
            app.manage(host);

            // Di Wayland pendaftaran bisa berhasil tanpa berfungsi, jadi ikon baki dan --float selalu tersedia.
            if let Err(e) = app.global_shortcut().register(SHORTCUT) {
                eprintln!("pintasan {SHORTCUT} tidak bisa dipakai: {e}");
            }
            let ask = MenuItem::with_id(app, "float", "Tanya agen", true, None::<&str>)?;
            let open = MenuItem::with_id(app, "main", "Buka HRIS", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("HRIS")
                .menu(&Menu::with_items(app, &[&ask, &open, &quit])?)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "float" => drop(float(app)),
                    "main" => drop(window(app, "main", "HRIS", 1240.0, 800.0)),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            window(&handle, "main", "HRIS", 1240.0, 800.0)?;
            if std::env::args().any(|a| a == "--float") {
                float(&handle)?;
            }
            Ok(())
        })
        .on_window_event(|w, event| match (w.label(), event) {
            ("float", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = w.hide();
            }
            ("main", WindowEvent::Destroyed) => w.app_handle().exit(0),
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("aplikasi tidak bisa dijalankan");
}
