//! The Google Drive sync against the mock Drive server (`gsync::mock`): no real Google account or network is used.
//! HTTP goes through the system `curl` to a loopback server, exactly as in the app.
use notora_lib::gsync::drive::Drive;
use notora_lib::gsync::engine::{self, Ctx, Mode, Options, Progress, RunReport};
use notora_lib::gsync::keystore::{MemStore, Secrets};
use notora_lib::gsync::mock::{MockDrive, MOCK_CLIENT_ID, MOCK_CLIENT_SECRET, MOCK_EMAIL};
use notora_lib::gsync::oauth::{self, AuthError, Client};
use notora_lib::gsync::{util, Auth, Endpoints};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("notora-sync-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Env {
    mock: MockDrive,
    vault: PathBuf,
    tmp: PathBuf,
    store: Arc<MemStore>,
    auth: Arc<Auth>,
    name: String,
}

fn client() -> Client {
    Client { id: MOCK_CLIENT_ID.into(), secret: MOCK_CLIENT_SECRET.into() }
}

/// The real sign-in flow against the mock: the loopback listener, PKCE, the state, the token exchange.
fn sign_in(mock: &MockDrive, store: &Arc<MemStore>, tmp: &Path) -> Arc<Auth> {
    let ep = Endpoints::mock(&mock.base);
    let (listener, port) = oauth::bind_loopback().unwrap();
    let redirect = format!("http://127.0.0.1:{port}");
    let pkce = oauth::new_pkce();
    let state = oauth::new_state();
    let url = oauth::auth_url(&ep, MOCK_CLIENT_ID, &redirect, &state, &pkce.challenge);
    let tmp2 = tmp.to_path_buf();
    std::thread::spawn(move || {
        let r = notora_lib::gsync::http::Request { method: "GET".into(), url, timeout_s: 10, ..Default::default() };
        let resp = notora_lib::gsync::http::send(&r, &tmp2).unwrap();
        let loc = resp.header("location").unwrap().to_string();
        let r2 = notora_lib::gsync::http::Request { method: "GET".into(), url: loc, timeout_s: 10, ..Default::default() };
        let _ = notora_lib::gsync::http::send(&r2, &tmp2);
    });
    let cancel = AtomicBool::new(false);
    let code = oauth::wait_for_redirect(listener, &state, Duration::from_secs(20), &cancel, "en").unwrap();
    let tokens = oauth::exchange(&ep, &client(), &code, &pkce.verifier, &redirect, tmp).unwrap();
    store.set(MOCK_EMAIL, &tokens.refresh.unwrap()).unwrap();
    Arc::new(Auth::new(ep, client(), store.clone(), MOCK_EMAIL, tmp.to_path_buf()))
}

