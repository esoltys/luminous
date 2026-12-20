//! Read-only summary and dismissal flag for the second-PC OneDrive library
//! sync setup walkthrough (#2971).

use super::device_id;
use super::sources::{list_suggested_folders, SyncedFolderSuggestion};
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// `app_state` key storing whether the user dismissed or finished the sync
/// setup walkthrough. Setting it never disables sync.
pub const KEY_WALKTHROUGH_DISMISSED: &str = "onedrive_sync_walkthrough_dismissed";

/// A synced WebDAV or OpenSubsonic server that still needs a local password
/// before it can connect on this PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerNeedingPassword {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub url: String,
    pub username: Option<String>,
}

/// Snapshot consumed by the OneDrive library sync setup walkthrough so the UI
/// does not assemble counts across multiple IPC calls or duplicate remote
/// detection logic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSetupSummary {
    pub has_other_device_data: bool,
    pub playlists_count: usize,
    pub stations_count: usize,
    pub pins_count: usize,
    pub suggested_folders: Vec<SyncedFolderSuggestion>,
    pub servers_needing_password: Vec<ServerNeedingPassword>,
    pub waiting_songs_count: usize,
    pub walkthrough_dismissed: bool,
}

/// Reads the current walkthrough summary from SQLite.
pub fn read_setup_summary(conn: &Connection) -> Result<SyncSetupSummary> {
    let self_device = device_id(conn)?.0;
    let has_remote_seen_file: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_onedrive_seen_files WHERE device_id != ?1)",
            params![self_device],
            |r| r.get(0),
        )
        .unwrap_or(false);

    let playlists_count = count_syncable_playlists(conn)?;
    let stations_count: usize = conn
        .query_row("SELECT COUNT(*) FROM radio_saved", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as usize;
    let pins_count: usize = conn
        .query_row("SELECT COUNT(*) FROM pinned_items", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as usize;

    let suggested_folders = list_suggested_folders(conn)?;
    let servers_needing_password = list_servers_needing_password(conn)?;
    let waiting_songs_count = count_waiting_song_keys(conn)?;

    let has_other_device_data = has_remote_seen_file
        || !suggested_folders.is_empty()
        || !servers_needing_password.is_empty()
        || waiting_songs_count > 0;

    let walkthrough_dismissed = is_walkthrough_dismissed(conn);

    Ok(SyncSetupSummary {
        has_other_device_data,
        playlists_count,
        stations_count,
        pins_count,
        suggested_folders,
        servers_needing_password,
        waiting_songs_count,
        walkthrough_dismissed,
    })
}

/// Persists whether the user dismissed or completed the sync setup walkthrough.
pub fn set_walkthrough_dismissed(conn: &Connection, dismissed: bool) -> Result<()> {
    let value = if dismissed { "true" } else { "false" };
    conn.execute(
        "INSERT INTO app_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![KEY_WALKTHROUGH_DISMISSED, value],
    )?;
    Ok(())
}

/// Returns whether the sync setup walkthrough has been dismissed on this PC.
pub fn is_walkthrough_dismissed(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = ?1",
        params![KEY_WALKTHROUGH_DISMISSED],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .is_some_and(|v| v == "true")
}

fn count_syncable_playlists(conn: &Connection) -> Result<usize> {
    let mut stmt =
        conn.prepare("SELECT name, dynamic_enabled, COALESCE(is_system, 0) FROM playlists")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, bool>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })?;
    let mut count = 0usize;
    for row in rows {
        let (name, dynamic_enabled, is_system) = row?;
        if crate::models::Playlist::is_syncable_row(&name, dynamic_enabled, is_system) {
            count += 1;
        }
    }
    Ok(count)
}

