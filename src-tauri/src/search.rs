//! Vault search over the in-memory index.
//!
//! Operators: `"exact phrase"`, `-exclude`, `path:`, `file:`, `tag:`, `line:` (a word, or `line:(two words)`
//! that must share one line), `/regex/`. A note matches when every positive term is found in its text or its
//! file name and no negative term is. Results are grouped by note with highlighted snippets.

use crate::index::{strip_md, Index, Note};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub match_case: bool,
    /// Maximum number of notes in the answer.
    pub limit: usize,
}

enum Kind {
    Text(Regex),
    Regex(Regex),
    Path(String),
    File(String),
    Tag(String),
    Line(Vec<Regex>),
}

struct Term {
    kind: Kind,
    negate: bool,
}

pub struct Query {
    terms: Vec<Term>,
    match_case: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub line: usize,
    pub text: String,
    /// Character ranges of the matches inside `text`.
    pub ranges: Vec<(usize, usize)>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FileResult {
    pub path: String,
    pub name_match: bool,
    pub count: usize,
    pub hits: Vec<Hit>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub files: Vec<FileResult>,
    pub total_files: usize,
    pub total_matches: usize,
    pub truncated: bool,
    pub ms: u64,
    /// Set when the query is not valid (a broken regex).
    pub error: Option<String>,
}

fn build_re(pat: &str, match_case: bool) -> Result<Regex, String> {
    RegexBuilder::new(pat).case_insensitive(!match_case).multi_line(true).build().map_err(|e| e.to_string())
}

/// Splits the query text into raw tokens: `(negate, key, value, quoted)`.
fn tokenize(q: &str) -> Vec<(bool, Option<String>, String, bool)> {
    let chars: Vec<char> = q.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut negate = false;
        if chars[i] == '-' && i + 1 < chars.len() && !chars[i + 1].is_whitespace() {
            negate = true;
            i += 1;
        }
        // Operator prefix `name:`.
        let mut key = None;
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_alphabetic() {
            j += 1;
        }
        if j > i && j < chars.len() && chars[j] == ':' {
            let k: String = chars[i..j].iter().collect::<String>().to_lowercase();
            if matches!(k.as_str(), "path" | "file" | "tag" | "line") {
                key = Some(k);
                i = j + 1;
            }
        }
        if i >= chars.len() {
            if key.is_some() {
                out.push((negate, key, String::new(), false));
            }
            break;
        }
        let (value, quoted) = if chars[i] == '"' {
            let mut k = i + 1;
            while k < chars.len() && chars[k] != '"' {
                k += 1;
            }
            let v: String = chars[i + 1..k.min(chars.len())].iter().collect();
            i = (k + 1).min(chars.len());
            (v, true)
        } else if chars[i] == '(' && key.as_deref() == Some("line") {
            let mut k = i + 1;
            while k < chars.len() && chars[k] != ')' {
                k += 1;
            }
            let v: String = chars[i + 1..k.min(chars.len())].iter().collect();
            i = (k + 1).min(chars.len());
            (v, false)
        } else if chars[i] == '/' && key.is_none() {
            // `/regex/`: ends at a `/` followed by a space or the end.
            let mut k = i + 1;
            let mut found = None;
            while k < chars.len() {
                if chars[k] == '/' && (k + 1 == chars.len() || chars[k + 1].is_whitespace()) {
                    found = Some(k);
                    break;
                }
                k += 1;
            }
            match found {
                Some(end) if end > i + 1 => {
                    let v: String = chars[i..=end].iter().collect();
                    i = end + 1;
                    (v, false)
                }
                _ => {
                    let mut k = i;
                    while k < chars.len() && !chars[k].is_whitespace() {
                        k += 1;
                    }
                    let v: String = chars[i..k].iter().collect();
                    i = k;
                    (v, false)
                }
            }
        } else {
            let mut k = i;
            while k < chars.len() && !chars[k].is_whitespace() {
                k += 1;
            }
            let v: String = chars[i..k].iter().collect();
            i = k;
            (v, false)
        };
        out.push((negate, key, value, quoted));
    }
    out
}

