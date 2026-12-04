//! Unit tests of the self-update module (`src/selfupdate.rs`, Notora's in-process-HTTP copy of the suite module).
//! `lib` has `test = false`, so the module is compiled into this test binary by path.
#![allow(dead_code)]

#[path = "../src/selfupdate.rs"]
mod selfupdate;

// ───────────── in-process HTTP (ureq) against a loopback server ─────────────

mod http_tests {
    use super::selfupdate::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Serves: /api (release JSON naming /asset-redirect), /asset-redirect (302 to /asset), /asset (bytes), anything else 404.
    fn serve(payload: Vec<u8>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let payload = payload.clone();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 4096];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (status, extra, body): (&str, String, Vec<u8>) = match path.as_str() {
                        "/api" => {
                            let j = serde_json::json!({"tag_name":"v9.9.9","html_url":"http://x/r","assets":[{"name":"Tool-win-x64.zip","browser_download_url":format!("http://127.0.0.1:{}/asset-redirect", s.local_addr().unwrap().port()),"size":payload.len(),"digest":null}]});
                            ("200 OK", "Content-Type: application/json\r\n".into(), j.to_string().into_bytes())
                        }
                        "/asset-redirect" => ("302 Found", "Location: /asset\r\n".into(), Vec::new()),
                        "/asset" => ("200 OK", String::new(), payload),
                        _ => ("404 Not Found", String::new(), b"no".to_vec()),
                    };
                    let _ = write!(s, "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = s.write_all(&body);
                });
            }
        });
        port
    }

    #[test]
    fn release_json_and_a_redirected_download_work_in_process() {
        let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let port = serve(payload.clone());
        std::env::set_var("HTTPTEST_UPDATE_API", format!("http://127.0.0.1:{port}/api"));
        let r = fetch_release("httptest", "x/y").expect("release");
        assert_eq!(r.tag, "v9.9.9");
        let a = pick_asset(&r, true).expect("asset");
        let dir = std::env::temp_dir().join(format!("notora-su-{port}"));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("asset.bin");
        let shared: Shared = Arc::new(Mutex::new(Phase::Idle));
        download(a, &to, &shared, true).expect("download follows the redirect");
        assert_eq!(std::fs::read(&to).unwrap(), payload);
        // A short or missing file is an error, never a half-installed update.
        let mut bad = a.clone();
        bad.url = format!("http://127.0.0.1:{port}/missing");
        assert_eq!(download(&bad, &to, &shared, true), Err(UpdateError::Download));
        // Plain http to anything but loopback is refused.
        let mut remote = a.clone();
        remote.url = "http://example.com/x".into();
        assert_eq!(download(&remote, &to, &shared, true), Err(UpdateError::Download));
        std::env::set_var("HTTPTEST_UPDATE_API", format!("http://127.0.0.1:{port}/nothing"));
        assert!(fetch_release("httptest", "x/y").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
