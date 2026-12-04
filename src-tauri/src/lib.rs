//! Notora: the Rust side of the Tauri app.
//!
//! - `vault.rs`: every file operation, confined to the opened vault folder;
//! - `parse.rs`, `index.rs`, `links.rs`, `search.rs`: the note index, link resolution, rename with link updates, search;
//! - `template.rs`: moment-style dates, template variables, daily-note names;
//! - `watcher.rs`, `session.rs`: the file watcher and the open vault;
//! - the NIMVORO contract: language marker next to the exe, update check, hand-off to the launcher and
//!   self-update without the launcher (`selfupdate.rs`, shared with the other tools).
//!
//! The editor and all screens live in the TypeScript frontend (`src/`, Svelte 5 and CodeMirror 6).

use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(not(windows))]
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, State, WindowEvent};

pub mod bases;
pub mod canvas;
pub mod pdf;
pub mod demo;
pub mod dql;
pub mod gsync;
pub mod index;
pub mod links;
pub mod parse;
pub mod search;
pub mod selfupdate;
pub mod session;
pub mod stats;
pub mod template;
pub mod vault;
pub mod watcher;

use index::{Backlinks, PropertyInfo, Resolved, TagCount};
use selfupdate::{Phase, Release, Route, UpdateError};
use session::{IndexStats, Session};
use vault::{Entry, TrashMode};

/// Tool id in the NIMVORO catalog.
const TOOL_ID: &str = "notora";
const REPO: &str = "GrigoryyKach/notora";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static STARTED: OnceLock<Instant> = OnceLock::new();

// ───────────── app files ─────────────

/// Folder with config.json and window.json. `NOTORA_DATA_DIR` overrides it (tests and demo screenshots).
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("NOTORA_DATA_DIR") {
        return PathBuf::from(d);
    }
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("Notora")
}

/// Reads a text file, dropping a UTF-8 byte-order mark if there is one.
pub fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(vault::decode(&bytes))
}

pub use vault::write_atomic as write_atomic_bytes;

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    vault::write_atomic(path, text.as_bytes())
}

/// `language` from the `.nimvoro.json` marker the launcher writes next to the exe.
pub fn marker_language(exe_dir: &Path) -> Option<String> {
    let text = read_text(&exe_dir.join(".nimvoro.json"))?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let lang = v.get("language")?.as_str()?;
    matches!(lang, "en" | "ru" | "uk").then(|| lang.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InitData {
    config: Option<String>,
    marker_language: Option<String>,
    version: &'static str,
    args: Vec<String>,
    data_dir: String,
    /// Test hook: `NOTORA_AUTO_UPDATE=1` starts the update as soon as a newer version is found.
    auto_update: bool,
    startup_ms: u64,
}

#[tauri::command]
fn init_state() -> InitData {
    let dir = data_dir();
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    InitData {
        config: read_text(&dir.join("config.json")),
        marker_language: exe_dir.and_then(|d| marker_language(&d)),
        version: env!("CARGO_PKG_VERSION"),
        args: std::env::args().skip(1).collect(),
        data_dir: dir.to_string_lossy().into_owned(),
        auto_update: std::env::var(selfupdate::env_name(TOOL_ID, "AUTO_UPDATE")).is_ok_and(|v| v == "1"),
        startup_ms: STARTED.get().map(|s| s.elapsed().as_millis() as u64).unwrap_or(0),
    }
}

#[tauri::command]
fn save_config(text: String) -> Result<(), String> {
    write_atomic(&data_dir().join("config.json"), &text).map_err(|e| e.to_string())
}

/// Writes a measurement report (`--bench`, start-up time) into `<data dir>/reports/`.
#[tauri::command]
fn write_report(name: String, text: String) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
        return Err("invalid".into());
    }
    write_atomic(&data_dir().join("reports").join(name), &text).map_err(|e| e.to_string())
}

#[tauri::command]
fn exit_app(app: tauri::AppHandle) {
    // A Drive sync that is due gets at most ten seconds before the app closes.
    gsync::manager::on_exit(&app);
    app.exit(0);
}

/// The test switches (`--shot`, `--selftest`, the mock Drive) only work with a throwaway data folder.
pub fn dev_switches_on() -> bool {
    std::env::var_os("NOTORA_DATA_DIR").is_some()
}

