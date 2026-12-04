//! The Drive v3 calls the sync uses. Files are uploaded as they are (no Google Docs conversion); large files go
//! through a resumable session in chunks. Every call retries transient failures with a growing delay.

use super::http::{self, HttpError, Request, Response};
use super::oauth::AuthError;
use super::util::{b64url, log, random_bytes, urlenc};
use super::{Auth, Endpoints};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const FIELDS: &str = "id,name,mimeType,parents,headRevisionId,md5Checksum,size,trashed,modifiedTime";

#[derive(Debug, Clone, PartialEq)]
pub enum DriveError {
    /// No network: the run is given up and retried later.
    Offline,
    /// The refresh token is gone or revoked: sign in again.
    Reauth,
    NotFound,
    /// A refusal or an unexpected answer from the API.
    Api(u16, String),
    /// The sync was cancelled (or ran out of time).
    Cancelled,
    Local(String),
}

impl DriveError {
    pub fn text(&self) -> String {
        match self {
            DriveError::Offline => "offline".into(),
            DriveError::Reauth => "reauth".into(),
            DriveError::NotFound => "not_found".into(),
            DriveError::Api(s, m) => format!("drive {s} {m}"),
            DriveError::Cancelled => "cancelled".into(),
            DriveError::Local(m) => m.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteFile {
    pub id: String,
    pub name: String,
    pub folder: bool,
    pub parents: Vec<String>,
    /// `headRevisionId`, else the content checksum: changes whenever the content changes.
    pub rev: String,
    pub size: u64,
    pub trashed: bool,
}

pub fn parse_file(v: &Value) -> Option<RemoteFile> {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str());
    Some(RemoteFile {
        id: s("id")?.to_string(),
        name: s("name").unwrap_or("").to_string(),
        folder: s("mimeType") == Some(FOLDER_MIME),
        parents: v.get("parents").and_then(|p| p.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        rev: s("headRevisionId").or(s("md5Checksum")).or(s("modifiedTime")).unwrap_or("").to_string(),
        size: s("size").and_then(|n| n.parse().ok()).unwrap_or(0),
        trashed: v.get("trashed").and_then(|t| t.as_bool()).unwrap_or(false),
    })
}

#[derive(Debug, Clone)]
pub struct Change {
    pub file_id: String,
    pub removed: bool,
    pub file: Option<RemoteFile>,
}

pub struct Drive {
    pub auth: Arc<Auth>,
    pub ep: Endpoints,
    pub scratch: PathBuf,
    pub cancel: Arc<AtomicBool>,
    /// Files above this size use a resumable upload session.
    pub small_limit: u64,
    pub chunk: u64,
    /// First retry delay; it doubles each time.
    pub delay_ms: u64,
    pub retries: u32,
}

fn esc_q(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

impl Drive {
    pub fn new(auth: Arc<Auth>, scratch: PathBuf, cancel: Arc<AtomicBool>) -> Drive {
        let ep = auth.ep.clone();
        Drive { auth, ep, scratch, cancel, small_limit: 5 * 1024 * 1024, chunk: 8 * 1024 * 1024, delay_ms: 500, retries: 4 }
    }

    fn check(&self) -> Result<(), DriveError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(DriveError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn tmp(&self, what: &str) -> PathBuf {
        let _ = std::fs::create_dir_all(&self.scratch);
        self.scratch.join(format!("{what}-{}.tmp", b64url(&random_bytes(9))))
    }

    /// One authorized request with retries. 401 refreshes the token once; 429 and 5xx and broken connections retry.
    fn call(&self, method: &str, url: &str, headers: Vec<(String, String)>, body_file: Option<&Path>, out_file: Option<&Path>, timeout_s: u32) -> Result<Response, DriveError> {
        let mut attempt = 0u32;
        let mut refreshed = false;
        loop {
            self.check()?;
            let token = self.auth.access().map_err(|e| match e {
                AuthError::Reauth => DriveError::Reauth,
                AuthError::Offline => DriveError::Offline,
                other => DriveError::Local(format!("auth: {other:?}")),
            })?;
            let mut h = headers.clone();
            h.push(("Authorization".into(), format!("Bearer {token}")));
            let req = Request { method: method.into(), url: url.into(), headers: h, form: None, body_file: body_file.map(Path::to_path_buf), out_file: out_file.map(Path::to_path_buf), timeout_s };
            let res = http::send(&req, &self.scratch);
            let transient = match &res {
                Ok(r) if r.status == 401 && !refreshed => {
                    refreshed = true;
                    self.auth.forget();
                    continue;
                }
                Ok(r) if r.status == 429 || r.status >= 500 => true,
                Ok(r) if r.status == 403 && r.body.windows(9).any(|w| w == b"RateLimit" || w == b"rateLimit") => true,
                Err(HttpError::Offline) | Err(HttpError::Interrupted) => true,
                _ => false,
            };
            if transient && attempt < self.retries {
                std::thread::sleep(Duration::from_millis(self.delay_ms << attempt));
                attempt += 1;
                continue;
            }
            log(&format!("{method} {} -> {}", url.split('?').next().unwrap_or(""), res.as_ref().map(|r| r.status.to_string()).unwrap_or_else(|e| format!("{e:?}"))));
            return match res {
                Ok(r) => Ok(r),
                Err(HttpError::Offline) | Err(HttpError::Interrupted) => Err(DriveError::Offline),
                Err(HttpError::Failed(m)) => Err(DriveError::Local(m)),
            };
        }
    }

    fn json_call(&self, method: &str, url: &str, body: Option<&Value>) -> Result<Value, DriveError> {
        let mut f = None;
        let mut headers = vec![];
        if let Some(b) = body {
            let p = self.tmp("json");
            std::fs::write(&p, b.to_string()).map_err(|e| DriveError::Local(e.to_string()))?;
            headers.push(("Content-Type".to_string(), "application/json; charset=UTF-8".to_string()));
            f = Some(p);
        }
        let r = self.call(method, url, headers, f.as_deref(), None, 60);
        if let Some(p) = &f {
            let _ = std::fs::remove_file(p);
        }
        let r = r?;
        match r.status {
            200 | 201 | 204 => Ok(serde_json::from_slice(&r.body).unwrap_or(Value::Null)),
            404 => Err(DriveError::NotFound),
            401 | 403 if String::from_utf8_lossy(&r.body).contains("invalid_grant") => Err(DriveError::Reauth),
            s => Err(DriveError::Api(s, api_message(&r.body))),
        }
    }

    pub fn about_email(&self) -> Result<String, DriveError> {
        let v = self.json_call("GET", &format!("{}/drive/v3/about?fields=user(emailAddress)", self.ep.api), None)?;
        Ok(v.pointer("/user/emailAddress").and_then(|e| e.as_str()).unwrap_or("").to_string())
    }

    pub fn find_folder(&self, name: &str, parent: &str) -> Result<Option<String>, DriveError> {
        let q = format!("name='{}' and mimeType='{FOLDER_MIME}' and '{}' in parents and trashed=false", esc_q(name), esc_q(parent));
        let v = self.json_call("GET", &format!("{}/drive/v3/files?q={}&fields=files(id)&pageSize=10", self.ep.api, urlenc(&q)), None)?;
        Ok(v.pointer("/files/0/id").and_then(|i| i.as_str()).map(str::to_string))
    }

    pub fn create_folder(&self, name: &str, parent: &str) -> Result<String, DriveError> {
        let v = self.json_call("POST", &format!("{}/drive/v3/files?fields=id", self.ep.api), Some(&json!({"name": name, "mimeType": FOLDER_MIME, "parents": [parent]})))?;
        v.get("id").and_then(|i| i.as_str()).map(str::to_string).ok_or_else(|| DriveError::Api(200, "no id".into()))
    }

    pub fn ensure_folder(&self, name: &str, parent: &str) -> Result<String, DriveError> {
        match self.find_folder(name, parent)? {
            Some(id) => Ok(id),
            None => self.create_folder(name, parent),
        }
    }

    /// Every live child of a folder.
    pub fn list_children(&self, parent: &str) -> Result<Vec<RemoteFile>, DriveError> {
        let mut out = Vec::new();
        let mut page = String::new();
        loop {
            let q = format!("'{}' in parents and trashed=false", esc_q(parent));
            let mut url = format!("{}/drive/v3/files?q={}&pageSize=1000&fields={}", self.ep.api, urlenc(&q), urlenc(&format!("nextPageToken,files({FIELDS})")));
            if !page.is_empty() {
                url.push_str(&format!("&pageToken={}", urlenc(&page)));
            }
            let v = self.json_call("GET", &url, None)?;
            if let Some(a) = v.get("files").and_then(|f| f.as_array()) {
                out.extend(a.iter().filter_map(parse_file));
            }
            match v.get("nextPageToken").and_then(|t| t.as_str()) {
                Some(t) if !t.is_empty() => page = t.to_string(),
                _ => return Ok(out),
            }
        }
    }

    pub fn start_page_token(&self) -> Result<String, DriveError> {
        let v = self.json_call("GET", &format!("{}/drive/v3/changes/startPageToken", self.ep.api), None)?;
        v.get("startPageToken").and_then(|t| t.as_str()).map(str::to_string).ok_or_else(|| DriveError::Api(200, "no token".into()))
    }

    /// Changes since `token`: the list and the token for next time.
    pub fn changes(&self, token: &str) -> Result<(Vec<Change>, String), DriveError> {
        let mut out = Vec::new();
        let mut tok = token.to_string();
        loop {
            let fields = format!("nextPageToken,newStartPageToken,changes(fileId,removed,file({FIELDS}))");
            let url = format!("{}/drive/v3/changes?pageToken={}&pageSize=1000&includeRemoved=true&fields={}", self.ep.api, urlenc(&tok), urlenc(&fields));
            let v = self.json_call("GET", &url, None)?;
            if let Some(a) = v.get("changes").and_then(|c| c.as_array()) {
                for c in a {
                    out.push(Change {
                        file_id: c.get("fileId").and_then(|i| i.as_str()).unwrap_or("").to_string(),
                        removed: c.get("removed").and_then(|r| r.as_bool()).unwrap_or(false),
                        file: c.get("file").and_then(parse_file),
                    });
                }
            }
            if let Some(n) = v.get("nextPageToken").and_then(|t| t.as_str()) {
                tok = n.to_string();
                continue;
            }
            let new = v.get("newStartPageToken").and_then(|t| t.as_str()).unwrap_or(&tok).to_string();
            return Ok((out, new));
        }
    }

    /// Uploads `src` as the content of a new file named `name` in `parent`, or as a new version of `existing`.
    pub fn upload(&self, src: &Path, name: &str, parent: &str, existing: Option<&str>) -> Result<RemoteFile, DriveError> {
        self.check()?;
        let size = std::fs::metadata(src).map_err(|e| DriveError::Local(e.to_string()))?.len();
        let meta = match existing {
            Some(_) => json!({}),
            None => json!({"name": name, "parents": [parent]}),
        };
        let v = if size <= self.small_limit { self.upload_multipart(src, &meta, existing)? } else { self.upload_resumable(src, size, &meta, existing)? };
        parse_file(&v).ok_or_else(|| DriveError::Api(200, "no file in answer".into()))
    }

    fn upload_multipart(&self, src: &Path, meta: &Value, existing: Option<&str>) -> Result<Value, DriveError> {
        let boundary = format!("notora{}", b64url(&random_bytes(12)));
        let body = self.tmp("multipart");
        let res = (|| -> std::io::Result<()> {
            let mut f = File::create(&body)?;
            write!(f, "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n")?;
            std::io::copy(&mut File::open(src)?, &mut f)?;
            write!(f, "\r\n--{boundary}--\r\n")?;
            Ok(())
        })();
        res.map_err(|e| DriveError::Local(e.to_string()))?;
        let (method, url) = match existing {
            Some(id) => ("PATCH", format!("{}/upload/drive/v3/files/{}?uploadType=multipart&fields={}", self.ep.upload, urlenc(id), urlenc(FIELDS))),
            None => ("POST", format!("{}/upload/drive/v3/files?uploadType=multipart&fields={}", self.ep.upload, urlenc(FIELDS))),
        };
        let r = self.call(method, &url, vec![("Content-Type".into(), format!("multipart/related; boundary={boundary}"))], Some(&body), None, 300);
        let _ = std::fs::remove_file(&body);
        let r = r?;
        match r.status {
            200 | 201 => serde_json::from_slice(&r.body).map_err(|e| DriveError::Local(e.to_string())),
            404 => Err(DriveError::NotFound),
            s => Err(DriveError::Api(s, api_message(&r.body))),
        }
    }

    fn upload_resumable(&self, src: &Path, size: u64, meta: &Value, existing: Option<&str>) -> Result<Value, DriveError> {
        let (method, url) = match existing {
            Some(id) => ("PATCH", format!("{}/upload/drive/v3/files/{}?uploadType=resumable&fields={}", self.ep.upload, urlenc(id), urlenc(FIELDS))),
            None => ("POST", format!("{}/upload/drive/v3/files?uploadType=resumable&fields={}", self.ep.upload, urlenc(FIELDS))),
        };
        let init = self.tmp("init");
        std::fs::write(&init, meta.to_string()).map_err(|e| DriveError::Local(e.to_string()))?;
        let r = self.call(
            method,
            &url,
            vec![
                ("Content-Type".into(), "application/json; charset=UTF-8".into()),
                ("X-Upload-Content-Type".into(), "application/octet-stream".into()),
                ("X-Upload-Content-Length".into(), size.to_string()),
            ],
            Some(&init),
            None,
            60,
        );
        let _ = std::fs::remove_file(&init);
        let r = r?;
        if r.status == 404 {
            return Err(DriveError::NotFound);
        }
        if r.status != 200 {
            return Err(DriveError::Api(r.status, api_message(&r.body)));
        }
        let session = r.header("location").ok_or_else(|| DriveError::Api(200, "no upload session".into()))?.to_string();
        let mut offset = 0u64;
        let mut src_file = File::open(src).map_err(|e| DriveError::Local(e.to_string()))?;
        let mut failures = 0u32;
        while offset < size {
            self.check()?;
            let n = self.chunk.min(size - offset);
            let chunk_path = self.tmp("chunk");
            let written = (|| -> std::io::Result<()> {
                src_file.seek(SeekFrom::Start(offset))?;
                let mut f = File::create(&chunk_path)?;
                std::io::copy(&mut (&mut src_file).take(n), &mut f)?;
                Ok(())
            })();
            written.map_err(|e| DriveError::Local(e.to_string()))?;
            let range = format!("bytes {}-{}/{}", offset, offset + n - 1, size);
            let res = self.session_put(&session, &range, Some(&chunk_path));
            let _ = std::fs::remove_file(&chunk_path);
            match res {
                Ok(r) if r.status == 308 => {
                    offset = next_offset(&r);
                    failures = 0;
                }
                Ok(r) if r.status == 200 || r.status == 201 => return serde_json::from_slice(&r.body).map_err(|e| DriveError::Local(e.to_string())),
                Ok(r) if r.status == 404 || r.status == 410 => return Err(DriveError::Api(r.status, "upload session expired".into())),
                Ok(r) => return Err(DriveError::Api(r.status, api_message(&r.body))),
                Err(DriveError::Offline) | Err(DriveError::Local(_)) if failures < 4 => {
                    // The connection broke: ask the server how much it has and continue from there.
                    failures += 1;
                    std::thread::sleep(Duration::from_millis(self.delay_ms << failures.min(4)));
                    if let Ok(r) = self.session_put(&session, &format!("bytes */{size}"), None) {
                        match r.status {
                            308 => offset = next_offset(&r),
                            200 | 201 => return serde_json::from_slice(&r.body).map_err(|e| DriveError::Local(e.to_string())),
                            _ => {}
                        }
                    }
                }
                Err(e) => return Err(e),
            }
        }
        // Everything was sent but no final answer came: ask for it.
        let r = self.session_put(&session, &format!("bytes */{size}"), None)?;
        match r.status {
            200 | 201 => serde_json::from_slice(&r.body).map_err(|e| DriveError::Local(e.to_string())),
            s => Err(DriveError::Api(s, "upload incomplete".into())),
        }
    }

    /// A PUT on the session URL. Not authorized with a bearer token: the URL itself is the credential.
    fn session_put(&self, url: &str, range: &str, body: Option<&Path>) -> Result<Response, DriveError> {
        self.check()?;
        let req = Request {
            method: "PUT".into(),
            url: url.into(),
            headers: vec![("Content-Range".into(), range.into()), ("Content-Type".into(), "application/octet-stream".into())],
            form: None,
            body_file: body.map(Path::to_path_buf),
            out_file: None,
            timeout_s: 300,
        };
        http::send(&req, &self.scratch).map_err(|e| match e {
            HttpError::Offline | HttpError::Interrupted => DriveError::Offline,
            HttpError::Failed(m) => DriveError::Local(m),
        })
    }

    /// Downloads the content of a file to `dest` (a temp path next to the final one).
    pub fn download(&self, id: &str, dest: &Path) -> Result<(), DriveError> {
        let url = format!("{}/drive/v3/files/{}?alt=media", self.ep.api, urlenc(id));
        let r = self.call("GET", &url, vec![], None, Some(dest), 600);
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                let _ = std::fs::remove_file(dest);
                return Err(e);
            }
        };
        if r.status == 200 {
            Ok(())
        } else {
            let msg = std::fs::read(dest).map(|b| api_message(&b)).unwrap_or_default();
            let _ = std::fs::remove_file(dest);
            Err(if r.status == 404 { DriveError::NotFound } else { DriveError::Api(r.status, msg) })
        }
    }

    /// Moves a file to the Drive trash (never a permanent delete).
    pub fn trash(&self, id: &str) -> Result<(), DriveError> {
        self.json_call("PATCH", &format!("{}/drive/v3/files/{}?fields=id", self.ep.api, urlenc(id)), Some(&json!({"trashed": true}))).map(|_| ())
    }

    /// Renames and/or moves a file without uploading it again.
    pub fn move_file(&self, id: &str, name: &str, add_parent: &str, remove_parent: &str) -> Result<RemoteFile, DriveError> {
        let mut url = format!("{}/drive/v3/files/{}?fields={}", self.ep.api, urlenc(id), urlenc(FIELDS));
        if add_parent != remove_parent {
            url.push_str(&format!("&addParents={}&removeParents={}", urlenc(add_parent), urlenc(remove_parent)));
        }
        let v = self.json_call("PATCH", &url, Some(&json!({"name": name})))?;
        parse_file(&v).ok_or_else(|| DriveError::Api(200, "no file in answer".into()))
    }

    pub fn get_file(&self, id: &str) -> Result<RemoteFile, DriveError> {
        let v = self.json_call("GET", &format!("{}/drive/v3/files/{}?fields={}", self.ep.api, urlenc(id), urlenc(FIELDS)), None)?;
        parse_file(&v).ok_or_else(|| DriveError::Api(200, "no file in answer".into()))
    }
}

fn next_offset(r: &Response) -> u64 {
    // `Range: bytes=0-N` means N+1 bytes are stored; no header means none.
    r.header("range").and_then(|h| h.rsplit('-').next()).and_then(|n| n.trim().parse::<u64>().ok()).map(|n| n + 1).unwrap_or(0)
}

/// The human message of a Drive error body, without anything else from it.
fn api_message(body: &[u8]) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    v.pointer("/error/message").and_then(|m| m.as_str()).or_else(|| v.get("error").and_then(|m| m.as_str())).unwrap_or("").chars().take(160).collect()
}