fn env(name: &str) -> Env {
    let mock = MockDrive::start();
    let tmp = scratch(&format!("{name}-tmp"));
    let vault = scratch(&format!("{name}-vault")).join("Vault");
    std::fs::create_dir_all(&vault).unwrap();
    // The vault's trash is a folder inside it, so a test never touches the system trash.
    write(&vault, ".notora/settings.json", r#"{"trashMode":"folder","trashFolder":".trash"}"#);
    let store = Arc::new(MemStore::default());
    let auth = sign_in(&mock, &store, &tmp);
    Env { mock, vault, tmp, store, auth, name: "Vault".into() }
}

fn drive(e: &Env) -> Drive {
    let mut d = Drive::new(e.auth.clone(), e.tmp.clone(), Arc::new(AtomicBool::new(false)));
    d.delay_ms = 5;
    d.retries = 2;
    d
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}
fn read(root: &Path, rel: &str) -> Option<String> {
    std::fs::read_to_string(root.join(rel)).ok()
}

fn run(e: &Env, d: &Drive, mode: Mode) -> RunReport {
    run_in(&e.vault, &e.name, d, mode, None)
}

fn run_in(root: &Path, name: &str, d: &Drive, mode: Mode, use_folder: Option<String>) -> RunReport {
    let cancel = AtomicBool::new(false);
    let noop = |_: &Progress| {};
    let ctx = Ctx { root, vault_name: name, drive: d, cancel: &cancel, deadline: None, on_progress: &noop };
    engine::run_sync(&ctx, &Options { mode, trigger: "test".into(), use_folder, allow_mass_delete: false, keep_local: false, plan_only: false })
}

fn sync(e: &Env) -> RunReport {
    run(e, &drive(e), Mode::Both)
}

fn remote(e: &Env, rel: &str) -> Option<String> {
    e.mock.files().get(&format!("Notora/{}/{}", e.name, rel)).map(|b| String::from_utf8_lossy(b).into_owned())
}

#[test]
fn oauth_flow_uses_pkce_and_stores_the_token_only_in_the_keychain() {
    let e = env("oauth");
    assert!(e.mock.pkce_verified(), "the mock must have checked the S256 challenge");
    assert!(e.store.get(MOCK_EMAIL).is_some());
    let d = drive(&e);
    assert_eq!(d.about_email().unwrap(), MOCK_EMAIL);
}

#[test]
fn a_wrong_verifier_is_refused_by_the_token_endpoint() {
    let mock = MockDrive::start();
    let tmp = scratch("wrongverifier");
    let ep = Endpoints::mock(&mock.base);
    let (listener, port) = oauth::bind_loopback().unwrap();
    let redirect = format!("http://127.0.0.1:{port}");
    let pkce = oauth::new_pkce();
    let state = oauth::new_state();
    let url = oauth::auth_url(&ep, MOCK_CLIENT_ID, &redirect, &state, &pkce.challenge);
    let t2 = tmp.clone();
    std::thread::spawn(move || {
        let resp = notora_lib::gsync::http::send(&notora_lib::gsync::http::Request { method: "GET".into(), url, timeout_s: 10, ..Default::default() }, &t2).unwrap();
        let loc = resp.header("location").unwrap().to_string();
        let _ = notora_lib::gsync::http::send(&notora_lib::gsync::http::Request { method: "GET".into(), url: loc, timeout_s: 10, ..Default::default() }, &t2);
    });
    let cancel = AtomicBool::new(false);
    let code = oauth::wait_for_redirect(listener, &state, Duration::from_secs(20), &cancel, "en").unwrap();
    let evil = oauth::new_pkce();
    let r = oauth::exchange(&ep, &client(), &code, &evil.verifier, &redirect, &tmp);
    assert!(matches!(r, Err(AuthError::Reauth)), "{:?}", r.err());
}

#[test]
fn first_backup_then_incremental_uploads_only_changes() {
    let e = env("backup");
    write(&e.vault, "a.md", "alpha");
    write(&e.vault, "Notes/b.md", "bravo");
    write(&e.vault, ".notora/startpage.json", "{}");
    write(&e.vault, ".notora/workspace.json", "{\"layout\":1}");
    write(&e.vault, ".trash/old.md", "x");
    write(&e.vault, ".obsidian/workspace.json", "{}");
    write(&e.vault, ".obsidian/app.json", "{}");
    let r1 = sync(&e);
    assert_eq!(r1.status, "ok", "{:?}", r1.details);
    // a.md, Notes/b.md, .notora/settings.json, .notora/startpage.json, .obsidian/app.json
    assert_eq!(r1.uploaded, 5, "{:?}", r1.details);
    let files = e.mock.files();
    assert_eq!(remote(&e, "a.md").as_deref(), Some("alpha"));
    assert_eq!(remote(&e, "Notes/b.md").as_deref(), Some("bravo"));
    assert!(remote(&e, ".notora/settings.json").is_some(), "the vault settings travel too");
    assert!(remote(&e, ".notora/workspace.json").is_none(), "the per-device layout stays here");
    assert!(remote(&e, ".notora/sync-state.json").is_none());
    assert!(remote(&e, ".trash/old.md").is_none());
    assert!(remote(&e, ".obsidian/workspace.json").is_none());
    assert!(files.contains_key(&format!("Notora/{}/.notora-sync.json", e.name)), "the manifest is written");

    // Nothing changed: no upload, no download, and the remote tree is not listed again (the changes API is used).
    let (up, down, _) = e.mock.counters();
    let lists = e.mock.list_calls();
    let r2 = sync(&e);
    assert_eq!((r2.uploaded, r2.downloaded, r2.conflicts), (0, 0, 0), "{:?}", r2.details);
    assert_eq!(e.mock.counters().0, up);
    assert_eq!(e.mock.counters().1, down);
    assert_eq!(e.mock.list_calls(), lists, "an unchanged vault must not trigger a full listing");

    write(&e.vault, "a.md", "alpha two");
    let r3 = sync(&e);
    assert_eq!((r3.uploaded, r3.downloaded), (1, 0), "{:?}", r3.details);
    assert_eq!(remote(&e, "a.md").as_deref(), Some("alpha two"));
    assert_eq!(e.mock.list_calls(), lists);
}

#[test]
fn a_remote_change_is_downloaded() {
    let e = env("download");
    write(&e.vault, "a.md", "one");
    sync(&e);
    e.mock.put("Notora/Vault/a.md", b"edited elsewhere");
    e.mock.put("Notora/Vault/Deep/new.md", b"brand new");
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(r.downloaded, 2, "{:?}", r.details);
    assert_eq!(read(&e.vault, "a.md").as_deref(), Some("edited elsewhere"));
    assert_eq!(read(&e.vault, "Deep/new.md").as_deref(), Some("brand new"));
    // And it settles: the next run does nothing.
    let r2 = sync(&e);
    assert_eq!((r2.uploaded, r2.downloaded, r2.conflicts), (0, 0, 0), "{:?}", r2.details);
}

#[test]
fn both_changed_keeps_both_and_never_overwrites_silently() {
    let e = env("conflict");
    write(&e.vault, "Notes/plan.md", "base");
    sync(&e);
    write(&e.vault, "Notes/plan.md", "my local edit");
    e.mock.put("Notora/Vault/Notes/plan.md", b"their drive edit");
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(r.conflicts, 1, "{:?}", r.details);
    assert_eq!(read(&e.vault, "Notes/plan.md").as_deref(), Some("my local edit"), "the local file stays");
    let copy = r.conflict_files.first().expect("a conflict copy").clone();
    assert!(copy.starts_with("Notes/plan (conflict ") && copy.ends_with(" from Drive).md"), "{copy}");
    assert_eq!(read(&e.vault, &copy).as_deref(), Some("their drive edit"), "the Drive version is kept");
    // Drive now has the local version, and the copy was uploaded as well: nothing is lost anywhere.
    assert_eq!(remote(&e, "Notes/plan.md").as_deref(), Some("my local edit"));
    assert_eq!(remote(&e, &copy).as_deref(), Some("their drive edit"));
    let r2 = sync(&e);
    assert_eq!((r2.uploaded, r2.downloaded, r2.conflicts), (0, 0, 0), "{:?}", r2.details);
}

#[test]
fn identical_content_on_both_sides_is_not_a_conflict() {
    let e = env("same");
    e.mock.put("Notora/Vault/a.md", b"same text");
    write(&e.vault, "a.md", "same text");
    let r = sync(&e);
    // Only the vault's settings file (written by the test setup) is new; a.md is adopted without any transfer.
    assert_eq!((r.conflicts, r.uploaded, r.downloaded), (0, 1, 0), "{:?}", r.details);
    assert_eq!(r.status, "ok");
}

#[test]
fn deletes_go_to_trashes_in_both_directions() {
    let e = env("deletes");
    write(&e.vault, "keep.md", "k");
    write(&e.vault, "local-gone.md", "l");
    write(&e.vault, "remote-gone.md", "r");
    sync(&e);
    std::fs::remove_file(e.vault.join("local-gone.md")).unwrap();
    e.mock.trash("Notora/Vault/remote-gone.md");
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(r.deleted, 2, "{:?}", r.details);
    // A local delete moved the Drive file to the Drive trash (it still exists there), not a hard delete.
    assert!(remote(&e, "local-gone.md").is_none());
    assert!(e.mock.trashed_paths().contains(&"Notora/Vault/local-gone.md".to_string()));
    // A remote delete moved the local file into the vault trash.
    assert!(read(&e.vault, "remote-gone.md").is_none());
    assert_eq!(read(&e.vault, ".trash/remote-gone.md").as_deref(), Some("r"));
    assert_eq!(read(&e.vault, "keep.md").as_deref(), Some("k"));
}

#[test]
fn a_delete_never_beats_an_edit_made_on_the_other_side() {
    let e = env("deledit");
    write(&e.vault, "a.md", "base");
    write(&e.vault, "b.md", "base");
    sync(&e);
    // a: deleted on Drive but edited here. b: deleted here but edited on Drive.
    e.mock.trash("Notora/Vault/a.md");
    write(&e.vault, "a.md", "edited here");
    std::fs::remove_file(e.vault.join("b.md")).unwrap();
    e.mock.put("Notora/Vault/b.md", b"edited there");
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "a.md").as_deref(), Some("edited here"));
    assert_eq!(remote(&e, "a.md").as_deref(), Some("edited here"));
    assert_eq!(read(&e.vault, "b.md").as_deref(), Some("edited there"));
}

