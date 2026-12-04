//! The sync of one vault with its Google Drive folder `Notora/<vault name>`.
//!
//! Per file the rule is three-way against the state of the last sync (`.notora/sync-state.json`):
//! only local changed: upload; only remote changed: download; both changed: keep both (the Drive version becomes a
//! local "conflict" copy, the local file stays and is uploaded). Deletes travel only when the other side did not
//! change, and always go to a trash (the vault's, or the Drive trash). Nothing is ever overwritten silently.

use super::drive::{Drive, DriveError, RemoteFile};
use super::util::excluded_by;
use crate::selfupdate::sha256_file;
use crate::vault::{self, TrashMode, Vault};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// One run that would move more than this many files, or more than this percent of the Drive copy, to the Drive trash asks first.
pub const MASS_DELETE_COUNT: usize = 5;
pub const MASS_DELETE_PERCENT: usize = 20;
pub const REMOTE_ROOT: &str = "Notora";
pub const MANIFEST: &str = ".notora-sync.json";
const BUILTIN_EXCLUDES: &[&str] = &[
    ".trash",
    ".git",
    ".notora/sync-state.json",
    ".notora/sync-config.json",
    ".notora/sync-history.json",
    ".notora/workspace*",
    ".obsidian/workspace*",
    "*.notora-tmp",
];
const HISTORY_MAX: usize = 50;
const DETAILS_MAX: usize = 400;

// ───────────── files of the sync ─────────────

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// `off`, `15m`, `1h`, `6h` or `1d`.
    pub interval: String,
    pub excludes: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config { interval: "1h".into(), excludes: Vec::new() }
    }
}

