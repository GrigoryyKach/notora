//! A local look-alike of Google's OAuth and Drive v3 endpoints used by the tests and the selftest. No real
//! Google account is involved anywhere. It speaks just enough: authorization redirect with PKCE check, token,
//! refresh, revoke, files (list, create, get, patch, media), multipart and resumable upload, and changes.

use super::util::{b64url, parse_query, urldec};
use crate::selfupdate::Sha256;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Default)]
pub struct MFile {
    pub id: String,
    pub name: String,
    pub folder: bool,
    pub parents: Vec<String>,
    pub content: Vec<u8>,
    pub rev: u64,
    pub trashed: bool,
    pub seq: u64,
}

#[derive(Default)]
struct Session {
    target: Option<String>,
    meta: Value,
    data: Vec<u8>,
}

#[derive(Default)]
struct Inner {
    files: HashMap<String, MFile>,
    next_id: u64,
    seq: u64,
    rev: u64,
    sessions: HashMap<String, Session>,
    codes: HashMap<String, String>,
    access: Vec<String>,
    refresh_valid: Vec<String>,
    token_n: u64,
    // Test switches and counters.
    down: bool,
    drop_next_chunk: bool,
    pub uploads: u64,
    pub downloads: u64,
    pub resumable: u64,
    pub token_calls: u64,
    pub revoked: u64,
    pub requests: u64,
    /// Drive API calls that change something (create, update, upload, trash): not GET, and not the sign-in.
    pub mutations: u64,
    pub list_calls: u64,
    pub seen_verifier_ok: bool,
}

pub struct MockDrive {
    pub base: String,
    inner: Arc<Mutex<Inner>>,
    stop: Arc<AtomicBool>,
}

pub const MOCK_EMAIL: &str = "demo.user@example.test";
pub const MOCK_CLIENT_ID: &str = "mock-client-id";
pub const MOCK_CLIENT_SECRET: &str = "mock-client-secret";

