//! File watcher: batches changes made outside the app (another editor, sync tools, git) and hands them over.

use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Dropping this stops the watching and ends the batching thread.
pub struct Watcher {
    _inner: RecommendedWatcher,
}

/// True for paths the app never shows: dot-folders (`.obsidian`, `.notora`, `.git`, `.trash`) and our temp files.
pub fn is_ignored(rel: &Path) -> bool {
    rel.components().any(|c| {
        let n = c.as_os_str().to_string_lossy();
        n.starts_with('.') || n.ends_with(".notora-tmp")
    })
}

/// Watches `root` and calls `on_batch` with the changed absolute paths, after a quiet period of ~150 ms.
pub fn start(root: &Path, on_batch: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Watcher, String> {
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(ev.kind, notify::EventKind::Access(_)) {
                return;
            }
            for p in ev.paths {
                let _ = tx.send(p);
            }
        }
    })
    .map_err(|e| e.to_string())?;
    w.watch(root, RecursiveMode::Recursive).map_err(|e| e.to_string())?;
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut set: BTreeSet<PathBuf> = BTreeSet::new();
            set.insert(first);
            let t0 = Instant::now();
            loop {
                match rx.recv_timeout(Duration::from_millis(150)) {
                    Ok(p) => {
                        set.insert(p);
                        if t0.elapsed() > Duration::from_secs(1) {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            let paths: Vec<PathBuf> = set
                .into_iter()
                .filter(|p| p.strip_prefix(&root).map(|r| !is_ignored(r)).unwrap_or(false))
                .collect();
            if !paths.is_empty() {
                on_batch(paths);
            }
        }
    });
    Ok(Watcher { _inner: w })
}