/// Folder for the demo vault (`--demo`), refreshed on every call.
#[tauri::command]
fn demo_vault() -> Result<String, String> {
    let dir = data_dir().join("demo-vault");
    demo::create(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

// ───────────── the open vault ─────────────

#[derive(Default)]
pub struct App {
    session: Mutex<Option<Arc<Session>>>,
}

impl App {
    fn get(&self) -> Result<Arc<Session>, String> {
        self.session.lock().map_err(|_| "poisoned".to_string())?.clone().ok_or_else(|| "no_vault".to_string())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultInfo {
    name: String,
    root: String,
}

fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(s)
}

fn open_session(app: &tauri::AppHandle, state: &App, path: &Path, excluded: Vec<String>) -> Result<VaultInfo, String> {
    let (a1, a2) = (app.clone(), app.clone());
    let s = Session::open(
        path,
        excluded,
        Arc::new(move |st: IndexStats| {
            let _ = a1.emit("index-ready", st);
        }),
        Arc::new(move |rels: Vec<String>| {
            let _ = a2.emit("vault-changed", rels);
        }),
    )?;
    let info = VaultInfo { name: s.vault.name.clone(), root: display_path(&s.vault.root) };
    let old = state.session.lock().map_err(|_| "poisoned".to_string())?.replace(Arc::new(s));
    if let Some(o) = old {
        o.close();
    }
    Ok(info)
}

#[tauri::command(async)]
fn vault_open(app: tauri::AppHandle, state: State<App>, path: String, excluded: Vec<String>) -> Result<VaultInfo, String> {
    open_session(&app, &state, Path::new(&path), excluded)
}

/// Creates the folder (and parents) and opens it as a vault.
#[tauri::command(async)]
fn vault_create(app: tauri::AppHandle, state: State<App>, path: String) -> Result<VaultInfo, String> {
    let p = PathBuf::from(&path);
    if !p.is_absolute() {
        return Err("invalid".into());
    }
    if p.exists() && !p.is_dir() {
        return Err("exists".into());
    }
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    open_session(&app, &state, &p, Vec::new())
}

#[tauri::command(async)]
fn vault_close(state: State<App>) {
    if let Ok(mut g) = state.session.lock() {
        if let Some(s) = g.take() {
            s.close();
        }
    }
}

#[tauri::command(async)]
fn vault_list(state: State<App>) -> Result<Vec<Entry>, String> {
    Ok(state.get()?.vault.list())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteText {
    text: String,
    mtime: i64,
}

#[tauri::command(async)]
fn vault_read(state: State<App>, path: String) -> Result<NoteText, String> {
    let (text, mtime) = state.get()?.vault.read_text(&path)?;
    Ok(NoteText { text, mtime })
}

#[tauri::command(async)]
fn vault_read_bytes(state: State<App>, path: String) -> Result<tauri::ipc::Response, String> {
    Ok(tauri::ipc::Response::new(state.get()?.vault.read_bytes(&path)?))
}

#[tauri::command(async)]
fn vault_write(state: State<App>, path: String, text: String) -> Result<i64, String> {
    let s = state.get()?;
    let m = s.vault.write_text(&path, &text)?;
    if let Ok(mut idx) = s.index.write() {
        idx.update_file(&s.vault, &path);
    }
    Ok(m)
}

#[tauri::command(async)]
fn vault_write_bytes(state: State<App>, path: String, bytes: Vec<u8>) -> Result<(), String> {
    let s = state.get()?;
    s.vault.write_bytes(&path, &bytes)?;
    if let Ok(mut idx) = s.index.write() {
        idx.update_file(&s.vault, &path);
    }
    Ok(())
}

#[tauri::command(async)]
fn vault_create_file(state: State<App>, path: String, content: String) -> Result<(), String> {
    let s = state.get()?;
    s.vault.create_file(&path, &content)?;
    if let Ok(mut idx) = s.index.write() {
        idx.update_file(&s.vault, &path);
    }
    Ok(())
}

#[tauri::command(async)]
fn vault_create_dir(state: State<App>, path: String) -> Result<(), String> {
    state.get()?.vault.create_dir(&path)
}

/// Creates `<dir>/<base>.<ext>`, or `<base> 1`, `<base> 2`, ... when taken. Returns the new relative path.
#[tauri::command(async)]
fn vault_new_unique(state: State<App>, dir: String, base: String, ext: String, content: String) -> Result<String, String> {
    let s = state.get()?;
    let dir = dir.trim_matches('/').to_string();
    for n in 0..1000 {
        let name = if n == 0 { format!("{base}{ext}") } else { format!("{base} {n}{ext}") };
        let rel = if dir.is_empty() { name } else { format!("{dir}/{name}") };
        match s.vault.create_file(&rel, &content) {
            Ok(()) => {
                if let Ok(mut idx) = s.index.write() {
                    idx.update_file(&s.vault, &rel);
                }
                return Ok(rel);
            }
            Err(e) if e == "exists" => continue,
            Err(e) => return Err(e),
        }
    }
    Err("exists".into())
}

#[tauri::command(async)]
fn vault_exists(state: State<App>, path: String) -> Result<bool, String> {
    Ok(state.get()?.vault.exists(&path))
}

#[tauri::command(async)]
fn vault_stat(state: State<App>, path: String) -> Result<Entry, String> {
    state.get()?.vault.stat(&path)
}

#[tauri::command(async)]
fn vault_move(state: State<App>, from: String, to: String, update_links: bool, link_format: String) -> Result<links::MoveReport, String> {
    let s = state.get()?;
    let mut idx = s.index.write().map_err(|_| "poisoned".to_string())?;
    links::apply_move(&s.vault, &mut idx, &from, &to, links::LinkFormat::parse(&link_format), update_links)
}

#[tauri::command(async)]
fn vault_move_preview(state: State<App>, from: String, to: String, link_format: String) -> Result<links::MoveReport, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(links::plan_move(&idx, &from, &to, links::LinkFormat::parse(&link_format)).report)
}

#[tauri::command(async)]
fn vault_copy(state: State<App>, path: String) -> Result<String, String> {
    let s = state.get()?;
    let n = s.vault.copy_path(&path)?;
    if let Ok(mut idx) = s.index.write() {
        idx.update_file(&s.vault, &n);
    }
    Ok(n)
}

#[tauri::command(async)]
fn vault_delete(state: State<App>, paths: Vec<String>, mode: String, trash_folder: String) -> Result<(), String> {
    let s = state.get()?;
    let mode = TrashMode::parse(&mode);
    for p in &paths {
        s.vault.delete(p, mode, &trash_folder)?;
        if let Ok(mut idx) = s.index.write() {
            idx.update_file(&s.vault, p);
            idx.remove_prefix(p);
        }
    }
    Ok(())
}

#[tauri::command(async)]
fn vault_state_read(state: State<App>, name: String) -> Result<Option<String>, String> {
    state.get()?.vault.read_state(&name)
}

#[tauri::command(async)]
fn vault_state_write(state: State<App>, name: String, text: String) -> Result<(), String> {
    state.get()?.vault.write_state(&name, &text)
}

/// Shows a file or folder of the vault in the system file manager.
#[tauri::command(async)]
fn reveal(state: State<App>, path: String) -> Result<(), String> {
    let s = state.get()?;
    let abs = s.vault.resolve(&path).or_else(|e| if path.is_empty() { Ok(s.vault.root.clone()) } else { Err(e) })?;
    let is_dir = abs.is_dir();
    let shown = display_path(&abs);
    #[cfg(windows)]
    {
        let mut c = Command::new("explorer.exe");
        if is_dir {
            c.arg(&shown);
        } else {
            c.raw_arg(format!("/select,\"{shown}\""));
        }
        let _ = c.creation_flags(CREATE_NO_WINDOW).spawn();
    }
    #[cfg(not(windows))]
    {
        let target = if is_dir { PathBuf::from(&shown) } else { PathBuf::from(&shown).parent().map(Path::to_path_buf).unwrap_or_default() };
        let _ = Command::new("xdg-open").arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
    Ok(())
}

/// Opens a vault file with the system's default application (a PDF reader, an image viewer, ...).
#[tauri::command(async)]
fn vault_open_external(state: State<App>, path: String) -> Result<(), String> {
    let s = state.get()?;
    let abs = s.vault.resolve(&path)?;
    if !abs.is_file() {
        return Err("not_found".into());
    }
    open_in_browser(&display_path(&abs));
    Ok(())
}

// ───────────── index and search ─────────────

#[tauri::command(async)]
fn index_resolve(state: State<App>, target: String, from: String) -> Result<Resolved, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(idx.resolve(&target, &from))
}

#[tauri::command(async)]
fn index_backlinks(state: State<App>, path: String) -> Result<Backlinks, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(idx.backlinks(&path))
}

#[tauri::command(async)]
fn index_tags(state: State<App>) -> Result<Vec<TagCount>, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(idx.tags())
}

#[tauri::command(async)]
fn index_aliases(state: State<App>) -> Result<Vec<index::AliasEntry>, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(idx.aliases())
}

