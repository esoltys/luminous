//! OS credential store persistence for OneDrive tokens.
//!
//! Tokens are stored exclusively in the operating system's credential store
//! (Windows Credential Manager or Linux Secret Service) and are never written
//! to SQLite, settings files, or logs.

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct StoredTokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub expires_at_epoch: u64,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub via_wam: bool,
}

impl std::fmt::Debug for StoredTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredTokens")
            .field("expires_at_epoch", &self.expires_at_epoch)
            .field("scopes", &self.scopes)
            .field("display_name", &self.display_name)
            .field("email", &self.email)
            .field("via_wam", &self.via_wam)
            .field("access_token", &"[REDACTED]")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

#[cfg(windows)]
mod platform {
    use super::StoredTokens;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use windows::core::PWSTR;
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    const TARGET_NAME: &str = "LuminousMusicPlayer/onedrive";

    fn wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn save(tokens: &StoredTokens) -> Result<(), String> {
        let json = serde_json::to_vec(tokens).map_err(|e| format!("Serialize tokens: {e}"))?;
        let mut target = wide_null(TARGET_NAME);
        let user = tokens
            .email
            .as_deref()
            .or(tokens.display_name.as_deref())
            .unwrap_or("onedrive");
        let mut user_wide = wide_null(user);

        // SAFETY: `target`, `user_wide`, and `json` outlive the synchronous `CredWriteW` call.
        let cred = CREDENTIALW {
            Flags: Default::default(),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            Comment: PWSTR::null(),
            LastWritten: Default::default(),
            CredentialBlobSize: json.len() as u32,
            CredentialBlob: json.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: PWSTR(user_wide.as_mut_ptr()),
        };
        unsafe { CredWriteW(&cred, 0) }
            .map_err(|e| format!("Windows Credential Manager write failed: {e}"))
    }

    pub fn load() -> Option<StoredTokens> {
        let target = wide_null(TARGET_NAME);
        let mut cred_ptr: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `CredReadW` allocates `*mut CREDENTIALW` which we always free with `CredFree`.
        let ok = unsafe {
            CredReadW(
                windows::core::PCWSTR(target.as_ptr()),
                CRED_TYPE_GENERIC,
                None,
                &mut cred_ptr,
            )
        };
        if ok.is_err() || cred_ptr.is_null() {
            return None;
        }
        let result = unsafe {
            let cred = &*cred_ptr;
            if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                None
            } else {
                let slice = std::slice::from_raw_parts(
                    cred.CredentialBlob,
                    cred.CredentialBlobSize as usize,
                );
                serde_json::from_slice::<StoredTokens>(slice).ok()
            }
        };
        unsafe { CredFree(cred_ptr as *const _) };
        result
    }

    pub fn clear() {
        let target = wide_null(TARGET_NAME);
        // SAFETY: `target` is null-terminated; missing entry is an expected no-op.
        let _ = unsafe {
            CredDeleteW(
                windows::core::PCWSTR(target.as_ptr()),
                CRED_TYPE_GENERIC,
                None,
            )
        };
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::StoredTokens;
    use std::io::Write;
    use std::process::{Command, Stdio};

    const SERVICE: &str = "luminous-onedrive";
    const ACCOUNT: &str = "default";

    pub fn save(tokens: &StoredTokens) -> Result<(), String> {
        let json = serde_json::to_string(tokens).map_err(|e| format!("Serialize tokens: {e}"))?;
        let mut child = Command::new("secret-tool")
            .args([
                "store",
                "--label=Luminous OneDrive",
                "service",
                SERVICE,
                "account",
                ACCOUNT,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to invoke secret-tool: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(json.as_bytes())
                .map_err(|e| format!("Failed to write secret-tool stdin: {e}"))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("secret-tool wait failed: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("secret-tool store failed: {err}"));
        }
        Ok(())
    }

    pub fn load() -> Option<StoredTokens> {
        let output = Command::new("secret-tool")
            .args(["lookup", "service", SERVICE, "account", ACCOUNT])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        serde_json::from_slice::<StoredTokens>(&output.stdout).ok()
    }

    pub fn clear() {
        let _ = Command::new("secret-tool")
            .args(["clear", "service", SERVICE, "account", ACCOUNT])
            .status();
    }
}

/// Holds the sign-in for this run only: the store for test runs, and for platforms with no
/// credential store.
mod memory {
    use super::StoredTokens;
    use parking_lot::Mutex;

    static TOKENS: Mutex<Option<StoredTokens>> = Mutex::new(None);

    pub fn save(tokens: &StoredTokens) -> Result<(), String> {
        *TOKENS.lock() = Some(tokens.clone());
        Ok(())
    }

    pub fn load() -> Option<StoredTokens> {
        TOKENS.lock().clone()
    }

    pub fn clear() {
        *TOKENS.lock() = None;
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
use memory as platform;

// A test run must never read, replace or delete the sign-in saved on this computer.

pub fn save(tokens: &StoredTokens) -> Result<(), String> {
    if crate::test_guard::is_test_mode() {
        return memory::save(tokens);
    }
    platform::save(tokens)
}

pub fn load() -> Option<StoredTokens> {
    if crate::test_guard::is_test_mode() {
        return memory::load();
    }
    platform::load()
}

pub fn clear() {
    if crate::test_guard::is_test_mode() {
        return memory::clear();
    }
    platform::clear()
}