fn list_servers_needing_password(conn: &Connection) -> Result<Vec<ServerNeedingPassword>> {
    let mut out = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, name, url, username
             FROM webdav_servers
             WHERE username IS NOT NULL
               AND TRIM(username) != ''
               AND (password IS NULL OR password = '')
             ORDER BY LOWER(name), id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ServerNeedingPassword {
                id: r.get(0)?,
                kind: "webdav".to_string(),
                name: r.get(1)?,
                url: r.get(2)?,
                username: r.get(3)?,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT id, name, url, username
             FROM subsonic_servers
             WHERE password IS NULL OR password = ''
             ORDER BY LOWER(name), id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ServerNeedingPassword {
                id: r.get(0)?,
                kind: "subsonic".to_string(),
                name: r.get(1)?,
                url: r.get(2)?,
                username: r.get(3)?,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
    }
    Ok(out)
}

fn count_waiting_song_keys(conn: &Connection) -> Result<usize> {
    let mut keys = BTreeSet::new();
    {
        let mut stmt = conn.prepare("SELECT DISTINCT sync_key FROM sync_unapplied_changes")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for row in rows {
            keys.insert(row?);
        }
    }
    {
        let mut stmt = conn.prepare("SELECT song_keys_json FROM sync_unapplied_playlist_songs")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for row in rows {
            if let Ok(list) = serde_json::from_str::<Vec<String>>(&row?) {
                for key in list {
                    keys.insert(key);
                }
            }
        }
    }
    Ok(keys.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(
            "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE directories (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path TEXT UNIQUE NOT NULL,
                 nickname TEXT,
                 icon TEXT,
                 color TEXT
             );
             CREATE TABLE sync_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE sync_onedrive_seen_files (
                 device_id TEXT NOT NULL,
                 file_name TEXT NOT NULL,
                 etag TEXT,
                 seen_at INTEGER NOT NULL,
                 PRIMARY KEY (device_id, file_name)
             );
             CREATE TABLE playlists (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 dynamic_enabled BOOLEAN NOT NULL DEFAULT 0,
                 is_system INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE radio_saved (
                 stationuuid TEXT PRIMARY KEY,
                 saved_at INTEGER NOT NULL,
                 name TEXT NOT NULL,
                 url TEXT NOT NULL
             );
             CREATE TABLE pinned_items (
                 item_type TEXT NOT NULL,
                 ref_key TEXT NOT NULL,
                 position INTEGER NOT NULL DEFAULT 0,
                 pinned_at INTEGER NOT NULL,
                 PRIMARY KEY (item_type, ref_key)
             );
             CREATE TABLE sync_suggested_folders (
                 source_key TEXT PRIMARY KEY,
                 path TEXT NOT NULL,
                 origin_device_name TEXT,
                 nickname TEXT,
                 icon TEXT,
                 color TEXT,
                 updated_at INTEGER NOT NULL DEFAULT 0,
                 dismissed INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE webdav_servers (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 url TEXT NOT NULL,
                 username TEXT,
                 password TEXT,
                 remote_path TEXT NOT NULL DEFAULT '/',
                 enabled INTEGER NOT NULL DEFAULT 1,
                 auto_sync_enabled INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE subsonic_servers (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 url TEXT NOT NULL,
                 username TEXT,
                 password TEXT,
                 enabled INTEGER NOT NULL DEFAULT 1,
                 auto_sync_enabled INTEGER NOT NULL DEFAULT 0,
                 auth_mode TEXT NOT NULL DEFAULT 'token'
             );
             CREATE TABLE sync_unapplied_changes (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 sync_key TEXT NOT NULL,
                 change_kind TEXT NOT NULL,
                 payload_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE sync_unapplied_playlist_songs (
                 playlist_sync_id TEXT PRIMARY KEY,
                 song_keys_json TEXT NOT NULL,
                 updated_at INTEGER NOT NULL
             );",
        )
        .expect("schema");
        conn
    }

    #[test]
    fn empty_db_reports_no_other_device_data() {
        let conn = test_conn();
        let summary = read_setup_summary(&conn).expect("summary");
        assert!(!summary.has_other_device_data);
        assert_eq!(summary.stations_count, 0);
        assert_eq!(summary.pins_count, 0);
        assert!(summary.suggested_folders.is_empty());
        assert!(summary.servers_needing_password.is_empty());
        assert_eq!(summary.waiting_songs_count, 0);
        assert!(!summary.walkthrough_dismissed);
    }

    #[test]
    fn seen_file_from_self_does_not_trigger_other_device_data() {
        let conn = test_conn();
        let self_id = device_id(&conn).expect("device_id").0;
        conn.execute(
            "INSERT INTO sync_onedrive_seen_files (device_id, file_name, etag, seen_at)
             VALUES (?1, 'self.json', 'e1', 1)",
            params![self_id],
        )
        .unwrap();
        let summary = read_setup_summary(&conn).expect("summary");
        assert!(!summary.has_other_device_data);
    }

    #[test]
    fn collects_remote_counts_folders_servers_and_deduped_waiting_keys() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO sync_onedrive_seen_files (device_id, file_name, etag, seen_at)
             VALUES ('other-pc', 'other.json', 'e2', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlists (name, dynamic_enabled, is_system) VALUES ('Road Trip', 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlists (name, dynamic_enabled, is_system) VALUES ('System Auto', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO radio_saved (stationuuid, saved_at, name, url)
             VALUES ('st-1', 1, 'Jazz FM', 'https://example.com/jazz')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO pinned_items (item_type, ref_key, position, pinned_at)
             VALUES ('playlist', 'pl-1', 0, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_suggested_folders (source_key, path, origin_device_name, updated_at, dismissed)
             VALUES ('loc:1', 'D:\\Music', 'Desktop', 1, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO webdav_servers (name, url, username, password, remote_path, enabled, auto_sync_enabled)
             VALUES ('NAS', 'https://nas.local', 'eric', NULL, '/', 1, 0),
                    ('Anon', 'https://anon.local', '', NULL, '/', 1, 1),
                    ('Ready', 'https://ready.local', 'eric', 'secret', '/', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO subsonic_servers (name, url, username, password, enabled, auto_sync_enabled, auth_mode)
             VALUES ('Navidrome', 'https://navi.local', 'eric', '', 1, 0, 'token'),
                    ('ReadySub', 'https://rsub.local', 'eric', 'secret', 1, 1, 'token')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_unapplied_changes (sync_key, change_kind, payload_json, updated_at)
             VALUES ('aud:k1', 'rating', '{}', 1), ('aud:k2', 'play', '{}', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_unapplied_playlist_songs (playlist_sync_id, song_keys_json, updated_at)
             VALUES ('pl-1', '[\"aud:k1\",\"aud:k3\"]', 1)",
            [],
        )
        .unwrap();

        let summary = read_setup_summary(&conn).expect("summary");
        assert!(summary.has_other_device_data);
        assert_eq!(summary.playlists_count, 1);
        assert_eq!(summary.stations_count, 1);
        assert_eq!(summary.pins_count, 1);
        assert_eq!(summary.suggested_folders.len(), 1);
        assert_eq!(summary.suggested_folders[0].path, "D:\\Music");
        assert_eq!(summary.servers_needing_password.len(), 2);
        assert_eq!(summary.servers_needing_password[0].kind, "webdav");
        assert_eq!(summary.servers_needing_password[0].name, "NAS");
        assert_eq!(summary.servers_needing_password[1].kind, "subsonic");
        assert_eq!(summary.servers_needing_password[1].name, "Navidrome");
        assert_eq!(summary.waiting_songs_count, 3);
    }

    #[test]
    fn dismissal_flag_round_trips() {
        let conn = test_conn();
        assert!(!is_walkthrough_dismissed(&conn));
        set_walkthrough_dismissed(&conn, true).unwrap();
        assert!(is_walkthrough_dismissed(&conn));
        set_walkthrough_dismissed(&conn, false).unwrap();
        assert!(!is_walkthrough_dismissed(&conn));
    }
}