#[tauri::command(async)]
fn index_properties(state: State<App>) -> Result<Vec<PropertyInfo>, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(idx.properties())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteInfo {
    headings: Vec<parse::Heading>,
    blocks: Vec<String>,
    tags: Vec<String>,
}

#[tauri::command(async)]
fn index_note_info(state: State<App>, path: String) -> Result<NoteInfo, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(match idx.notes.get(&path) {
        Some(n) => NoteInfo { headings: n.parsed.headings.clone(), blocks: n.parsed.blocks.clone(), tags: n.parsed.tags.clone() },
        None => NoteInfo { headings: Vec::new(), blocks: Vec::new(), tags: Vec::new() },
    })
}

/// Existing note paths a link target can still resolve to (for unresolved-link styling in one batch).
#[tauri::command(async)]
fn index_resolve_many(state: State<App>, targets: Vec<String>, from: String) -> Result<Vec<Resolved>, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(targets.iter().map(|t| idx.resolve(t, &from)).collect())
}

#[tauri::command(async)]
fn index_set_excluded(state: State<App>, excluded: Vec<String>) -> Result<(), String> {
    state.get()?.reindex(excluded);
    Ok(())
}

#[tauri::command(async)]
fn index_stats(state: State<App>) -> Result<IndexStats, String> {
    let s = state.get()?;
    let st = *s.stats.lock().map_err(|_| "poisoned".to_string())?;
    Ok(st)
}

