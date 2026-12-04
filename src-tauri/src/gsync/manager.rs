//! The Tauri side of the Drive sync: connection state, the commands the UI calls, the schedule, and the status
//! events. The keys come from the build (`gsync::build_client`); with `NOTORA_SYNC_MOCK=http://127.0.0.1:<port>`
//! (or the dev mock of the selftest) everything talks to the local mock server instead and no Google keys are used.

use super::drive::{Drive, DriveError};
use super::engine::{self, Config, Ctx, Mode, Options, Progress, RemoteVault, RunReport};
use super::keystore::{self, MemStore, Secrets};
use super::mock::{MockDrive, MOCK_CLIENT_ID, MOCK_CLIENT_SECRET, MOCK_EMAIL};
use super::oauth::{self, AuthError, Client};
use super::util::log;
use super::{build_client, Auth, Endpoints};
use crate::App;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize, Deserialize, Default, Clone)]
struct AccountFile {
    email: String,
    reauth: bool,
}

#[derive(Default)]
struct Inner {
    running: bool,
    cancel: Arc<AtomicBool>,
    progress: Option<Progress>,
    connecting: bool,
    connect_cancel: Arc<AtomicBool>,
    offline: bool,
    last_error: String,
    backoff_until: Option<Instant>,
    backoff_n: u32,
    /// The account in mock mode (nothing is written to disk there).
    mock_account: Option<AccountFile>,
    last_emit: Option<Instant>,
}

#[derive(Default)]
pub struct SyncMgr {
    inner: Mutex<Inner>,
    mock: Mutex<Option<Arc<MockDrive>>>,
    mem: Arc<MemStore>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncInfo {
    pub available: bool,
    pub mock: bool,
    pub connected: bool,
    pub account: String,
    pub reauth: bool,
    pub connecting: bool,
    pub running: bool,
    pub progress: Option<Progress>,
    pub offline: bool,
    pub last_error: String,
    pub vault_open: bool,
    pub vault_empty: bool,
    pub vault_name: String,
    pub has_state: bool,
    pub last_sync: i64,
    pub last_status: String,
    pub next_due: i64,
    pub config: Config,
}

struct Setup {
    ep: Endpoints,
    client: Client,
    mock: bool,
}

fn account_path() -> PathBuf {
    crate::data_dir().join("sync-account.json")
}

fn scratch_dir() -> PathBuf {
    crate::data_dir().join("sync-tmp")
}

impl SyncMgr {
    fn mock_base(&self) -> Option<String> {
        if let Some(m) = self.mock.lock().ok().and_then(|m| m.clone()) {
            return Some(m.base.clone());
        }
        std::env::var("NOTORA_SYNC_MOCK").ok().filter(|u| u.starts_with("http://127.0.0.1"))
    }

    fn setup(&self) -> Option<Setup> {
        if let Some(b) = self.mock_base() {
            return Some(Setup { ep: Endpoints::mock(&b), client: Client { id: MOCK_CLIENT_ID.into(), secret: MOCK_CLIENT_SECRET.into() }, mock: true });
        }
        build_client().map(|client| Setup { ep: Endpoints::google(), client, mock: false })
    }

    fn store(&self, mock: bool) -> Arc<dyn Secrets> {
        if mock {
            self.mem.clone()
        } else {
            Arc::from(keystore::os_store())
        }
    }

    fn account(&self, mock: bool) -> Option<AccountFile> {
        if mock {
            return self.inner.lock().ok()?.mock_account.clone();
        }
        let a: AccountFile = std::fs::read(account_path()).ok().and_then(|b| serde_json::from_slice(&b).ok())?;
        if a.email.is_empty() {
            None
        } else {
            Some(a)
        }
    }

    fn set_account(&self, mock: bool, a: Option<AccountFile>) {
        if mock {
            if let Ok(mut i) = self.inner.lock() {
                i.mock_account = a;
            }
            return;
        }
        match a {
            Some(a) => {
                let _ = crate::write_atomic(&account_path(), &serde_json::to_string(&a).unwrap_or_default());
            }
            None => {
                let _ = std::fs::remove_file(account_path());
            }
        }
    }

