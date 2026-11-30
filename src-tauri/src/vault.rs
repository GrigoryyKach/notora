//! The vault: every file operation of the app goes through here and is confined to the vault folder.
//!
//! Paths cross the IPC boundary as vault-relative strings with `/` separators. `Vault::resolve` is the only
//! way to turn one into a real path. It rejects absolute paths, drive letters, `..`, backslashes and anything
//! that reaches outside the vault through a symlink or a junction. `.obsidian/` and `.notora/` are never
//! reachable through the user-file API (`.notora/` has its own whitelisted state files).

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Folders that are not part of the note tree (settings of Obsidian and Notora, git, the in-vault trash).
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

#[derive(Clone, Debug)]
pub struct Vault {
    /// Canonical absolute path of the vault folder.
    pub root: PathBuf,
    pub name: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: i64,
    /// Creation time (falls back to the modification time where the file system has none).
    pub ctime: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrashMode {
    System,
    Folder,
    Permanent,
}

impl TrashMode {
    pub fn parse(s: &str) -> TrashMode {
        match s {
            "folder" => TrashMode::Folder,
            "permanent" => TrashMode::Permanent,
            _ => TrashMode::System,
        }
    }
}

pub fn mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn ctime_ms(meta: &fs::Metadata) -> i64 {
    meta.created()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or_else(|| mtime_ms(meta))
}

fn io(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "not_found".into(),
        std::io::ErrorKind::AlreadyExists => "exists".into(),
        std::io::ErrorKind::PermissionDenied => "denied".into(),
        _ => format!("io: {e}"),
    }
}

/// Validates one file or folder name (not a path). Returns an error code for the UI.
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name.trim().is_empty() {
        return Err("empty");
    }
    if name == "." || name == ".." {
        return Err("invalid");
    }
    if name.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')) {
        return Err("chars");
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("ending");
    }
    if name.chars().count() > 200 {
        return Err("long");
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    if RESERVED.contains(&stem.as_str()) {
        return Err("reserved");
    }
    Ok(())
}

/// Splits a vault-relative path into clean components or explains why it is not allowed.
pub fn clean_rel(rel: &str) -> Result<Vec<String>, String> {
    if rel.contains('\\') || rel.contains('\0') {
        return Err("invalid".into());
    }
    if rel.starts_with('/') {
        return Err("escape".into());
    }
    let mut out = Vec::new();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err("escape".into()),
            p => {
                if p.contains(':') {
                    // Drive letters, NTFS streams and the like.
                    return Err("escape".into());
                }
                if p.ends_with('.') || p.ends_with(' ') {
                    return Err("invalid".into());
                }
                out.push(p.to_string());
            }
        }
    }
    Ok(out)
}

pub fn join_rel(parts: &[String]) -> String {
    parts.join("/")
}