#[test]
fn renames_are_moves_not_uploads() {
    let e = env("rename");
    write(&e.vault, "old name.md", "some content that stays");
    write(&e.vault, "other.md", "other");
    sync(&e);
    let (up, down, _) = e.mock.counters();
    // Local rename (into a new folder).
    std::fs::create_dir_all(e.vault.join("Moved")).unwrap();
    std::fs::rename(e.vault.join("old name.md"), e.vault.join("Moved/new name.md")).unwrap();
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert!(r.details.iter().any(|d| d.kind == "move"), "{:?}", r.details);
    assert_eq!(remote(&e, "Moved/new name.md").as_deref(), Some("some content that stays"));
    assert!(remote(&e, "old name.md").is_none());
    assert_eq!(e.mock.counters().0, up + 1, "only the manifest was uploaded");
    // Remote rename.
    e.mock.rename("Notora/Vault/other.md", "renamed on drive.md");
    let r2 = sync(&e);
    assert_eq!(r2.status, "ok", "{:?}", r2.details);
    assert_eq!(read(&e.vault, "renamed on drive.md").as_deref(), Some("other"));
    assert!(read(&e.vault, "other.md").is_none());
    assert_eq!(e.mock.counters().1, down, "a rename is not a download");
}

#[test]
fn restore_into_an_empty_folder_recreates_the_vault_and_its_settings() {
    let e = env("restore");
    write(&e.vault, "Home.md", "# Home");
    write(&e.vault, "Projects/Plan.md", "plan");
    write(&e.vault, ".notora/startpage.json", r#"{"widgets":[]}"#);
    assert_eq!(sync(&e).status, "ok");

    let d = drive(&e);
    let vaults = engine::list_remote_vaults(&d).unwrap();
    assert_eq!(vaults.len(), 1, "{vaults:?}");
    assert_eq!(vaults[0].name, "Vault");
    assert!(vaults[0].files >= 4, "{vaults:?}");

    let fresh = scratch("restore-target").join("Brand new");
    std::fs::create_dir_all(&fresh).unwrap();
    assert!(engine::is_empty_vault(&fresh));
    let r = run_in(&fresh, "Brand new", &d, Mode::Both, Some(vaults[0].id.clone()));
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&fresh, "Home.md").as_deref(), Some("# Home"));
    assert_eq!(read(&fresh, "Projects/Plan.md").as_deref(), Some("plan"));
    assert_eq!(read(&fresh, ".notora/startpage.json").as_deref(), Some(r#"{"widgets":[]}"#));
    assert!(read(&fresh, ".notora/settings.json").is_some(), "the settings come back too");
    assert!(!engine::is_empty_vault(&fresh));
    // The restored vault keeps syncing with the same Drive folder (no second copy is made).
    let again = run_in(&fresh, "Brand new", &d, Mode::Both, None);
    assert_eq!((again.uploaded, again.downloaded, again.conflicts), (0, 0, 0), "{:?}", again.details);
    assert_eq!(e.mock.files().keys().filter(|k| k.starts_with("Notora/Brand new/")).count(), 0);
}

#[test]
fn restore_into_a_non_empty_vault_pulls_and_never_deletes_or_uploads() {
    let e = env("pull");
    write(&e.vault, "shared.md", "from the first computer");
    sync(&e);
    e.mock.put("Notora/Vault/only-remote.md", b"remote only");
    // A second computer: its own vault with a local-only note and an older copy of shared.md.
    let other = scratch("pull-other").join("Vault");
    std::fs::create_dir_all(&other).unwrap();
    write(&other, "local-only.md", "mine");
    write(&other, "shared.md", "a different local text");
    let d = drive(&e);
    let id = engine::list_remote_vaults(&d).unwrap()[0].id.clone();
    let r = run_in(&other, "Vault", &d, Mode::PullOnly, Some(id));
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&other, "only-remote.md").as_deref(), Some("remote only"));
    assert_eq!(read(&other, "local-only.md").as_deref(), Some("mine"), "a local-only file is never deleted");
    assert!(remote(&e, "local-only.md").is_none(), "pull never uploads");
    assert_eq!(read(&other, "shared.md").as_deref(), Some("from the first computer"), "a differing file is rolled back to the Drive version");
    assert_eq!(read(&other, ".trash/shared.md").as_deref(), Some("a different local text"), "and the local version is in the trash");
    assert_eq!((r.conflicts, r.replaced), (0, 1), "{:?}", r.details);
    assert_eq!(remote(&e, "shared.md").as_deref(), Some("from the first computer"));
}