    fn info(&self, app: &AppHandle) -> SyncInfo {
        let setup = self.setup();
        let mock = setup.as_ref().is_some_and(|s| s.mock);
        let acct = if setup.is_some() { self.account(mock) } else { None };
        let mut out = SyncInfo { available: setup.is_some(), mock, ..Default::default() };
        if let Some(a) = &acct {
            out.connected = true;
            out.account = a.email.clone();
            out.reauth = a.reauth;
        }
        if let Ok(i) = self.inner.lock() {
            out.connecting = i.connecting;
            out.running = i.running;
            out.progress = i.progress.clone();
            out.offline = i.offline;
            out.last_error = i.last_error.clone();
        }
        if let Some(app_state) = app.try_state::<App>() {
            if let Ok(s) = app_state.get() {
                let root = &s.vault.root;
                let st = engine::load_state(root);
                let cfg = engine::load_config(root);
                out.vault_open = true;
                out.vault_name = s.vault.name.clone();
                out.vault_empty = engine::is_empty_vault(root);
                out.has_state = !st.root_id.is_empty();
                out.last_sync = st.last_sync;
                out.last_status = st.last_status.clone();
                if let Some(secs) = engine::interval_secs(&cfg.interval) {
                    if out.has_state && out.connected {
                        out.next_due = st.last_sync + (secs as i64) * 1000;
                    }
                }
                out.config = cfg;
            }
        }
        out
    }

    fn emit(&self, app: &AppHandle) {
        let _ = app.emit("sync-status", self.info(app));
    }
}

fn err_code(e: &AuthError) -> &'static str {
    match e {
        AuthError::Reauth => "reauth",
        AuthError::Offline => "offline",
        AuthError::Denied(_) => "denied",
        AuthError::StateMismatch => "state",
        AuthError::Timeout => "timeout",
        AuthError::Cancelled => "cancelled",
        AuthError::Failed(_) => "failed",
    }
}

// ───────────── commands ─────────────

#[tauri::command(async)]
pub fn sync_info(app: AppHandle, mgr: State<SyncMgr>) -> SyncInfo {
    mgr.info(&app)
}

/// Signs in through the system browser. Returns the account's email, or an error code for the UI.
#[tauri::command(async)]
pub fn sync_connect(app: AppHandle, mgr: State<SyncMgr>, lang: String) -> Result<String, String> {
    let setup = mgr.setup().ok_or("unavailable")?;
    {
        let mut i = mgr.inner.lock().map_err(|_| "failed")?;
        if i.connecting {
            return Err("busy".into());
        }
        i.connecting = true;
        i.connect_cancel = Arc::new(AtomicBool::new(false));
    }
    mgr.emit(&app);
    let cancel = mgr.inner.lock().map(|i| i.connect_cancel.clone()).unwrap_or_default();
    let result = connect_inner(&mgr, &setup, &lang, &cancel);
    if let Ok(mut i) = mgr.inner.lock() {
        i.connecting = false;
        i.last_error = result.as_ref().err().cloned().unwrap_or_default();
    }
    mgr.emit(&app);
    result
}

