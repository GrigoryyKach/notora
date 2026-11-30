//! Numbers for the start page, computed from the index in one pass.

use crate::dql::parse_date;
use crate::index::{strip_md, Index};
use serde::Serialize;

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PathTime {
    pub path: String,
    pub time: i64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DueTask {
    pub path: String,
    pub line: usize,
    pub text: String,
    pub due: String,
    pub overdue: bool,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Unresolved {
    pub source: String,
    pub target: String,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct StartStats {
    pub notes: usize,
    pub words: usize,
    pub recent: Vec<PathTime>,
    pub top_tags: Vec<(String, usize)>,
    pub orphan_count: usize,
    pub orphans: Vec<String>,
    pub unresolved_count: usize,
    pub unresolved: Vec<Unresolved>,
    pub tasks_open: usize,
    pub tasks_due: Vec<DueTask>,
    pub created_week: usize,
    pub created_recent: Vec<PathTime>,
    pub ms: u64,
}

/// The date of a task: `[due:: 2026-12-01]`, `(due:: ...)` or the calendar emoji followed by a date.
fn due_of(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    if let Some(i) = lower.find("due::") {
        let rest = text[i + 5..].trim_start();
        if rest.len() >= 10 && parse_date(&rest[..10]).is_some() {
            return Some(rest[..10].to_string());
        }
    }
    for mark in ["📅", "🗓️", "🗓"] {
        if let Some(i) = text.find(mark) {
            let rest = text[i + mark.len()..].trim_start();
            if rest.len() >= 10 && rest.is_char_boundary(10) && parse_date(&rest[..10]).is_some() {
                return Some(rest[..10].to_string());
            }
        }
    }
    None
}

pub fn start_stats(idx: &Index, today: &str, week_ago_ms: i64) -> StartStats {
    let t0 = std::time::Instant::now();
    let mut s = StartStats { notes: idx.notes.len(), ..Default::default() };
    let inl = idx.inlinks_map();
    let week_limit = parse_date(today).map(|d| d.0 + 7 * 86_400_000).unwrap_or(i64::MAX);
    let today_ms = parse_date(today).map(|d| d.0).unwrap_or(0);
    let mut recent: Vec<PathTime> = Vec::new();
    let mut created: Vec<PathTime> = Vec::new();
    let mut tags: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut orphans: Vec<&String> = Vec::new();
    for (p, n) in &idx.notes {
        s.words += n.parsed.words;
        for t in &n.parsed.tags {
            *tags.entry(t.as_str()).or_default() += 1;
        }
        if let Some(e) = idx.files.get(p) {
            recent.push(PathTime { path: p.clone(), time: e.mtime });
            if e.ctime >= week_ago_ms {
                s.created_week += 1;
                created.push(PathTime { path: p.clone(), time: e.ctime });
            }
        }
        let mut has_out = false;
        for l in &n.parsed.links {
            match idx.resolve_link(l, p) {
                Some(_) => has_out = true,
                None => {
                    if !l.embed {
                        s.unresolved_count += 1;
                        if s.unresolved.len() < 20 {
                            s.unresolved.push(Unresolved { source: p.clone(), target: l.target.clone() });
                        }
                    }
                }
            }
        }
        if !has_out && !inl.contains_key(p) {
            orphans.push(p);
        }
        for t in &n.parsed.tasks {
            if t.status == ' ' {
                s.tasks_open += 1;
                if let Some(due) = due_of(&t.text) {
                    let ms = parse_date(&due).map(|d| d.0).unwrap_or(i64::MAX);
                    if ms <= week_limit {
                        s.tasks_due.push(DueTask { path: p.clone(), line: t.line, text: t.text.clone(), due, overdue: ms < today_ms });
                    }
                }
            }
        }
    }
    recent.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.path.cmp(&b.path)));
    recent.truncate(8);
    s.recent = recent;
    created.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.path.cmp(&b.path)));
    created.truncate(8);
    s.created_recent = created;
    let mut tv: Vec<(String, usize)> = tags.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    tv.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    tv.truncate(10);
    s.top_tags = tv;
    orphans.sort_by_key(|p| p.to_lowercase());
    s.orphan_count = orphans.len();
    s.orphans = orphans.into_iter().take(15).map(|p| p.to_string()).collect();
    s.tasks_due.sort_by(|a, b| a.due.cmp(&b.due).then_with(|| a.path.cmp(&b.path)));
    s.tasks_due.truncate(12);
    let _ = strip_md;
    s.ms = t0.elapsed().as_millis() as u64;
    s
}
