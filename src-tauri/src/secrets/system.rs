//! The operating system's credential store, as a [`SecretStore`](super::SecretStore).

pub(super) use platform::open;

#[cfg(windows)]
mod platform {
    use super::super::SecretStore;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    /// Windows Credential Manager, under generic credentials.
    pub(crate) struct CredentialManager;

    pub(crate) fn open() -> Option<CredentialManager> {
        Some(CredentialManager)
    }

    fn target(account: &str) -> Vec<u16> {
        format!("LuminousMusicPlayer/{account}")
            .encode_utf16()
            .chain(Some(0))
            .collect()
    }

    impl SecretStore for CredentialManager {
        fn get(&self, account: &str) -> Result<Option<String>, String> {
            let target = target(account);
            let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `target` is null-terminated; `cred` is only read after
            // success and is freed with `CredFree`.
            let read = unsafe {
                CredReadW(
                    windows::core::PCWSTR(target.as_ptr()),
                    CRED_TYPE_GENERIC,
                    None,
                    &mut cred,
                )
            };
            if let Err(e) = read {
                return if e.code() == ERROR_NOT_FOUND.to_hresult() {
                    Ok(None)
                } else {
                    Err(e.to_string())
                };
            }
            // SAFETY: a successful read returns a valid credential whose blob
            // is `CredentialBlobSize` bytes long.
            let value = unsafe {
                let blob = (*cred).CredentialBlob;
                let bytes = if blob.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(blob, (*cred).CredentialBlobSize as usize).to_vec()
                };
                CredFree(cred as *const _);
                String::from_utf8(bytes)
            };
            value.map(Some).map_err(|e| e.to_string())
        }

        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            let mut target = target(account);
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: PWSTR(target.as_mut_ptr()),
                CredentialBlobSize: value.len() as u32,
                CredentialBlob: value.as_ptr() as *mut u8,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            // SAFETY: `target` and `value` outlive the synchronous call, which
            // doesn't write through either pointer.
            unsafe { CredWriteW(&cred, 0) }.map_err(|e| e.to_string())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            let target = target(account);
            // SAFETY: `target` is null-terminated.
            let deleted = unsafe {
                CredDeleteW(
                    windows::core::PCWSTR(target.as_ptr()),
                    CRED_TYPE_GENERIC,
                    None,
                )
            };
            match deleted {
                Err(e) if e.code() != ERROR_NOT_FOUND.to_hresult() => Err(e.to_string()),
                _ => Ok(()),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::super::SecretStore;
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Long enough to type a password into a keyring unlock prompt.
    const TIMEOUT: Duration = Duration::from_secs(60);

    enum Request {
        Get(String),
        Set(String, String),
        Delete(String),
    }

    type Reply = Result<Option<String>, String>;

    /// The Secret Service (the secret portal inside Flatpak).
    ///
    /// Its client is async while callers hold a database connection on
    /// arbitrary threads, some inside a Tokio runtime, so one thread with its
    /// own runtime serves every request.
    pub(crate) struct SecretService {
        requests: mpsc::Sender<(Request, mpsc::Sender<Reply>)>,
    }

    pub(crate) fn open() -> Option<SecretService> {
        let (requests, inbox) = mpsc::channel::<(Request, mpsc::Sender<Reply>)>();
        std::thread::Builder::new()
            .name("secret-service".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(e) => {
                        log::warn!("Couldn't start the credential store thread: {e}");
                        return;
                    }
                };
                for (request, reply) in inbox {
                    let _ = reply.send(runtime.block_on(serve(request)));
                }
            })
            .ok()?;
        Some(SecretService { requests })
    }

    /// Looking for an entry works on a locked keyring, so the unlock prompt
    /// only appears when there is something to read, change or save.
    async fn serve(request: Request) -> Reply {
        let keyring = oo7::Keyring::new().await.map_err(text)?;
        let (Request::Get(account) | Request::Set(account, _) | Request::Delete(account)) =
            &request;
        let attributes = HashMap::from([
            ("application".to_string(), "luminous".to_string()),
            ("account".to_string(), account.clone()),
        ]);
        let found = keyring.search_items(&attributes).await.map_err(text)?;
        if found.is_empty() && !matches!(request, Request::Set(..)) {
            return Ok(None);
        }
        keyring.unlock().await.map_err(text)?;
        match &request {
            Request::Get(_) => {
                // Searched again: an item found while locked stays locked.
                let found = keyring.search_items(&attributes).await.map_err(text)?;
                let Some(item) = found.first() else {
                    return Ok(None);
                };
                let secret = item.secret().await.map_err(text)?;
                String::from_utf8(secret.as_bytes().to_vec())
                    .map(Some)
                    .map_err(text)
            }
            Request::Set(_, value) => keyring
                .create_item("Luminous saved sign-in", &attributes, value.as_str(), true)
                .await
                .map(|()| None)
                .map_err(text),
            Request::Delete(_) => keyring
                .delete(&attributes)
                .await
                .map(|()| None)
                .map_err(text),
        }
    }

    fn text(e: impl std::fmt::Display) -> String {
        e.to_string()
    }

    impl SecretService {
        fn ask(&self, request: Request) -> Reply {
            let (reply, answer) = mpsc::channel();
            self.requests
                .send((request, reply))
                .map_err(|_| "the credential store thread stopped".to_string())?;
            answer
                .recv_timeout(TIMEOUT)
                .map_err(|_| "the credential store didn't answer".to_string())?
        }
    }

    impl SecretStore for SecretService {
        fn get(&self, account: &str) -> Result<Option<String>, String> {
            self.ask(Request::Get(account.to_string()))
        }

        fn set(&self, account: &str, value: &str) -> Result<(), String> {
            self.ask(Request::Set(account.to_string(), value.to_string()))
                .map(|_| ())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.ask(Request::Delete(account.to_string())).map(|_| ())
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::super::SecretStore;

    /// No credential store on this platform: secrets stay in the database.
    pub(crate) struct Unsupported;

    pub(crate) fn open() -> Option<Unsupported> {
        None
    }

    impl SecretStore for Unsupported {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            Ok(None)
        }

        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Err("unsupported".into())
        }

        fn delete(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
}
