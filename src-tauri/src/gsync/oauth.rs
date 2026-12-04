//! Google OAuth for an installed app: the system browser, a loopback redirect, PKCE (S256) and a random `state`.
//! Scope is `drive.file` only (files this app created). Tokens are returned to the caller, which keeps them in the
//! OS keychain; nothing here stores or logs them.

use super::http::{self, HttpError, Request};
use super::util::{b64url, parse_query, random_bytes, urlenc};
use super::Endpoints;
use crate::selfupdate::Sha256;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

#[derive(Clone)]
pub struct Client {
    pub id: String,
    pub secret: String,
}

pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    pub expires_in: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AuthError {
    /// The refresh token is expired or revoked (`invalid_grant`): the user must sign in again.
    Reauth,
    Offline,
    /// The user said no in the browser, or Google refused.
    Denied(String),
    StateMismatch,
    Timeout,
    Cancelled,
    Failed(String),
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

/// A fresh PKCE pair: a 64-character verifier from 48 random bytes and its S256 challenge.
pub fn new_pkce() -> Pkce {
    let verifier = b64url(&random_bytes(48));
    Pkce { challenge: challenge_of(&verifier), verifier }
}

pub fn challenge_of(verifier: &str) -> String {
    let mut h = Sha256::new();
    h.update(verifier.as_bytes());
    let hex = h.finish();
    let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
    b64url(&bytes)
}

pub fn new_state() -> String {
    b64url(&random_bytes(24))
}

pub fn auth_url(ep: &Endpoints, client_id: &str, redirect: &str, state: &str, challenge: &str) -> String {
    format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&code_challenge={}&code_challenge_method=S256&access_type=offline&prompt=consent",
        ep.auth,
        urlenc(client_id),
        urlenc(redirect),
        urlenc(SCOPE),
        urlenc(state),
        urlenc(challenge)
    )
}

/// Opens a loopback listener on a random port.
pub fn bind_loopback() -> std::io::Result<(TcpListener, u16)> {
    let l = TcpListener::bind("127.0.0.1:0")?;
    let port = l.local_addr()?.port();
    Ok((l, port))
}

fn page(lang: &str, ok: bool) -> String {
    let (title, text) = match (lang, ok) {
        ("ru", true) => ("Готово", "Эту вкладку можно закрыть и вернуться в Notora."),
        ("uk", true) => ("Готово", "Цю вкладку можна закрити й повернутися до Notora."),
        (_, true) => ("Done", "You can close this tab and return to Notora."),
        ("ru", false) => ("Не удалось", "Вход не завершён. Закройте вкладку и попробуйте ещё раз в Notora."),
        ("uk", false) => ("Не вдалося", "Вхід не завершено. Закрийте вкладку й спробуйте ще раз у Notora."),
        (_, false) => ("Not completed", "Sign-in was not completed. Close this tab and try again in Notora."),
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Notora</title>\
<style>body{{font:16px system-ui,sans-serif;background:#19191b;color:#ededed;display:grid;place-items:center;height:100vh;margin:0}}\
main{{text-align:center;max-width:26rem;padding:1rem}}h1{{font-size:1.3rem;color:#d65ce0;margin:0 0 .6rem}}p{{margin:0;color:#b5b5ba}}</style></head>\
<body><main><h1>{title}</h1><p>{text}</p></main></body></html>"
    )
}

fn respond(mut s: TcpStream, status: &str, body: &str) {
    let msg = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}", body.len());
    let _ = s.write_all(msg.as_bytes());
    let _ = s.flush();
}

/// Waits for the one redirect request of the browser and returns the authorization code.
/// The listener is consumed: it is closed after the request (or on timeout or cancel).
pub fn wait_for_redirect(listener: TcpListener, expected_state: &str, timeout: Duration, cancel: &AtomicBool, lang: &str) -> Result<String, AuthError> {
    listener.set_nonblocking(true).map_err(|e| AuthError::Failed(e.to_string()))?;
    let end = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(AuthError::Cancelled);
        }
        if Instant::now() > end {
            return Err(AuthError::Timeout);
        }
        match listener.accept() {
            Ok((mut s, _)) => {
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while buf.len() < 8192 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let text = String::from_utf8_lossy(&buf).into_owned();
                let target = text.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                let params = parse_query(query);
                let get = |k: &str| params.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
                if path != "/" || (get("code").is_none() && get("error").is_none()) {
                    // A favicon request or a stray probe: not the redirect. Keep waiting.
                    respond(s, "404 Not Found", "");
                    continue;
                }
                if get("state").as_deref() != Some(expected_state) {
                    respond(s, "400 Bad Request", &page(lang, false));
                    return Err(AuthError::StateMismatch);
                }
                if let Some(e) = get("error") {
                    respond(s, "200 OK", &page(lang, false));
                    return Err(AuthError::Denied(e));
                }
                respond(s, "200 OK", &page(lang, true));
                return Ok(get("code").unwrap_or_default());
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(AuthError::Failed(e.to_string())),
        }
    }
}

fn token_call(ep: &Endpoints, form: String, scratch: &Path) -> Result<Tokens, AuthError> {
    let r = Request { method: "POST".into(), url: ep.token.clone(), form: Some(form), timeout_s: 30, ..Default::default() };
    let resp = http::send(&r, scratch).map_err(|e| match e {
        HttpError::Offline => AuthError::Offline,
        HttpError::Interrupted => AuthError::Offline,
        HttpError::Failed(m) => AuthError::Failed(m),
    })?;
    let v: serde_json::Value = serde_json::from_slice(&resp.body).unwrap_or_default();
    if resp.status != 200 {
        let code = v.get("error").and_then(|e| e.as_str()).unwrap_or("");
        return Err(if code == "invalid_grant" { AuthError::Reauth } else { AuthError::Failed(format!("token endpoint {} {}", resp.status, code)) });
    }
    let access = v.get("access_token").and_then(|t| t.as_str()).ok_or_else(|| AuthError::Failed("no access token".into()))?.to_string();
    Ok(Tokens { access, refresh: v.get("refresh_token").and_then(|t| t.as_str()).map(str::to_string), expires_in: v.get("expires_in").and_then(|n| n.as_u64()).unwrap_or(3600) })
}

pub fn exchange(ep: &Endpoints, c: &Client, code: &str, verifier: &str, redirect: &str, scratch: &Path) -> Result<Tokens, AuthError> {
    let form = format!(
        "grant_type=authorization_code&code={}&client_id={}&client_secret={}&code_verifier={}&redirect_uri={}",
        urlenc(code),
        urlenc(&c.id),
        urlenc(&c.secret),
        urlenc(verifier),
        urlenc(redirect)
    );
    token_call(ep, form, scratch)
}

pub fn refresh(ep: &Endpoints, c: &Client, refresh_token: &str, scratch: &Path) -> Result<Tokens, AuthError> {
    let form = format!("grant_type=refresh_token&refresh_token={}&client_id={}&client_secret={}", urlenc(refresh_token), urlenc(&c.id), urlenc(&c.secret));
    token_call(ep, form, scratch)
}

/// Tells Google to forget the token. Failures are ignored: the local copy is deleted either way.
pub fn revoke(ep: &Endpoints, token: &str, scratch: &Path) {
    let r = Request { method: "POST".into(), url: ep.revoke.clone(), form: Some(format!("token={}", urlenc(token))), timeout_s: 20, ..Default::default() };
    let _ = http::send(&r, scratch);
}
