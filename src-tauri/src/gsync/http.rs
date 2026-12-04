//! HTTPS in process through `ureq` (rustls, bundled root certificates). No process is spawned, so no header ever
//! leaves this program except on the TLS connection.
//!
//! Nothing here logs a header, a URL or a body, and errors carry only a short kind, never the request.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
    /// Any other failure (a short kind, never the request).
    Failed(String),
}

/// Allows plain http only for the loopback mock server; everything else must be https.
pub fn url_ok(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1")
}

fn map_transport(t: &ureq::Transport) -> HttpError {
    use ureq::ErrorKind as K;
    match t.kind() {
        K::Dns | K::ConnectionFailed => HttpError::Offline,
        K::Io => HttpError::Interrupted,
        K::InvalidUrl | K::UnknownScheme => HttpError::Failed("bad url".into()),
        K::ProxyConnect | K::ProxyUnauthorized => HttpError::Failed("proxy".into()),
        K::TooManyRedirects | K::BadStatus | K::BadHeader | K::HTTP => HttpError::Failed("bad answer".into()),
        _ => HttpError::Failed("transport".into()),
    }
}

pub fn send(r: &Request, _scratch: &Path) -> Result<Response, HttpError> {
    if !url_ok(&r.url) {
        return Err(HttpError::Failed("insecure url".into()));
    }
    let timeout = Duration::from_secs(if r.timeout_s == 0 { 60 } else { r.timeout_s as u64 });
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .try_proxy_from_env(true)
        .timeout_connect(Duration::from_secs(20))
        .timeout(timeout)
        .build();
    let mut req = agent.request(&r.method, &r.url);
    for (k, v) in &r.headers {
        req = req.set(k, v);
    }
    let result = if let Some(f) = &r.form {
        req.set("Content-Type", "application/x-www-form-urlencoded").send_string(f)
    } else if let Some(p) = &r.body_file {
        let file = File::open(p).map_err(|_| HttpError::Failed("body file".into()))?;
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        req.set("Content-Length", &len.to_string()).send(file)
    } else if matches!(r.method.as_str(), "POST" | "PUT" | "PATCH") {
        req.set("Content-Length", "0").send_bytes(&[])
    } else {
        req.call()
    };
    // 4xx and 5xx are answers like any other: the caller reads the status.
    let resp = match result {
        Ok(resp) => resp,
        Err(ureq::Error::Status(_, resp)) => resp,
        Err(ureq::Error::Transport(t)) => return Err(map_transport(&t)),
    };
    let status = resp.status();
    let headers: Vec<(String, String)> = resp
        .headers_names()
        .into_iter()
        .filter_map(|n| resp.header(&n).map(|v| (n.to_ascii_lowercase(), v.to_string())))
        .collect();
    let mut reader = resp.into_reader();
    let body = if let Some(o) = &r.out_file {
        let mut f = File::create(o).map_err(|_| HttpError::Failed("out file".into()))?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buf).map_err(|_| HttpError::Interrupted)?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n]).map_err(|_| HttpError::Failed("out file".into()))?;
        }
        Vec::new()
    } else {
        let mut v = Vec::new();
        reader.read_to_end(&mut v).map_err(|_| HttpError::Interrupted)?;
        v
    };
    Ok(Response { status, headers, body })
}
