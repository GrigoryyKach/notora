//! The vault index: every note parsed once, kept in memory, updated per file when the watcher reports a change.
//!
//! Link resolution follows Obsidian: a name resolves to the note with that name anywhere in the vault (shortest
//! path), a path with folders must match the end of a path, comparison ignores case, and an ambiguous name
//! prefers the note closest to the one that links to it.
//!
//! Later stages build on this struct: Dataview and Bases (N2) query `notes`, the start page reads its totals.

use crate::canvas;
use crate::parse::{self, Link, Parsed};
use crate::vault::{Entry, Vault};
use regex::RegexBuilder;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub struct Note {
    pub parsed: Parsed,
    pub text: String,
    pub mtime: i64,
}

/// A canvas or a board: its raw JSON, and its text as the note parser sees it (links, searchable words).
pub struct Board {
    pub raw: String,
    pub note: Note,
}

#[derive(Default)]
pub struct Index {
    /// Every non-hidden file of the vault (notes and attachments), by relative path.
    pub files: BTreeMap<String, Entry>,
    pub notes: HashMap<String, Note>,
    /// `.canvas` boards and `.excalidraw` drawings, by relative path (not notes: Dataview does not list them).
    pub boards: HashMap<String, Board>,
    /// Lower-case file name (and note name without `.md`) -> paths.
    names: HashMap<String, Vec<String>>,
    /// Lower-case path -> real path.
    lower: HashMap<String, String>,
    pub excluded: Vec<String>,
    /// target path -> notes that link to it; built on first use, dropped when any note changes.
    inlinks: std::sync::Mutex<Option<std::sync::Arc<HashMap<String, Vec<String>>>>>,
    /// Note paths sorted by lower-case path; built on first use, dropped when any note changes.
    sorted: std::sync::Mutex<Option<std::sync::Arc<Vec<String>>>>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub path: Option<String>,
    pub ambiguous: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Backlink {
    pub source: String,
    pub line: usize,
    pub context: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Backlinks {
    pub linked: Vec<Backlink>,
    pub unlinked: Vec<Backlink>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub tag: String,
    pub count: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AliasEntry {
    pub path: String,
    pub alias: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PropertyInfo {
    pub name: String,
    pub count: usize,
    /// Kind guessed from the values: text, list, number, checkbox, date.
    pub kind: String,
}

pub fn is_md(path: &str) -> bool {
    path.len() > 3 && path[path.len() - 3..].eq_ignore_ascii_case(".md")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn strip_md(name: &str) -> &str {
    if is_md(name) {
        &name[..name.len() - 3]
    } else {
        name
    }
}

pub fn dir_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..i],
        None => "",
    }
}

fn excluded_by(path: &str, excluded: &[String]) -> bool {
    excluded.iter().any(|e| {
        let e = e.trim_matches('/');
        !e.is_empty() && (path == e || path.starts_with(&format!("{e}/")))
    })
}

impl Index {
    pub fn new(excluded: Vec<String>) -> Index {
        Index { excluded, ..Default::default() }
    }

    /// Reads every note of the vault (in parallel) and builds the index.
    pub fn build(vault: &Vault, excluded: Vec<String>) -> Index {
        let entries = vault.list();
        let md: Vec<&Entry> = entries.iter().filter(|e| !e.dir && is_md(&e.path) && !excluded_by(&e.path, &excluded)).collect();
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
        let chunk = md.len().div_ceil(threads).max(1);
        let mut notes: HashMap<String, Note> = HashMap::with_capacity(md.len());
        std::thread::scope(|s| {
            let handles: Vec<_> = md
                .chunks(chunk)
                .map(|c| {
                    s.spawn(move || {
                        c.iter()
                            .filter_map(|e| {
                                let (text, mtime) = vault.read_text(&e.path).ok()?;
                                Some((e.path.clone(), Note { parsed: parse::parse(&text), text, mtime }))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for h in handles {
                if let Ok(v) = h.join() {
                    notes.extend(v);
                }
            }
        });
        let mut idx = Index { excluded, notes, ..Default::default() };
        for e in entries.iter().filter(|e| !e.dir && canvas::is_canvas(&e.path) && !excluded_by(&e.path, &idx.excluded)) {
            if let Some(b) = load_board(vault, &e.path) {
                idx.boards.insert(e.path.clone(), b);
            }
        }
        for e in entries.into_iter().filter(|e| !e.dir) {
            idx.files.insert(e.path.clone(), e);
        }
        idx.rebuild_names();
        idx
    }

    fn rebuild_names(&mut self) {
        self.names.clear();
        self.lower.clear();
        let paths: Vec<String> = self.files.keys().cloned().collect();
        for p in paths {
            self.add_name(&p);
        }
    }

    fn add_name(&mut self, path: &str) {
        let fname = file_name(path).to_lowercase();
        self.lower.insert(path.to_lowercase(), path.to_string());
        if is_md(path) {
            self.names.entry(strip_md(&fname).to_string()).or_default().push(path.to_string());
        }
        self.names.entry(fname).or_default().push(path.to_string());
    }

    fn remove_name(&mut self, path: &str) {
        let fname = file_name(path).to_lowercase();
        self.lower.remove(&path.to_lowercase());
        for key in [fname.clone(), strip_md(&fname).to_string()] {
            if let Some(v) = self.names.get_mut(&key) {
                v.retain(|p| p != path);
                if v.is_empty() {
                    self.names.remove(&key);
                }
            }
        }
    }

    fn drop_caches(&self) {
        if let Ok(mut g) = self.inlinks.lock() {
            *g = None;
        }
        if let Ok(mut g) = self.sorted.lock() {
            *g = None;
        }
    }

    /// Every note path, sorted case-insensitively (the order Dataview results come out in).
    pub fn sorted_paths(&self) -> std::sync::Arc<Vec<String>> {
        if let Ok(g) = self.sorted.lock() {
            if let Some(v) = g.as_ref() {
                return v.clone();
            }
        }
        let mut v: Vec<(String, &String)> = self.notes.keys().map(|k| (k.to_lowercase(), k)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        let arc = std::sync::Arc::new(v.into_iter().map(|x| x.1.clone()).collect::<Vec<_>>());
        if let Ok(mut g) = self.sorted.lock() {
            *g = Some(arc.clone());
        }
        arc
    }

    /// For every note, the notes that link to it (embeds and Markdown links included), sorted and without repeats.
    pub fn inlinks_map(&self) -> std::sync::Arc<HashMap<String, Vec<String>>> {
        if let Ok(g) = self.inlinks.lock() {
            if let Some(m) = g.as_ref() {
                return m.clone();
            }
        }
        let mut m: HashMap<String, Vec<String>> = HashMap::new();
        for (src, note) in &self.notes {
            for l in &note.parsed.links {
                if let Some(t) = self.resolve_link(l, src) {
                    let v = m.entry(t).or_default();
                    if !v.contains(src) {
                        v.push(src.clone());
                    }
                }
            }
        }
        for (src, b) in &self.boards {
            for l in &b.note.parsed.links {
                if let Some(t) = self.resolve_link(l, src) {
                    let v = m.entry(t).or_default();
                    if !v.contains(src) {
                        v.push(src.clone());
                    }
                }
            }
        }
        for v in m.values_mut() {
            v.sort();
        }
        let arc = std::sync::Arc::new(m);
        if let Ok(mut g) = self.inlinks.lock() {
            *g = Some(arc.clone());
        }
        arc
    }

    /// Resolved targets of a note's links, in order, without repeats.
    pub fn outlinks(&self, path: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(n) = self.notes.get(path) {
            for l in &n.parsed.links {
                if let Some(t) = self.resolve_link(l, path) {
                    if !out.contains(&t) {
                        out.push(t);
                    }
                }
            }
        }
        out
    }

    /// Re-reads one path after a change on disk. A missing file is removed from the index.
    pub fn update_file(&mut self, vault: &Vault, rel: &str) {
        self.drop_caches();
        let had = self.files.contains_key(rel);
        let on_disk = vault.stat(rel).ok().filter(|e| !e.dir);
        match on_disk {
            Some(entry) => {
                if !had {
                    self.add_name(rel);
                }
                if is_md(rel) && !excluded_by(rel, &self.excluded) {
                    if let Ok((text, mtime)) = vault.read_text(rel) {
                        self.notes.insert(rel.to_string(), Note { parsed: parse::parse(&text), text, mtime });
                    }
                } else {
                    self.notes.remove(rel);
                }
                if canvas::is_canvas(rel) && !excluded_by(rel, &self.excluded) {
                    match load_board(vault, rel) {
                        Some(b) => {
                            self.boards.insert(rel.to_string(), b);
                        }
                        None => {
                            self.boards.remove(rel);
                        }
                    }
                }
                self.files.insert(rel.to_string(), entry);
            }
            None => {
                if had {
                    self.remove_name(rel);
                }
                self.files.remove(rel);
                self.notes.remove(rel);
                self.boards.remove(rel);
            }
        }
    }

    /// Drops everything below a removed or renamed folder.
    pub fn remove_prefix(&mut self, prefix: &str) {
        self.drop_caches();
        let pre = format!("{}/", prefix.trim_end_matches('/'));
        let gone: Vec<String> = self.files.keys().filter(|p| p.starts_with(&pre)).cloned().collect();
        for p in gone {
            self.remove_name(&p);
            self.files.remove(&p);
            self.notes.remove(&p);
            self.boards.remove(&p);
        }
    }

    // ───────────── resolution ─────────────

    /// Resolves the target of a link written in note `from` to a path in the vault.
    pub fn resolve(&self, target: &str, from: &str) -> Resolved {
        let none = Resolved { path: None, ambiguous: false };
        let t = target.trim();
        if t.is_empty() {
            return Resolved { path: Some(from.to_string()), ambiguous: false };
        }
        let t = t.replace('\\', "/");
        // Relative forms: `./x`, `../x`.
        if t.starts_with("./") || t.starts_with("../") {
            let joined = normalize_join(dir_of(from), &t);
            return match joined.and_then(|j| self.lookup_path(&j)) {
                Some(p) => Resolved { path: Some(p), ambiguous: false },
                None => none,
            };
        }
        let t = t.trim_start_matches('/');
        let key = t.to_lowercase();
        if key.contains('/') {
            // A path: exact from the root first, then the end of any path.
            if let Some(p) = self.lookup_path(t) {
                return Resolved { path: Some(p), ambiguous: false };
            }
            let tail = format!("/{key}");
            let tail_md = format!("/{key}.md");
            let mut cands: Vec<&String> = self.files.keys().filter(|p| {
                let l = p.to_lowercase();
                l.ends_with(&tail) || l.ends_with(&tail_md)
            }).collect();
            return self.pick(&mut cands, from);
        }
        match self.names.get(&key) {
            Some(v) if v.len() == 1 => Resolved { path: Some(v[0].clone()), ambiguous: false },
            Some(v) => {
                let mut c: Vec<&String> = v.iter().collect();
                self.pick(&mut c, from)
            }
            None => none,
        }
    }

    fn lookup_path(&self, p: &str) -> Option<String> {
        let l = p.trim_matches('/').to_lowercase();
        if let Some(x) = self.lower.get(&l) {
            return Some(x.clone());
        }
        self.lower.get(&format!("{l}.md")).cloned()
    }

    /// Among several candidates: same folder as the linking note, then the fewest folders, then alphabetical.
    fn pick(&self, cands: &mut Vec<&String>, from: &str) -> Resolved {
        if cands.is_empty() {
            return Resolved { path: None, ambiguous: false };
        }
        let from_dir = dir_of(from).to_lowercase();
        cands.sort_by(|a, b| {
            let ka = (dir_of(a).to_lowercase() != from_dir, a.matches('/').count(), a.to_lowercase());
            let kb = (dir_of(b).to_lowercase() != from_dir, b.matches('/').count(), b.to_lowercase());
            ka.cmp(&kb)
        });
        Resolved { path: Some(cands[0].clone()), ambiguous: cands.len() > 1 }
    }

    pub fn resolve_link(&self, link: &Link, from: &str) -> Option<String> {
        if link.md {
            // `[text](path.md)`: relative to the note, then to the vault root.
            let rel = normalize_join(dir_of(from), &link.target).and_then(|j| self.lookup_path(&j));
            return rel.or_else(|| self.lookup_path(&link.target));
        }
        self.resolve(&link.target, from).path
    }

    // ───────────── queries ─────────────

    pub fn backlinks(&self, target: &str) -> Backlinks {
        let mut out = Backlinks::default();
        let Some(me) = self.notes.get(target) else { return out };
        let mut linking: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut sources: Vec<(&String, &Note)> = self.notes.iter().chain(self.boards.iter().map(|(p, b)| (p, &b.note))).collect();
        sources.sort_by(|a, b| a.0.cmp(b.0));
        for (src, note) in &sources {
            if src.as_str() == target {
                continue;
            }
            for l in &note.parsed.links {
                if self.resolve_link(l, src).as_deref() == Some(target) {
                    linking.insert(src.as_str());
                    out.linked.push(Backlink { source: (*src).clone(), line: l.line, context: line_text(&note.text, l.line) });
                }
            }
        }
        // Unlinked mentions: the note's name or an alias written as plain text in notes that do not link to it.
        let mut names: Vec<String> = vec![strip_md(file_name(target)).to_string()];
        names.extend(me.parsed.aliases.iter().cloned());
        names.retain(|n| n.chars().count() >= 3);
        if !names.is_empty() {
            let pat = names.iter().map(|n| regex::escape(n)).collect::<Vec<_>>().join("|");
            if let Ok(re) = RegexBuilder::new(&format!(r"(?:^|[^\p{{L}}\p{{N}}_])(?:{pat})(?:$|[^\p{{L}}\p{{N}}_])")).case_insensitive(true).build() {
                'files: for (src, note) in &sources {
                    if src.as_str() == target || linking.contains(src.as_str()) {
                        continue;
                    }
                    let mut count = 0;
                    for (ln, line) in note.text.lines().enumerate() {
                        if !line.contains(|c: char| c.is_alphanumeric()) {
                            continue;
                        }
                        let stripped = strip_links(line);
                        if re.is_match(&stripped) {
                            out.unlinked.push(Backlink { source: (*src).clone(), line: ln, context: line.trim().to_string() });
                            count += 1;
                            if count >= 3 {
                                break;
                            }
                        }
                    }
                    if out.unlinked.len() >= 200 {
                        break 'files;
                    }
                }
            }
        }
        out
    }

    pub fn tags(&self) -> Vec<TagCount> {
        let mut m: HashMap<&str, usize> = HashMap::new();
        for n in self.notes.values() {
            for t in &n.parsed.tags {
                *m.entry(t.as_str()).or_default() += 1;
            }
        }
        let mut v: Vec<TagCount> = m.into_iter().map(|(t, c)| TagCount { tag: t.to_string(), count: c }).collect();
        v.sort_by(|a, b| a.tag.to_lowercase().cmp(&b.tag.to_lowercase()));
        v
    }

    pub fn aliases(&self) -> Vec<AliasEntry> {
        let mut v = Vec::new();
        for (p, n) in &self.notes {
            for a in &n.parsed.aliases {
                v.push(AliasEntry { path: p.clone(), alias: a.clone() });
            }
        }
        v.sort_by(|a, b| a.alias.cmp(&b.alias));
        v
    }

    pub fn properties(&self) -> Vec<PropertyInfo> {
        let mut m: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for n in self.notes.values() {
            if let Some(serde_json::Value::Object(o)) = &n.parsed.frontmatter {
                for (k, v) in o {
                    let kind = guess_kind(v);
                    let e = m.entry(k.clone()).or_insert((0, kind.clone()));
                    e.0 += 1;
                    if e.1 != kind && e.1 == "text" {
                        e.1 = kind;
                    }
                }
            }
        }
        m.into_iter().map(|(name, (count, kind))| PropertyInfo { name, count, kind }).collect()
    }

    /// Notes that no other note links to, and links that resolve to nothing (for the N2 start page).
    pub fn unresolved_count(&self) -> usize {
        let mut n = 0;
        for (src, note) in &self.notes {
            for l in &note.parsed.links {
                if !l.embed && self.resolve_link(l, src).is_none() {
                    n += 1;
                }
            }
        }
        n
    }
}

fn load_board(vault: &Vault, rel: &str) -> Option<Board> {
    let (raw, mtime) = vault.read_text(rel).ok()?;
    let text = canvas::pseudo_text(rel, &raw)?;
    Some(Board { raw, note: Note { parsed: parse::parse(&text), text, mtime } })
}

fn guess_kind(v: &serde_json::Value) -> String {
    use serde_json::Value::*;
    match v {
        Bool(_) => "checkbox",
        Number(_) => "number",
        Array(_) => "list",
        String(s) => {
            let b = s.as_bytes();
            let date = b.len() >= 10 && b[4] == b'-' && b[7] == b'-' && b[..4].iter().all(u8::is_ascii_digit);
            if date && s.len() == 10 {
                "date"
            } else if date && s.contains('T') {
                "datetime"
            } else {
                "text"
            }
        }
        _ => "text",
    }
    .to_string()
}

fn line_text(text: &str, line: usize) -> String {
    text.lines().nth(line).unwrap_or("").trim().to_string()
}

/// Removes `[[...]]` and `[..](..)` spans so that mentions inside existing links do not count as unlinked.
fn strip_links(line: &str) -> String {
    if !line.contains("[[") && !line.contains("](") {
        return line.to_string();
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find("[[") {
        out.push_str(&rest[..i]);
        match rest[i..].find("]]") {
            Some(j) => rest = &rest[i + j + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `dir` + a relative path with `./` and `../` segments. None when it climbs above the vault root.
pub fn normalize_join(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

pub fn relative_path(from_dir: &str, to: &str) -> String {
    let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = to.split('/').filter(|s| !s.is_empty()).collect();
    let mut i = 0;
    while i < a.len() && i + 1 < b.len() && a[i] == b[i] {
        i += 1;
    }
    let mut out: Vec<String> = vec!["..".to_string(); a.len() - i];
    out.extend(b[i..].iter().map(|s| s.to_string()));
    out.join("/")
}

/// Path of a file for display and tests: where `Path` is relative to the vault root.
pub fn rel_string(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}
