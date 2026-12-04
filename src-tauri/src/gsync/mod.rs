//! Google Drive backup and sync for a vault.
//!
//! - `oauth.rs`: system-browser sign-in with a loopback redirect and PKCE (scope `drive.file`);
//! - `keystore.rs`: the refresh token in the OS keychain;
//! - `http.rs`: HTTP through the system `curl`, secrets on stdin only;
//! - `drive.rs`: the Drive v3 calls the sync needs (files, resumable upload, changes);
//! - `engine.rs`: the three-way sync of one vault against its Drive folder, conflict copies, history;
//! - `manager.rs`: the Tauri commands, the schedule and the status the UI shows;
//! - `mock.rs`: a local Drive/OAuth look-alike for the tests and the selftest (no Google account is ever used).
//!
//! The client ID and secret come from the build environment (`NOTORA_GOOGLE_CLIENT_ID` / `_SECRET`, read with
//! `option_env!`). Without them the app builds and the Sync section says it is not available in this build.

pub mod drive;
pub mod engine;
pub mod http;
pub mod keystore;
pub mod manager;
pub mod mock;
pub mod oauth;
pub mod util;

use keystore::Secrets;
use oauth::{AuthError, Client};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub api: String,
    pub upload: String,
}

impl Endpoints {
    pub fn google() -> Endpoints {
        Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com".into(),
            upload: "https://www.googleapis.com".into(),
        }
    }

    /// Every endpoint on one loopback server (the mock).
    pub fn mock(base: &str) -> Endpoints {
        let b = base.trim_end_matches('/');
        Endpoints { auth: format!("{b}/auth"), token: format!("{b}/token"), revoke: format!("{b}/revoke"), api: b.into(), upload: b.into() }
    }
}

/// The client from the build environment. `None` when this build has no Google keys.
pub fn build_client() -> Option<Client> {
    let id = option_env!("NOTORA_GOOGLE_CLIENT_ID").unwrap_or("");
    let secret = option_env!("NOTORA_GOOGLE_CLIENT_SECRET").unwrap_or("");
    if id.is_empty() || secret.is_empty() {
        None
    } else {
        Some(Client { id: id.to_string(), secret: secret.to_string() })
    }
}

/// Gives out a valid access token, refreshing it from the keychain's refresh token when it runs out.
pub struct Auth {
    pub ep: Endpoints,
    pub client: Client,
    pub store: Arc<dyn Secrets>,
    pub account: String,
    pub scratch: PathBuf,
    cached: Mutex<Option<(String, Instant)>>,
}

impl Auth {
    pub fn new(ep: Endpoints, client: Client, store: Arc<dyn Secrets>, account: &str, scratch: PathBuf) -> Auth {
        Auth { ep, client, store, account: account.to_string(), scratch, cached: Mutex::new(None) }
    }

    pub fn access(&self) -> Result<String, AuthError> {
        if let Some((t, until)) = self.cached.lock().ok().and_then(|c| c.clone()) {
            if Instant::now() < until {
                return Ok(t);
            }
        }
        let rt = self.store.get(&self.account).ok_or(AuthError::Reauth)?;
        match oauth::refresh(&self.ep, &self.client, &rt, &self.scratch) {
            Ok(tok) => {
                if let Some(new_rt) = &tok.refresh {
                    let _ = self.store.set(&self.account, new_rt);
                }
                let until = Instant::now() + Duration::from_secs(tok.expires_in.saturating_sub(90).max(5));
                if let Ok(mut c) = self.cached.lock() {
                    *c = Some((tok.access.clone(), until));
                }
                Ok(tok.access)
            }
            Err(AuthError::Reauth) => {
                // The refresh token is dead (a Testing-status Google app expires it after 7 days): forget it.
                self.store.delete(&self.account);
                self.forget();
                Err(AuthError::Reauth)
            }
            Err(e) => Err(e),
        }
    }

    /// Drops the cached access token (after a 401).
    pub fn forget(&self) {
        if let Ok(mut c) = self.cached.lock() {
            *c = None;
        }
    }
}