fn connect_inner(mgr: &SyncMgr, setup: &Setup, lang: &str, cancel: &Arc<AtomicBool>) -> Result<String, String> {
    let (listener, port) = oauth::bind_loopback().map_err(|_| "failed".to_string())?;
    let redirect = format!("http://127.0.0.1:{port}");
    let pkce = oauth::new_pkce();
    let state = oauth::new_state();
    let url = oauth::auth_url(&setup.ep, &setup.client.id, &redirect, &state, &pkce.challenge);
    if setup.mock {
        // No browser in the mock mode: follow the mock's redirect ourselves, like a browser would.
        let u = url.clone();
        std::thread::spawn(move || {
            let r = super::http::Request { method: "GET".into(), url: u, timeout_s: 10, ..Default::default() };
            if let Ok(resp) = super::http::send(&r, &scratch_dir()) {
                if let Some(loc) = resp.header("location") {
                    let r2 = super::http::Request { method: "GET".into(), url: loc.to_string(), timeout_s: 10, ..Default::default() };
                    let _ = super::http::send(&r2, &scratch_dir());
                }
            }
        });
    } else {
        crate::open_in_browser(&url);
    }
    let code = oauth::wait_for_redirect(listener, &state, Duration::from_secs(300), cancel, lang).map_err(|e| err_code(&e).to_string())?;
    let tokens = oauth::exchange(&setup.ep, &setup.client, &code, &pkce.verifier, &redirect, &scratch_dir()).map_err(|e| err_code(&e).to_string())?;
    let refresh = tokens.refresh.ok_or("failed")?;
    let store = mgr.store(setup.mock);
    // Ask Drive who this is with a temporary entry, then keep the token under the account's email.
    store.set("pending", &refresh).map_err(|e| e)?;
    let auth = Arc::new(Auth::new(setup.ep.clone(), setup.client.clone(), store.clone(), "pending", scratch_dir()));
    let drive = Drive::new(auth, scratch_dir(), Arc::new(AtomicBool::new(false)));
    let email = match drive.about_email() {
        Ok(e) if !e.is_empty() => e,
        Ok(_) => MOCK_EMAIL.to_string(),
        Err(e) => {
            store.delete("pending");
            return Err(match e {
                DriveError::Offline => "offline".into(),
                _ => "failed".into(),
            });
        }
    };
    let latest = store.get("pending").unwrap_or(refresh);
    store.set(&email, &latest)?;
    store.delete("pending");
    mgr.set_account(setup.mock, Some(AccountFile { email: email.clone(), reauth: false }));
    log("connected");
    Ok(email)
}

#[tauri::command]
pub fn sync_connect_cancel(mgr: State<SyncMgr>) {
    if let Ok(i) = mgr.inner.lock() {
        i.connect_cancel.store(true, Ordering::Relaxed);
    }
}

