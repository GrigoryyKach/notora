//! Where the refresh token lives: the OS keychain (Windows Credential Manager; on Linux the Secret Service through
//! `secret-tool`). The token is never written to a file of the app or the vault. A memory store is used for tests
//! and for the mock-server mode.

use std::collections::HashMap;
use std::sync::Mutex;

pub trait Secrets: Send + Sync {
    fn get(&self, account: &str) -> Option<String>;
    fn set(&self, account: &str, secret: &str) -> Result<(), String>;
    fn delete(&self, account: &str);
}

#[derive(Default)]
pub struct MemStore(Mutex<HashMap<String, String>>);

impl Secrets for MemStore {
    fn get(&self, account: &str) -> Option<String> {
        self.0.lock().ok()?.get(account).cloned()
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        self.0.lock().map_err(|_| "poisoned".to_string())?.insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) {
        if let Ok(mut m) = self.0.lock() {
            m.remove(account);
        }
    }
}

/// The credential target name for an account.
pub fn target(account: &str) -> String {
    format!("Notora/GoogleDrive/{account}")
}

pub fn os_store() -> Box<dyn Secrets> {
    Box::new(OsStore)
}

pub struct OsStore;

#[cfg(windows)]
mod win {
    use super::target;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn get(account: &str) -> Option<String> {
        let name = wide(&target(account));
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut p).ok()?;
            if p.is_null() {
                return None;
            }
            let c = &*p;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(p as *const _);
            String::from_utf8(bytes).ok()
        }
    }

    pub fn set(account: &str, secret: &str) -> Result<(), String> {
        let mut name = wide(&target(account));
        let mut user = wide("Notora");
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_mut_ptr()),
            UserName: PWSTR(user.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        unsafe { CredWriteW(&cred, 0).map_err(|e| format!("keychain: {}", e.code().0)) }
    }

    pub fn delete(account: &str) {
        let name = wide(&target(account));
        unsafe {
            let _ = CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None);
        }
    }
}

#[cfg(windows)]
impl Secrets for OsStore {
    fn get(&self, account: &str) -> Option<String> {
        win::get(account)
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        win::set(account, secret)
    }
    fn delete(&self, account: &str) {
        win::delete(account)
    }
}

#[cfg(not(windows))]
impl Secrets for OsStore {
    fn get(&self, account: &str) -> Option<String> {
        let out = std::process::Command::new("secret-tool")
            .args(["lookup", "service", "notora-google", "account", account])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8(out.stdout).ok()?;
        let s = s.trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        use std::io::Write;
        // The secret goes to secret-tool on its standard input, never on the command line.
        let mut child = std::process::Command::new("secret-tool")
            .args(["store", "--label=Notora Google Drive", "service", "notora-google", "account", account])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "no_keyring".to_string())?;
        if let Some(mut i) = child.stdin.take() {
            let _ = i.write_all(secret.as_bytes());
        }
        match child.wait() {
            Ok(s) if s.success() => Ok(()),
            _ => Err("no_keyring".into()),
        }
    }

    fn delete(&self, account: &str) {
        let _ = std::process::Command::new("secret-tool")
            .args(["clear", "service", "notora-google", "account", account])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}