pub fn interval_secs(s: &str) -> Option<u64> {
    match s {
        "15m" => Some(15 * 60),
        "1h" => Some(3600),
        "6h" => Some(6 * 3600),
        "1d" => Some(24 * 3600),
        _ => None,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FileRec {
    pub id: String,
    pub hash: String,
    pub size: u64,
    pub mtime: i64,
    pub rev: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub version: u32,
    pub account: String,
    pub root_id: String,
    pub vault_folder: String,
    pub manifest_id: String,
    pub page_token: String,
    pub files: BTreeMap<String, FileRec>,
    /// Folder path (`""` is the vault folder) to Drive id.
    pub folders: BTreeMap<String, String>,
    pub last_sync: i64,
    pub last_status: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Detail {
    pub kind: String,
    pub path: String,
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RunReport {
    pub id: i64,
    pub started: i64,
    pub finished: i64,
    pub trigger: String,
    pub mode: String,
    /// `ok`, `errors`, `offline`, `reauth`, `cancelled` or `failed`.
    pub status: String,
    pub uploaded: u32,
    pub downloaded: u32,
    pub deleted: u32,
    pub conflicts: u32,
    pub errors: u32,
    pub bytes_up: u64,
    pub bytes_down: u64,
    pub details: Vec<Detail>,
    pub conflict_files: Vec<String>,
    /// Files a sync would move to the Drive trash but did not, waiting for the user to confirm (a mass delete).
    pub pending_deletes: Vec<String>,
    /// Restore: local files whose content was replaced by the Drive version (the old ones went to the trash).
    pub replaced: u32,
    /// A restore plan (nothing was changed): files to download, and changed files the restore would replace.
    pub planned_downloads: u32,
    pub planned_replaces: u32,
    pub replace_files: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: String,
    pub done: u32,
    pub total: u32,
    pub bytes_done: u64,
    pub current: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// Upload, download, resolve.
    Both,
    /// Only bring remote content here: no uploads, no remote deletes, no local deletes.
    PullOnly,
}

fn notora_dir(root: &Path) -> PathBuf {
    root.join(".notora")
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    vault::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

pub fn load_config(root: &Path) -> Config {
    read_json(&notora_dir(root).join("sync-config.json"))
}
pub fn save_config(root: &Path, c: &Config) -> Result<(), String> {
    write_json(&notora_dir(root).join("sync-config.json"), c)
}
pub fn load_state(root: &Path) -> State {
    read_json(&notora_dir(root).join("sync-state.json"))
}
pub fn save_state(root: &Path, s: &State) -> Result<(), String> {
    write_json(&notora_dir(root).join("sync-state.json"), s)
}
pub fn load_history(root: &Path) -> Vec<RunReport> {
    read_json(&notora_dir(root).join("sync-history.json"))
}
fn push_history(root: &Path, r: &RunReport) {
    let mut h = load_history(root);
    h.insert(0, r.clone());
    h.truncate(HISTORY_MAX);
    let _ = write_json(&notora_dir(root).join("sync-history.json"), &h);
}

/// Patterns that are never synced: the built-in list, the user's list and the vault's own trash folder.
pub fn exclude_patterns(root: &Path, cfg: &Config) -> Vec<String> {
    let mut p: Vec<String> = BUILTIN_EXCLUDES.iter().map(|s| s.to_string()).collect();
    p.extend(cfg.excludes.iter().cloned());
    if let Ok(t) = fs::read_to_string(notora_dir(root).join("settings.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
            if v.get("trashMode").and_then(|m| m.as_str()) == Some("folder") {
                let f = v.get("trashFolder").and_then(|m| m.as_str()).unwrap_or(".trash").trim().trim_matches('/').to_string();
                if !f.is_empty() {
                    p.push(f);
                }
            }
        }
    }
    p
}

fn trash_settings(root: &Path) -> (TrashMode, String) {
    let v: serde_json::Value = fs::read_to_string(notora_dir(root).join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    (TrashMode::parse(v.get("trashMode").and_then(|m| m.as_str()).unwrap_or("system")), v.get("trashFolder").and_then(|m| m.as_str()).unwrap_or(".trash").to_string())
}

// ───────────── local files ─────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub size: u64,
    pub mtime: i64,
}

/// Every file of the vault that is not excluded. Links are not followed.
pub fn scan(root: &Path, patterns: &[String]) -> BTreeMap<String, Local> {
    let mut out = BTreeMap::new();
    fn walk(dir: &Path, rel: &str, patterns: &[String], out: &mut BTreeMap<String, Local>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if excluded_by(patterns, &r) {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                walk(&e.path(), &r, patterns, out);
            } else if ft.is_file() {
                if let Ok(m) = e.metadata() {
                    out.insert(r, Local { size: m.len(), mtime: vault::mtime_ms(&m) });
                }
            }
        }
    }
    walk(root, "", patterns, &mut out);
    out
}

/// The absolute path for a vault-relative path from the outside world (Drive names), checked for escapes.
fn local_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let parts = vault::clean_rel(rel)?;
    if parts.is_empty() {
        return Err("empty".into());
    }
    for p in &parts {
        if p.starts_with('.') {
            // Dot folders (`.notora`, `.obsidian`) are allowed; the name rules below still apply to the rest.
            if p == "." || p == ".." {
                return Err("escape".into());
            }
            continue;
        }
        vault::validate_name(p).map_err(|e| e.to_string())?;
    }
    let mut full = root.to_path_buf();
    for p in &parts {
        full.push(p);
    }
    // The deepest existing ancestor must lie inside the vault once links are resolved.
    let mut cur: &Path = &full;
    loop {
        if fs::symlink_metadata(cur).is_ok() {
            let canon = cur.canonicalize().map_err(|_| "escape".to_string())?;
            let rootc = root.canonicalize().map_err(|_| "escape".to_string())?;
            if !canon.starts_with(&rootc) {
                return Err("escape".into());
            }
            break;
        }
        match cur.parent() {
            Some(p) => cur = p,
            None => return Err("escape".into()),
        }
    }
    Ok(full)
}

fn rec_from(path: &Path, id: &str, rev: &str, hash: &str) -> FileRec {
    let m = fs::metadata(path).ok();
    FileRec { id: id.to_string(), hash: hash.to_string(), size: m.as_ref().map(|m| m.len()).unwrap_or(0), mtime: m.as_ref().map(vault::mtime_ms).unwrap_or(0), rev: rev.to_string() }
}

fn parent_of(p: &str) -> &str {
    p.rfind('/').map(|i| &p[..i]).unwrap_or("")
}
fn name_of(p: &str) -> &str {
    p.rfind('/').map(|i| &p[i + 1..]).unwrap_or(p)
}

/// "Note.md" -> "Note (conflict 2026-12-04 1530 from Drive).md", numbered if that exists.
pub fn conflict_path(root: &Path, rel: &str, stamp: &str) -> String {
    let (stem, ext) = vault::split_ext(name_of(rel));
    let dir = parent_of(rel);
    let mut n = 1;
    loop {
        let suffix = if n == 1 { String::new() } else { format!(" {n}") };
        let name = format!("{stem} (conflict {stamp} from Drive{suffix}){ext}");
        let cand = if dir.is_empty() { name } else { format!("{dir}/{name}") };
        if fs::symlink_metadata(root.join(&cand)).is_err() {
            return cand;
        }
        n += 1;
    }
}

/// Puts a local file in a trash: a normal note by the vault's trash setting, a settings file in `.trash/`.
fn trash_local(root: &Path, rel: &str) -> Result<(), String> {
    let (mode, folder) = trash_settings(root);
    if rel.starts_with('.') {
        let src = local_path(root, rel)?;
        if mode == TrashMode::Permanent {
            return fs::remove_file(&src).map_err(|e| e.to_string());
        }
        let mut dest = root.join(".trash").join(rel);
        let mut n = 2;
        while dest.exists() {
            dest = root.join(".trash").join(format!("{rel}.{n}"));
            n += 1;
        }
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        return fs::rename(&src, &dest).map_err(|e| e.to_string());
    }
    Vault::open(root)?.delete(rel, mode, &folder)
}

// ───────────── the run ─────────────

pub struct Ctx<'a> {
    pub root: &'a Path,
    pub vault_name: &'a str,
    pub drive: &'a Drive,
    pub cancel: &'a AtomicBool,
    pub deadline: Option<Instant>,
    pub on_progress: &'a dyn Fn(&Progress),
}

pub struct Options {
    pub mode: Mode,
    pub trigger: String,
    /// Restore: use this existing Drive folder as the vault folder.
    pub use_folder: Option<String>,
    /// The user confirmed a large number of Drive deletes (see `MASS_DELETE_COUNT`).
    pub allow_mass_delete: bool,
    /// Restore: leave files that differ from Drive alone (the default is to replace them with the Drive version).
    pub keep_local: bool,
    /// Only work out what a restore would do and report it; change nothing here or on Drive.
    pub plan_only: bool,
}

#[allow(dead_code)]
enum Act {
    Upload { path: String, id: Option<String> },
    Download { path: String, id: String, rev: String, size: u64 },
    Conflict { path: String, id: String, rev: String, size: u64 },
    TrashLocal(String),
    TrashRemote { path: String, id: String },
    Adopt { path: String, rec: FileRec },
    Drop(String),
    /// Restore with "keep my changed files": leave the file, remember Drive's version as the base.
    Keep { path: String, id: String, rev: String },
    MoveRemote { from: String, to: String, id: String },
    RenameLocal { from: String, to: String },
}

struct Abort(String);

struct Run<'a, 'b> {
    c: &'b Ctx<'a>,
    state: State,
    report: RunReport,
    progress: Progress,
    hashes: HashMap<String, String>,
    dirty: u32,
}

fn plain(e: &DriveError) -> String {
    e.text()
}

impl<'a, 'b> Run<'a, 'b> {
    fn note(&mut self, kind: &str, path: &str, note: &str) {
        if self.report.details.len() < DETAILS_MAX || kind == "error" || kind == "conflict" {
            self.report.details.push(Detail { kind: kind.into(), path: path.into(), note: note.into() });
        }
    }

    fn error(&mut self, path: &str, msg: &str) {
        self.report.errors += 1;
        self.note("error", path, msg);
    }

    fn stop_check(&self) -> Result<(), Abort> {
        if self.c.cancel.load(Ordering::Relaxed) || self.c.deadline.is_some_and(|d| Instant::now() > d) {
            return Err(Abort("cancelled".into()));
        }
        Ok(())
    }

    fn tick(&mut self, current: &str) {
        self.progress.current = current.to_string();
        (self.c.on_progress)(&self.progress);
    }

    fn hash_of(&mut self, path: &str) -> Result<String, String> {
        if let Some(h) = self.hashes.get(path) {
            return Ok(h.clone());
        }
        let abs = local_path(self.c.root, path)?;
        let h = sha256_file(&abs).map_err(|e| e.to_string())?;
        self.hashes.insert(path.to_string(), h.clone());
        Ok(h)
    }

    fn save(&mut self) {
        let _ = save_state(self.c.root, &self.state);
        self.dirty = 0;
    }

    fn bump(&mut self) {
        self.dirty += 1;
        if self.dirty >= 25 {
            self.save();
        }
    }

    fn dir_id(&mut self, dir: &str) -> Result<String, DriveError> {
        if let Some(id) = self.state.folders.get(dir) {
            return Ok(id.clone());
        }
        let parent = self.dir_id(parent_of(dir))?;
        let id = self.c.drive.ensure_folder(name_of(dir), &parent)?;
        self.state.folders.insert(dir.to_string(), id.clone());
        Ok(id)
    }

    fn map_err(&self, e: DriveError) -> Abort {
        Abort(plain(&e))
    }
}

fn fatal(e: &DriveError) -> bool {
    matches!(e, DriveError::Offline | DriveError::Reauth | DriveError::Cancelled)
}

fn status_of(reason: &str) -> &'static str {
    match reason {
        "offline" => "offline",
        "reauth" => "reauth",
        "cancelled" => "cancelled",
        _ => "failed",
    }
}

/// One sync run. Never panics on bad input; every outcome is in the returned report (also saved to the history).
pub fn run_sync(c: &Ctx, opts: &Options) -> RunReport {
    let started = now_ms();
    let mut run = Run {
        c,
        state: load_state(c.root),
        report: RunReport { id: started, started, trigger: opts.trigger.clone(), mode: if opts.mode == Mode::Both { "sync".into() } else { "pull".into() }, ..Default::default() },
        progress: Progress { phase: "prepare".into(), ..Default::default() },
        hashes: HashMap::new(),
        dirty: 0,
    };
    let outcome = sync_inner(&mut run, opts);
    run.report.status = match outcome {
        Ok(()) if run.report.errors == 0 => "ok".into(),
        Ok(()) => "errors".into(),
        Err(Abort(reason)) => {
            run.note("error", "", &reason);
            run.report.errors += 1;
            status_of(&reason).into()
        }
    };
    run.report.finished = now_ms();
    if opts.plan_only {
        return run.report;
    }
    run.state.last_sync = now_ms();
    run.state.last_status = run.report.status.clone();
    run.save();
    run.report.finished = now_ms();
    push_history(c.root, &run.report);
    (c.on_progress)(&Progress { phase: "done".into(), ..run.progress.clone() });
    run.report
}

fn sync_inner(run: &mut Run, opts: &Options) -> Result<(), Abort> {
    let c = run.c;
    let drive = c.drive;
    let cfg = load_config(c.root);
    let patterns = exclude_patterns(c.root, &cfg);

    // 1. The remote folder.
    run.tick("");
    if let Some(folder) = &opts.use_folder {
        // A restore starts from a clean state: whatever an older state says about this folder (files "deleted here",
        // "already synced") must not steer it. The state is rebuilt from what the restore brings.
        let f = drive.get_file(folder).map_err(|e| run.map_err(e))?;
        let acct = std::mem::take(&mut run.state.account);
        run.state = State { account: acct, root_id: folder.clone(), vault_folder: f.name, ..Default::default() };
    }
    let mut fresh_remote = false;
    if !run.state.root_id.is_empty() {
        match drive.get_file(&run.state.root_id) {
            Ok(f) if !f.trashed => {}
            Ok(_) | Err(DriveError::NotFound) => {
                // The Drive folder is gone: start over from this computer (the files here are the master copy).
                run.note("info", "", "the Drive folder was removed; backing up again");
                let acct = std::mem::take(&mut run.state.account);
                run.state = State { account: acct, ..Default::default() };
            }
            Err(e) => return Err(run.map_err(e)),
        }
    }
    if run.state.root_id.is_empty() && opts.mode != Mode::Both {
        return Err(Abort("nothing on Drive to pull yet".into()));
    }
    if run.state.root_id.is_empty() {
        let notora = drive.ensure_folder(REMOTE_ROOT, "root").map_err(|e| run.map_err(e))?;
        let name = c.vault_name.to_string();
        let vf = drive.ensure_folder(&name, &notora).map_err(|e| run.map_err(e))?;
        run.state.root_id = vf.clone();
        run.state.vault_folder = name;
        run.state.folders.clear();
        run.state.files.clear();
        run.state.page_token.clear();
        fresh_remote = true;
    }
    let root_id = run.state.root_id.clone();
    run.state.folders.insert(String::new(), root_id.clone());
    run.stop_check()?;

    // 2. What is on Drive now.
    run.progress.phase = "remote".into();
    run.tick("");
    let mut new_token = String::new();
    let mut remote: BTreeMap<String, RemoteFile> = BTreeMap::new();
    let mut full = run.state.page_token.is_empty();
    if !full {
        match drive.changes(&run.state.page_token) {
            Ok((changes, tok)) => {
                new_token = tok;
                let id_to_dir: HashMap<String, String> = run.state.folders.iter().map(|(p, i)| (i.clone(), p.clone())).collect();
                let by_id: HashMap<String, String> = run.state.files.iter().map(|(p, r)| (r.id.clone(), p.clone())).collect();
                for (p, r) in &run.state.files {
                    remote.insert(p.clone(), RemoteFile { id: r.id.clone(), rev: r.rev.clone(), size: r.size, name: name_of(p).into(), ..Default::default() });
                }
                for ch in changes {
                    if ch.removed || ch.file.as_ref().is_some_and(|f| f.trashed) {
                        if id_to_dir.contains_key(&ch.file_id) && ch.file_id != root_id {
                            full = true; // a folder went away: look at everything
                            break;
                        }
                        if let Some(p) = by_id.get(&ch.file_id) {
                            remote.remove(p);
                        }
                        continue;
                    }
                    let Some(f) = ch.file else { continue };
                    let Some(parent) = f.parents.first() else { continue };
                    if f.folder {
                        if id_to_dir.contains_key(&f.id) {
                            // A known folder was renamed or moved: look at everything.
                            let known = &id_to_dir[&f.id];
                            let now_at = id_to_dir.get(parent).map(|d| if d.is_empty() { f.name.clone() } else { format!("{d}/{}", f.name) });
                            if now_at.as_deref() != Some(known.as_str()) {
                                full = true;
                                break;
                            }
                        } else if id_to_dir.contains_key(parent) {
                            full = true; // a new folder in our tree
                            break;
                        }
                        continue;
                    }
                    let Some(dir) = id_to_dir.get(parent) else { continue }; // not ours
                    let path = if dir.is_empty() { f.name.clone() } else { format!("{dir}/{}", f.name) };
                    if dir.is_empty() && f.name == MANIFEST {
                        run.state.manifest_id = f.id.clone();
                        continue;
                    }
                    if let Some(old) = by_id.get(&f.id) {
                        if *old != path {
                            remote.remove(old);
                        }
                    }
                    remote.insert(path, f);
                }
            }
            Err(e) if fatal(&e) => return Err(run.map_err(e)),
            Err(_) => full = true, // an expired page token or anything odd: list everything
        }
    }
    if full {
        remote.clear();
        new_token = drive.start_page_token().map_err(|e| run.map_err(e))?;
        run.state.folders.clear();
        run.state.folders.insert(String::new(), root_id.clone());
        let mut stack = vec![(String::new(), root_id.clone())];
        while let Some((dir, id)) = stack.pop() {
            run.stop_check()?;
            let kids = drive.list_children(&id).map_err(|e| run.map_err(e))?;
            let mut seen = BTreeSet::new();
            for k in kids {
                let path = if dir.is_empty() { k.name.clone() } else { format!("{dir}/{}", k.name) };
                if k.folder {
                    if seen.insert(format!("d:{}", k.name)) {
                        run.state.folders.insert(path.clone(), k.id.clone());
                        stack.push((path, k.id));
                    }
                } else if dir.is_empty() && k.name == MANIFEST {
                    run.state.manifest_id = k.id;
                } else if seen.insert(format!("f:{}", k.name)) {
                    remote.insert(path, k);
                } else {
                    run.note("info", &path, "more than one Drive file has this name; the first is used");
                }
            }
        }
    }
    // Remote paths this app never syncs, or that this computer could not store.
    remote.retain(|p, _| !excluded_by(&patterns, p) && !p.contains("//") && !p.starts_with('/'));

    // 3. What is here now.
    run.progress.phase = "local".into();
    run.tick("");
    let mut local = scan(c.root, &patterns);
    let mut sfiles = run.state.files.clone();
    run.stop_check()?;

    let mut acts: Vec<Act> = Vec::new();
    let both = opts.mode == Mode::Both;

    // Renames made on Drive: the same file id at a new path. Carry them out here instead of delete + download.
    {
        let mut by_id: HashMap<String, String> = HashMap::new();
        for (p, r) in &remote {
            by_id.insert(r.id.clone(), p.clone());
        }
        let moves: Vec<(String, String)> = sfiles
            .iter()
            .filter(|(p, _)| !remote.contains_key(*p))
            .filter_map(|(p, s)| by_id.get(&s.id).map(|q| (p.clone(), q.clone())))
            .collect();
        for (from, to) in moves {
            let unchanged = match (local.get(&from), sfiles.get(&from)) {
                (Some(l), Some(s)) => (l.size == s.size && l.mtime == s.mtime) || run.hash_of(&from).map(|h| h == s.hash).unwrap_or(false),
                _ => false,
            };
            if unchanged && !local.contains_key(&to) && !sfiles.contains_key(&to) && local_path(c.root, &to).is_ok() {
                acts.push(Act::RenameLocal { from: from.clone(), to: to.clone() });
                if let Some(s) = sfiles.remove(&from) {
                    sfiles.insert(to.clone(), s);
                }
                if let Some(l) = local.remove(&from) {
                    local.insert(to.clone(), l);
                }
                if let Some(h) = run.hashes.remove(&from) {
                    run.hashes.insert(to, h);
                }
            }
        }
    }

    // Renames made here: a new local file with the content of a file that vanished and is unchanged on Drive.
    if both {
        let gone: Vec<String> = sfiles.keys().filter(|p| !local.contains_key(*p) && remote.get(*p).is_some_and(|r| r.rev == sfiles[*p].rev)).cloned().collect();
        if !gone.is_empty() {
            let fresh: Vec<String> = local.keys().filter(|p| !sfiles.contains_key(*p) && !remote.contains_key(*p)).cloned().collect();
            let mut taken: BTreeSet<String> = BTreeSet::new();
            for from in gone {
                let want = sfiles[&from].clone();
                for to in &fresh {
                    if taken.contains(to) || local[to].size != want.size {
                        continue;
                    }
                    if run.hash_of(to).map(|h| h == want.hash).unwrap_or(false) {
                        taken.insert(to.clone());
                        acts.push(Act::MoveRemote { from: from.clone(), to: to.clone(), id: want.id.clone() });
                        let r = remote.remove(&from);
                        sfiles.remove(&from);
                        let mut rec = want.clone();
                        rec.mtime = local[to].mtime;
                        sfiles.insert(to.clone(), rec);
                        if let Some(r) = r {
                            remote.insert(to.clone(), r);
                        }
                        break;
                    }
                }
            }
        }
    }

    // The three-way rule for every path.
    let mut paths: BTreeSet<String> = BTreeSet::new();
    paths.extend(local.keys().cloned());
    paths.extend(sfiles.keys().cloned());
    paths.extend(remote.keys().cloned());
    for p in paths {
        let l = local.get(&p).cloned();
        let s = sfiles.get(&p).cloned();
        let r = remote.get(&p).cloned();
        let local_changed = |run: &mut Run| -> bool {
            match (&l, &s) {
                (None, _) => false,
                (Some(_), None) => true,
                (Some(l), Some(s)) => {
                    if l.size == s.size && l.mtime == s.mtime {
                        false
                    } else {
                        run.hash_of(&p).map(|h| h != s.hash).unwrap_or(true)
                    }
                }
            }
        };
        let remote_changed = |s: &Option<FileRec>, r: &RemoteFile| s.as_ref().is_none_or(|s| s.rev != r.rev);
        match (&l, &s, &r) {
            (None, None, None) => {}
            (None, Some(_), None) => acts.push(Act::Drop(p.clone())),
            (Some(_), None, None) => {
                if both {
                    acts.push(Act::Upload { path: p.clone(), id: None });
                }
            }
            (Some(_), Some(_), None) => {
                // Deleted on Drive.
                if both {
                    if local_changed(run) {
                        acts.push(Act::Upload { path: p.clone(), id: None }); // edited here since: keep it and put it back
                    } else {
                        acts.push(Act::TrashLocal(p.clone()));
                    }
                }
            }
            (None, None, Some(r)) => acts.push(Act::Download { path: p.clone(), id: r.id.clone(), rev: r.rev.clone(), size: r.size }),
            (None, Some(s), Some(r)) => {
                // Deleted here.
                // Pull-only (restore): a file missing here is always brought back, whatever the state says about it.
                if !both || remote_changed(&Some(s.clone()), r) {
                    acts.push(Act::Download { path: p.clone(), id: r.id.clone(), rev: r.rev.clone(), size: r.size });
                } else if both {
                    acts.push(Act::TrashRemote { path: p.clone(), id: r.id.clone() });
                }
            }
            (Some(_), None, Some(r)) => acts.push(Act::Conflict { path: p.clone(), id: r.id.clone(), rev: r.rev.clone(), size: r.size }),
            (Some(_), Some(_), Some(r)) => {
                let lc = local_changed(run);
                let rc = remote_changed(&s, r);
                match (lc, rc) {
                    (false, false) => {
                        // Keep the stored mtime fresh so the next scan does not hash again.
                        if let (Some(l), Some(s)) = (&l, &s) {
                            if l.mtime != s.mtime || l.size != s.size {
                                let mut rec = s.clone();
                                rec.mtime = l.mtime;
                                rec.size = l.size;
                                acts.push(Act::Adopt { path: p.clone(), rec });
                            }
                        }
                    }
                    (true, false) => {
                        if both {
                            acts.push(Act::Upload { path: p.clone(), id: Some(r.id.clone()) });
                        }
                    }
                    (false, true) => acts.push(Act::Download { path: p.clone(), id: r.id.clone(), rev: r.rev.clone(), size: r.size }),
                    (true, true) => acts.push(Act::Conflict { path: p.clone(), id: r.id.clone(), rev: r.rev.clone(), size: r.size }),
                }
            }
        }
    }

    // Restore: a file that differs is replaced by the Drive version, or left alone when the user asked to keep them.
    if !both && opts.keep_local {
        for a in acts.iter_mut() {
            if let Act::Conflict { path, id, rev, .. } = a {
                *a = Act::Keep { path: path.clone(), id: id.clone(), rev: rev.clone() };
            }
        }
    }
    if opts.plan_only {
        let mut downloads = 0;
        let mut replaces = Vec::new();
        for a in &acts {
            match a {
                Act::Download { .. } => downloads += 1,
                Act::Conflict { path, id, .. } => {
                    // Both exist: it only counts when the content differs.
                    let Ok(abs) = local_path(c.root, path) else { continue };
                    let tmp = tmp_name(&abs);
                    if let Some(dir) = tmp.parent() {
                        let _ = fs::create_dir_all(dir);
                    }
                    match drive.download(id, &tmp) {
                        Ok(()) => {
                            let same = sha256_file(&tmp).ok().is_some_and(|h| run.hash_of(path).ok().is_some_and(|l| l == h));
                            let _ = fs::remove_file(&tmp);
                            if !same {
                                replaces.push(path.clone());
                            }
                        }
                        Err(e) if fatal(&e) => {
                            let _ = fs::remove_file(&tmp);
                            return Err(run.map_err(e));
                        }
                        Err(_) => {
                            let _ = fs::remove_file(&tmp);
                        }
                    }
                }
                _ => {}
            }
        }
        run.report.planned_downloads = downloads;
        run.report.planned_replaces = replaces.len() as u32;
        run.report.replace_files = replaces.into_iter().take(50).collect();
        return Ok(());
    }

    // A large number of Drive deletes in one run waits for the user's yes.
    if both && !opts.allow_mass_delete {
        let doomed: Vec<String> = acts.iter().filter_map(|a| if let Act::TrashRemote { path, .. } = a { Some(path.clone()) } else { None }).collect();
        let n = doomed.len();
        if n > MASS_DELETE_COUNT || (n >= 2 && n * 100 > remote.len() * MASS_DELETE_PERCENT) {
            acts.retain(|a| !matches!(a, Act::TrashRemote { .. }));
            run.note("info", "", &format!("{n} files would go to the Drive trash; waiting for confirmation"));
            run.report.pending_deletes = doomed;
        }
    }

    // 4. Do it.
    run.progress.phase = "transfer".into();
    run.progress.total = acts.len() as u32;
    run.progress.done = 0;
    let mut aborted: Option<Abort> = None;
    let mut work = 0u32;
    for act in acts {
        if let Err(a) = run.stop_check() {
            aborted = Some(a);
            break;
        }
        let label = match &act {
            Act::Upload { path, .. } | Act::Download { path, .. } | Act::Conflict { path, .. } | Act::TrashLocal(path) | Act::TrashRemote { path, .. } | Act::Adopt { path, .. } | Act::Drop(path) | Act::Keep { path, .. } => path.clone(),
            Act::MoveRemote { to, .. } | Act::RenameLocal { to, .. } => to.clone(),
        };
        run.tick(&label);
        if !matches!(act, Act::Adopt { .. } | Act::Drop(_)) {
            work += 1;
        }
        if let Err(a) = apply(run, act, &local) {
            aborted = Some(a);
            break;
        }
        run.progress.done += 1;
    }
    let _ = fresh_remote;
    if let Some(a) = aborted {
        return Err(a);
    }

    // 5. Finish: the manifest and the page token (the token moves on only after a clean run).
    if run.report.errors == 0 {
        run.state.page_token = new_token;
    }
    // A pull never writes to Drive, the manifest included.
    if both && (work > 0 || run.state.manifest_id.is_empty()) {
        write_manifest(run);
    }
    Ok(())
}

fn write_manifest(run: &mut Run) {
    let files: BTreeMap<&String, serde_json::Value> = run.state.files.iter().map(|(p, r)| (p, serde_json::json!({"hash": r.hash, "size": r.size}))).collect();
    let body = serde_json::json!({"app": "Notora", "version": 1, "vault": run.state.vault_folder, "updated": now_ms(), "files": files});
    let tmp = run.c.drive.scratch.join(format!("manifest-{}.tmp", now_ms()));
    let _ = fs::create_dir_all(&run.c.drive.scratch);
    if fs::write(&tmp, body.to_string()).is_err() {
        return;
    }
    let existing = if run.state.manifest_id.is_empty() { None } else { Some(run.state.manifest_id.clone()) };
    let root = run.state.root_id.clone();
    let res = match run.c.drive.upload(&tmp, MANIFEST, &root, existing.as_deref()) {
        Err(DriveError::NotFound) => run.c.drive.upload(&tmp, MANIFEST, &root, None),
        other => other,
    };
    let _ = fs::remove_file(&tmp);
    if let Ok(f) = res {
        run.state.manifest_id = f.id;
    }
}

fn apply(run: &mut Run, act: Act, local: &BTreeMap<String, Local>) -> Result<(), Abort> {
    let c = run.c;
    let root = c.root;
    match act {
        Act::Drop(p) => {
            run.state.files.remove(&p);
            run.bump();
        }
        Act::Keep { path, id, rev } => {
            run.state.files.insert(path.clone(), FileRec { id, hash: String::new(), size: 0, mtime: 0, rev });
            run.note("keep", &path, "kept as it is here");
            run.bump();
        }
        Act::Adopt { path, rec } => {
            run.state.files.insert(path, rec);
            run.bump();
        }
        Act::Upload { path, id } => upload_one(run, &path, id)?,
        Act::Download { path, id, rev, size: _ } => {
            let abs = match local_path(root, &path) {
                Ok(a) => a,
                Err(e) => {
                    run.error(&path, &format!("cannot store here: {e}"));
                    return Ok(());
                }
            };
            let tmp = tmp_name(&abs);
            if let Some(dir) = abs.parent() {
                let _ = fs::create_dir_all(dir);
            }
            match c.drive.download(&id, &tmp) {
                Ok(()) => {}
                Err(DriveError::NotFound) => {
                    run.error(&path, "the Drive file is gone");
                    return Ok(());
                }
                Err(e) if fatal(&e) => return Err(run.map_err(e)),
                Err(e) => {
                    run.error(&path, &plain(&e));
                    return Ok(());
                }
            }
            // The local file must still be what the scan saw, or it was edited meanwhile: then keep both.
            let before = local.get(&path);
            let now = fs::metadata(&abs).ok().map(|m| Local { size: m.len(), mtime: vault::mtime_ms(&m) });
            if before.cloned() != now && (before.is_some() || now.is_some()) {
                let _ = fs::remove_file(&tmp);
                return conflict(run, &path, &id, &rev);
            }
            let hash = sha256_file(&tmp).map_err(|e| Abort(e.to_string()))?;
            if let Err(e) = fs::rename(&tmp, &abs) {
                let _ = fs::remove_file(&tmp);
                run.error(&path, &format!("cannot write: {e}"));
                return Ok(());
            }
            let rec = rec_from(&abs, &id, &rev, &hash);
            run.report.downloaded += 1;
            run.report.bytes_down += rec.size;
            run.progress.bytes_done += rec.size;
            run.note("download", &path, "");
            run.state.files.insert(path, rec);
            run.bump();
        }
        Act::Conflict { path, id, rev, size: _ } => conflict(run, &path, &id, &rev)?,
        Act::TrashLocal(path) => match trash_local(root, &path) {
            Ok(()) => {
                run.report.deleted += 1;
                run.note("trashLocal", &path, "deleted on Drive");
                run.state.files.remove(&path);
                run.bump();
            }
            Err(e) => run.error(&path, &format!("cannot delete: {e}")),
        },
        Act::TrashRemote { path, id } => match c.drive.trash(&id) {
            Ok(()) | Err(DriveError::NotFound) => {
                run.report.deleted += 1;
                run.note("trashRemote", &path, "moved to the Drive trash");
                run.state.files.remove(&path);
                run.bump();
            }
            Err(e) if fatal(&e) => return Err(run.map_err(e)),
            Err(e) => run.error(&path, &plain(&e)),
        },
        Act::MoveRemote { from, to, id } => {
            let from_parent = run.state.folders.get(parent_of(&from)).cloned().unwrap_or_default();
            let to_parent = match run.dir_id(parent_of(&to)) {
                Ok(i) => i,
                Err(e) if fatal(&e) => return Err(run.map_err(e)),
                Err(e) => {
                    run.error(&to, &plain(&e));
                    return Ok(());
                }
            };
            match c.drive.move_file(&id, name_of(&to), &to_parent, &from_parent) {
                Ok(f) => {
                    let mut rec = run.state.files.remove(&from).unwrap_or_default();
                    rec.rev = f.rev;
                    rec.id = f.id;
                    if let Some(m) = local.get(&to) {
                        rec.mtime = m.mtime;
                    }
                    run.report.uploaded += 0;
                    run.note("move", &to, &format!("moved from {from}"));
                    run.state.files.insert(to, rec);
                    run.bump();
                }
                Err(e) if fatal(&e) => return Err(run.map_err(e)),
                Err(_) => {
                    // Could not move it: fall back to a plain upload of the new path (the old one is trashed next run).
                    run.state.files.remove(&from);
                    return upload_one(run, &to, None);
                }
            }
        }
        Act::RenameLocal { from, to } => {
            let (Ok(a), Ok(b)) = (local_path(root, &from), local_path(root, &to)) else { return Ok(()) };
            if let Some(dir) = b.parent() {
                let _ = fs::create_dir_all(dir);
            }
            match fs::rename(&a, &b) {
                Ok(()) => {
                    if let Some(mut rec) = run.state.files.remove(&from) {
                        rec.mtime = fs::metadata(&b).ok().map(|m| vault::mtime_ms(&m)).unwrap_or(rec.mtime);
                        run.state.files.insert(to.clone(), rec);
                    }
                    run.note("move", &to, &format!("renamed from {from}"));
                    run.bump();
                }
                Err(e) => run.error(&to, &format!("cannot rename: {e}")),
            }
        }
    }
    Ok(())
}

fn tmp_name(abs: &Path) -> PathBuf {
    let mut t = abs.as_os_str().to_owned();
    t.push(".notora-tmp");
    PathBuf::from(t)
}

fn upload_one(run: &mut Run, path: &str, id: Option<String>) -> Result<(), Abort> {
    let c = run.c;
    let abs = match local_path(c.root, path) {
        Ok(a) => a,
        Err(e) => {
            run.error(path, &format!("cannot read: {e}"));
            return Ok(());
        }
    };
    let hash = match run.hash_of(path) {
        Ok(h) => h,
        Err(e) => {
            run.error(path, &format!("cannot read: {e}"));
            return Ok(());
        }
    };
    let before = fs::metadata(&abs).ok();
    let parent = match run.dir_id(parent_of(path)) {
        Ok(i) => i,
        Err(e) if fatal(&e) => return Err(run.map_err(e)),
        Err(e) => {
            run.error(path, &plain(&e));
            return Ok(());
        }
    };
    let res = match c.drive.upload(&abs, name_of(path), &parent, id.as_deref()) {
        Err(DriveError::NotFound) if id.is_some() => c.drive.upload(&abs, name_of(path), &parent, None),
        other => other,
    };
    match res {
        Ok(f) => {
            let size = before.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = before.as_ref().map(vault::mtime_ms).unwrap_or(0);
            run.state.files.insert(path.to_string(), FileRec { id: f.id, hash, size, mtime, rev: f.rev });
            run.report.uploaded += 1;
            run.report.bytes_up += size;
            run.progress.bytes_done += size;
            run.note("upload", path, "");
            run.bump();
            Ok(())
        }
        Err(e) if fatal(&e) => Err(run.map_err(e)),
        Err(e) => {
            run.error(path, &plain(&e));
            Ok(())
        }
    }
}

/// Both sides changed (or both exist with no common base): same content is adopted, different content keeps both.
fn conflict(run: &mut Run, path: &str, id: &str, rev: &str) -> Result<(), Abort> {
    let c = run.c;
    let abs = match local_path(c.root, path) {
        Ok(a) => a,
        Err(e) => {
            run.error(path, &format!("cannot store here: {e}"));
            return Ok(());
        }
    };
    let tmp = tmp_name(&abs);
    if let Err(e) = c.drive.download(id, &tmp) {
        if fatal(&e) {
            return Err(run.map_err(e));
        }
        run.error(path, &plain(&e));
        return Ok(());
    }
    let remote_hash = sha256_file(&tmp).map_err(|e| Abort(e.to_string()))?;
    run.hashes.remove(path);
    let local_hash = match run.hash_of(path) {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            run.error(path, &format!("cannot read: {e}"));
            return Ok(());
        }
    };
    if remote_hash == local_hash {
        let _ = fs::remove_file(&tmp);
        let rec = rec_from(&abs, id, rev, &local_hash);
        run.state.files.insert(path.to_string(), rec);
        run.bump();
        return Ok(());
    }
    if opts_pull(run) {
        // Restore: the Drive version goes into the note. The local version goes to the trash first, by the trash mode.
        if let Err(e) = trash_local(c.root, path) {
            let _ = fs::remove_file(&tmp);
            run.error(path, &format!("cannot move the local version to the trash: {e}"));
            return Ok(());
        }
        if let Err(e) = fs::rename(&tmp, &abs) {
            let _ = fs::remove_file(&tmp);
            run.error(path, &format!("cannot write: {e}"));
            return Ok(());
        }
        let rec = rec_from(&abs, id, rev, &remote_hash);
        run.report.replaced += 1;
        run.report.bytes_down += rec.size;
        run.note("replace", path, "the Drive version replaced the local one (which is in the trash)");
        run.hashes.remove(path);
        run.state.files.insert(path.to_string(), rec);
        run.bump();
        return Ok(());
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M").to_string();
    let copy = conflict_path(c.root, path, &stamp);
    let copy_abs = match local_path(c.root, &copy) {
        Ok(a) => a,
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            run.error(path, &format!("cannot save the conflict copy: {e}"));
            return Ok(());
        }
    };
    if let Err(e) = fs::rename(&tmp, &copy_abs) {
        let _ = fs::remove_file(&tmp);
        run.error(path, &format!("cannot save the conflict copy: {e}"));
        return Ok(());
    }
    run.report.conflicts += 1;
    run.report.conflict_files.push(copy.clone());
    run.note("conflict", path, &copy);
    // The local file stays and becomes the Drive version; the old Drive content now lives in the copy.
    upload_one(run, path, Some(id.to_string()))?;
    run.hashes.remove(&copy);
    upload_one(run, &copy, None)
}