#[tauri::command(async)]
fn vault_search(state: State<App>, query: String, options: search::Options) -> Result<search::SearchResult, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(search::search(&idx, &query, &options))
}

// ───────────── templates and daily notes ─────────────

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TemplateArgs {
    date_format: String,
    time_format: String,
    lang: String,
}

#[tauri::command(async)]
fn template_insert(state: State<App>, template: String, note_text: String, title: String, args: TemplateArgs) -> Result<template::Inserted, String> {
    let s = state.get()?;
    let (text, _) = s.vault.read_text(&template)?;
    let now = chrono::Local::now().naive_local();
    let v = template::Vars { title: &title, now, date_format: &args.date_format, time_format: &args.time_format, lang: &args.lang };
    Ok(template::insert_into(&text, &note_text, &v))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DailyResult {
    path: String,
    created: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DailyArgs {
    /// `YYYY-MM-DD` of the day to open; today when missing.
    #[serde(default)]
    date: Option<String>,
    folder: String,
    format: String,
    template: String,
    date_format: String,
    time_format: String,
    lang: String,
}

/// Returns today's note, creating it from the template when it does not exist.
#[tauri::command(async)]
fn daily_open(state: State<App>, args: DailyArgs) -> Result<DailyResult, String> {
    let s = state.get()?;
    let now = match args.date.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
        Some(d) => {
            let t = chrono::Local::now().time();
            d.and_time(t)
        }
        None => chrono::Local::now().naive_local(),
    };
    let path = template::daily_path(&args.folder, &args.format, &now, &args.lang);
    if s.vault.exists(&path) {
        return Ok(DailyResult { path, created: false });
    }
    let title = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".md").to_string();
    let body = if args.template.trim().is_empty() {
        String::new()
    } else {
        match s.vault.read_text(&args.template) {
            Ok((t, _)) => {
                let v = template::Vars { title: &title, now, date_format: &args.date_format, time_format: &args.time_format, lang: &args.lang };
                let ins = template::insert_into(&t, "", &v);
                format!("{}{}", ins.frontmatter.unwrap_or_default(), ins.body)
            }
            Err(_) => String::new(),
        }
    };
    s.vault.create_file(&path, &body)?;
    if let Ok(mut idx) = s.index.write() {
        idx.update_file(&s.vault, &path);
    }
    Ok(DailyResult { path, created: true })
}

