//! Reads one Markdown note into the facts the index needs: links, headings, tags, tasks, block ids and
//! frontmatter. Code blocks and inline code are skipped. Positions are byte offsets into the whole text.

use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    /// Target as written, without the `#anchor` part (`Folder/Note`, `Note.md`, `image.png`).
    pub target: String,
    /// Text after `#`: a heading, or `^block-id`.
    pub anchor: Option<String>,
    pub alias: Option<String>,
    pub embed: bool,
    /// A `[text](path.md)` link instead of `[[wiki]]`.
    pub md: bool,
    /// Zero-based line.
    pub line: usize,
    /// Byte range of the whole link in the text.
    pub start: usize,
    pub end: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub line: usize,
    pub done: bool,
    /// The character inside the brackets (` `, `x`, `/`, `-` ...).
    pub status: char,
    pub text: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Parsed {
    pub links: Vec<Link>,
    pub headings: Vec<Heading>,
    pub tags: Vec<String>,
    pub tasks: Vec<Task>,
    /// `^block-id` markers at the end of lines.
    pub blocks: Vec<String>,
    pub frontmatter: Option<Value>,
    /// Inline fields: `key:: value` lines and `[key:: value]` brackets, as written.
    pub fields: Vec<(String, String)>,
    pub aliases: Vec<String>,
    /// Number of words in the body (for the N2 start page).
    pub words: usize,
}

fn re_wiki() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(!?)\[\[([^\[\]|#^]*)(?:#([^\[\]|]*))?(?:\|([^\[\]]*))?\]\]").unwrap())
}
fn re_md_link() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(!?)\[[^\]\n]*\]\(([^)\s]+?)(?:#([^)\s]*))?\)").unwrap())
}
fn re_tag() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:^|[\s(])#([\p{L}\p{N}_\-/]+)").unwrap())
}
fn re_heading() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$").unwrap())
}
fn re_task() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\s*(?:[-*+]|\d+[.)])\s+\[([ xX])\]\s+(.*)$").unwrap())
}
fn re_field_line() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\s*(?:(?:[-*+]|\d+[.)])\s+(?:\[.\]\s+)?)?([\p{L}\p{N}_][\p{L}\p{N}_ \-/]*?)::\s*(\S.*?)\s*$").unwrap())
}
fn re_field_inline() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\[(]([\p{L}\p{N}_\-]+)::\s*([^\])]*)[\])]").unwrap())
}
fn re_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s\^([A-Za-z0-9-]+)\s*$").unwrap())
}

/// Splits a leading `---` ... `---` frontmatter block off. Returns the YAML text, the byte offset where the
/// body starts, and the number of lines the block occupies.
pub fn split_frontmatter(text: &str) -> Option<(&str, usize, usize)> {
    let rest = text.strip_prefix("---")?;
    let first_nl = rest.find('\n')?;
    if !rest[..first_nl].trim().is_empty() {
        return None;
    }
    let yaml_start = 3 + first_nl + 1;
    let mut pos = yaml_start;
    let mut lines = 1;
    for line in text[yaml_start..].split_inclusive('\n') {
        lines += 1;
        let t = line.trim_end_matches(['\n', '\r']);
        if t.trim_end() == "---" || t.trim_end() == "..." {
            let yaml = &text[yaml_start..pos];
            return Some((yaml, pos + line.len(), lines));
        }
        pos += line.len();
    }
    None
}