impl MockDrive {
    pub fn start() -> MockDrive {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let inner = Arc::new(Mutex::new(Inner { next_id: 1, ..Default::default() }));
        let stop = Arc::new(AtomicBool::new(false));
        let (i2, s2) = (inner.clone(), stop.clone());
        std::thread::spawn(move || {
            while !s2.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((s, _)) => {
                        // A socket accepted from a non-blocking listener can be non-blocking too (Windows).
                        let _ = s.set_nonblocking(false);
                        let i3 = i2.clone();
                        std::thread::spawn(move || handle(s, i3, port));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        MockDrive { base: format!("http://127.0.0.1:{port}"), inner, stop }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        f(&mut self.inner.lock().unwrap())
    }

    // ───────── test controls ─────────

    pub fn set_down(&self, down: bool) {
        self.with(|i| i.down = down);
    }
    pub fn drop_next_chunk(&self) {
        self.with(|i| i.drop_next_chunk = true);
    }
    /// Makes every refresh token invalid, as when a Testing-status app's token expires.
    pub fn expire_refresh_tokens(&self) {
        self.with(|i| {
            i.refresh_valid.clear();
            i.access.clear();
        });
    }
    pub fn counters(&self) -> (u64, u64, u64) {
        self.with(|i| (i.uploads, i.downloads, i.resumable))
    }
    pub fn list_calls(&self) -> u64 {
        self.with(|i| i.list_calls)
    }
    pub fn mutations(&self) -> u64 {
        self.with(|i| i.mutations)
    }
    pub fn requests(&self) -> u64 {
        self.with(|i| i.requests)
    }
    pub fn revoked(&self) -> u64 {
        self.with(|i| i.revoked)
    }
    pub fn pkce_verified(&self) -> bool {
        self.with(|i| i.seen_verifier_ok)
    }
    pub fn token_calls(&self) -> u64 {
        self.with(|i| i.token_calls)
    }

    /// The path of a file from the top (`Notora/vault/a/b.md`), folders by name.
    fn path_of(i: &Inner, f: &MFile) -> String {
        let mut parts = vec![f.name.clone()];
        let mut cur = f.parents.first().cloned();
        while let Some(p) = cur {
            if p == "root" {
                break;
            }
            match i.files.get(&p) {
                Some(pf) => {
                    parts.push(pf.name.clone());
                    cur = pf.parents.first().cloned();
                }
                None => break,
            }
        }
        parts.reverse();
        parts.join("/")
    }

    /// Live (not trashed) non-folder files by full path.
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        self.with(|i| i.files.values().filter(|f| !f.folder && !f.trashed).map(|f| (Self::path_of(i, f), f.content.clone())).collect())
    }

    pub fn trashed_paths(&self) -> Vec<String> {
        self.with(|i| i.files.values().filter(|f| f.trashed).map(|f| Self::path_of(i, f)).collect())
    }

    fn ensure_path(i: &mut Inner, dirs: &[&str]) -> String {
        let mut parent = "root".to_string();
        for d in dirs {
            let found = i.files.values().find(|f| f.folder && !f.trashed && f.name == *d && f.parents.first() == Some(&parent)).map(|f| f.id.clone());
            parent = match found {
                Some(id) => id,
                None => new_file(i, d, true, &parent, Vec::new()),
            };
        }
        parent
    }

    /// Creates or overwrites a remote file as another device would (`path` is the full path from the top).
    pub fn put(&self, path: &str, content: &[u8]) {
        self.with(|i| {
            let parts: Vec<&str> = path.split('/').collect();
            let (name, dirs) = parts.split_last().unwrap();
            let parent = Self::ensure_path(i, dirs);
            let existing = i.files.values().find(|f| !f.folder && !f.trashed && f.name == *name && f.parents.first() == Some(&parent)).map(|f| f.id.clone());
            match existing {
                Some(id) => set_content(i, &id, content.to_vec()),
                None => {
                    new_file(i, name, false, &parent, content.to_vec());
                }
            }
        });
    }

    pub fn trash(&self, path: &str) {
        self.with(|i| {
            let id = i.files.values().find(|f| !f.trashed && Self::path_of(i, f) == path).map(|f| f.id.clone());
            if let Some(id) = id {
                i.seq += 1;
                let s = i.seq;
                let f = i.files.get_mut(&id).unwrap();
                f.trashed = true;
                f.seq = s;
            }
        });
    }

    pub fn rename(&self, from: &str, to_name: &str) {
        self.with(|i| {
            let id = i.files.values().find(|f| !f.trashed && Self::path_of(i, f) == from).map(|f| f.id.clone());
            if let Some(id) = id {
                i.seq += 1;
                let s = i.seq;
                let f = i.files.get_mut(&id).unwrap();
                f.name = to_name.to_string();
                f.seq = s;
            }
        });
    }
}

fn new_file(i: &mut Inner, name: &str, folder: bool, parent: &str, content: Vec<u8>) -> String {
    let id = format!("f{}", i.next_id);
    i.next_id += 1;
    i.seq += 1;
    i.rev += 1;
    let f = MFile { id: id.clone(), name: name.to_string(), folder, parents: vec![parent.to_string()], content, rev: i.rev, trashed: false, seq: i.seq };
    i.files.insert(id.clone(), f);
    id
}

fn set_content(i: &mut Inner, id: &str, content: Vec<u8>) {
    i.seq += 1;
    i.rev += 1;
    let (s, r) = (i.seq, i.rev);
    if let Some(f) = i.files.get_mut(id) {
        f.content = content;
        f.rev = r;
        f.seq = s;
    }
}

fn file_json(f: &MFile) -> Value {
    json!({
        "id": f.id, "name": f.name,
        "mimeType": if f.folder { "application/vnd.google-apps.folder" } else { "application/octet-stream" },
        "parents": f.parents, "headRevisionId": format!("r{}", f.rev), "size": f.content.len().to_string(),
        "trashed": f.trashed, "modifiedTime": "2026-01-01T00:00:00Z"
    })
}

// ───────────── HTTP plumbing ─────────────

struct Req {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(s: &mut TcpStream) -> Option<Req> {
    s.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end;
    loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            head_end = p;
            break;
        }
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut it = first.split_whitespace();
    let method = it.next()?.to_string();
    let target = it.next()?.to_string();
    let headers: HashMap<String, String> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let len: usize = headers.get("content-length").and_then(|l| l.parse().ok()).unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    // A chunk that the test wants dropped: take only half of it, then hang up without an answer.
    let mut req = Req { method, path: urldec_path(path), query: parse_query(q), headers, body: Vec::new() };
    let drop_half = req.path.starts_with("/upload/session/") && DROP.with(|d| d.load(Ordering::Relaxed));
    while body.len() < len {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
        if drop_half && body.len() >= len / 2 {
            break;
        }
    }
    req.body = body;
    Some(req)
}

thread_local! {
    static DROP: AtomicBool = const { AtomicBool::new(false) };
}

fn urldec_path(p: &str) -> String {
    urldec(p)
}

fn reply(s: &mut TcpStream, status: u16, headers: &[(&str, String)], body: &[u8]) {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        302 => "Found",
        308 => "Resume Incomplete",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Error",
    };
    let mut out = format!("HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = s.write_all(out.as_bytes());
    let _ = s.write_all(body);
    let _ = s.flush();
    let _ = s.shutdown(Shutdown::Write);
}

fn json_reply(s: &mut TcpStream, status: u16, v: Value) {
    reply(s, status, &[("Content-Type", "application/json".into())], v.to_string().as_bytes());
}

fn handle(mut s: TcpStream, inner: Arc<Mutex<Inner>>, port: u16) {
    {
        let mut g = inner.lock().unwrap();
        g.requests += 1;
        if g.down {
            return; // hang up: the client sees a broken connection
        }
        let drop_chunk = g.drop_next_chunk;
        drop(g);
        DROP.with(|d| d.store(drop_chunk, Ordering::Relaxed));
    }
    let Some(req) = read_request(&mut s) else { return };
    let q = |k: &str| req.query.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
    let mut g = inner.lock().unwrap();
    if req.method != "GET" && (req.path.starts_with("/drive/") || req.path.starts_with("/upload/")) {
        g.mutations += 1;
    }

    // ───── OAuth ─────
    if req.method == "GET" && req.path == "/auth" {
        let (Some(redirect), Some(state), Some(challenge)) = (q("redirect_uri"), q("state"), q("code_challenge")) else { return json_reply(&mut s, 400, json!({"error": "invalid_request"})) };
        if q("code_challenge_method").as_deref() != Some("S256") || q("scope").as_deref() != Some("https://www.googleapis.com/auth/drive.file") {
            return json_reply(&mut s, 400, json!({"error": "invalid_request"}));
        }
        let code = format!("code-{}", b64url(&super::util::random_bytes(9)));
        g.codes.insert(code.clone(), challenge);
        drop(g);
        let loc = format!("{redirect}/?code={}&state={}", super::util::urlenc(&code), super::util::urlenc(&state));
        return reply(&mut s, 302, &[("Location", loc)], b"");
    }
    if req.method == "POST" && req.path == "/token" {
        g.token_calls += 1;
        let form = parse_query(&String::from_utf8_lossy(&req.body));
        let f = |k: &str| form.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone()).unwrap_or_default();
        if f("client_id") != MOCK_CLIENT_ID || f("client_secret") != MOCK_CLIENT_SECRET {
            return json_reply(&mut s, 401, json!({"error": "invalid_client"}));
        }
        g.token_n += 1;
        let access = format!("mock-access-{}", g.token_n);
        if f("grant_type") == "authorization_code" {
            let Some(challenge) = g.codes.remove(&f("code")) else { return json_reply(&mut s, 400, json!({"error": "invalid_grant"})) };
            let mut h = Sha256::new();
            h.update(f("code_verifier").as_bytes());
            let hex = h.finish();
            let bytes: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
            if b64url(&bytes) != challenge {
                return json_reply(&mut s, 400, json!({"error": "invalid_grant", "error_description": "bad verifier"}));
            }
            g.seen_verifier_ok = true;
            let refresh = format!("mock-refresh-{}", g.token_n);
            g.refresh_valid.push(refresh.clone());
            g.access.push(access.clone());
            return json_reply(&mut s, 200, json!({"access_token": access, "refresh_token": refresh, "expires_in": 3600, "token_type": "Bearer"}));
        }
        if f("grant_type") == "refresh_token" {
            if !g.refresh_valid.contains(&f("refresh_token")) {
                return json_reply(&mut s, 400, json!({"error": "invalid_grant", "error_description": "Token has been expired or revoked."}));
            }
            g.access.push(access.clone());
            return json_reply(&mut s, 200, json!({"access_token": access, "expires_in": 3600, "token_type": "Bearer"}));
        }
        return json_reply(&mut s, 400, json!({"error": "unsupported_grant_type"}));
    }
    if req.method == "POST" && req.path == "/revoke" {
        let form = parse_query(&String::from_utf8_lossy(&req.body));
        let t = form.iter().find(|(a, _)| a == "token").map(|(_, v)| v.clone()).unwrap_or_default();
        g.refresh_valid.retain(|r| *r != t);
        g.access.retain(|a| *a != t);
        g.revoked += 1;
        return json_reply(&mut s, 200, json!({}));
    }

    // ───── resumable session (the URL is the credential, as at Google) ─────
    if req.method == "PUT" && req.path.starts_with("/upload/session/") {
        let sid = req.path.trim_start_matches("/upload/session/").to_string();
        let range = req.headers.get("content-range").cloned().unwrap_or_default();
        if !g.sessions.contains_key(&sid) {
            return json_reply(&mut s, 404, json!({"error": "no session"}));
        }
        let total: usize = range.rsplit('/').next().and_then(|t| t.parse().ok()).unwrap_or(0);
        if let Some(rest) = range.strip_prefix("bytes ") {
            if !rest.starts_with('*') {
                let start: usize = rest.split('-').next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let sess = g.sessions.get_mut(&sid).unwrap();
                sess.data.truncate(start);
                sess.data.extend_from_slice(&req.body);
                if DROP.with(|d| d.load(Ordering::Relaxed)) {
                    g.drop_next_chunk = false;
                    return; // the chunk is kept half-written and the connection just ends
                }
            }
        }
        let have = g.sessions.get(&sid).unwrap().data.len();
        if have >= total && total > 0 {
            let sess = g.sessions.remove(&sid).unwrap();
            g.uploads += 1;
            g.resumable += 1;
            let file = finish_upload(&mut g, sess.target, &sess.meta, sess.data);
            return json_reply(&mut s, 200, file_json(&file));
        }
        let mut h = vec![];
        if have > 0 {
            h.push(("Range", format!("bytes=0-{}", have - 1)));
        }
        return reply(&mut s, 308, &h, b"");
    }

    // ───── Drive (needs a valid access token) ─────
    let bearer = req.headers.get("authorization").and_then(|a| a.strip_prefix("Bearer ")).unwrap_or("").to_string();
    if !g.access.contains(&bearer) {
        return json_reply(&mut s, 401, json!({"error": {"code": 401, "message": "Invalid Credentials"}}));
    }
    let p = req.path.as_str();
    if req.method == "GET" && p == "/drive/v3/about" {
        return json_reply(&mut s, 200, json!({"user": {"emailAddress": MOCK_EMAIL}}));
    }
    if req.method == "GET" && p == "/drive/v3/changes/startPageToken" {
        return json_reply(&mut s, 200, json!({"startPageToken": g.seq.to_string()}));
    }
    if req.method == "GET" && p == "/drive/v3/changes" {
        let since: u64 = q("pageToken").and_then(|t| t.parse().ok()).unwrap_or(0);
        let mut list: Vec<&MFile> = g.files.values().filter(|f| f.seq > since).collect();
        list.sort_by_key(|f| f.seq);
        let changes: Vec<Value> = list.iter().map(|f| json!({"fileId": f.id, "removed": false, "file": file_json(f)})).collect();
        return json_reply(&mut s, 200, json!({"changes": changes, "newStartPageToken": g.seq.to_string()}));
    }
    if req.method == "GET" && p == "/drive/v3/files" {
        g.list_calls += 1;
        let qs = q("q").unwrap_or_default();
        let parent = qs.find("' in parents").and_then(|e| qs[..e].rfind('\'').map(|b| qs[b + 1..e].to_string()));
        let name = qs.find("name='").map(|b| {
            let rest = &qs[b + 6..];
            let mut out = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => out.extend(chars.next()),
                    '\'' => break,
                    c => out.push(c),
                }
            }
            out
        });
        let folder_only = qs.contains("mimeType='application/vnd.google-apps.folder'");
        let list: Vec<Value> = g
            .files
            .values()
            .filter(|f| !f.trashed && parent.as_ref().is_none_or(|pr| f.parents.contains(pr)) && name.as_ref().is_none_or(|n| f.name == *n) && (!folder_only || f.folder))
            .map(file_json)
            .collect();
        return json_reply(&mut s, 200, json!({"files": list}));
    }
    if req.method == "POST" && p == "/drive/v3/files" {
        let meta: Value = serde_json::from_slice(&req.body).unwrap_or_default();
        let name = meta["name"].as_str().unwrap_or("untitled").to_string();
        let parent = meta["parents"][0].as_str().unwrap_or("root").to_string();
        let folder = meta["mimeType"].as_str() == Some("application/vnd.google-apps.folder");
        let id = new_file(&mut g, &name, folder, &parent, Vec::new());
        return json_reply(&mut s, 200, file_json(&g.files[&id]));
    }
    if let Some(id) = p.strip_prefix("/drive/v3/files/") {
        let id = id.to_string();
        if !g.files.contains_key(&id) {
            return json_reply(&mut s, 404, json!({"error": {"code": 404, "message": "File not found"}}));
        }
        if req.method == "GET" {
            if q("alt").as_deref() == Some("media") {
                g.downloads += 1;
                let data = g.files[&id].content.clone();
                return reply(&mut s, 200, &[("Content-Type", "application/octet-stream".into())], &data);
            }
            return json_reply(&mut s, 200, file_json(&g.files[&id]));
        }
        if req.method == "PATCH" {
            let meta: Value = serde_json::from_slice(&req.body).unwrap_or_default();
            g.seq += 1;
            let seq = g.seq;
            let add = q("addParents");
            let remove = q("removeParents");
            let f = g.files.get_mut(&id).unwrap();
            if let Some(n) = meta["name"].as_str() {
                f.name = n.to_string();
            }
            if let Some(t) = meta["trashed"].as_bool() {
                f.trashed = t;
            }
            if let Some(r) = remove {
                f.parents.retain(|x| *x != r);
            }
            if let Some(a) = add {
                if !f.parents.contains(&a) {
                    f.parents.push(a);
                }
            }
            f.seq = seq;
            return json_reply(&mut s, 200, file_json(f));
        }
    }
    // ───── uploads ─────
    if p == "/upload/drive/v3/files" || p.starts_with("/upload/drive/v3/files/") {
        let target = p.strip_prefix("/upload/drive/v3/files/").map(str::to_string);
        if let Some(t) = &target {
            if !g.files.contains_key(t) {
                return json_reply(&mut s, 404, json!({"error": {"code": 404, "message": "File not found"}}));
            }
        }
        match q("uploadType").as_deref() {
            Some("multipart") => {
                let ct = req.headers.get("content-type").cloned().unwrap_or_default();
                let boundary = ct.split("boundary=").nth(1).unwrap_or("").to_string();
                let Some((meta, content)) = split_multipart(&req.body, &boundary) else { return json_reply(&mut s, 400, json!({"error": "bad multipart"})) };
                g.uploads += 1;
                let file = finish_upload(&mut g, target, &serde_json::from_slice(&meta).unwrap_or_default(), content);
                return json_reply(&mut s, 200, file_json(&file));
            }
            Some("resumable") => {
                let meta: Value = serde_json::from_slice(&req.body).unwrap_or_default();
                let sid = format!("s{}", g.next_id);
                g.next_id += 1;
                g.sessions.insert(sid.clone(), Session { target, meta, data: Vec::new() });
                return reply(&mut s, 200, &[("Location", format!("http://127.0.0.1:{port}/upload/session/{sid}"))], b"");
            }
            _ => {}
        }
    }
    json_reply(&mut s, 404, json!({"error": {"code": 404, "message": format!("mock: no route {} {}", req.method, req.path)}}));
}