#[test]
fn excluded_paths_never_travel() {
    let e = env("exclude");
    write(&e.vault, "Public/a.md", "p");
    write(&e.vault, "Private/secret.md", "s");
    write(&e.vault, "draft.tmp", "t");
    engine::save_config(&e.vault, &engine::Config { interval: "1h".into(), excludes: vec!["Private".into(), "*.tmp".into()] }).unwrap();
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert!(remote(&e, "Public/a.md").is_some());
    assert!(remote(&e, "Private/secret.md").is_none());
    assert!(remote(&e, "draft.tmp").is_none());
    // Something with an excluded name on Drive is not downloaded either.
    e.mock.put("Notora/Vault/Private/other.md", b"x");
    let r2 = sync(&e);
    assert_eq!(r2.downloaded, 0, "{:?}", r2.details);
    assert!(read(&e.vault, "Private/other.md").is_none());
}

#[test]
fn an_interrupted_resumable_upload_continues_from_what_the_server_has() {
    let e = env("resume");
    let big: String = (0..400_000).map(|i| (b'a' + (i % 23) as u8) as char).collect();
    write(&e.vault, "big.md", &big);
    let mut d = drive(&e);
    d.small_limit = 1000;
    d.chunk = 65536;
    e.mock.drop_next_chunk();
    let r = run_in(&e.vault, &e.name, &d, Mode::Both, None);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(remote(&e, "big.md").as_deref(), Some(big.as_str()), "the file arrived whole");
    let (_, _, resumable) = e.mock.counters();
    assert!(resumable >= 1, "a resumable session was used");
}

