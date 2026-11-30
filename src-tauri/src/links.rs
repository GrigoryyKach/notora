//! Renaming and moving with link updates: finds every link that points at a moved file and rewrites it,
//! keeping aliases, `#headings`, `#^blocks`, embeds (`!`) and the user's way of writing the link.

use crate::index::{dir_of, is_md, normalize_join, relative_path, strip_md, Index};
use crate::parse::{percent_encode_path, Link};
use crate::vault::Vault;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LinkFormat {
    Shortest,
    Relative,
    Absolute,
}

impl LinkFormat {
    pub fn parse(s: &str) -> LinkFormat {
        match s {
            "relative" => LinkFormat::Relative,
            "absolute" => LinkFormat::Absolute,
            _ => LinkFormat::Shortest,
        }
    }
}

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoveReport {
    /// Notes whose text changes.
    pub files: usize,
    /// Links rewritten.
    pub links: usize,
}

pub struct Plan {
    /// Every (old, new) path that moves: one for a file, one per file inside a folder.
    pub moves: Vec<(String, String)>,
    /// (path of the note before the move, new text).
    pub rewrites: Vec<(String, String)>,
    pub report: MoveReport,
}

/// The paths affected by moving `from` to `to` (a file, or every file below a folder).
pub fn moved_files(index: &Index, from: &str, to: &str) -> Vec<(String, String)> {
    if index.files.contains_key(from) {
        return vec![(from.to_string(), to.to_string())];
    }
    let pre = format!("{}/", from.trim_end_matches('/'));
    index.files.keys().filter(|p| p.starts_with(&pre)).map(|p| (p.clone(), format!("{}/{}", to.trim_end_matches('/'), &p[pre.len()..]))).collect()
}

pub fn plan_move(index: &Index, from: &str, to: &str, fmt: LinkFormat) -> Plan {
    let moves = moved_files(index, from, to);
    let map: HashMap<&str, &str> = moves.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut rewrites = Vec::new();
    let mut report = MoveReport::default();
    let mut sources: Vec<&String> = index.notes.keys().collect();
    sources.sort();
    for src in sources {
        let note = &index.notes[src];
        let src_new = map.get(src.as_str()).copied().unwrap_or(src.as_str());
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for l in &note.parsed.links {
            let Some(target) = index.resolve_link(l, src) else { continue };
            let Some(new_target) = map.get(target.as_str()) else { continue };
            let repl = rewrite(index, l, &note.text[l.start..l.end], src, src_new, &target, new_target, &map, fmt);
            if repl != note.text[l.start..l.end] {
                edits.push((l.start, l.end, repl));
            }
        }
        if edits.is_empty() {
            continue;
        }
        let mut text = note.text.clone();
        for (s, e, r) in edits.iter().rev() {
            text.replace_range(*s..*e, r);
        }
        report.files += 1;
        report.links += edits.len();
        rewrites.push((src.clone(), text));
    }
    // Boards keep file references as plain paths: rewrite those in place.
    let mut boards: Vec<&String> = index.boards.keys().collect();
    boards.sort();
    for src in boards {
        if let Some((text, n)) = crate::canvas::rewrite_file_refs(src, &index.boards[src].raw, &map) {
            report.files += 1;
            report.links += n;
            rewrites.push((src.clone(), text));
        }
    }
    Plan { moves, rewrites, report }
}

#[allow(clippy::too_many_arguments)]
fn rewrite(index: &Index, l: &Link, old_text: &str, src_old: &str, src_new: &str, old_target: &str, new_target: &str, map: &HashMap<&str, &str>, fmt: LinkFormat) -> String {
    let _ = src_old;
    let anchor = l.anchor.as_ref().map(|a| format!("#{a}")).unwrap_or_default();
    if l.md {
        // `[text](url)`: keep the text, write a relative path when the old one was relative.
        let head = old_text.rfind("](").map(|i| &old_text[..i + 2]).unwrap_or("[](");
        let rel_style = normalize_join(dir_of(src_old), &l.target).is_some_and(|j| j.eq_ignore_ascii_case(old_target));
        let url = if rel_style { relative_path(dir_of(src_new), new_target) } else { new_target.to_string() };
        return format!("{head}{}{})", percent_encode_path(&url), percent_encode_slash_anchor(&anchor));
    }
    let had_md_ext = l.target.to_lowercase().ends_with(".md");
    let path_form = l.target.contains('/') || l.target.starts_with('.');
    let full = |p: &str| -> String {
        if is_md(p) && !had_md_ext {
            strip_md(p).to_string()
        } else {
            p.to_string()
        }
    };
    let new_name = new_target.rsplit('/').next().unwrap_or(new_target);
    let ambiguous_name = || {
        let key = new_name.to_lowercase();
        let key_stem = strip_md(&key).to_string();
        index.files.keys().any(|p| {
            let fname = p.rsplit('/').next().unwrap_or(p).to_lowercase();
            map.get(p.as_str()).is_none() && (fname == key || (is_md(p) && strip_md(&fname) == key_stem && is_md(new_target)))
        })
    };
    let text = match fmt {
        LinkFormat::Absolute => full(new_target),
        LinkFormat::Relative => full(&relative_path(dir_of(src_new), new_target)),
        LinkFormat::Shortest => {
            if path_form || ambiguous_name() {
                if l.target.starts_with('.') {
                    full(&relative_path(dir_of(src_new), new_target))
                } else {
                    full(new_target)
                }
            } else {
                full(new_name)
            }
        }
    };
    let alias = l.alias.as_ref().map(|a| format!("|{a}")).unwrap_or_default();
    format!("{}[[{text}{anchor}{alias}]]", if l.embed { "!" } else { "" })
}

fn percent_encode_slash_anchor(a: &str) -> String {
    a.replace(' ', "%20")
}

/// Moves `from` to `to` on disk, rewriting links in other notes when `update` is set. Returns the report.
pub fn apply_move(vault: &Vault, index: &mut Index, from: &str, to: &str, fmt: LinkFormat, update: bool) -> Result<MoveReport, String> {
    let plan = if update {
        plan_move(index, from, to, fmt)
    } else {
        Plan { moves: moved_files(index, from, to), rewrites: Vec::new(), report: MoveReport::default() }
    };
    vault.move_path(from, to)?;
    let map: HashMap<&str, &str> = plan.moves.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    // Index first: the old paths are gone, the new ones are there.
    if index.files.contains_key(from) {
        index.update_file(vault, from);
    } else {
        index.remove_prefix(from);
    }
    for (_, new) in &plan.moves {
        index.update_file(vault, new);
    }
    let mut errors = 0;
    for (src, text) in &plan.rewrites {
        let dest = map.get(src.as_str()).copied().unwrap_or(src.as_str());
        if vault.write_text(dest, text).is_err() {
            errors += 1;
        }
        index.update_file(vault, dest);
    }
    if errors > 0 {
        return Err(format!("links_partial:{errors}"));
    }
    Ok(plan.report)
}