fn finish_upload(g: &mut Inner, target: Option<String>, meta: &Value, content: Vec<u8>) -> MFile {
    let id = match target {
        Some(id) => {
            set_content(g, &id, content);
            id
        }
        None => {
            let name = meta["name"].as_str().unwrap_or("untitled").to_string();
            let parent = meta["parents"][0].as_str().unwrap_or("root").to_string();
            new_file(g, &name, false, &parent, content)
        }
    };
    g.files[&id].clone()
}

fn split_multipart(body: &[u8], boundary: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let delim = format!("--{boundary}").into_bytes();
    let find = |hay: &[u8], needle: &[u8], from: usize| hay[from..].windows(needle.len()).position(|w| w == needle).map(|p| p + from);
    let first = find(body, &delim, 0)?;
    let meta_head_end = find(body, b"\r\n\r\n", first)? + 4;
    let meta_end = find(body, &[b"\r\n".as_slice(), &delim].concat(), meta_head_end)?;
    let meta = body[meta_head_end..meta_end].to_vec();
    let second = meta_end + 2 + delim.len();
    let content_start = find(body, b"\r\n\r\n", second)? + 4;
    let closing = [b"\r\n".as_slice(), &delim, b"--".as_slice()].concat();
    // The closing delimiter is the last occurrence: file content may contain anything but is followed by it.
    let content_end = body.windows(closing.len()).rposition(|w| w == closing.as_slice())?;
    Some((meta, body[content_start..content_end].to_vec()))
}
