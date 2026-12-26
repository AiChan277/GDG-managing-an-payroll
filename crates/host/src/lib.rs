//! Host: satu pintu untuk semua layar.
//!
//! Setiap permintaan lewat [`Host::call`] dengan nama jendela sebagai kunci sesi. Hak akses diperiksa
//! di satu tabel ([`access::required`]) sebelum permintaan dijalankan. Metode yang tidak ada di tabel ditolak.

mod access;
mod admin;
mod company_db;
mod export;
mod lead;
mod mailer;
mod payslip_pdf;
pub mod secrets;
mod staff;

#[cfg(test)]
mod tests;

pub use access::Need;

use agent::{mask::Masker, Ctx};
use chrono::{DateTime, Local};
use gate::{Action, Approved, Decider, Gate, GateError};
use provider::{Model, ModelConfig};
use secrets::Secrets;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use store::{auth, people, runs, seed, settings, Db, StoreError};
use tokio::sync::{broadcast, RwLock};

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("{0}")]
    Invalid(String),
    #[error("Masuk dulu untuk melanjutkan.")]
    SignedOut,
    #[error("Kamu tidak punya akses ke halaman ini.")]
    Forbidden,
    #[error("Pilih mode demo atau siapkan data perusahaan lebih dulu.")]
    NotReady,
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Gate(#[from] GateError),
    #[error(transparent)]
    Agent(#[from] agent::AgentError),
    #[error(transparent)]
    Model(#[from] provider::ModelError),
    #[error(transparent)]
    Connector(#[from] connector::ConnectorError),
    #[error("Berkas tidak bisa ditulis: {0}")]
    Io(#[from] std::io::Error),
    #[error("Permintaan tidak valid: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, HostError>;

pub(crate) fn invalid<T>(why: impl Into<String>) -> Result<T> {
    Err(HostError::Invalid(why.into()))
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub employee_id: String,
    pub name: String,
    pub unit: String,
    pub role: String,
    /// Kantor, operasional, atau atasan. Menentukan isi dasbor staf.
    pub domain: String,
}

impl Session {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Demo,
    Company,
}

#[derive(Clone)]
pub(crate) struct Workspace {
    pub db: Db,
    pub gate: Gate,
    pub mode: Mode,
}

/// Waktu bisa dibekukan untuk pengujian.
pub type Clock = Arc<dyn Fn() -> DateTime<Local> + Send + Sync>;

pub struct Host {
    dir: PathBuf,
    workspace: RwLock<Option<Workspace>>,
    sessions: Mutex<HashMap<String, Session>>,
    secrets: Box<dyn Secrets>,
    clock: Clock,
    changed: broadcast::Sender<()>,
    /// Percobaan gagal per akun, supaya kata sandi dan PIN tidak bisa ditebak berulang.
    failures: Mutex<HashMap<String, (u32, DateTime<Local>)>>,
}

const MAX_FAILURES: u32 = 5;
const LOCKOUT_MIN: i64 = 5;

fn arg<T: DeserializeOwned>(params: &Value) -> Result<T> {
    Ok(serde_json::from_value(params.clone())?)
}

fn domain_of(e: &people::Employee, leads: bool) -> &'static str {
    match (leads, e.work_type.as_str()) {
        (true, _) => "atasan",
        (_, "kantor") => "kantor",
        _ => "operasional",
    }
}

impl Host {
    pub async fn open(dir: &Path, secrets: Box<dyn Secrets>, clock: Clock) -> Result<Arc<Self>> {
        std::fs::create_dir_all(dir)?;
        let host = Arc::new(Self {
            dir: dir.to_owned(),
            workspace: RwLock::new(None),
            sessions: Mutex::default(),
            secrets,
            clock,
            changed: broadcast::channel(32).0,
            failures: Mutex::default(),
        });
        let last = std::fs::read_to_string(dir.join("mode.json")).ok().and_then(|s| serde_json::from_str::<Mode>(&s).ok());
        if let Some(mode) = last {
            host.load(mode).await?;
        }
        Ok(host)
    }

    pub(crate) fn now(&self) -> DateTime<Local> {
        (self.clock)()
    }

    /// Penanda bahwa data berubah, supaya semua jendela memuat ulang.
    pub fn changes(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }

    pub(crate) fn notify(&self) {
        let _ = self.changed.send(());
    }

    async fn load(&self, mode: Mode) -> Result<Workspace> {
        let file = if mode == Mode::Demo { "demo.db" } else { "perusahaan.db" };
        let db = store::open(&self.dir.join(file)).await?;
        let gate = Gate::open(db.clone()).await.map_err(StoreError::from)?;
        if mode == Mode::Demo && seed::is_empty(&db).await? {
            seed::demo(&db, self.now()).await?;
        }
        std::fs::write(self.dir.join("mode.json"), serde_json::to_string(&mode)?)?;
        let w = Workspace { db, gate, mode };
        *self.workspace.write().await = Some(w.clone());
        self.lock_sessions().clear();
        Ok(w)
    }

    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) async fn ws(&self) -> Result<Workspace> {
        self.workspace.read().await.clone().ok_or(HostError::NotReady)
    }

    /// Jendela mengambang memakai sesi jendela admin.
    fn session(&self, window: &str) -> Option<Session> {
        let key = if window == "float" { "main" } else { window };
        self.lock_sessions().get(key).cloned()
    }

    /// Memasukkan pengguna tanpa kata sandi. Hanya untuk jendela staf di mode demo.
    pub async fn demo_session(&self, window: &str, username: &str) -> Result<()> {
        if self.ws().await?.mode != Mode::Demo {
            return Err(HostError::Forbidden);
        }
        self.sign_in(window, username, seed::DEMO_PASSWORD).await.map(|_| ())
    }

    fn guard(&self, key: &str) -> Result<()> {
        let map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match map.get(key) {
            Some((n, since)) if *n >= MAX_FAILURES && (self.now() - *since).num_minutes() < LOCKOUT_MIN => {
                invalid(format!("Terlalu banyak percobaan. Coba lagi dalam {LOCKOUT_MIN} menit."))
            }
            _ => Ok(()),
        }
    }

    fn count(&self, key: &str, ok: bool) {
        let mut map = self.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if ok {
            map.remove(key);
        } else {
            let now = self.now();
            let entry = map.entry(key.to_owned()).or_insert((0, now));
            *entry = (entry.0 + 1, now);
        }
    }

    /// PIN kosong berarti tidak diberikan. PIN yang salah dihitung sebagai percobaan gagal.
    pub(crate) async fn decider(&self, w: &Workspace, me: &Session, pin: Option<&str>) -> Result<Decider> {
        let mut pin_verified = false;
        if let Some(pin) = pin.filter(|p| !p.is_empty()) {
            let key = format!("pin:{}", me.employee_id);
            self.guard(&key)?;
            pin_verified = auth::verify_pin(&w.db, &me.employee_id, pin).await?;
            self.count(&key, pin_verified);
            if !pin_verified {
                return invalid("PIN salah.");
            }
        }
        Ok(Decider { user_id: me.employee_id.clone(), is_admin: me.is_admin(), is_lead: me.domain == "atasan", pin_verified })
    }

    async fn sign_in(&self, window: &str, username: &str, password: &str) -> Result<Session> {
        let w = self.ws().await?;
        let key = format!("masuk:{}", username.trim().to_lowercase());
        self.guard(&key)?;
        let outcome = auth::login(&w.db, username, password).await;
        self.count(&key, outcome.is_ok());
        let account = outcome?;
        let e = people::get(&w.db, &account.employee_id).await?;
        let leads = !people::reports_to(&w.db, &e.id).await?.is_empty();
        let domain = domain_of(&e, leads).to_owned();
        let s = Session { employee_id: e.id, name: e.name, unit: e.unit, role: account.role, domain };
        self.lock_sessions().insert(window.to_owned(), s.clone());
        Ok(s)
    }

    pub async fn call(self: &Arc<Self>, window: &str, method: &str, params: Value) -> Result<Value> {
        let need = access::required(method).ok_or_else(|| HostError::Invalid(format!("Metode {method} tidak dikenal.")))?;
        if need == Need::Nobody {
            return self.public(window, method, &params).await;
        }
        let session = self.session(window).ok_or(HostError::SignedOut)?;
        if need == Need::Admin && !session.is_admin() {
            return Err(HostError::Forbidden);
        }
        if need == Need::Lead && session.domain != "atasan" {
            return Err(HostError::Forbidden);
        }
        let w = self.ws().await?;
        let out = match need {
            Need::Admin => self.admin(&w, &session, method, &params).await?,
            Need::Lead if method != "team.overview" => self.lead(&w, &session, method, &params).await?,
            _ => self.staff(&w, &session, window, method, &params).await?,
        };
        if access::writes(method) {
            self.notify();
        }
        Ok(out)
    }

    async fn public(&self, window: &str, method: &str, params: &Value) -> Result<Value> {
        match method {
            "app.state" => {
                let w = self.workspace.read().await.clone();
                let ready = match &w {
                    Some(w) => !seed::is_empty(&w.db).await?,
                    None => false,
                };
                Ok(json!({
                    "ready": ready,
                    "mode": w.map(|w| w.mode),
                    "session": self.session(window),
                    "today": self.now().date_naive(),
                    "demo": {"password": seed::DEMO_PASSWORD, "pin": seed::DEMO_PIN},
                }))
            }
            "setup.demo" => {
                self.load(Mode::Demo).await?;
                self.notify();
                Ok(Value::Null)
            }
            "setup.company" => {
                #[derive(Deserialize)]
                struct P {
                    name: String,
                    email: String,
                    username: String,
                    password: String,
                    pin: String,
                }
                let p: P = arg(params)?;
                let w = self.load(Mode::Company).await?;
                if !seed::is_empty(&w.db).await? {
                    return Ok(Value::Null);
                }
                if p.name.trim().is_empty() || p.username.trim().len() < 3 {
                    return invalid("Nama dan nama pengguna (paling sedikit 3 huruf) wajib diisi.");
                }
                if p.password.chars().count() < 8 {
                    return invalid("Kata sandi paling sedikit 8 karakter.");
                }
                if p.pin.len() != 6 || !p.pin.bytes().all(|b| b.is_ascii_digit()) {
                    return invalid("PIN harus 6 angka.");
                }
                let admin = people::Employee {
                    id: "ADMIN".into(),
                    name: p.name.trim().into(),
                    unit: "Kantor".into(),
                    position: "Admin HR".into(),
                    work_type: "kantor".into(),
                    supervisor_id: None,
                    email: p.email.trim().into(),
                    ptkp: None,
                    base_wage: 0,
                    fixed_allowance: 0,
                    jkk_bps: 10,
                    weekly_capacity: 40.0,
                    skills: vec![],
                    leave_quota: 12,
                    active: true,
                    source: "aplikasi".into(),
                };
                people::upsert(&w.db, &admin).await?;
                let pin = auth::hash(&p.pin)?;
                auth::create(&w.db, "ADMIN", &p.username.trim().to_lowercase(), "admin", &auth::hash(&p.password)?, Some(&pin))
                    .await?;
                self.notify();
                Ok(Value::Null)
            }
            "auth.login" => {
                #[derive(Deserialize)]
                struct P {
                    username: String,
                    password: String,
                }
                let p: P = arg(params)?;
                Ok(json!(self.sign_in(window, &p.username, &p.password).await?))
            }
            _ => Err(HostError::Forbidden),
        }
    }

    pub(crate) async fn ctx(&self, w: &Workspace, user: &str) -> Result<Ctx> {
        let config: ModelConfig = settings::get(&w.db, "model").await?.unwrap_or_default();
        // Model yang salah atur tidak boleh menghentikan alur yang bisa berjalan tanpa model.
        let model = Model::connect(&config, self.secrets.get("model")).ok();
        let model_label = if model.is_some() { config.label() } else { ModelConfig::Off.label() };
        Ok(Ctx { db: w.db.clone(), gate: w.gate.clone(), model, model_label, user_id: user.into(), now: self.now() })
    }

    /// Keputusan yang diambil admin sendiri. Tetap lewat gerbang supaya jejaknya sama.
    pub(crate) async fn direct<A: Action>(&self, w: &Workspace, by: &Decider, id: i64, version: &str) -> Result<Approved<A>> {
        let now = self.now().to_utc();
        w.gate.approve::<A>(id, by, None, now).await?;
        Ok(w.gate.redeem::<A>(id, version, now).await?)
    }

    /// Dipanggil berkala: menutup yang kedaluwarsa dan mengirim antrean email.
    pub async fn tick(self: &Arc<Self>) -> Result<()> {
        let Ok(w) = self.ws().await else { return Ok(()) };
        let now = self.now().to_utc();
        let mut touched = false;
        for id in w.gate.expire_due(now).await? {
            touched = true;
            self.after_rejection(&w, id, "Usulan kedaluwarsa sebelum diputuskan.").await?;
        }
        for t in store::tasks::expire_offers(&w.db, now).await? {
            touched = true;
            let ctx = self.ctx(&w, "sistem").await?;
            agent::leave_flow::on_answer(&ctx, &t).await?;
        }
        touched |= mailer::flush(self, &w).await? > 0;
        if touched {
            self.notify();
        }
        Ok(())
    }

    /// Memberi tahu proses agen bahwa usulannya tidak jadi dijalankan.
    pub(crate) async fn after_rejection(&self, w: &Workspace, approval_id: i64, why: &str) -> Result<()> {
        let Some(run_id) = w.gate.get(approval_id).await?.run_id else { return Ok(()) };
        let ctx = self.ctx(w, "sistem").await?;
        if runs::get(&w.db, run_id).await?.kind == "izin" {
            agent::leave_flow::on_rejected(&ctx, run_id, approval_id, why).await?;
        } else {
            if let Some(step) = runs::step_for_approval(&w.db, approval_id).await? {
                runs::finish_step(&w.db, step, "ditolak", None).await?;
            }
            agent::chat::resume(&ctx, run_id, approval_id, &json!({"status": "ditolak admin", "alasan": why}), true).await?;
        }
        Ok(())
    }

    pub(crate) async fn unmask(&self, w: &Workspace, run: &mut runs::Run) -> Result<()> {
        if let Some(text) = run.answer.as_ref().and_then(|a| a["text"].as_str()) {
            let clear = Masker::load(&w.db).await?.unmask(text);
            if let Some(a) = run.answer.as_mut() {
                a["text"] = json!(clear);
            }
        }
        Ok(())
    }

    /// Pekerjaan yang memanggil model bisa lama, jadi dijalankan di belakang layar.
    /// Tanpa model, hasilnya ditunggu supaya layar langsung menampilkan keadaan terbaru.
    pub(crate) async fn follow_up<F>(self: &Arc<Self>, slow: bool, work: F) -> Result<()>
    where
        F: std::future::Future<Output = agent::Result<()>> + Send + 'static,
    {
        if !slow {
            return Ok(work.await?);
        }
        let host = self.clone();
        tokio::spawn(async move {
            if let Err(e) = work.await {
                tracing::error!("proses agen gagal: {e}");
            }
            host.notify();
        });
        Ok(())
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn secrets(&self) -> &dyn Secrets {
        &*self.secrets
    }

    pub(crate) fn sign_out(&self, window: &str) {
        self.lock_sessions().remove(window);
    }
}
