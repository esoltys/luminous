//! Saved passwords, API keys and sign-ins (#3406).
//!
//! Each [`Secret`] lives in the operating system's credential store (Windows
//! Credential Manager or the Linux Secret Service), not in the database. Its old
//! database column (or `app_state` row) stays as the fallback for a machine
//! without a working store, and as the place an older database still holds it,
//! so a non-empty column always wins over the store: [`write`] empties it
//! whenever the store has taken the value.
//!
//! Callers never see where a value is. They read and write it by name, and save
//! or delete a server row through [`update_row`] / [`delete_row`] so its secret
//! follows it.
//!
//! Store entries are specific to the database file, so a copied or throwaway
//! profile can't read or overwrite another profile's sign-ins, and a server's
//! entry is also specific to its URL, so a restored database can't send a saved
//! password somewhere else.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

mod system;

/// One saved secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    ListenBrainzToken,
    LastfmSessionKey,
    LastfmApiKey,
    LastfmApiSecret,
    FanartApiKey,
    /// The password of the `webdav_servers` row with this id.
    WebDavPassword(i64),
    /// The password or API key of the `subsonic_servers` row with this id.
    SubsonicSecret(i64),
}

const APP_STATE_SECRETS: [Secret; 5] = [
    Secret::ListenBrainzToken,
    Secret::LastfmSessionKey,
    Secret::LastfmApiKey,
    Secret::LastfmApiSecret,
    Secret::FanartApiKey,
];

impl Secret {
    fn app_state_key(self) -> Option<&'static str> {
        match self {
            Secret::ListenBrainzToken => Some("listenbrainz_token"),
            Secret::LastfmSessionKey => Some("lastfm_session_key"),
            Secret::LastfmApiKey => Some("lastfm_api_key"),
            Secret::LastfmApiSecret => Some("lastfm_api_secret"),
            Secret::FanartApiKey => Some("fanart_api_key"),
            Secret::WebDavPassword(_) | Secret::SubsonicSecret(_) => None,
        }
    }

    /// `(table, id)` for a server secret.
    fn server_row(self) -> Option<(&'static str, i64)> {
        match self {
            Secret::WebDavPassword(id) => Some(("webdav_servers", id)),
            Secret::SubsonicSecret(id) => Some(("subsonic_servers", id)),
            _ => None,
        }
    }
}

/// A place that keeps secrets outside the database.
trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, String>;
    fn set(&self, account: &str, value: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// Remembers what the wrapped store answered, so opening each song of a server
/// doesn't go back to the OS. Failures aren't remembered.
struct Cached<S> {
    inner: S,
    seen: Mutex<HashMap<String, Option<String>>>,
}

impl<S> Cached<S> {
    fn new(inner: S) -> Self {
        Self {
            inner,
            seen: Mutex::new(HashMap::new()),
        }
    }
}

impl<S: SecretStore> SecretStore for Cached<S> {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        if let Some(hit) = self.seen.lock().get(account) {
            return Ok(hit.clone());
        }
        let value = self.inner.get(account)?;
        self.seen.lock().insert(account.to_string(), value.clone());
        Ok(value)
    }

    fn set(&self, account: &str, value: &str) -> Result<(), String> {
        self.seen.lock().remove(account);
        self.inner.set(account, value)
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.seen.lock().remove(account);
        self.inner.delete(account)
    }
}

static DATABASE_ONLY: AtomicBool = AtomicBool::new(false);

/// Keeps secrets in the database for the rest of the run. For a portable
/// install, whose sign-ins travel with its folder and which leaves nothing
/// behind on the computers it visits. Call before anything reads a secret.
pub fn keep_in_database() {
    DATABASE_ONLY.store(true, Ordering::Relaxed);
}

fn system_store() -> Option<&'static dyn SecretStore> {
    // Unit tests never touch the developer's real credential store.
    if cfg!(test) || DATABASE_ONLY.load(Ordering::Relaxed) {
        return None;
    }
    static STORE: OnceLock<Option<Box<dyn SecretStore>>> = OnceLock::new();
    STORE
        .get_or_init(|| system::open().map(|s| Box::new(Cached::new(s)) as Box<dyn SecretStore>))
        .as_deref()
}

/// The store-backed implementation behind the module's functions, split out so
/// tests can supply their own store.
struct Vault<'a> {
    store: Option<&'a dyn SecretStore>,
    /// Prefix that keeps this database's entries apart from any other's.
    profile: String,
}

