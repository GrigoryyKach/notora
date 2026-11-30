//! An open vault: the confined file API, the index and the watcher that keeps the index current.

use crate::index::Index;
use crate::vault::Vault;
use crate::watcher::{self, Watcher};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

#[derive(Serialize, Clone, Copy, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStats {
    pub notes: usize,
    pub files: usize,
    pub words: usize,
    pub ms: u64,
}

pub type ReadyHook = Arc<dyn Fn(IndexStats) + Send + Sync>;
pub type ChangeHook = Arc<dyn Fn(Vec<String>) + Send + Sync>;

pub struct Session {
    pub vault: Vault,
    pub index: Arc<RwLock<Index>>,
    pub stats: Arc<Mutex<IndexStats>>,
    watcher: Arc<Mutex<Option<Watcher>>>,
}

impl Session {
    /// Opens the folder. The index is built on a background thread; `on_ready` fires when it is complete.
    /// `on_change` receives the vault-relative paths changed on disk by anything (this app included).
    pub fn open(path: &Path, excluded: Vec<String>, on_ready: ReadyHook, on_change: ChangeHook) -> Result<Session, String> {
        let vault = Vault::open(path)?;
        let index = Arc::new(RwLock::new(Index::new(excluded.clone())));
        let stats = Arc::new(Mutex::new(IndexStats::default()));
        let watcher: Arc<Mutex<Option<Watcher>>> = Arc::new(Mutex::new(None));
        {
            let (vault, index, stats, watcher) = (vault.clone(), index.clone(), stats.clone(), watcher.clone());
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let built = Index::build(&vault, excluded);
                let s = IndexStats {
                    notes: built.notes.len(),
                    files: built.files.len(),
                    words: built.notes.values().map(|n| n.parsed.words).sum(),
                    ms: t0.elapsed().as_millis() as u64,
                };
                if let Ok(mut g) = index.write() {
                    *g = built;
                }
                if let Ok(mut g) = stats.lock() {
                    *g = s;
                }
                let root = vault.root.clone();
                let (v2, i2) = (vault.clone(), index.clone());
                let w = watcher::start(&root, move |abs| {
                    let rels: Vec<String> = abs.iter().filter_map(|p| v2.rel(p)).collect();
                    if let Ok(mut idx) = i2.write() {
                        for rel in &rels {
                            apply_change(&v2, &mut idx, rel);
                        }
                    }
                    if !rels.is_empty() {
                        on_change(rels);
                    }
                });
                if let Ok(mut g) = watcher.lock() {
                    *g = w.ok();
                }
                on_ready(s);
            });
        }
        Ok(Session { vault, index, stats, watcher })
    }

    /// Rebuilds the index (the excluded folders changed).
    pub fn reindex(&self, excluded: Vec<String>) {
        let built = Index::build(&self.vault, excluded);
        if let Ok(mut g) = self.index.write() {
            *g = built;
        }
    }

    pub fn close(&self) {
        if let Ok(mut g) = self.watcher.lock() {
            *g = None;
        }
    }
}

/// Brings the index in line with one path on disk: a file, a folder that appeared, or something that is gone.
fn apply_change(vault: &Vault, idx: &mut Index, rel: &str) {
    match vault.stat(rel) {
        Ok(e) if e.dir => {
            let abs = vault.root.join(rel);
            let mut found = Vec::new();
            vault.walk(&abs, &mut |p, m| {
                if !m.is_dir() {
                    if let Some(r) = vault.rel(p) {
                        found.push(r);
                    }
                }
            });
            for r in found {
                idx.update_file(vault, &r);
            }
        }
        Ok(_) => idx.update_file(vault, rel),
        Err(_) => {
            idx.update_file(vault, rel);
            idx.remove_prefix(rel);
        }
    }
}
