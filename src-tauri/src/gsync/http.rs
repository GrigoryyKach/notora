//! HTTP through the system `curl`, the same way the self-updater does it (no TLS stack is linked into the app).
//!
//! Secrets never appear on a command line, where other processes could read them: the URL, the headers
//! (`Authorization`) and form fields go to curl as a config on its standard input. File bodies are passed by path
//! and hold only vault content. Nothing here logs a header or a body.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Default)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// A form body (`application/x-www-form-urlencoded`), already percent-encoded.
    pub form: Option<String>,
    /// A body read from this file.
    pub body_file: Option<PathBuf>,
    /// The response body is written here instead of being returned.
    pub out_file: Option<PathBuf>,
    pub timeout_s: u32,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        let n = name.to_ascii_lowercase();
        self.headers.iter().find(|(k, _)| *k == n).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HttpError {
    /// No route or DNS: the computer is offline.
    Offline,
    /// The connection broke or timed out in the middle of a transfer.
    Interrupted,
    /// curl could not be started or failed in another way.
    Failed(String),
}

fn quote(v: &str) -> String {
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// The curl config for one request.
pub fn config(r: &Request) -> String {
    let mut c = String::new();
    c.push_str(&format!("url = {}\n", quote(&r.url)));
    c.push_str(&format!("request = {}\n", quote(&r.method)));
    c.push_str(&format!("max-time = {}\n", r.timeout_s.max(1)));
    // No "Expect: 100-continue" round trip for large bodies.
    c.push_str("header = \"Expect:\"\n");
    for (k, v) in &r.headers {
        c.push_str(&format!("header = {}\n", quote(&format!("{k}: {v}"))));
    }
    if let Some(f) = &r.form {
        c.push_str("header = \"Content-Type: application/x-www-form-urlencoded\"\n");
        c.push_str(&format!("data = {}\n", quote(f)));
    } else if let Some(p) = &r.body_file {
        c.push_str(&format!("data-binary = {}\n", quote(&format!("@{}", p.to_string_lossy()))));
    } else if matches!(r.method.as_str(), "POST" | "PUT" | "PATCH") {
        c.push_str("header = \"Content-Length: 0\"\n");
    }
    if let Some(o) = &r.out_file {
        c.push_str(&format!("output = {}\n", quote(&o.to_string_lossy())));
    }
    c
}

pub fn parse_headers(raw: &str) -> (u16, Vec<(String, String)>) {
    // The last block that starts with HTTP/ wins (an interim "100 Continue" comes first).
    let mut status = 0u16;
    let mut headers = Vec::new();
    for line in raw.lines() {
        let line = line.trim_end();
        if line.starts_with("HTTP/") {
            status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            headers.clear();
        } else if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    (status, headers)
}

fn curl_exe() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    c
}

/// Allows plain http only for the loopback mock server; everything else must be https.
pub fn url_ok(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1")
}

pub fn send(r: &Request, scratch: &Path) -> Result<Response, HttpError> {
    if !url_ok(&r.url) {
        return Err(HttpError::Failed("insecure url".into()));
    }
    let body_path = match &r.out_file {
        Some(p) => p.clone(),
        None => {
            let n = super::util::b64url(&super::util::random_bytes(9));
            let _ = std::fs::create_dir_all(scratch);
            scratch.join(format!("resp-{n}.tmp"))
        }
    };
    let mut req_cfg = Request { method: r.method.clone(), url: r.url.clone(), headers: r.headers.clone(), form: r.form.clone(), body_file: r.body_file.clone(), out_file: Some(body_path.clone()), timeout_s: r.timeout_s };
    if req_cfg.timeout_s == 0 {
        req_cfg.timeout_s = 60;
    }
    let mut child = curl_exe()
        .args(["-sS", "-D", "-", "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| HttpError::Failed(format!("curl: {}", e.kind())))?;
    if let Some(mut stdin) = child.stdin.take() {
        let cfg = config(&req_cfg);
        // curl reads the whole config before it starts: write and close.
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| HttpError::Failed(format!("curl: {}", e.kind())))?;
    let result = if out.status.success() {
        let (status, headers) = parse_headers(&String::from_utf8_lossy(&out.stdout));
        if status == 0 {
            Err(HttpError::Failed("no status".into()))
        } else {
            let body = if r.out_file.is_some() { Vec::new() } else { std::fs::read(&body_path).unwrap_or_default() };
            Ok(Response { status, headers, body })
        }
    } else {
        Err(match out.status.code() {
            Some(6) | Some(7) => HttpError::Offline,
            Some(28) | Some(18) | Some(52) | Some(55) | Some(56) | Some(35) => HttpError::Interrupted,
            Some(c) => HttpError::Failed(format!("curl exit {c}")),
            None => HttpError::Failed("curl killed".into()),
        })
    };
    if r.out_file.is_none() {
        let _ = std::fs::remove_file(&body_path);
    }
    result
}
