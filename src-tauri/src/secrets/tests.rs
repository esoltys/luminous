use super::*;

#[derive(Default)]
struct MemoryStore {
    entries: Mutex<HashMap<String, String>>,
    broken: std::sync::atomic::AtomicBool,
}

impl MemoryStore {
    fn check(&self) -> Result<(), String> {
        if self.broken.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("locked".into());
        }
        Ok(())
    }

    fn values(&self) -> Vec<String> {
        let mut values: Vec<_> = self.entries.lock().values().cloned().collect();
        values.sort();
        values
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        self.check()?;
        Ok(self.entries.lock().get(account).cloned())
    }

    fn set(&self, account: &str, value: &str) -> Result<(), String> {
        self.check()?;
        self.entries
            .lock()
            .insert(account.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.check()?;
        self.entries.lock().remove(account);
        Ok(())
    }
}

fn vault<'a>(store: &'a MemoryStore, profile: &str) -> Vault<'a> {
    Vault {
        store: Some(store),
        profile: profile.to_string(),
    }
}

fn conn() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT);
         CREATE TABLE webdav_servers (id INTEGER PRIMARY KEY, url TEXT, password TEXT);
         CREATE TABLE subsonic_servers (id INTEGER PRIMARY KEY, url TEXT, password TEXT);
         INSERT INTO webdav_servers VALUES (1, 'https://dav.example.com/', 'dav-pass');
         INSERT INTO subsonic_servers VALUES (1, 'https://sub.example.com', 'sub-pass');
         INSERT INTO app_state VALUES ('lastfm_session_key', 'session');",
    )
    .unwrap();
    conn
}

#[test]
fn migration_moves_everything_out_of_the_database() {
    let (conn, store) = (conn(), MemoryStore::default());
    let v = vault(&store, "a");
    assert_eq!(v.migrate(&conn).unwrap(), 3);
    for secret in all_secrets(&conn).unwrap() {
        assert_eq!(column(&conn, secret), None);
    }
    assert_eq!(
        v.read(&conn, Secret::WebDavPassword(1)).as_deref(),
        Some("dav-pass")
    );
    assert_eq!(
        v.read(&conn, Secret::LastfmSessionKey).as_deref(),
        Some("session")
    );
    assert_eq!(v.migrate(&conn).unwrap(), 0);
}

#[test]
fn an_unreachable_store_leaves_secrets_in_the_database() {
    let (conn, store) = (conn(), MemoryStore::default());
    store
        .broken
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let v = vault(&store, "a");
    assert_eq!(v.migrate(&conn).unwrap(), 0);
    v.write(&conn, Secret::FanartApiKey, Some("key")).unwrap();
    assert_eq!(v.read(&conn, Secret::FanartApiKey).as_deref(), Some("key"));
    assert_eq!(
        column(&conn, Secret::SubsonicSecret(1)).as_deref(),
        Some("sub-pass")
    );
}

#[test]
fn another_profile_cannot_see_or_change_entries() {
    let (conn, store) = (conn(), MemoryStore::default());
    vault(&store, "a").migrate(&conn).unwrap();
    let other = vault(&store, "b");
    assert_eq!(other.read(&conn, Secret::SubsonicSecret(1)), None);
    other.write(&conn, Secret::SubsonicSecret(1), None).unwrap();
    assert!(store.values().contains(&"sub-pass".to_string()));
}

#[test]
fn a_changed_url_without_a_save_does_not_receive_the_password() {
    let (conn, store) = (conn(), MemoryStore::default());
    let v = vault(&store, "a");
    v.migrate(&conn).unwrap();
    conn.execute("UPDATE subsonic_servers SET url = 'https://other'", [])
        .unwrap();
    assert_eq!(v.read(&conn, Secret::SubsonicSecret(1)), None);
}

#[test]
fn saving_a_server_carries_its_password_to_the_new_url() {
    let (conn, store) = (conn(), MemoryStore::default());
    let v = vault(&store, "a");
    v.migrate(&conn).unwrap();
    let secret = Secret::WebDavPassword(1);
    v.update_row(&conn, secret, None, || {
        conn.execute("UPDATE webdav_servers SET url = 'https://new'", [])
    })
    .unwrap();
    assert_eq!(v.read(&conn, secret).as_deref(), Some("dav-pass"));
    assert_eq!(store.values(), ["dav-pass", "session", "sub-pass"]);

    v.update_row(&conn, secret, Some(""), || Ok::<_, rusqlite::Error>(()))
        .unwrap();
    assert_eq!(v.read(&conn, secret), None);
}

#[test]
fn deleting_a_server_forgets_its_password() {
    let (conn, store) = (conn(), MemoryStore::default());
    let v = vault(&store, "a");
    v.migrate(&conn).unwrap();
    v.delete_row(&conn, Secret::SubsonicSecret(1), || {
        conn.execute("DELETE FROM subsonic_servers", [])
    })
    .unwrap();
    assert_eq!(store.values(), ["dav-pass", "session"]);
}

#[test]
fn a_stripped_and_scrubbed_copy_holds_no_secret_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy.db");
    {
        let file = Connection::open(&path).unwrap();
        file.execute_batch(
            "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE webdav_servers (id INTEGER PRIMARY KEY, url TEXT, password TEXT);
             CREATE TABLE subsonic_servers (id INTEGER PRIMARY KEY, url TEXT, password TEXT);
             INSERT INTO webdav_servers VALUES (1, 'https://d', 'NEEDLE-ONE');
             INSERT INTO app_state VALUES ('fanart_api_key', 'NEEDLE-TWO');",
        )
        .unwrap();
        strip(&file).unwrap();
    }
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(6).any(|w| w == b"NEEDLE"));
}

#[test]
fn a_restore_keeps_database_secrets_only_for_the_same_server() {
    let before = conn();
    let held = hold_database_secrets(&before);
    let restored = conn();
    restored
        .execute_batch(
            "DELETE FROM app_state;
             UPDATE webdav_servers SET password = NULL;
             UPDATE subsonic_servers SET password = NULL, url = 'https://elsewhere';",
        )
        .unwrap();
    restore_database_secrets(&restored, held);
    assert_eq!(
        column(&restored, Secret::WebDavPassword(1)).as_deref(),
        Some("dav-pass")
    );
    assert_eq!(column(&restored, Secret::SubsonicSecret(1)), None);
    assert_eq!(
        column(&restored, Secret::LastfmSessionKey).as_deref(),
        Some("session")
    );
}