/// The note names (without folder and extension) `format` gives for each `YYYY-MM-DD` date: the calendar uses them to mark days.
#[tauri::command]
fn format_dates(format: String, lang: String, dates: Vec<String>) -> Vec<String> {
    let fmt = if format.trim().is_empty() { "YYYY-MM-DD".to_string() } else { format };
    dates
        .iter()
        .map(|d| match chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d") {
            Ok(date) => template::format_moment(&fmt, &date.and_hms_opt(12, 0, 0).unwrap(), &lang),
            Err(_) => String::new(),
        })
        .collect()
}

/// The vault that is open, without opening it again: a second window attaches to the one index and watcher.
#[tauri::command]
fn vault_current(state: State<App>) -> Option<VaultInfo> {
    let s = state.get().ok()?;
    Some(VaultInfo { name: s.vault.name.clone(), root: display_path(&s.vault.root) })
}

/// Opens another window on the same vault. The frontend of that window attaches to the open session.
#[tauri::command]
async fn open_window(app: tauri::AppHandle, open: Option<String>, probe: Option<bool>) -> Result<String, String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(2);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let label = format!("win{n}");
    let mut url = String::from("index.html?window=2");
    if let Some(p) = open.filter(|p| !p.is_empty()) {
        url.push_str("&open=");
        for b in p.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                url.push(b as char);
            } else {
                url.push_str(&format!("%{b:02X}"));
            }
        }
    }
    if probe == Some(true) {
        url.push_str("&probe=1");
    }
    tauri::WebviewWindowBuilder::new(&app, &label, tauri::WebviewUrl::App(url.into()))
        .title("Notora")
        .inner_size(1000.0, 720.0)
        .min_inner_size(520.0, 360.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(label)
}

/// How many windows are open.
#[tauri::command]
fn window_count(app: tauri::AppHandle) -> usize {
    app.webview_windows().len()
}

/// `format` applied to the current time: the live sample next to date-format settings.
#[tauri::command]
fn format_date(format: String, lang: String) -> String {
    template::format_moment(&format, &chrono::Local::now().naive_local(), &lang)
}

// ───────────── updates (NIMVORO contract) ─────────────

/// Folder that holds `launcher.json`: `%APPDATA%\NIMVORO` on Windows, `~/.config/NIMVORO` on Linux.
#[cfg(windows)]
fn nimvoro_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("NIMVORO"))
}

#[cfg(not(windows))]
fn nimvoro_dir() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("NIMVORO"))
}

/// Path to the launcher (NIMVORO.exe, or the AppImage / binary on Linux), which it records in `launcher.json`.
pub fn launcher_path() -> Option<PathBuf> {
    let text = read_text(&nimvoro_dir()?.join("launcher.json"))?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let p = PathBuf::from(v.get("path")?.as_str()?);
    p.exists().then_some(p)
}

#[derive(Serialize, Deserialize)]
struct Latest {
    tag: String,
    url: String,
}

/// Release found by the last check, and the progress of a running self-update.
pub struct Upd {
    release: Mutex<Option<Release>>,
    phase: selfupdate::Shared,
}

impl Default for Upd {
    fn default() -> Self {
        Self { release: Mutex::new(None), phase: std::sync::Arc::new(Mutex::new(Phase::Idle)) }
    }
}

/// Latest release of the repo through curl, or None when the check failed (or there is no repo yet).
#[tauri::command(async)]
fn check_update(upd: State<Upd>) -> Option<Latest> {
    let r = selfupdate::fetch_release(TOOL_ID, REPO)?;
    let latest = Latest { tag: r.tag.clone(), url: r.html_url.clone() };
    *upd.release.lock().ok()? = Some(r);
    Some(latest)
}

/// Starts the update. Returns `"launcher"` (handed to `<launcher> --update <id>`, the app should exit),
/// `"self"` (the app updates itself in the background: poll `update_phase`) or `"page"` (the release page was opened).
#[tauri::command]
fn apply_update(upd: State<Upd>) -> &'static str {
    let busy = !matches!(upd.phase.lock().map(|p| p.clone()), Ok(Phase::Idle | Phase::Failed(_)) | Err(_));
    if busy {
        return "self";
    }
    let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from));
    let writable = dir.as_deref().is_some_and(selfupdate::dir_writable);
    match selfupdate::choose_route(launcher_path(), writable) {
        Route::Launcher(exe) => {
            if Command::new(&exe).args(["--update", TOOL_ID]).spawn().is_ok() {
                return "launcher";
            }
        }
        Route::SelfUpdate => {
            let release = upd.release.lock().ok().and_then(|g| g.clone());
            if let Some(r) = release {
                selfupdate::set_phase(&upd.phase, Phase::Downloading { done: 0, total: 0 });
                selfupdate::run(TOOL_ID, r, upd.phase.clone(), selfupdate::Restart::default());
                return "self";
            }
        }
        Route::OpenPage => {}
    }
    open_in_browser(&format!("https://github.com/{REPO}/releases/latest"));
    "page"
}