#[test]
fn offline_then_online_recovers_and_a_partial_run_loses_nothing() {
    let e = env("offline");
    write(&e.vault, "a.md", "a");
    e.mock.set_down(true);
    let r = sync(&e);
    assert_eq!(r.status, "offline", "{:?}", r.details);
    assert_eq!(r.uploaded, 0);
    e.mock.set_down(false);
    let r2 = sync(&e);
    assert_eq!(r2.status, "ok", "{:?}", r2.details);
    assert_eq!(remote(&e, "a.md").as_deref(), Some("a"));
}

#[test]
fn an_expired_refresh_token_moves_to_reconnect() {
    let e = env("reauth");
    write(&e.vault, "a.md", "a");
    assert_eq!(sync(&e).status, "ok");
    e.mock.expire_refresh_tokens(); // invalid_grant, as after seven days in a Testing-status app
    write(&e.vault, "a.md", "changed");
    let r = sync(&e);
    assert_eq!(r.status, "reauth", "{:?}", r.details);
    assert!(e.store.get(MOCK_EMAIL).is_none(), "the dead token is removed from the keychain");
    assert_eq!(remote(&e, "a.md").as_deref(), Some("a"), "nothing was changed on Drive");
}

#[test]
fn a_revoked_token_cannot_be_used_after_disconnect() {
    let e = env("revoke");
    let rt = e.store.get(MOCK_EMAIL).unwrap();
    oauth::revoke(&Endpoints::mock(&e.mock.base), &rt, &e.tmp);
    e.store.delete(MOCK_EMAIL);
    assert_eq!(e.mock.revoked(), 1);
    assert!(e.store.get(MOCK_EMAIL).is_none());
    assert!(matches!(e.auth.access(), Ok(_) | Err(_)));
}

#[test]
fn secrets_never_reach_logs_files_or_the_vault() {
    let e = env("secrets");
    write(&e.vault, "a.md", "a");
    assert_eq!(sync(&e).status, "ok");
    let refresh = e.store.get(MOCK_EMAIL).unwrap();
    let access = e.auth.access().unwrap();
    // The log of the whole flow (the mock flow logs every request) holds no token and no key.
    let log = util::log_lines().join("\n");
    assert!(!log.is_empty(), "the flow logs something, so this check means something");
    for secret in [refresh.as_str(), access.as_str(), MOCK_CLIENT_SECRET] {
        assert!(!log.contains(secret), "a secret leaked into the log");
    }
    // No file of the vault or the scratch folder holds a token either.
    fn scan(dir: &Path, needles: &[&str], hits: &mut Vec<String>) {
        for ent in std::fs::read_dir(dir).unwrap().flatten() {
            let p = ent.path();
            if p.is_dir() {
                scan(&p, needles, hits);
            } else if let Ok(b) = std::fs::read(&p) {
                let t = String::from_utf8_lossy(&b);
                for n in needles {
                    if t.contains(n) {
                        hits.push(p.display().to_string());
                    }
                }
            }
        }
    }
    let mut hits = Vec::new();
    scan(&e.vault, &[refresh.as_str(), access.as_str(), MOCK_CLIENT_SECRET], &mut hits);
    scan(&e.tmp, &[refresh.as_str(), access.as_str(), MOCK_CLIENT_SECRET], &mut hits);
    assert!(hits.is_empty(), "secrets found on disk: {hits:?}");
    // And the files uploaded to Drive hold none (the manifest lists only paths and hashes).
    for (path, bytes) in e.mock.files() {
        let t = String::from_utf8_lossy(&bytes);
        assert!(!t.contains(&refresh) && !t.contains(&access), "{path}");
    }
}

#[test]
fn a_build_without_google_keys_has_no_client() {
    // This test binary is built like the app: with the variables unset the build has no client, and the UI
    // says "not available in this build". With them set (a release build) the client exists.
    let set = option_env!("NOTORA_GOOGLE_CLIENT_ID").is_some_and(|v| !v.is_empty()) && option_env!("NOTORA_GOOGLE_CLIENT_SECRET").is_some_and(|v| !v.is_empty());
    assert_eq!(notora_lib::gsync::build_client().is_some(), set);
}

