//! Canvases (`.excalidraw`) and boards (`.canvas`, JSON Canvas): the index reads their text and links so they show
//! up in search and in backlinks, and a rename of a linked file is written back into a board.
//!
//! The files stay plain JSON. For the index each one is turned into a small Markdown-like text (card text, labels,
//! `![[file]]` for file cards, the `[[Note]]` links of drawing elements) which the normal note parser understands.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;

/// A file the index reads as a drawing or a board (`.excalidraw.md` is a normal Markdown note and is not listed here).
pub fn is_canvas(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    l.ends_with(".canvas") || l.ends_with(".excalidraw")
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

/// The searchable, parseable text of a canvas or board file; `None` when the JSON is broken.
pub fn pseudo_text(path: &str, raw: &str) -> Option<String> {
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let mut out = String::new();
    if path.to_ascii_lowercase().ends_with(".canvas") {
        for n in v.get("nodes").and_then(|n| n.as_array()).into_iter().flatten() {
            match str_of(n, "type") {
                Some("text") => {
                    if let Some(t) = str_of(n, "text") {
                        out.push_str(t);
                        out.push('\n');
                    }
                }
                Some("file") => {
                    if let Some(f) = str_of(n, "file") {
                        out.push_str(&format!("![[{}{}]]\n", f, str_of(n, "subpath").unwrap_or("")));
                    }
                }
                Some("group") => {
                    if let Some(l) = str_of(n, "label") {
                        out.push_str(l);
                        out.push('\n');
                    }
                }
                Some("link") => {
                    if let Some(u) = str_of(n, "url") {
                        out.push_str(u);
                        out.push('\n');
                    }
                }
                _ => {}
            }
        }
        for e in v.get("edges").and_then(|n| n.as_array()).into_iter().flatten() {
            if let Some(l) = str_of(e, "label") {
                out.push_str(l);
                out.push('\n');
            }
        }
    } else {
        for e in v.get("elements").and_then(|n| n.as_array()).into_iter().flatten() {
            if e.get("isDeleted").and_then(|d| d.as_bool()).unwrap_or(false) {
                continue;
            }
            if let Some(t) = str_of(e, "text") {
                out.push_str(t);
                out.push('\n');
            }
            if let Some(l) = str_of(e, "link") {
                if let Some(p) = l.strip_prefix("notora-note:") {
                    // A note embedded on the canvas.
                    out.push_str(&format!("![[{p}]]"));
                } else if l.starts_with("[[") || l.contains("://") {
                    out.push_str(l);
                } else if !l.is_empty() {
                    out.push_str(&format!("[[{l}]]"));
                }
                out.push('\n');
            }
        }
    }
    Some(out)
}

/// A board's `file` references moved: `(old, new)` paths are rewritten in place, so the key order, the
/// indentation and every unknown field of the file stay as they were. `None` when nothing changes.
pub fn rewrite_file_refs(path: &str, raw: &str, map: &HashMap<&str, &str>) -> Option<(String, usize)> {
    if !path.to_ascii_lowercase().ends_with(".canvas") {
        return None;
    }
    let mut text = raw.to_string();
    let mut n = 0;
    for (old, new) in map {
        let (Ok(o), Ok(w)) = (serde_json::to_string(old), serde_json::to_string(new)) else { continue };
        let re = Regex::new(&format!(r#"("file"\s*:\s*){}"#, regex::escape(&o))).ok()?;
        let count = re.find_iter(&text).count();
        if count > 0 {
            text = re.replace_all(&text, |c: &regex::Captures| format!("{}{}", &c[1], w)).into_owned();
            n += count;
        }
    }
    if n == 0 {
        None
    } else {
        Some((text, n))
    }
}
