//! Unit tests of the small parts of the Drive sync: base64url and globs, the redacting log, the curl config,
//! PKCE and the loopback listener, and the keychain store. (`lib` has `test = false`, so they live here.)
use notora_lib::gsync::http::{config, parse_headers, url_ok, Request};
use notora_lib::gsync::keystore::{MemStore, Secrets};
use notora_lib::gsync::oauth::{auth_url, bind_loopback, challenge_of, new_pkce, new_state, wait_for_redirect, AuthError};
use notora_lib::gsync::util::*;
use notora_lib::gsync::Endpoints;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[test]
fn b64url_matches_rfc7636_example() {
    let digest: [u8; 32] = [19, 211, 30, 150, 26, 26, 216, 236, 47, 22, 177, 12, 76, 152, 46, 8, 118, 168, 120, 173, 109, 241, 68, 86, 110, 225, 137, 74, 203, 112, 249, 195];
    assert_eq!(b64url(&digest), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    assert_eq!(b64url(b""), "");
    assert_eq!(b64url(b"f"), "Zg");
    assert_eq!(b64url(b"fo"), "Zm8");
}

#[test]
fn globs() {
    assert!(glob_match("*.md", "a.md"));
    assert!(!glob_match("*.md", "d/a.md"));
    assert!(glob_match("**/a.md", "d/e/a.md"));
    assert!(glob_match("workspace*", "workspace.json"));
    let pats = vec!["Private".to_string(), "*.tmp".to_string(), "Work/Secret/**".to_string(), ".notora/workspace*".to_string()];
    assert!(excluded_by(&pats, "Private/a.md"));
    assert!(excluded_by(&pats, "x/Private/a.md"));
    assert!(excluded_by(&pats, "x/y.tmp"));
    assert!(excluded_by(&pats, "Work/Secret/a/b.md"));
    assert!(excluded_by(&pats, ".notora/workspace.json"));
    assert!(!excluded_by(&pats, ".notora/settings.json"));
    assert!(!excluded_by(&pats, "Work/Public/a.md"));
}

#[test]
fn redaction() {
    let r = redact("POST token {\"access_token\":\"ya29.SECRET\",\"refresh_token\":\"1//SECRET2\"} Authorization: Bearer ya29.SECRET3 code=4/0ABC&state=x");
    assert!(!r.contains("SECRET") && !r.contains("4/0ABC"), "{r}");
    assert!(r.contains("state=x"));
}

#[test]
fn query_round_trip() {
    let q = parse_query("code=4%2F0Ab&state=a+b");
    assert_eq!(q[0], ("code".into(), "4/0Ab".into()));
    assert_eq!(q[1], ("state".into(), "a b".into()));
    assert_eq!(urldec(&urlenc("a b/ü")), "a b/ü");
}

#[test]
fn curl_config_escapes_and_carries_secrets_on_stdin_only() {
    let r = Request { method: "POST".into(), url: "https://x/y".into(), headers: vec![("Authorization".into(), "Bearer a\"b\\c".into())], form: Some("a=b".into()), ..Default::default() };
    let c = config(&r);
    assert!(c.contains("header = \"Authorization: Bearer a\\\"b\\\\c\""));
    assert!(c.contains("data = \"a=b\""));
    assert!(c.contains("header = \"Expect:\""));
}

#[test]
fn response_headers_take_the_last_block() {
    let (s, h) = parse_headers("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 308 Resume\r\nRange: bytes=0-9\r\nLocation: http://x\r\n\r\n");
    assert_eq!(s, 308);
    assert!(h.iter().any(|(k, v)| k == "range" && v == "bytes=0-9"));
}

#[test]
fn plain_http_only_on_loopback() {
    assert!(url_ok("https://www.googleapis.com/x"));
    assert!(url_ok("http://127.0.0.1:5/x"));
    assert!(!url_ok("http://example.com/x"));
}

#[test]
fn pkce_challenge_is_s256_of_the_verifier() {
    assert_eq!(challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    let p = new_pkce();
    assert_eq!(p.verifier.len(), 64);
    assert!(p.verifier.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    assert_eq!(p.challenge, challenge_of(&p.verifier));
    assert_ne!(new_pkce().verifier, p.verifier);
    assert_ne!(new_state(), new_state());
}

#[test]
fn the_authorization_url_has_pkce_state_and_the_single_scope() {
    let ep = Endpoints::google();
    let u = auth_url(&ep, "id.apps", "http://127.0.0.1:5000", "st8", "chal");
    assert!(u.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
    assert!(u.contains("code_challenge=chal&code_challenge_method=S256"));
    assert!(u.contains("state=st8"));
    assert!(u.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file&"));
    assert!(!u.contains("client_secret"));
}

fn hit(port: u16, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

#[test]
fn the_loopback_listener_accepts_one_request_with_the_right_state_and_then_closes() {
    let (l, port) = bind_loopback().unwrap();
    let cancel = AtomicBool::new(false);
    let h = std::thread::spawn(move || wait_for_redirect(l, "S1", Duration::from_secs(5), &cancel, "ru"));
    assert!(hit(port, "/favicon.ico").starts_with("HTTP/1.1 404"));
    let page = hit(port, "/?code=abc&state=S1");
    assert!(page.contains("200 OK") && page.contains("Notora"), "{page}");
    assert!(page.contains("Эту вкладку можно закрыть"), "the page is in the app language");
    assert_eq!(h.join().unwrap(), Ok("abc".to_string()));
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "the listener must be closed after one request");
}

#[test]
fn a_state_mismatch_is_rejected() {
    let (l, port) = bind_loopback().unwrap();
    let cancel = AtomicBool::new(false);
    let h = std::thread::spawn(move || wait_for_redirect(l, "GOOD", Duration::from_secs(5), &cancel, "en"));
    let page = hit(port, "/?code=abc&state=EVIL");
    assert!(page.starts_with("HTTP/1.1 400"));
    assert_eq!(h.join().unwrap(), Err(AuthError::StateMismatch));
}

#[test]
fn the_listener_times_out_and_can_be_cancelled() {
    let (l, _) = bind_loopback().unwrap();
    let cancel = AtomicBool::new(false);
    assert_eq!(wait_for_redirect(l, "x", Duration::from_millis(200), &cancel, "en"), Err(AuthError::Timeout));
    let (l, _) = bind_loopback().unwrap();
    let cancel = AtomicBool::new(true);
    assert_eq!(wait_for_redirect(l, "x", Duration::from_secs(5), &cancel, "en"), Err(AuthError::Cancelled));
}

#[test]
fn a_denied_request_is_reported() {
    let (l, port) = bind_loopback().unwrap();
    let cancel = AtomicBool::new(false);
    let h = std::thread::spawn(move || wait_for_redirect(l, "S", Duration::from_secs(5), &cancel, "uk"));
    let _ = hit(port, "/?error=access_denied&state=S");
    assert_eq!(h.join().unwrap(), Err(AuthError::Denied("access_denied".into())));
}

#[test]
fn memory_store_round_trip() {
    let s = MemStore::default();
    assert!(s.get("a").is_none());
    s.set("a", "x").unwrap();
    assert_eq!(s.get("a").as_deref(), Some("x"));
    s.delete("a");
    assert!(s.get("a").is_none());
}

/// The real Windows Credential Manager, with a throwaway account name that is removed again.
#[cfg(windows)]
#[test]
fn credential_manager_round_trip() {
    let s = notora_lib::gsync::keystore::OsStore;
    let acct = format!("selftest-{}@example.invalid", std::process::id());
    s.set(&acct, "not-a-real-token-123").unwrap();
    assert_eq!(s.get(&acct).as_deref(), Some("not-a-real-token-123"));
    s.set(&acct, "second").unwrap();
    assert_eq!(s.get(&acct).as_deref(), Some("second"));
    s.delete(&acct);
    assert!(s.get(&acct).is_none());
}