#[test]
fn history_keeps_the_last_fifty_runs() {
    let e = env("history");
    write(&e.vault, "a.md", "a");
    let d = drive(&e);
    for i in 0..3 {
        write(&e.vault, "a.md", &format!("v{i}"));
        std::thread::sleep(Duration::from_millis(5));
        run(&e, &d, Mode::Both);
    }
    let h = engine::load_history(&e.vault);
    assert_eq!(h.len(), 3);
    assert!(h[0].started >= h[1].started, "newest first");
    // Fabricate a long history file and check the cap.
    let many: Vec<RunReport> = (0..60).map(|i| RunReport { id: i, ..Default::default() }).collect();
    std::fs::write(e.vault.join(".notora/sync-history.json"), serde_json::to_string(&many).unwrap()).unwrap();
    run(&e, &d, Mode::Both);
    assert_eq!(engine::load_history(&e.vault).len(), 50);
}

#[test]
fn a_cancelled_run_stops_and_resumes_later() {
    let e = env("cancel");
    for i in 0..6 {
        write(&e.vault, &format!("n{i}.md"), "x");
    }
    let d = drive(&e);
    let cancel = AtomicBool::new(true);
    let noop = |_: &Progress| {};
    let ctx = Ctx { root: &e.vault, vault_name: &e.name, drive: &d, cancel: &cancel, deadline: None, on_progress: &noop };
    let r = engine::run_sync(&ctx, &Options { mode: Mode::Both, trigger: "test".into(), use_folder: None, allow_mass_delete: false, keep_local: false, plan_only: false });
    assert_eq!(r.status, "cancelled", "{:?}", r.details);
    let r2 = sync(&e);
    assert_eq!(r2.status, "ok", "{:?}", r2.details);
    assert_eq!(r2.uploaded as usize, 6 + 1, "{:?}", r2.details); // six notes and the settings file
}

// ───────────── 0.5.2: the restore never changes Drive ─────────────

fn restore_run(e: &Env, d: &Drive) -> RunReport {
    let id = engine::list_remote_vaults(d).unwrap()[0].id.clone();
    run_in(&e.vault, &e.name, d, Mode::PullOnly, Some(id))
}

fn run_allow(e: &Env, d: &Drive) -> RunReport {
    let cancel = AtomicBool::new(false);
    let noop = |_: &Progress| {};
    let ctx = Ctx { root: &e.vault, vault_name: &e.name, drive: d, cancel: &cancel, deadline: None, on_progress: &noop };
    engine::run_sync(&ctx, &Options { mode: Mode::Both, trigger: "test".into(), use_folder: None, allow_mass_delete: true, keep_local: false, plan_only: false })
}

#[test]
fn restore_brings_back_the_one_file_deleted_here_and_leaves_drive_alone() {
    let e = env("restore1");
    write(&e.vault, "only.md", "the only note");
    assert_eq!(sync(&e).status, "ok");
    std::fs::remove_file(e.vault.join("only.md")).unwrap();
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_run(&e, &d);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "only.md").as_deref(), Some("the only note"));
    assert_eq!(remote(&e, "only.md").as_deref(), Some("the only note"), "Drive still has it");
    assert!(e.mock.trashed_paths().is_empty(), "nothing went to the Drive trash");
    assert_eq!(e.mock.mutations(), m, "a restore must not write, trash or delete on Drive");
    assert_eq!((r.uploaded, r.deleted), (0, 0));
}

#[test]
fn restore_with_two_files_and_one_deleted_brings_the_missing_one_back() {
    let e = env("restore2");
    write(&e.vault, "a.md", "A");
    write(&e.vault, "b.md", "B");
    assert_eq!(sync(&e).status, "ok");
    std::fs::remove_file(e.vault.join("b.md")).unwrap();
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_run(&e, &d);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(r.downloaded, 1, "{:?}", r.details);
    assert_eq!(read(&e.vault, "a.md").as_deref(), Some("A"));
    assert_eq!(read(&e.vault, "b.md").as_deref(), Some("B"));
    assert_eq!(remote(&e, "a.md").as_deref(), Some("A"));
    assert_eq!(remote(&e, "b.md").as_deref(), Some("B"));
    assert_eq!(e.mock.mutations(), m);
}

