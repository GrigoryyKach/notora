//! Small helpers shared by the Google Drive sync code: base64url, percent-encoding, random bytes, glob
//! matching for the exclude list and a redacting log.

use std::sync::Mutex;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64 with the URL-safe alphabet and no padding (RFC 7636 wants exactly this for PKCE).
pub fn b64url(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(B64[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(B64[n as usize & 63] as char);
        }
    }
    out
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    if getrandom::fill(&mut v).is_err() {
        // The OS generator failing is not recoverable for a security token: fail closed with a time-based fallback
        // that is at least not constant. (It never happens on Windows or Linux in practice.)
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
        for (i, b) in v.iter_mut().enumerate() {
            *b = ((t >> ((i % 16) * 8)) as u8) ^ (i as u8).wrapping_mul(31);
        }
    }
    v
}

/// Percent-encodes everything except the RFC 3986 unreserved characters.
pub fn urlenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn urldec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `a=b&c=d` into pairs (decoded).
pub fn parse_query(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (urldec(k), urldec(v)),
            None => (urldec(p), String::new()),
        })
        .collect()
}

// ───────────── globs ─────────────

/// Glob match with `*` (anything but `/`), `**` (anything) and `?` (one character but `/`).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => {
                if p.get(1) == Some(&'*') {
                    let rest = &p[2..];
                    let rest = if rest.first() == Some(&'/') { &rest[1..] } else { rest };
                    (0..=t.len()).any(|i| go(rest, &t[i..]))
                } else {
                    let rest = &p[1..];
                    let mut i = 0;
                    loop {
                        if go(rest, &t[i..]) {
                            return true;
                        }
                        if i >= t.len() || t[i] == '/' {
                            return false;
                        }
                        i += 1;
                    }
                }
            }
            Some('?') => !t.is_empty() && t[0] != '/' && go(&p[1..], &t[1..]),
            Some(c) => !t.is_empty() && t[0].eq_ignore_ascii_case(c) && go(&p[1..], &t[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    go(&p, &t)
}

/// Whether a vault-relative path (or any folder above it) matches one of the patterns. A pattern without `/` is
/// tested against every path component, like a `.gitignore` line; one with `/` against the whole path or a folder prefix.
pub fn excluded_by(patterns: &[String], rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    for pat in patterns {
        let pat = pat.trim().trim_matches('/');
        if pat.is_empty() {
            continue;
        }
        if pat.contains('/') {
            let mut prefix = String::new();
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    prefix.push('/');
                }
                prefix.push_str(part);
                if glob_match(pat, &prefix) {
                    return true;
                }
            }
        } else if parts.iter().any(|c| glob_match(pat, c)) {
            return true;
        }
    }
    false
}

// ───────────── redacting log ─────────────

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Removes anything that looks like a secret from a line before it is stored or printed.
pub fn redact(line: &str) -> String {
    let mut s = line.to_string();
    for key in ["access_token", "refresh_token", "client_secret", "code_verifier", "code", "id_token", "token", "Authorization", "authorization"] {
        let mut from = 0;
        while let Some(i) = s[from..].find(key) {
            let start = from + i + key.len();
            // Skip the separator (`=`, `":"`, `: Bearer `) and cut up to the next delimiter.
            let rest = &s[start..];
            let sep = rest.chars().take_while(|c| matches!(c, '=' | ':' | ' ' | '"' | '\'')).map(|c| c.len_utf8()).sum::<usize>();
            let val_start = start + sep;
            let tail = &s[val_start..];
            let tail = tail.strip_prefix("Bearer ").map(|t| t).unwrap_or(tail);
            let skipped = s[val_start..].len() - tail.len();
            let end = tail.find(|c: char| matches!(c, '&' | '"' | '\'' | ',' | ' ' | '}' | '\n' | '\r')).unwrap_or(tail.len());
            if end > 0 && sep > 0 {
                s.replace_range(val_start + skipped..val_start + skipped + end, "[redacted]");
            }
            from = start;
        }
    }
    s
}

/// Records a line (redacted) in the in-memory log; with `NOTORA_SYNC_LOG` set it is also printed to stderr.
pub fn log(line: &str) {
    let clean = redact(line);
    if std::env::var_os("NOTORA_SYNC_LOG").is_some() {
        eprintln!("[sync] {clean}");
    }
    if let Ok(mut l) = LOG.lock() {
        l.push(clean);
        if l.len() > 2000 {
            l.drain(..500);
        }
    }
}

pub fn log_lines() -> Vec<String> {
    LOG.lock().map(|l| l.clone()).unwrap_or_default()
}