/// Progress of the self-update for the UI: `{ phase, done, total, error }`.
#[tauri::command]
fn update_phase(upd: State<Upd>) -> serde_json::Value {
    let p = upd.phase.lock().map(|p| p.clone()).unwrap_or(Phase::Idle);
    let (name, done, total, error) = match p {
        Phase::Idle => ("idle", 0, 0, None),
        Phase::Downloading { done, total } => ("downloading", done, total, None),
        Phase::Verifying => ("verifying", 0, 0, None),
        Phase::Installing => ("installing", 0, 0, None),
        Phase::Restarting => ("restarting", 0, 0, None),
        Phase::Failed(e) => ("failed", 0, 0, Some(error_code(e))),
    };
    serde_json::json!({ "phase": name, "done": done, "total": total, "error": error })
}

fn error_code(e: UpdateError) -> &'static str {
    match e {
        UpdateError::Download => "download",
        UpdateError::BadDigest => "digest",
        UpdateError::NoDigest => "nodigest",
        UpdateError::NoAsset | UpdateError::Extract | UpdateError::BadPackage => "package",
        UpdateError::SwapFailed => "install",
        UpdateError::Restart => "restart",
        UpdateError::SaveFailed => "save",
    }
}

#[cfg(windows)]
fn open_in_browser(url: &str) {
    let _ = Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).creation_flags(CREATE_NO_WINDOW).spawn();
}

/// Linux: the default browser through xdg-open (callers already restrict the URL).
#[cfg(not(windows))]
fn open_in_browser(url: &str) {
    let _ = Command::new("xdg-open").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Only links to the project's GitHub and the support page are opened.
#[tauri::command]
fn open_url(url: String) {
    if url.starts_with("https://github.com/GrigoryyKach/") || url == "https://donatello.to/MicsGame" {
        open_in_browser(&url);
    }
}

// ───────────── Dataview, Bases, start page ─────────────

#[tauri::command(async)]
fn dql_run(state: State<App>, query: String, this: String) -> Result<dql::QueryOut, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(dql::run_query(&idx, &query, &this))
}

#[tauri::command(async)]
fn dql_inline(state: State<App>, expr: String, this: String) -> Result<serde_json::Value, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(dql::run_inline(&idx, &expr, &this))
}

#[tauri::command(async)]
fn base_run(state: State<App>, path: String, view: usize) -> Result<bases::BaseOut, String> {
    let s = state.get()?;
    let (text, _) = s.vault.read_text(&path)?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    Ok(bases::run_base(&idx, &path, &text, view))
}

#[tauri::command(async)]
fn start_stats(state: State<App>) -> Result<stats::StartStats, String> {
    let s = state.get()?;
    let idx = s.index.read().map_err(|_| "poisoned".to_string())?;
    let now = chrono::Local::now();
    let today = now.format("%Y-%m-%d").to_string();
    let week_ago = (now - chrono::Duration::days(7)).timestamp_millis();
    Ok(stats::start_stats(&idx, &today, week_ago))
}

/// A link the user clicked in a note: web pages and e-mail addresses open in the default application.
#[tauri::command]
fn open_link(url: String) {
    let lower = url.to_ascii_lowercase();
    let clean = !url.chars().any(|c| c.is_control() || c == '"' || c == ' ');
    if clean && (lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")) {
        open_in_browser(&url);
    }
}

// ───────────── window state ─────────────

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
pub struct WinState {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub maximized: bool,
}

/// A saved window is restored only if its title bar would be reachable on one of the monitors.
pub fn fits(state: &WinState, monitors: &[(i32, i32, u32, u32)]) -> bool {
    if state.w < 300 || state.h < 200 {
        return false;
    }
    // A 120 x 40 strip at the top-left of the window must lie inside some monitor.
    let (sx0, sy0, sx1, sy1) = (state.x + 40, state.y, state.x + 160, state.y + 40);
    monitors.iter().any(|&(mx, my, mw, mh)| sx0 >= mx && sy0 >= my && sx1 <= mx + mw as i32 && sy1 <= my + mh as i32)
}