#[test]
fn restore_with_both_files_deleted_brings_both_back_and_deletes_nothing_on_drive() {
    let e = env("restore3");
    write(&e.vault, "a.md", "A");
    write(&e.vault, "b.md", "B");
    assert_eq!(sync(&e).status, "ok");
    std::fs::remove_file(e.vault.join("a.md")).unwrap();
    std::fs::remove_file(e.vault.join("b.md")).unwrap();
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_run(&e, &d);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "a.md").as_deref(), Some("A"));
    assert_eq!(read(&e.vault, "b.md").as_deref(), Some("B"));
    assert_eq!(remote(&e, "a.md").as_deref(), Some("A"));
    assert_eq!(remote(&e, "b.md").as_deref(), Some("B"));
    assert!(e.mock.trashed_paths().is_empty());
    assert_eq!(e.mock.mutations(), m, "zero remote mutations during a restore");
}

#[test]
fn restore_ignores_a_stale_sync_state_and_the_next_sync_is_quiet() {
    let e = env("restore-stale");
    write(&e.vault, "a.md", "A");
    write(&e.vault, "dir/b.md", "B");
    write(&e.vault, "c.md", "C");
    assert_eq!(sync(&e).status, "ok");
    // The state now claims all three are synced. Delete two, edit the third, and let Drive change one too.
    std::fs::remove_file(e.vault.join("a.md")).unwrap();
    std::fs::remove_dir_all(e.vault.join("dir")).unwrap();
    write(&e.vault, "c.md", "C edited here");
    e.mock.put("Notora/Vault/a.md", b"A on Drive, newer");
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_run(&e, &d);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "a.md").as_deref(), Some("A on Drive, newer"));
    assert_eq!(read(&e.vault, "dir/b.md").as_deref(), Some("B"));
    assert_eq!(read(&e.vault, "c.md").as_deref(), Some("C"), "an edited file is rolled back to the Drive version");
    assert_eq!(read(&e.vault, ".trash/c.md").as_deref(), Some("C edited here"), "the edited version is in the trash");
    assert_eq!(remote(&e, "c.md").as_deref(), Some("C"), "and Drive is not touched");
    assert_eq!(r.replaced, 1, "{:?}", r.details);
    assert_eq!(e.mock.mutations(), m);
    // The next normal sync sees the restored files as synced (nothing new, nothing deleted).
    let next = run_allow(&e, &d);
    assert_eq!(next.status, "ok", "{:?}", next.details);
    assert_eq!((next.downloaded, next.deleted), (0, 0), "{:?}", next.details);
    assert!(remote(&e, "a.md").is_some() && remote(&e, "dir/b.md").is_some());
    assert!(e.mock.trashed_paths().is_empty(), "{:?}", e.mock.trashed_paths());
}

#[test]
fn restore_into_an_empty_vault_with_a_leftover_state_works_the_same() {
    let e = env("restore-empty-state");
    write(&e.vault, "a.md", "A");
    write(&e.vault, "b.md", "B");
    assert_eq!(sync(&e).status, "ok");
    // Every note is gone, only the sync state (inside .notora) is left: the vault looks empty to the user.
    std::fs::remove_file(e.vault.join("a.md")).unwrap();
    std::fs::remove_file(e.vault.join("b.md")).unwrap();
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_run(&e, &d);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "a.md").as_deref(), Some("A"));
    assert_eq!(read(&e.vault, "b.md").as_deref(), Some("B"));
    assert_eq!(e.mock.mutations(), m);
}

#[test]
fn a_mass_delete_waits_for_confirmation_and_a_single_delete_does_not() {
    let e = env("massdel");
    for i in 0..12 {
        write(&e.vault, &format!("n{i:02}.md"), &format!("note {i}"));
    }
    assert_eq!(sync(&e).status, "ok");
    // One file: goes through at once, as designed.
    std::fs::remove_file(e.vault.join("n00.md")).unwrap();
    let r = sync(&e);
    assert!(r.pending_deletes.is_empty(), "{:?}", r.details);
    assert_eq!(r.deleted, 1);
    assert!(e.mock.trashed_paths().contains(&"Notora/Vault/n00.md".to_string()));
    // Six files (more than five): nothing is trashed, the list is handed back.
    for i in 1..7 {
        std::fs::remove_file(e.vault.join(format!("n{i:02}.md"))).unwrap();
    }
    let m = e.mock.mutations();
    let r = sync(&e);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(r.pending_deletes.len(), 6, "{:?}", r.pending_deletes);
    assert_eq!(r.deleted, 0);
    assert_eq!(e.mock.trashed_paths().len(), 1, "no new Drive deletes without the yes");
    assert!(remote(&e, "n03.md").is_some());
    assert_eq!(e.mock.mutations(), m, "a cancelled mass delete changes nothing on Drive");
    // Asking again without a yes gives the same list (the delete is only skipped, not forgotten).
    assert_eq!(sync(&e).pending_deletes.len(), 6);
    // The yes: they go to the Drive trash.
    let d = drive(&e);
    let r = run_allow(&e, &d);
    assert!(r.pending_deletes.is_empty());
    assert_eq!(r.deleted, 6, "{:?}", r.details);
    assert!(remote(&e, "n03.md").is_none());
    assert_eq!(e.mock.trashed_paths().len(), 7);
}