/// Replaces `` `inline code` `` spans with spaces of the same length, so offsets stay valid.
fn mask_inline_code(line: &str) -> String {
    if !line.contains('`') {
        return line.to_string();
    }
    let b = line.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'`' {
            let mut n = 0;
            while i + n < b.len() && b[i + n] == b'`' {
                n += 1;
            }
            // Find a closing run of the same length.
            let mut j = i + n;
            let mut found = None;
            while j < b.len() {
                if b[j] == b'`' {
                    let mut m = 0;
                    while j + m < b.len() && b[j + m] == b'`' {
                        m += 1;
                    }
                    if m == n {
                        found = Some(j + m);
                        break;
                    }
                    j += m;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = found {
                for o in out.iter_mut().take(end).skip(i) {
                    *o = b' ';
                }
                i = end;
                continue;
            }
            i += n;
        } else {
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| line.to_string())
}

fn is_fence(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    (n >= 3).then_some((c, n))
}

fn clean_tag(raw: &str) -> Option<String> {
    let t = raw.trim_matches('/');
    if t.is_empty() || t.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(t.to_string())
}

/// All links of a text, with byte positions. Used by the index and by rename (link rewriting).
pub fn find_links(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut in_fence: Option<(char, usize)> = None;
    let mut off = 0usize;
    let (skip_to, first_line) = match split_frontmatter(text) {
        Some((_, body, lines)) => (body, lines),
        None => (0, 0),
    };
    for (ln, raw_line) in text.split_inclusive('\n').enumerate() {
        let line_start = off;
        off += raw_line.len();
        if off <= skip_to && ln < first_line {
            continue;
        }
        let line = raw_line.trim_end_matches(['\n', '\r']);
        if let Some((c, n)) = in_fence {
            if let Some((c2, n2)) = is_fence(line) {
                if c2 == c && n2 >= n && line.trim().chars().all(|x| x == c) {
                    in_fence = None;
                }
            }
            continue;
        }
        if let Some(f) = is_fence(line) {
            in_fence = Some(f);
            continue;
        }
        let masked = mask_inline_code(line);
        for c in re_wiki().captures_iter(&masked) {
            let m = c.get(0).unwrap();
            out.push(Link {
                target: c.get(2).map(|x| x.as_str().trim().to_string()).unwrap_or_default(),
                anchor: c.get(3).map(|x| x.as_str().trim().to_string()).filter(|s| !s.is_empty()),
                alias: c.get(4).map(|x| x.as_str().to_string()),
                embed: &c[1] == "!",
                md: false,
                line: ln,
                start: line_start + m.start(),
                end: line_start + m.end(),
            });
        }
        for c in re_md_link().captures_iter(&masked) {
            let url = c.get(2).unwrap().as_str();
            if url.contains("://") || url.starts_with("mailto:") || url.starts_with('#') {
                continue;
            }
            let m = c.get(0).unwrap();
            out.push(Link {
                target: percent_decode(url),
                anchor: c.get(3).map(|x| percent_decode(x.as_str())).filter(|s| !s.is_empty()),
                alias: None,
                embed: &c[1] == "!",
                md: true,
                line: ln,
                start: line_start + m.start(),
                end: line_start + m.end(),
            });
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(Ok(v)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode_path(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.' | '~') || !ch.is_ascii() {
            out.push(ch);
        } else {
            let mut buf = [0u8; 4];
            for b in ch.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

fn string_list(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => s.split([',', '\n']).map(|x| x.trim().trim_start_matches('#').to_string()).filter(|x| !x.is_empty()).collect(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| match x {
                Value::String(s) => Some(s.trim().trim_start_matches('#').to_string()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

pub fn parse(text: &str) -> Parsed {
    let mut p = Parsed::default();
    let (body_start, first_line) = match split_frontmatter(text) {
        Some((yaml, body, lines)) => {
            if let Ok(v) = serde_yaml::from_str::<Value>(yaml) {
                if v.is_object() {
                    for key in ["tags", "tag"] {
                        if let Some(t) = v.get(key) {
                            p.tags.extend(string_list(t).iter().filter_map(|x| clean_tag(x)));
                        }
                    }
                    for key in ["aliases", "alias"] {
                        if let Some(a) = v.get(key) {
                            p.aliases.extend(string_list(a));
                        }
                    }
                    p.frontmatter = Some(v);
                }
            }
            (body, lines)
        }
        None => (0, 0),
    };
    p.links = find_links(text);

    let mut in_fence: Option<(char, usize)> = None;
    let mut off = 0usize;
    for (ln, raw_line) in text.split_inclusive('\n').enumerate() {
        off += raw_line.len();
        if off <= body_start && ln < first_line {
            continue;
        }
        let line = raw_line.trim_end_matches(['\n', '\r']);
        if let Some((c, n)) = in_fence {
            if let Some((c2, n2)) = is_fence(line) {
                if c2 == c && n2 >= n && line.trim().chars().all(|x| x == c) {
                    in_fence = None;
                }
            }
            continue;
        }
        if let Some(f) = is_fence(line) {
            in_fence = Some(f);
            continue;
        }
        p.words += line.split_whitespace().count();
        if let Some(c) = re_heading().captures(line) {
            p.headings.push(Heading { level: c[1].len() as u8, text: c[2].trim().to_string(), line: ln });
        }
        if let Some(c) = re_task().captures(line) {
            p.tasks.push(Task { line: ln, done: &c[1] != " ", status: c[1].chars().next().unwrap_or(' '), text: c[2].trim().to_string() });
        }
        if line.contains("::") {
            let masked = mask_inline_code(line);
            let mut found_inline = false;
            for c in re_field_inline().captures_iter(&masked) {
                found_inline = true;
                p.fields.push((c[1].to_string(), c[2].trim().to_string()));
            }
            if !found_inline {
                if let Some(c) = re_field_line().captures(&masked) {
                    p.fields.push((c[1].trim().to_string(), c[2].trim().to_string()));
                }
            }
        }
        if let Some(c) = re_block().captures(line) {
            p.blocks.push(c[1].to_string());
        }
        if line.contains('#') {
            let masked = mask_inline_code(line);
            // Wiki links, embeds and URLs may contain `#`; blank them first.
            let masked = re_wiki().replace_all(&masked, |c: &regex::Captures| " ".repeat(c[0].len())).into_owned();
            let masked = re_md_link().replace_all(&masked, |c: &regex::Captures| " ".repeat(c[0].len())).into_owned();
            let skip_heading = re_heading().is_match(&masked);
            if !skip_heading {
                for c in re_tag().captures_iter(&masked) {
                    let start = c.get(1).unwrap().start();
                    // Skip URL fragments such as `https://x/#frag`.
                    if start >= 2 && masked[..start - 1].ends_with('/') {
                        continue;
                    }
                    if let Some(t) = clean_tag(&c[1]) {
                        p.tags.push(t);
                    }
                }
            }
        }
    }
    p.tags.sort();
    p.tags.dedup();
    p
}