impl Vault {
    pub fn open(path: &Path) -> Result<Vault, String> {
        let root = path.canonicalize().map_err(io)?;
        if !root.is_dir() {
            return Err("not_a_folder".into());
        }
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.to_string_lossy().into_owned());
        Ok(Vault { root, name })
    }

    /// Absolute path of a vault-relative path, checked against escapes. The target need not exist.
    /// `.obsidian` and `.notora` are refused here: they are not user files.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, String> {
        let parts = clean_rel(rel)?;
        if parts.first().is_some_and(|p| p == ".obsidian" || p == ".notora") {
            return Err("protected".into());
        }
        self.resolve_parts(&parts)
    }

    fn resolve_parts(&self, parts: &[String]) -> Result<PathBuf, String> {
        let mut full = self.root.clone();
        for p in parts {
            full.push(p);
        }
        self.confine(&full)?;
        Ok(full)
    }

    /// The deepest existing ancestor of `full` must lie inside the vault once symlinks are resolved.
    fn confine(&self, full: &Path) -> Result<(), String> {
        let mut cur = full;
        loop {
            if fs::symlink_metadata(cur).is_ok() {
                let canon = cur.canonicalize().map_err(|_| "escape".to_string())?;
                return if canon.starts_with(&self.root) { Ok(()) } else { Err("escape".into()) };
            }
            match cur.parent() {
                Some(p) => cur = p,
                None => return Err("escape".into()),
            }
        }
    }

    /// Vault-relative form (`/` separators) of an absolute path inside the vault.
    pub fn rel(&self, abs: &Path) -> Option<String> {
        let r = abs.strip_prefix(&self.root).ok()?;
        Some(r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
    }

    /// Files of the folder `.notora/` (the app's own per-vault state), by whitelisted name.
    pub fn state_path(&self, name: &str) -> Result<PathBuf, String> {
        const ALLOWED: &[&str] = &["settings.json", "workspace.json", "bookmarks.json", "types.json", "startpage.json", "stats.json"];
        if !ALLOWED.contains(&name) {
            return Err("invalid".into());
        }
        let dir = self.root.join(".notora");
        // `.notora` itself must not be a link that leads out of the vault.
        if fs::symlink_metadata(&dir).is_ok() {
            self.confine(&dir)?;
        }
        Ok(dir.join(name))
    }

    pub fn read_state(&self, name: &str) -> Result<Option<String>, String> {
        let p = self.state_path(name)?;
        match fs::read(&p) {
            Ok(b) => Ok(Some(decode(&b))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    pub fn write_state(&self, name: &str, text: &str) -> Result<(), String> {
        let p = self.state_path(name)?;
        write_atomic(&p, text.as_bytes()).map_err(io)
    }

    // ───────────── listing ─────────────

    /// Every file and folder of the vault except dot-entries, without following links that leave the vault.
    pub fn list(&self) -> Vec<Entry> {
        let mut out = Vec::new();
        self.walk(&self.root, &mut |abs, meta| {
            if let Some(rel) = self.rel(abs) {
                out.push(Entry { path: rel, dir: meta.is_dir(), size: if meta.is_dir() { 0 } else { meta.len() }, mtime: mtime_ms(meta), ctime: ctime_ms(meta) });
            }
        });
        out
    }

    pub fn walk(&self, dir: &Path, f: &mut dyn FnMut(&Path, &fs::Metadata)) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if is_hidden_name(&name) || name.ends_with(".notora-tmp") {
                continue;
            }
            let path = e.path();
            let Ok(ft) = e.file_type() else { continue };
            let Ok(meta) = e.metadata() else { continue };
            if ft.is_symlink() || ft.is_dir() {
                // Folders (and symlinks, which also covers junctions) are checked by their real location.
                match path.canonicalize() {
                    Ok(c) if c.starts_with(&self.root) => {}
                    _ => continue,
                }
            }
            let meta = if ft.is_symlink() { fs::metadata(&path).unwrap_or(meta) } else { meta };
            if meta.is_dir() {
                f(&path, &meta);
                self.walk(&path, f);
            } else {
                f(&path, &meta);
            }
        }
    }

    // ───────────── reading and writing ─────────────

    pub fn read_text(&self, rel: &str) -> Result<(String, i64), String> {
        let p = self.resolve(rel)?;
        let meta = fs::metadata(&p).map_err(io)?;
        if meta.is_dir() {
            return Err("is_dir".into());
        }
        let b = fs::read(&p).map_err(io)?;
        Ok((decode(&b), mtime_ms(&meta)))
    }

    pub fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let p = self.resolve(rel)?;
        fs::read(&p).map_err(io)
    }

    pub fn write_text(&self, rel: &str, text: &str) -> Result<i64, String> {
        let p = self.resolve(rel)?;
        if p == self.root {
            return Err("invalid".into());
        }
        write_atomic(&p, text.as_bytes()).map_err(io)?;
        Ok(fs::metadata(&p).map(|m| mtime_ms(&m)).unwrap_or(0))
    }

    pub fn write_bytes(&self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        let p = self.resolve(rel)?;
        write_atomic(&p, bytes).map_err(io)
    }

    /// Creates a new file; fails when it exists.
    pub fn create_file(&self, rel: &str, content: &str) -> Result<(), String> {
        let p = self.resolve(rel)?;
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        validate_name(&name).map_err(|e| format!("name:{e}"))?;
        if fs::symlink_metadata(&p).is_ok() {
            return Err("exists".into());
        }
        write_atomic(&p, content.as_bytes()).map_err(io)
    }

    pub fn create_dir(&self, rel: &str) -> Result<(), String> {
        let p = self.resolve(rel)?;
        if p == self.root {
            return Err("invalid".into());
        }
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        validate_name(&name).map_err(|e| format!("name:{e}"))?;
        if fs::symlink_metadata(&p).is_ok() {
            return Err("exists".into());
        }
        fs::create_dir_all(&p).map_err(io)
    }

    pub fn exists(&self, rel: &str) -> bool {
        self.resolve(rel).map(|p| fs::symlink_metadata(p).is_ok()).unwrap_or(false)
    }

    pub fn stat(&self, rel: &str) -> Result<Entry, String> {
        let p = self.resolve(rel)?;
        let meta = fs::metadata(&p).map_err(io)?;
        Ok(Entry { path: self.rel(&p).unwrap_or_default(), dir: meta.is_dir(), size: meta.len(), mtime: mtime_ms(&meta), ctime: ctime_ms(&meta) })
    }

    /// Renames or moves a file or folder. The destination must not exist (a change of letter case is allowed).
    pub fn move_path(&self, from: &str, to: &str) -> Result<(), String> {
        let a = self.resolve(from)?;
        let b = self.resolve(to)?;
        if a == self.root || b == self.root {
            return Err("invalid".into());
        }
        let name = b.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        validate_name(&name).map_err(|e| format!("name:{e}"))?;
        fs::symlink_metadata(&a).map_err(io)?;
        if a.is_dir() && b.starts_with(&a) && a != b {
            return Err("into_self".into());
        }
        if fs::symlink_metadata(&b).is_ok() {
            let same = matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y);
            if !same {
                return Err("exists".into());
            }
        }
        if let Some(parent) = b.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        fs::rename(&a, &b).map_err(io)
    }

    /// Copies a file or folder next to the original as "name copy", "name copy 2", ... Returns the new relative path.
    pub fn copy_path(&self, rel: &str) -> Result<String, String> {
        let a = self.resolve(rel)?;
        if a == self.root {
            return Err("invalid".into());
        }
        let meta = fs::metadata(&a).map_err(io)?;
        let dir = a.parent().ok_or("invalid")?.to_path_buf();
        let fname = a.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (stem, ext) = if meta.is_dir() { (fname.clone(), String::new()) } else { split_ext(&fname) };
        let mut n = 1;
        let dest = loop {
            let suffix = if n == 1 { " copy".to_string() } else { format!(" copy {n}") };
            let cand = dir.join(format!("{stem}{suffix}{ext}"));
            if fs::symlink_metadata(&cand).is_err() {
                break cand;
            }
            n += 1;
        };
        if meta.is_dir() {
            self.copy_dir(&a, &dest)?;
        } else {
            fs::copy(&a, &dest).map_err(io)?;
        }
        self.rel(&dest).ok_or_else(|| "invalid".into())
    }

    fn copy_dir(&self, from: &Path, to: &Path) -> Result<(), String> {
        fs::create_dir_all(to).map_err(io)?;
        for e in fs::read_dir(from).map_err(io)?.flatten() {
            let ft = e.file_type().map_err(io)?;
            if ft.is_symlink() {
                continue;
            }
            let dest = to.join(e.file_name());
            if ft.is_dir() {
                self.copy_dir(&e.path(), &dest)?;
            } else {
                fs::copy(e.path(), &dest).map_err(io)?;
            }
        }
        Ok(())
    }

    /// Deletes a file or folder according to the trash mode. The vault folder itself is never deleted.
    pub fn delete(&self, rel: &str, mode: TrashMode, trash_folder: &str) -> Result<(), String> {
        let p = self.resolve(rel)?;
        if p == self.root {
            return Err("invalid".into());
        }
        fs::symlink_metadata(&p).map_err(io)?;
        match mode {
            TrashMode::System => trash::delete(&p).map_err(|e| format!("trash: {e}")),
            TrashMode::Permanent => {
                let meta = fs::symlink_metadata(&p).map_err(io)?;
                if meta.is_dir() && !meta.file_type().is_symlink() {
                    fs::remove_dir_all(&p).map_err(io)
                } else {
                    fs::remove_file(&p).or_else(|_| fs::remove_dir(&p)).map_err(io)
                }
            }
            TrashMode::Folder => {
                let tf = if trash_folder.trim().is_empty() { ".trash" } else { trash_folder };
                let parts = clean_rel(tf)?;
                if parts.is_empty() || parts.first().is_some_and(|f| f == ".obsidian" || f == ".notora") {
                    return Err("invalid".into());
                }
                let tdir = self.resolve_parts(&parts)?;
                let relp = self.rel(&p).ok_or("invalid")?;
                if p.starts_with(&tdir) {
                    // Already in the trash folder: nothing sensible to move it to.
                    return Err("in_trash".into());
                }
                let mut dest = tdir.join(&relp);
                if fs::symlink_metadata(&dest).is_ok() {
                    let fname = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let (stem, ext) = split_ext(&fname);
                    let dir = dest.parent().map(Path::to_path_buf).unwrap_or_else(|| tdir.clone());
                    let mut n = 2;
                    loop {
                        let cand = dir.join(format!("{stem} {n}{ext}"));
                        if fs::symlink_metadata(&cand).is_err() {
                            dest = cand;
                            break;
                        }
                        n += 1;
                    }
                }
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(io)?;
                }
                self.confine(&dest)?;
                fs::rename(&p, &dest).map_err(io)
            }
        }
    }
}

/// "name.tar.gz" -> ("name.tar", ".gz"); a name without extension keeps an empty one.
pub fn split_ext(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// UTF-8 text without a byte-order mark.
pub fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    match text.strip_prefix('\u{feff}') {
        Some(t) => t.to_string(),
        None => text.into_owned(),
    }
}

/// Writes through a temporary file next to the target and renames it over the target, so a crash never
/// leaves half a file. Creates missing parent folders.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".notora-tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}