impl Query {
    pub fn parse(q: &str, opts: &Options) -> Result<Query, String> {
        let mut terms = Vec::new();
        for (negate, key, value, quoted) in tokenize(q) {
            let kind = match key.as_deref() {
                Some("path") => Kind::Path(value),
                Some("file") => Kind::File(value),
                Some("tag") => Kind::Tag(value.trim_start_matches('#').to_string()),
                Some("line") => {
                    let words: Vec<&str> = value.split_whitespace().collect();
                    if words.is_empty() {
                        continue;
                    }
                    Kind::Line(words.iter().map(|w| build_re(&regex::escape(w), opts.match_case)).collect::<Result<_, _>>()?)
                }
                _ => {
                    if value.is_empty() {
                        continue;
                    }
                    if !quoted && value.len() > 2 && value.starts_with('/') && value.ends_with('/') {
                        Kind::Regex(build_re(&value[1..value.len() - 1], opts.match_case)?)
                    } else {
                        Kind::Text(build_re(&regex::escape(&value), opts.match_case)?)
                    }
                }
            };
            terms.push(Term { kind, negate });
        }
        Ok(Query { terms, match_case: opts.match_case })
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    fn contains(&self, hay: &str, needle: &str) -> bool {
        if self.match_case {
            hay.contains(needle)
        } else {
            hay.to_lowercase().contains(&needle.to_lowercase())
        }
    }

    fn term_present(&self, t: &Term, path: &str, note: &Note) -> bool {
        let name = strip_md(path.rsplit('/').next().unwrap_or(path));
        match &t.kind {
            Kind::Text(re) | Kind::Regex(re) => re.is_match(&note.text) || re.is_match(name),
            Kind::Path(p) => self.contains(path, p),
            Kind::File(f) => self.contains(name, f),
            Kind::Tag(tag) => {
                let tag = tag.to_lowercase();
                note.parsed.tags.iter().any(|x| {
                    let x = x.to_lowercase();
                    x == tag || x.starts_with(&format!("{tag}/"))
                })
            }
            Kind::Line(res) => note.text.lines().any(|l| res.iter().all(|r| r.is_match(l))),
        }
    }

    /// The result for one note, or None when it does not match.
    pub fn run_note(&self, path: &str, note: &Note) -> Option<FileResult> {
        for t in &self.terms {
            let present = self.term_present(t, path, note);
            if present == t.negate {
                return None;
            }
        }
        let name = strip_md(path.rsplit('/').next().unwrap_or(path));
        let positives: Vec<&Term> = self.terms.iter().filter(|t| !t.negate).collect();
        let name_match = positives.iter().any(|t| matches!(&t.kind, Kind::Text(re) | Kind::Regex(re) if re.is_match(name)) || matches!(&t.kind, Kind::File(f) if self.contains(name, f)));
        let plain: Vec<&Regex> = positives.iter().filter_map(|t| if let Kind::Text(r) | Kind::Regex(r) = &t.kind { Some(r) } else { None }).collect();
        let groups: Vec<&Vec<Regex>> = positives.iter().filter_map(|t| if let Kind::Line(r) = &t.kind { Some(r) } else { None }).collect();
        let mut hits = Vec::new();
        let mut count = 0;
        if !plain.is_empty() || !groups.is_empty() {
            for (ln, line) in note.text.lines().enumerate() {
                let mut ranges: Vec<(usize, usize)> = Vec::new();
                for re in &plain {
                    ranges.extend(re.find_iter(line).filter(|m| m.start() < m.end()).map(|m| (m.start(), m.end())));
                }
                for g in &groups {
                    if g.iter().all(|r| r.is_match(line)) {
                        for re in g.iter() {
                            ranges.extend(re.find_iter(line).filter(|m| m.start() < m.end()).map(|m| (m.start(), m.end())));
                        }
                    }
                }
                if ranges.is_empty() {
                    continue;
                }
                count += ranges.len();
                if hits.len() < 5 {
                    hits.push(snippet(ln, line, ranges));
                }
            }
        }
        Some(FileResult { path: path.to_string(), name_match, count, hits })
    }
}

/// A line of at most ~200 characters around the first match, with the match ranges in characters.
fn snippet(ln: usize, line: &str, mut ranges: Vec<(usize, usize)>) -> Hit {
    ranges.sort();
    ranges.dedup();
    let first = ranges[0].0;
    // Byte -> char offsets.
    let idx: Vec<usize> = line.char_indices().map(|(i, _)| i).chain(std::iter::once(line.len())).collect();
    let to_char = |b: usize| idx.partition_point(|&x| x < b);
    let nchars = idx.len() - 1;
    let lead = line.len() - line.trim_start().len();
    let first_c = to_char(first);
    let mut start = to_char(lead);
    let mut prefix = "";
    if first_c.saturating_sub(start) > 70 {
        start = first_c - 60;
        prefix = "…";
    }
    let end = (start + 200).min(nchars);
    let text: String = line.chars().skip(start).take(end - start).collect::<String>().trim_end().to_string();
    let off = prefix.chars().count();
    let tlen = text.chars().count();
    let rs = ranges
        .iter()
        .filter_map(|&(a, b)| {
            let (a, b) = (to_char(a), to_char(b));
            if a < start || a >= start + tlen {
                return None;
            }
            Some((a - start + off, (b - start + off).min(tlen + off)))
        })
        .collect();
    Hit { line: ln, text: format!("{prefix}{text}"), ranges: rs }
}

pub fn search(index: &Index, q: &str, opts: &Options) -> SearchResult {
    let t0 = std::time::Instant::now();
    let query = match Query::parse(q, opts) {
        Ok(q) => q,
        Err(e) => return SearchResult { error: Some(e), ..Default::default() },
    };
    if query.is_empty() {
        return SearchResult::default();
    }
    let notes: Vec<(&String, &Note)> = index.notes.iter().chain(index.boards.iter().map(|(p, b)| (p, &b.note))).collect();
    let threads = if notes.len() > 1500 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8) } else { 1 };
    let chunk = notes.len().div_ceil(threads).max(1);
    let mut found: Vec<FileResult> = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = notes.chunks(chunk).map(|c| s.spawn(|| c.iter().filter_map(|(p, n)| query.run_note(p, n)).collect::<Vec<_>>())).collect();
        for h in handles {
            if let Ok(v) = h.join() {
                found.extend(v);
            }
        }
    });
    found.sort_by(|a, b| b.name_match.cmp(&a.name_match).then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase())));
    let total_files = found.len();
    let total_matches = found.iter().map(|f| f.count.max(1)).sum();
    let limit = if opts.limit == 0 { 200 } else { opts.limit };
    let truncated = found.len() > limit;
    found.truncate(limit);
    SearchResult { files: found, total_files, total_matches, truncated, ms: t0.elapsed().as_millis() as u64, error: None }
}