/// Revokes the token at Google and removes it from the keychain.
#[tauri::command(async)]
pub fn sync_disconnect(app: AppHandle, mgr: State<SyncMgr>) -> Result<(), String> {
    let setup = mgr.setup().ok_or("unavailable")?;
    if let Ok(i) = mgr.inner.lock() {
        i.cancel.store(true, Ordering::Relaxed);
    }
    if let Some(a) = mgr.account(setup.mock) {
        let store = mgr.store(setup.mock);
        if let Some(t) = store.get(&a.email) {
            oauth::revoke(&setup.ep, &t, &scratch_dir());
        }
        store.delete(&a.email);
    }
    mgr.set_account(setup.mock, None);
    mgr.emit(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn sync_set_config(app: AppHandle, state: State<App>, mgr: State<SyncMgr>, config: Config) -> Result<(), String> {
    let s = state.get()?;
    let mut c = config;
    c.excludes = c.excludes.into_iter().map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect();
    if c.interval != "off" && engine::interval_secs(&c.interval).is_none() {
        c.interval = "1h".into();
    }
    engine::save_config(&s.vault.root, &c)?;
    mgr.emit(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn sync_history(state: State<App>) -> Result<Vec<RunReport>, String> {
    Ok(engine::load_history(&state.get()?.vault.root))
}

#[tauri::command]
pub fn sync_cancel(mgr: State<SyncMgr>) {
    if let Ok(i) = mgr.inner.lock() {
        i.cancel.store(true, Ordering::Relaxed);
    }
}

/// Starts a sync in the background. `mode` is `sync` or `pull`.
#[tauri::command(async)]
pub fn sync_run(app: AppHandle, mgr: State<SyncMgr>, mode: String) -> Result<(), String> {
    start_run(&app, &mgr, if mode == "pull" { Mode::PullOnly } else { Mode::Both }, "manual", None, None, mode == "confirm", false).map(|_| ())
}

#[tauri::command(async)]
pub fn sync_remote_vaults(mgr: State<SyncMgr>) -> Result<Vec<RemoteVault>, String> {
    let (drive, _) = make_drive(&mgr, Arc::new(AtomicBool::new(false)))?;
    engine::list_remote_vaults(&drive).map_err(|e| e.text())
}

/// Recreates a vault from Drive into the open (empty) vault folder. Runs in the background like a sync.
#[tauri::command(async)]
pub fn sync_restore(app: AppHandle, state: State<App>, mgr: State<SyncMgr>, folder_id: String, keep_local: bool) -> Result<(), String> {
    state.get()?;
    start_run(&app, &mgr, Mode::PullOnly, "restore", Some(folder_id), None, false, keep_local).map(|_| ())
}

/// What a restore from this Drive vault would do here, for the summary before it runs. Changes nothing, here or on Drive.
#[tauri::command(async)]
pub fn sync_restore_plan(state: State<App>, mgr: State<SyncMgr>, folder_id: String) -> Result<RunReport, String> {
    let s = state.get()?;
    let (root, name) = (s.vault.root.clone(), s.vault.name.clone());
    let (drive, _) = make_drive(&mgr, Arc::new(AtomicBool::new(false)))?;
    let cancel = AtomicBool::new(false);
    let noop = |_: &Progress| {};
    let ctx = Ctx { root: &root, vault_name: &name, drive: &drive, cancel: &cancel, deadline: None, on_progress: &noop };
    let r = engine::run_sync(&ctx, &Options { mode: Mode::PullOnly, trigger: "plan".into(), use_folder: Some(folder_id), allow_mass_delete: false, keep_local: false, plan_only: true });
    if r.status == "ok" { Ok(r) } else { Err(r.status) }
}

// ───────────── running ─────────────

fn make_drive(mgr: &SyncMgr, cancel: Arc<AtomicBool>) -> Result<(Drive, bool), String> {
    let setup = mgr.setup().ok_or("unavailable")?;
    let acct = mgr.account(setup.mock).ok_or("not_connected")?;
    if acct.reauth {
        return Err("reauth".into());
    }
    let auth = Arc::new(Auth::new(setup.ep.clone(), setup.client.clone(), mgr.store(setup.mock), &acct.email, scratch_dir()));
    let mut d = Drive::new(auth, scratch_dir(), cancel);
    if setup.mock {
        d.delay_ms = 40;
        d.retries = 2;
    }
    Ok((d, setup.mock))
}

fn start_run(app: &AppHandle, mgr: &SyncMgr, mode: Mode, trigger: &str, use_folder: Option<String>, deadline: Option<Duration>, allow_mass_delete: bool, keep_local: bool) -> Result<std::thread::JoinHandle<RunReport>, String> {
    let state = app.try_state::<App>().ok_or("no_vault")?;
    let session = state.get()?;
    let (root, name) = (session.vault.root.clone(), session.vault.name.clone());
    let cancel = {
        let mut i = mgr.inner.lock().map_err(|_| "failed")?;
        if i.running {
            return Err("busy".into());
        }
        i.running = true;
        i.cancel = Arc::new(AtomicBool::new(false));
        i.progress = None;
        i.cancel.clone()
    };
    let made = make_drive(mgr, cancel.clone());
    let (drive, mock) = match made {
        Ok(d) => d,
        Err(e) => {
            if let Ok(mut i) = mgr.inner.lock() {
                i.running = false;
            }
            return Err(e);
        }
    };
    mgr.emit(app);
    let app2 = app.clone();
    let trigger = trigger.to_string();
    Ok(std::thread::spawn(move || {
        let mgr = app2.state::<SyncMgr>();
        let a3 = app2.clone();
        let on_progress = move |p: &Progress| {
            let m = a3.state::<SyncMgr>();
            let emit_now = {
                let mut i = m.inner.lock().unwrap();
                i.progress = Some(p.clone());
                let due = i.last_emit.is_none_or(|t| t.elapsed() > Duration::from_millis(150)) || p.phase == "done";
                if due {
                    i.last_emit = Some(Instant::now());
                }
                due
            };
            if emit_now {
                m.emit(&a3);
            }
        };
        let ctx = Ctx { root: &root, vault_name: &name, drive: &drive, cancel: &cancel, deadline: deadline.map(|d| Instant::now() + d), on_progress: &on_progress };
        let report = engine::run_sync(&ctx, &Options { mode, trigger, use_folder, allow_mass_delete, keep_local, plan_only: false });
        finish(&app2, &mgr, &report, mock);
        report
    }))
}

fn finish(app: &AppHandle, mgr: &SyncMgr, r: &RunReport, mock: bool) {
    {
        let mut i = mgr.inner.lock().unwrap();
        i.running = false;
        i.progress = None;
        match r.status.as_str() {
            "offline" => {
                i.offline = true;
                i.backoff_n = (i.backoff_n + 1).min(6);
                i.backoff_until = Some(Instant::now() + Duration::from_secs(30 << (i.backoff_n - 1)).min(Duration::from_secs(900)));
            }
            _ => {
                i.offline = false;
                i.backoff_n = 0;
                i.backoff_until = None;
            }
        }
        i.last_error = if r.status == "failed" { r.details.iter().rev().find(|d| d.kind == "error").map(|d| d.note.clone()).unwrap_or_default() } else { String::new() };
    }
    if r.status == "reauth" {
        if let Some(mut a) = mgr.account(mock) {
            a.reauth = true;
            mgr.set_account(mock, Some(a));
        }
    }
    let _ = app.emit("sync-done", r);
    mgr.emit(app);
}

// ───────────── schedule and exit ─────────────

fn due(app: &AppHandle, mgr: &SyncMgr, ignore_interval_wait: bool) -> Option<PathBuf> {
    let setup = mgr.setup()?;
    let acct = mgr.account(setup.mock)?;
    if acct.reauth {
        return None;
    }
    let (running, backoff) = {
        let i = mgr.inner.lock().ok()?;
        (i.running || i.connecting, i.backoff_until)
    };
    if running {
        return None;
    }
    let st = app.try_state::<App>()?;
    let session = st.get().ok()?;
    let root = session.vault.root.clone();
    let cfg = engine::load_config(&root);
    let state = engine::load_state(&root);
    if state.root_id.is_empty() {
        return None; // automatic runs start after the first manual back up of this vault
    }
    let secs = engine::interval_secs(&cfg.interval)?;
    let waited = (engine::now_ms() - state.last_sync) / 1000;
    if state.last_status == "offline" {
        if backoff.is_some_and(|b| Instant::now() < b) {
            return None;
        }
        return Some(root);
    }
    if waited >= secs as i64 || ignore_interval_wait && waited >= secs as i64 {
        Some(root)
    } else {
        None
    }
}

/// Checks every 20 seconds whether a scheduled sync is due.
pub fn start_scheduler(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        let mgr = app.state::<SyncMgr>();
        if due(&app, &mgr, false).is_some() {
            let _ = start_run(&app, &mgr, Mode::Both, "schedule", None, None, false, false);
        }
    });
}

/// On close: a due sync gets at most 10 seconds, then the app exits and resumes next start.
pub fn on_exit(app: &AppHandle) {
    let mgr = app.state::<SyncMgr>();
    if due(app, &mgr, true).is_none() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    if let Ok(h) = start_run(app, &mgr, Mode::Both, "close", None, Some(Duration::from_secs(10)), false, false) {
        let end = Instant::now() + Duration::from_secs(12);
        while !h.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

// ───────────── dev mock (selftest and screenshots) ─────────────

/// Controls the in-process mock Drive: `start`, `stop`, `put <path> <content>`, `trash <path>`, `list`, `expire`, `down`, `up`.
#[tauri::command(async)]
pub fn sync_dev_mock(app: AppHandle, mgr: State<SyncMgr>, action: String, a: String, b: String) -> Result<String, String> {
    if !crate::dev_switches_on() {
        return Err("dev only".into());
    }
    let cur = mgr.mock.lock().map_err(|_| "poisoned")?.clone();
    match action.as_str() {
        "start" => {
            let m = cur.unwrap_or_else(|| Arc::new(MockDrive::start()));
            let base = m.base.clone();
            *mgr.mock.lock().map_err(|_| "poisoned")? = Some(m);
            mgr.emit(&app);
            Ok(base)
        }
        "stop" => {
            if let Some(m) = cur {
                m.stop();
            }
            *mgr.mock.lock().map_err(|_| "poisoned")? = None;
            mgr.emit(&app);
            Ok(String::new())
        }
        other => {
            let m = cur.ok_or("no mock")?;
            match other {
                "put" => m.put(&a, b.as_bytes()),
                "trash" => m.trash(&a),
                "expire" => m.expire_refresh_tokens(),
                "down" => m.set_down(true),
                "up" => m.set_down(false),
                "list" => {
                    let mut v = m.files().keys().cloned().collect::<Vec<_>>();
                    v.sort();
                    return Ok(v.join("\n"));
                }
                _ => return Err("unknown".into()),
            }
            Ok(String::new())
        }
    }
}