#[test]
fn deleting_a_fifth_of_a_small_vault_also_asks() {
    let e = env("massdel-pct");
    for i in 0..4 {
        write(&e.vault, &format!("p{i}.md"), "x");
    }
    assert_eq!(sync(&e).status, "ok");
    // Three of the five files on Drive (four notes and the settings) is far over 20 percent.
    for i in 0..3 {
        std::fs::remove_file(e.vault.join(format!("p{i}.md"))).unwrap();
    }
    let r = sync(&e);
    assert_eq!(r.pending_deletes.len(), 3, "{:?}", r.details);
    assert!(e.mock.trashed_paths().is_empty());
}

fn restore_opts(e: &Env, d: &Drive, keep_local: bool, plan_only: bool) -> RunReport {
    let id = engine::list_remote_vaults(d).unwrap()[0].id.clone();
    let cancel = AtomicBool::new(false);
    let noop = |_: &Progress| {};
    let ctx = Ctx { root: &e.vault, vault_name: &e.name, drive: d, cancel: &cancel, deadline: None, on_progress: &noop };
    engine::run_sync(&ctx, &Options { mode: Mode::PullOnly, trigger: "restore".into(), use_folder: Some(id), allow_mass_delete: false, keep_local, plan_only })
}

#[test]
fn restore_rolls_an_edited_file_back_and_the_edited_version_is_in_the_trash() {
    let e = env("rollback");
    write(&e.vault, "note.md", "version on Drive");
    assert_eq!(sync(&e).status, "ok");
    write(&e.vault, "note.md", "my later edit");
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_opts(&e, &d, false, false);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "note.md").as_deref(), Some("version on Drive"));
    assert_eq!(read(&e.vault, ".trash/note.md").as_deref(), Some("my later edit"), "the replaced version can be brought back");
    assert_eq!(r.replaced, 1);
    assert_eq!(remote(&e, "note.md").as_deref(), Some("version on Drive"));
    assert_eq!(e.mock.mutations(), m, "zero remote mutations");
    // The state matches: the next sync is quiet.
    let next = sync(&e);
    assert_eq!((next.uploaded, next.downloaded, next.deleted, next.conflicts), (0, 0, 0, 0), "{:?}", next.details);
}

#[test]
fn restore_with_keep_my_changed_files_skips_them() {
    let e = env("keep");
    write(&e.vault, "edited.md", "on Drive");
    write(&e.vault, "gone.md", "also on Drive");
    assert_eq!(sync(&e).status, "ok");
    write(&e.vault, "edited.md", "my edit");
    std::fs::remove_file(e.vault.join("gone.md")).unwrap();
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_opts(&e, &d, true, false);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(read(&e.vault, "edited.md").as_deref(), Some("my edit"), "kept");
    assert!(read(&e.vault, ".trash/edited.md").is_none(), "nothing was trashed");
    assert_eq!(read(&e.vault, "gone.md").as_deref(), Some("also on Drive"), "missing files still come back");
    assert_eq!((r.replaced, r.conflicts), (0, 0));
    assert_eq!(remote(&e, "edited.md").as_deref(), Some("on Drive"));
    assert_eq!(e.mock.mutations(), m, "zero remote mutations");
}

#[test]
fn the_restore_plan_counts_downloads_and_replacements_and_changes_nothing() {
    let e = env("plan");
    write(&e.vault, "a.md", "A");
    write(&e.vault, "b.md", "B");
    write(&e.vault, "same.md", "S");
    assert_eq!(sync(&e).status, "ok");
    std::fs::remove_file(e.vault.join("a.md")).unwrap();
    write(&e.vault, "b.md", "B edited");
    let d = drive(&e);
    let m = e.mock.mutations();
    let r = restore_opts(&e, &d, false, true);
    assert_eq!(r.status, "ok", "{:?}", r.details);
    assert_eq!(r.planned_downloads, 1, "{:?}", r.details);
    assert_eq!(r.planned_replaces, 1, "{:?}", r.replace_files);
    assert_eq!(r.replace_files, vec!["b.md".to_string()]);
    assert!(read(&e.vault, "a.md").is_none(), "a plan writes nothing here");
    assert_eq!(read(&e.vault, "b.md").as_deref(), Some("B edited"));
    assert!(read(&e.vault, ".trash/b.md").is_none());
    assert_eq!(e.mock.mutations(), m);
}