fn opts_pull(run: &Run) -> bool {
    run.report.mode == "pull"
}

// ───────────── restore ─────────────

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteVault {
    pub id: String,
    pub name: String,
    pub files: u64,
    pub updated: i64,
}

/// The vaults found under `Notora/` in Drive.
pub fn list_remote_vaults(drive: &Drive) -> Result<Vec<RemoteVault>, DriveError> {
    let Some(notora) = drive.find_folder(REMOTE_ROOT, "root")? else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for k in drive.list_children(&notora)? {
        if !k.folder {
            continue;
        }
        let (mut files, mut updated) = (0u64, 0i64);
        if let Some(m) = drive.list_children(&k.id)?.into_iter().find(|f| !f.folder && f.name == MANIFEST) {
            let tmp = drive.scratch.join(format!("m-{}.tmp", k.id));
            let _ = fs::create_dir_all(&drive.scratch);
            if drive.download(&m.id, &tmp).is_ok() {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&fs::read(&tmp).unwrap_or_default()) {
                    files = v.get("files").and_then(|f| f.as_object()).map(|o| o.len() as u64).unwrap_or(0);
                    updated = v.get("updated").and_then(|u| u.as_i64()).unwrap_or(0);
                }
            }
            let _ = fs::remove_file(&tmp);
        }
        out.push(RemoteVault { id: k.id, name: k.name, files, updated });
    }
    out.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.name.cmp(&b.name)));
    Ok(out)
}

/// A folder is "empty" for a restore when it holds nothing but hidden entries.
pub fn is_empty_vault(root: &Path) -> bool {
    fs::read_dir(root).map(|rd| rd.flatten().all(|e| e.file_name().to_string_lossy().starts_with('.'))).unwrap_or(false)
}