struct Live(Mutex<WinState>);

fn window_file() -> PathBuf {
    data_dir().join("window.json")
}

fn restore_window(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    let saved: Option<WinState> = read_text(&window_file()).and_then(|t| serde_json::from_str(&t).ok());
    if let Some(s) = saved {
        let monitors: Vec<(i32, i32, u32, u32)> = win
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height))
            .collect();
        if fits(&s, &monitors) {
            let _ = win.set_size(PhysicalSize::new(s.w, s.h));
            let _ = win.set_position(PhysicalPosition::new(s.x, s.y));
            if s.maximized {
                let _ = win.maximize();
            }
            if let Some(live) = app.try_state::<Live>() {
                *live.0.lock().unwrap() = s;
            }
        } else {
            let _ = win.center();
        }
    }
}

/// The window starts hidden and the frontend calls this once the first screen is painted (no white flash).
#[tauri::command]
fn show_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn track_window(window: &tauri::Window, event: &WindowEvent) {
    // Only the main window's size and place are remembered.
    if window.label() != "main" {
        return;
    }
    let Some(live) = window.app_handle().try_state::<Live>() else { return };
    match event {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
            let mut s = live.0.lock().unwrap();
            s.maximized = window.is_maximized().unwrap_or(false);
            if !s.maximized && !window.is_minimized().unwrap_or(false) {
                if let (Ok(p), Ok(sz)) = (window.outer_position(), window.outer_size()) {
                    s.x = p.x;
                    s.y = p.y;
                    s.w = sz.width;
                    s.h = sz.height;
                }
            }
        }
        WindowEvent::CloseRequested { .. } => {
            let s = *live.0.lock().unwrap();
            if s.w > 0 {
                if let Ok(text) = serde_json::to_string(&s) {
                    let _ = write_atomic(&window_file(), &text);
                }
            }
        }
        _ => {}
    }
}

pub fn run() {
    let _ = STARTED.set(Instant::now());
    // After a self-update: wait for the old process, then remove its leftovers.
    selfupdate::startup(TOOL_ID);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Upd::default())
        .manage(App::default())
        .manage(gsync::manager::SyncMgr::default())
        .manage(Live(Mutex::new(WinState::default())))
        .setup(|app| {
            restore_window(app.handle());
            gsync::manager::start_scheduler(app.handle().clone());
            // Safety net: the window is shown even if the frontend never reports in.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(6));
                if let Some(w) = handle.get_webview_window("main") {
                    let _ = w.show();
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| track_window(window, event))
        .invoke_handler(tauri::generate_handler![
            init_state,
            save_config,
            write_report,
            exit_app,
            demo_vault,
            show_window,
            vault_open,
            vault_create,
            vault_close,
            vault_list,
            vault_read,
            vault_read_bytes,
            vault_write,
            vault_write_bytes,
            vault_create_file,
            vault_create_dir,
            vault_new_unique,
            vault_exists,
            vault_stat,
            vault_move,
            vault_move_preview,
            vault_copy,
            vault_delete,
            vault_state_read,
            vault_state_write,
            reveal,
            vault_open_external,
            index_resolve,
            index_resolve_many,
            index_backlinks,
            index_tags,
            index_aliases,
            index_properties,
            index_note_info,
            index_set_excluded,
            index_stats,
            vault_search,
            template_insert,
            daily_open,
            format_dates,
            vault_current,
            open_window,
            window_count,
            pdf::pdf_export,
            pdf::pdf_info,
            format_date,
            check_update,
            apply_update,
            update_phase,
            open_url,
            open_link,
            dql_run,
            dql_inline,
            base_run,
            start_stats,
            gsync::manager::sync_info,
            gsync::manager::sync_connect,
            gsync::manager::sync_connect_cancel,
            gsync::manager::sync_disconnect,
            gsync::manager::sync_set_config,
            gsync::manager::sync_history,
            gsync::manager::sync_cancel,
            gsync::manager::sync_run,
            gsync::manager::sync_remote_vaults,
            gsync::manager::sync_restore,
            gsync::manager::sync_restore_plan,
            gsync::manager::sync_dev_mock
        ])
        .run(tauri::generate_context!())
        .expect("error while running Notora");
}