impl Vault<'_> {
    fn system(conn: &Connection) -> Vault<'static> {
        // An in-memory database has no identity to file entries under.
        let path = conn.path().unwrap_or_default();
        Vault {
            store: system_store().filter(|_| !path.is_empty()),
            profile: profile_id(path),
        }
    }

    /// The store entry name for `secret`, or `None` when its server row is gone.
    fn account(&self, conn: &Connection, secret: Secret) -> Option<String> {
        if let Some(key) = secret.app_state_key() {
            return Some(format!("{}/{key}", self.profile));
        }
        let (table, id) = secret.server_row()?;
        let url: String = conn
            .query_row(
                &format!("SELECT url FROM {table} WHERE id = ?1"),
                params![id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()?;
        let url = url.trim().trim_end_matches('/').to_lowercase();
        Some(format!("{}/{table}/{id}/{url}", self.profile))
    }

    fn read(&self, conn: &Connection, secret: Secret) -> Option<String> {
        if let Some(value) = column(conn, secret) {
            return Some(value);
        }
        let account = self.account(conn, secret)?;
        match self.store?.get(&account) {
            Ok(value) => value,
            Err(e) => {
                log::warn!("Couldn't read {secret:?} from the credential store: {e}");
                None
            }
        }
    }

    fn write(
        &self,
        conn: &Connection,
        secret: Secret,
        value: Option<&str>,
    ) -> rusqlite::Result<()> {
        let Some(account) = self.account(conn, secret) else {
            return Ok(());
        };
        let value = value.filter(|v| !v.is_empty());
        let stored = match (self.store, value) {
            (Some(store), Some(value)) => {
                // Only trust the store once it hands the same value back.
                let result = store
                    .set(&account, value)
                    .and_then(|()| store.get(&account))
                    .and_then(|got| {
                        (got.as_deref() == Some(value))
                            .then_some(())
                            .ok_or_else(|| "the saved value didn't read back".to_string())
                    });
                if let Err(e) = &result {
                    log::warn!("Keeping {secret:?} in the database: {e}");
                    let _ = store.delete(&account);
                }
                result.is_ok()
            }
            (Some(store), None) => {
                if let Err(e) = store.delete(&account) {
                    log::warn!("Couldn't remove {secret:?} from the credential store: {e}");
                }
                true
            }
            (None, _) => false,
        };
        set_column(conn, secret, value.filter(|_| !stored))
    }

    fn update_row<T, E: From<rusqlite::Error>>(
        &self,
        conn: &Connection,
        secret: Secret,
        replacement: Option<&str>,
        update: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let old_account = self.account(conn, secret);
        let carried = self.read(conn, secret);
        let result = update()?;
        // With nothing to save (none was saved, or the store couldn't be
        // asked) every entry is left alone rather than cleared.
        let Some(value) = replacement.map(str::to_string).or(carried) else {
            return Ok(result);
        };
        self.write(conn, secret, Some(&value))?;
        if let (Some(store), Some(old)) = (self.store, old_account) {
            if self.account(conn, secret).as_ref() != Some(&old) {
                let _ = store.delete(&old);
            }
        }
        Ok(result)
    }

    fn delete_row<T, E>(
        &self,
        conn: &Connection,
        secret: Secret,
        delete: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let account = self.account(conn, secret);
        let result = delete()?;
        if let (Some(store), Some(account)) = (self.store, account) {
            if let Err(e) = store.delete(&account) {
                log::warn!("Couldn't remove {secret:?} from the credential store: {e}");
            }
        }
        Ok(result)
    }

    /// Moves every secret still in the database into the store, returning how
    /// many moved.
    fn migrate(&self, conn: &Connection) -> rusqlite::Result<usize> {
        if self.store.is_none() {
            return Ok(0);
        }
        let mut moved = 0;
        for secret in all_secrets(conn)? {
            if let Some(value) = column(conn, secret) {
                self.write(conn, secret, Some(&value))?;
                if column(conn, secret).is_none() {
                    moved += 1;
                }
            }
        }
        Ok(moved)
    }
}

fn profile_id(db_path: &str) -> String {
    let path = if cfg!(windows) {
        db_path.to_lowercase()
    } else {
        db_path.to_string()
    };
    Sha256::digest(path.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The value the database itself holds, if any.
fn column(conn: &Connection, secret: Secret) -> Option<String> {
    let value: Option<Option<String>> = if let Some(key) = secret.app_state_key() {
        conn.query_row(
            "SELECT value FROM app_state WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
    } else {
        let (table, id) = secret.server_row()?;
        conn.query_row(
            &format!("SELECT password FROM {table} WHERE id = ?1"),
            params![id],
            |r| r.get(0),
        )
        .optional()
    }
    .ok()
    .flatten();
    value.flatten().filter(|v| !v.is_empty())
}

fn set_column(conn: &Connection, secret: Secret, value: Option<&str>) -> rusqlite::Result<()> {
    if let Some(key) = secret.app_state_key() {
        match value {
            Some(value) => conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?,
            None => conn.execute("DELETE FROM app_state WHERE key = ?1", params![key])?,
        };
    } else if let Some((table, id)) = secret.server_row() {
        conn.execute(
            &format!("UPDATE {table} SET password = ?1 WHERE id = ?2"),
            params![value, id],
        )?;
    }
    Ok(())
}

/// The app-wide secrets plus one for every saved server.
fn all_secrets(conn: &Connection) -> rusqlite::Result<Vec<Secret>> {
    let mut secrets = APP_STATE_SECRETS.to_vec();
    for (table, make) in [
        (
            "webdav_servers",
            Secret::WebDavPassword as fn(i64) -> Secret,
        ),
        ("subsonic_servers", Secret::SubsonicSecret),
    ] {
        let mut stmt = conn.prepare(&format!("SELECT id FROM {table}"))?;
        for id in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            secrets.push(make(id?));
        }
    }
    Ok(secrets)
}

/// The saved value of `secret`, or `None` when nothing is saved (or the
/// credential store can't be reached).
pub fn read(conn: &Connection, secret: Secret) -> Option<String> {
    Vault::system(conn).read(conn, secret)
}

/// Saves `value` as `secret`; `None` or an empty string forgets it. A store
/// failure isn't an error: the value then stays in the database.
pub fn write(conn: &Connection, secret: Secret, value: Option<&str>) -> rusqlite::Result<()> {
    Vault::system(conn).write(conn, secret, value)
}

/// Runs `update` on a server's row, then saves `replacement` as its secret, or
/// carries the previous one over when `None`, even if the URL changed.
/// `update` must not set the password column.
pub fn update_row<T, E: From<rusqlite::Error>>(
    conn: &Connection,
    secret: Secret,
    replacement: Option<&str>,
    update: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    Vault::system(conn).update_row(conn, secret, replacement, update)
}

/// Runs `delete` on a server's row, then forgets its secret.
pub fn delete_row<T, E>(
    conn: &Connection,
    secret: Secret,
    delete: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    Vault::system(conn).delete_row(conn, secret, delete)
}

const SCRUB_PENDING_KEY: &str = "secrets_scrub_pending";

/// Moves secrets an older version left in the database into the credential
/// store, then rewrites the database file so the old text doesn't linger in its
/// free pages. Returns whether anything moved (now or in an interrupted run).
/// Safe to run at every launch.
///
/// Must run before other threads or connections touch the database: migrating
/// a column isn't serialized against concurrent [`write`] calls, and [`scrub`]
/// needs exclusive access for `VACUUM` and `wal_checkpoint(TRUNCATE)`.
pub fn migrate(conn: &Connection) -> rusqlite::Result<bool> {
    let pending = |conn: &Connection| {
        conn.query_row(
            "SELECT 1 FROM app_state WHERE key = ?1",
            params![SCRUB_PENDING_KEY],
            |_| Ok(()),
        )
        .optional()
        .map(|found| found.is_some())
    };
    let vault = Vault::system(conn);
    let has_plaintext = vault.store.is_some()
        && all_secrets(conn)?
            .into_iter()
            .any(|s| column(conn, s).is_some());
    if has_plaintext {
        // Marked before anything moves, so a crash still gets the scrub.
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, '1')",
            params![SCRUB_PENDING_KEY],
        )?;
        let moved = vault.migrate(conn)?;
        log::info!("Moved {moved} saved sign-ins to the system credential store");
    }
    if !pending(conn)? {
        return Ok(false);
    }
    scrub(conn)?;
    conn.execute(
        "DELETE FROM app_state WHERE key = ?1",
        params![SCRUB_PENDING_KEY],
    )?;
    Ok(true)
}

/// Rewrites the database and empties its write-ahead log. Runs before
/// concurrent connections start so `VACUUM` doesn't hit lock contention and
/// `wal_checkpoint(TRUNCATE)` isn't silently skipped by an active snapshot.
fn scrub(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
}

/// Removes every secret from `conn`'s database without touching the credential
/// store: for a copy that is about to leave this machine.
pub fn strip(conn: &Connection) -> rusqlite::Result<()> {
    for secret in all_secrets(conn)? {
        set_column(conn, secret, None)?;
    }
    conn.execute_batch("VACUUM;")
}

/// The secrets held in this database itself (a machine without a store), kept
/// aside while a restored backup overwrites it.
pub struct DatabaseSecrets(Vec<(Secret, Option<String>, String)>);

pub fn hold_database_secrets(conn: &Connection) -> DatabaseSecrets {
    let held = all_secrets(conn)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| Some((s, server_url(conn, s), column(conn, s)?)))
        .collect();
    DatabaseSecrets(held)
}

/// Puts held secrets back wherever the restored database has none and the
/// server, if any, is still the same one.
pub fn restore_database_secrets(conn: &Connection, held: DatabaseSecrets) {
    for (secret, url, value) in held.0 {
        if column(conn, secret).is_none() && server_url(conn, secret) == url {
            if let Err(e) = set_column(conn, secret, Some(&value)) {
                log::warn!("Couldn't keep {secret:?} across the restore: {e}");
            }
        }
    }
}

fn server_url(conn: &Connection, secret: Secret) -> Option<String> {
    let (table, id) = secret.server_row()?;
    conn.query_row(
        &format!("SELECT url FROM {table} WHERE id = ?1"),
        params![id],
        |r| r.get(0),
    )
    .ok()
}

#[cfg(test)]
mod tests;
