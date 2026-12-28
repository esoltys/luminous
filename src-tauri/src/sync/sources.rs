//! Syncing music sources across PCs (#2968): WebDAV and Subsonic servers
//! (metadata only, never passwords), OneDrive source folders (matched with
//! canonical lowercase drive IDs), and local watched folders (stored strictly
//! as dismissible suggestions in `sync_suggested_folders`).

use super::{device_id, record_best_effort};
use crate::secrets::{self, Secret};
use anyhow::Result;
use luminous_remote::onedrive::normalize_drive_id;
use luminous_sync::{
    local_folder_source_key, onedrive_source_key, subsonic_source_key, webdav_source_key,
    LocalChange, MusicSourceSnapshot, SourceAppearance,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// A local music folder suggested by another PC via library sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncedFolderSuggestion {
    pub source_key: String,
    pub path: String,
    pub origin_device_name: Option<String>,
    pub nickname: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
}

fn origin_device_name(conn: &Connection) -> Option<String> {
    crate::onedrive::backup::read_machine_nickname(conn)
}

/// Applies a remote `SetMusicSource` change to SQLite.
///
/// - `WebDav` / `Subsonic`: upserts metadata only (never touches `password`);
///   `None` removes the matching server row.
/// - `OneDrive`: matches `drive_id` case-insensitively via
///   [`normalize_drive_id`]; `None` removes the matching folder row.
/// - `LocalFolder`: inserts/updates `sync_suggested_folders` (never
///   `directories`); `None` deletes only the suggestion and never removes a
///   locally watched directory.
pub fn apply_music_source(
    conn: &Connection,
    source_key: &str,
    source: Option<&MusicSourceSnapshot>,
) -> Result<bool> {
    let Some(snapshot) = source else {
        return remove_music_source(conn, source_key);
    };

    match snapshot {
        MusicSourceSnapshot::WebDav {
            name,
            url,
            username,
            remote_path,
            appearance,
        } => {
            let norm_path = if remote_path.trim().is_empty() {
                "/"
            } else {
                remote_path.trim()
            };
            let existing_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM webdav_servers
                     WHERE LOWER(RTRIM(TRIM(url), '/')) = LOWER(RTRIM(TRIM(?1), '/'))
                       AND CASE WHEN TRIM(remote_path) = '' THEN '/' ELSE TRIM(remote_path) END = ?2
                     LIMIT 1",
                    params![url, norm_path],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(id) = existing_id {
                conn.execute(
                    "UPDATE webdav_servers
                     SET name = ?1, username = ?2, remote_path = ?3,
                         nickname = ?4, icon = ?5, color = ?6
                     WHERE id = ?7",
                    params![
                        name,
                        username,
                        norm_path,
                        appearance.nickname,
                        appearance.icon,
                        appearance.color,
                        id
                    ],
                )?;
            } else {
                // Start with auto_sync_enabled = 0 when a username is present (needs a
                // local password before syncing) so the scheduler never fails repeatedly.
                let auto_sync = username.as_deref().map(str::trim).is_none_or(str::is_empty);
                conn.execute(
                    "INSERT INTO webdav_servers
                        (name, url, username, password, remote_path, enabled, auto_sync_enabled, nickname, icon, color)
                     VALUES (?1, ?2, ?3, NULL, ?4, 1, ?5, ?6, ?7, ?8)",
                    params![
                        name,
                        url.trim(),
                        username,
                        norm_path,
                        auto_sync,
                        appearance.nickname,
                        appearance.icon,
                        appearance.color
                    ],
                )?;
            }
            Ok(true)
        }
        MusicSourceSnapshot::Subsonic {
            name,
            url,
            username,
            auth_mode,
            appearance,
        } => {
            let existing_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM subsonic_servers
                     WHERE LOWER(RTRIM(TRIM(url), '/')) = LOWER(RTRIM(TRIM(?1), '/'))
                       AND TRIM(username) = TRIM(?2)
                     LIMIT 1",
                    params![url, username],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(id) = existing_id {
                conn.execute(
                    "UPDATE subsonic_servers
                     SET name = ?1, auth_mode = ?2,
                         nickname = ?3, icon = ?4, color = ?5
                     WHERE id = ?6",
                    params![
                        name,
                        auth_mode,
                        appearance.nickname,
                        appearance.icon,
                        appearance.color,
                        id
                    ],
                )?;
            } else {
                // Synced Subsonic servers always arrive without a password/API key;
                // keep auto_sync_enabled = 0 until the user enters one locally.
                conn.execute(
                    "INSERT INTO subsonic_servers
                        (name, url, username, password, enabled, auto_sync_enabled, nickname, icon, color, auth_mode)
                     VALUES (?1, ?2, ?3, NULL, 1, 0, ?4, ?5, ?6, ?7)",
                    params![
                        name,
                        url.trim(),
                        username.trim(),
                        appearance.nickname,
                        appearance.icon,
                        appearance.color,
                        auth_mode
                    ],
                )?;
            }
            Ok(true)
        }
        MusicSourceSnapshot::OneDrive {
            drive_id,
            item_id,
            name,
            path,
            appearance,
        } => {
            let canon_drive = normalize_drive_id(drive_id);
            let existing_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM onedrive_sources
                     WHERE LOWER(drive_id) = ?1 AND item_id = ?2
                     LIMIT 1",
                    params![canon_drive, item_id],
                    |row| row.get(0),
                )
                .optional()?;

            if let Some(id) = existing_id {
                conn.execute(
                    "UPDATE onedrive_sources
                     SET drive_id = ?1, name = ?2, path = ?3,
                         nickname = ?4, icon = ?5, color = ?6
                     WHERE id = ?7",
                    params![
                        canon_drive,
                        name,
                        path,
                        appearance.nickname,
                        appearance.icon,
                        appearance.color,
                        id
                    ],
                )?;
            } else {
                conn.execute(
                    "INSERT INTO onedrive_sources
                        (drive_id, item_id, name, path, nickname, icon, color)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        canon_drive,
                        item_id,
                        name,
                        path,
                        appearance.nickname,
                        appearance.icon,
                        appearance.color
                    ],
                )?;
            }
            Ok(true)
        }
        MusicSourceSnapshot::LocalFolder {
            path,
            origin_device_name,
            appearance,
        } => {
            conn.execute(
                "INSERT INTO sync_suggested_folders
                    (source_key, path, origin_device_name, nickname, icon, color, dismissed, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, strftime('%s', 'now'))
                 ON CONFLICT(source_key) DO UPDATE SET
                    path = excluded.path,
                    origin_device_name = excluded.origin_device_name,
                    nickname = excluded.nickname,
                    icon = excluded.icon,
                    color = excluded.color,
                    updated_at = excluded.updated_at",
                params![
                    source_key,
                    path,
                    origin_device_name,
                    appearance.nickname,
                    appearance.icon,
                    appearance.color
                ],
            )?;
            Ok(true)
        }
    }
}

fn remove_music_source(conn: &Connection, source_key: &str) -> Result<bool> {
    if let Some(rest) = source_key.strip_prefix("webdav:") {
        let Some((url, path)) = rest.split_once('|') else {
            return Ok(false);
        };
        let ids = conn
            .prepare(
                "SELECT id FROM webdav_servers
                 WHERE LOWER(RTRIM(TRIM(url), '/')) = ?1
                   AND CASE WHEN TRIM(remote_path) = '' THEN '/' ELSE TRIM(remote_path) END = ?2",
            )?
            .query_map(params![url, path], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for &id in &ids {
            secrets::delete_row(conn, Secret::WebDavPassword(id), || {
                conn.execute("DELETE FROM webdav_servers WHERE id = ?1", params![id])
            })?;
        }
        return Ok(!ids.is_empty());
    }

    if let Some(rest) = source_key.strip_prefix("subsonic:") {
        let Some((url, username)) = rest.split_once('|') else {
            return Ok(false);
        };
        let ids = conn
            .prepare(
                "SELECT id FROM subsonic_servers
                 WHERE LOWER(RTRIM(TRIM(url), '/')) = ?1 AND TRIM(username) = ?2",
            )?
            .query_map(params![url, username], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for &id in &ids {
            secrets::delete_row(conn, Secret::SubsonicSecret(id), || {
                conn.execute("DELETE FROM subsonic_servers WHERE id = ?1", params![id])
            })?;
        }
        return Ok(!ids.is_empty());
    }

    if let Some(rest) = source_key.strip_prefix("onedrive:") {
        let Some((drive_id, item_id)) = rest.split_once('/') else {
            return Ok(false);
        };
        let canon = normalize_drive_id(drive_id);
        let ids = conn
            .prepare("SELECT id FROM onedrive_sources WHERE LOWER(drive_id) = ?1 AND item_id = ?2")?
            .query_map(params![canon, item_id], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in &ids {
            crate::onedrive::music_source::remove_folder(conn, *id)?;
        }
        return Ok(!ids.is_empty());
    }

    if source_key.starts_with("local:") {
        // Removing a local folder on another PC only removes the suggestion;
        // it never removes an actively watched local directory.
        let n = conn.execute(
            "DELETE FROM sync_suggested_folders WHERE source_key = ?1",
            params![source_key],
        )?;
        return Ok(n > 0);
    }

    Ok(false)
}

/// Lists non-dismissed local folder suggestions received from other PCs,
/// excluding paths already watched on this PC.
pub fn list_suggested_folders(conn: &Connection) -> Result<Vec<SyncedFolderSuggestion>> {
    let mut stmt = conn.prepare(
        "SELECT s.source_key, s.path, s.origin_device_name, s.nickname, s.icon, s.color
         FROM sync_suggested_folders s
         WHERE s.dismissed = 0
           AND NOT EXISTS (
               SELECT 1 FROM directories d WHERE LOWER(TRIM(d.path)) = LOWER(TRIM(s.path))
           )
         ORDER BY s.updated_at DESC, s.path ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(SyncedFolderSuggestion {
            source_key: row.get(0)?,
            path: row.get(1)?,
            origin_device_name: row.get(2)?,
            nickname: row.get(3)?,
            icon: row.get(4)?,
            color: row.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Marks a synced local folder suggestion as dismissed on this PC.
pub fn dismiss_suggested_folder(conn: &Connection, source_key: &str) -> Result<bool> {
    let n = conn.execute(
        "UPDATE sync_suggested_folders SET dismissed = 1 WHERE source_key = ?1",
        params![source_key],
    )?;
    Ok(n > 0)
}

/// Collects all local music sources as `SetMusicSource` changes for initial export.
pub fn collect_all_music_sources(conn: &Connection) -> Result<Vec<LocalChange>> {
    let dev = device_id(conn)?.0;
    let origin = origin_device_name(conn);
    let mut changes = Vec::new();

    {
        let mut stmt = conn.prepare(
            "SELECT name, url, username, remote_path, nickname, icon, color
             FROM webdav_servers ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let url: String = row.get(1)?;
            let remote_path: String = row.get(3)?;
            Ok((
                webdav_source_key(&url, &remote_path),
                MusicSourceSnapshot::WebDav {
                    name: row.get(0)?,
                    url,
                    username: row.get(2)?,
                    remote_path,
                    appearance: SourceAppearance {
                        nickname: row.get(4)?,
                        icon: row.get(5)?,
                        color: row.get(6)?,
                    },
                },
            ))
        })?;
        for row in rows {
            let (source_key, snap) = row?;
            changes.push(LocalChange::SetMusicSource {
                source_key,
                source: Some(snap),
            });
        }
    }

    {
        let mut stmt = conn.prepare(
            "SELECT name, url, username, auth_mode, nickname, icon, color
             FROM subsonic_servers ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let url: String = row.get(1)?;
            let username: String = row.get(2)?;
            Ok((
                subsonic_source_key(&url, &username),
                MusicSourceSnapshot::Subsonic {
                    name: row.get(0)?,
                    url,
                    username,
                    auth_mode: row.get(3)?,
                    appearance: SourceAppearance {
                        nickname: row.get(4)?,
                        icon: row.get(5)?,
                        color: row.get(6)?,
                    },
                },
            ))
        })?;
        for row in rows {
            let (source_key, snap) = row?;
            changes.push(LocalChange::SetMusicSource {
                source_key,
                source: Some(snap),
            });
        }
    }

    {
        let mut stmt = conn.prepare(
            "SELECT drive_id, item_id, name, path, nickname, icon, color
             FROM onedrive_sources ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let drive_id = normalize_drive_id(&row.get::<_, String>(0)?);
            let item_id: String = row.get(1)?;
            Ok((
                onedrive_source_key(&drive_id, &item_id),
                MusicSourceSnapshot::OneDrive {
                    drive_id,
                    item_id,
                    name: row.get(2)?,
                    path: row.get(3)?,
                    appearance: SourceAppearance {
                        nickname: row.get(4)?,
                        icon: row.get(5)?,
                        color: row.get(6)?,
                    },
                },
            ))
        })?;
        for row in rows {
            let (source_key, snap) = row?;
            changes.push(LocalChange::SetMusicSource {
                source_key,
                source: Some(snap),
            });
        }
    }

    {
        let mut stmt =
            conn.prepare("SELECT path, nickname, icon, color FROM directories ORDER BY id ASC")?;
        let rows = stmt.query_map([], |row| {
            let path: String = row.get(0)?;
            Ok((
                local_folder_source_key(&dev, &path),
                MusicSourceSnapshot::LocalFolder {
                    path,
                    origin_device_name: origin.clone(),
                    appearance: SourceAppearance {
                        nickname: row.get(1)?,
                        icon: row.get(2)?,
                        color: row.get(3)?,
                    },
                },
            ))
        })?;
        for row in rows {
            let (source_key, snap) = row?;
            changes.push(LocalChange::SetMusicSource {
                source_key,
                source: Some(snap),
            });
        }
    }

    Ok(changes)
}

pub fn record_webdav_server(conn: &Connection, id: i64) {
    let Ok(Some((source_key, snap))) = conn
        .query_row(
            "SELECT name, url, username, remote_path, nickname, icon, color
             FROM webdav_servers WHERE id = ?1",
            params![id],
            |row| {
                let url: String = row.get(1)?;
                let remote_path: String = row.get(3)?;
                Ok((
                    webdav_source_key(&url, &remote_path),
                    MusicSourceSnapshot::WebDav {
                        name: row.get(0)?,
                        url,
                        username: row.get(2)?,
                        remote_path,
                        appearance: SourceAppearance {
                            nickname: row.get(4)?,
                            icon: row.get(5)?,
                            color: row.get(6)?,
                        },
                    },
                ))
            },
        )
        .optional()
    else {
        return;
    };
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key,
            source: Some(snap),
        },
    );
}

pub fn record_webdav_removed(conn: &Connection, url: &str, remote_path: &str) {
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key: webdav_source_key(url, remote_path),
            source: None,
        },
    );
}

pub fn record_subsonic_server(conn: &Connection, id: i64) {
    let Ok(Some((source_key, snap))) = conn
        .query_row(
            "SELECT name, url, username, auth_mode, nickname, icon, color
             FROM subsonic_servers WHERE id = ?1",
            params![id],
            |row| {
                let url: String = row.get(1)?;
                let username: String = row.get(2)?;
                Ok((
                    subsonic_source_key(&url, &username),
                    MusicSourceSnapshot::Subsonic {
                        name: row.get(0)?,
                        url,
                        username,
                        auth_mode: row.get(3)?,
                        appearance: SourceAppearance {
                            nickname: row.get(4)?,
                            icon: row.get(5)?,
                            color: row.get(6)?,
                        },
                    },
                ))
            },
        )
        .optional()
    else {
        return;
    };
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key,
            source: Some(snap),
        },
    );
}

pub fn record_subsonic_removed(conn: &Connection, url: &str, username: &str) {
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key: subsonic_source_key(url, username),
            source: None,
        },
    );
}

pub fn record_onedrive_source(conn: &Connection, drive_id: &str, item_id: &str) {
    let canon = normalize_drive_id(drive_id);
    let Ok(Some((source_key, snap))) = conn
        .query_row(
            "SELECT drive_id, item_id, name, path, nickname, icon, color
             FROM onedrive_sources WHERE LOWER(drive_id) = ?1 AND item_id = ?2",
            params![canon, item_id],
            |row| {
                let drive_id = normalize_drive_id(&row.get::<_, String>(0)?);
                let item_id: String = row.get(1)?;
                Ok((
                    onedrive_source_key(&drive_id, &item_id),
                    MusicSourceSnapshot::OneDrive {
                        drive_id,
                        item_id,
                        name: row.get(2)?,
                        path: row.get(3)?,
                        appearance: SourceAppearance {
                            nickname: row.get(4)?,
                            icon: row.get(5)?,
                            color: row.get(6)?,
                        },
                    },
                ))
            },
        )
        .optional()
    else {
        return;
    };
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key,
            source: Some(snap),
        },
    );
}

pub fn record_onedrive_removed(conn: &Connection, drive_id: &str, item_id: &str) {
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key: onedrive_source_key(drive_id, item_id),
            source: None,
        },
    );
}

pub fn record_local_folder(conn: &Connection, path: &str) {
    let Ok(dev) = device_id(conn) else {
        return;
    };
    let origin = origin_device_name(conn);
    let Ok(Some((source_key, snap))) = conn
        .query_row(
            "SELECT path, nickname, icon, color FROM directories WHERE path = ?1",
            params![path],
            |row| {
                let path: String = row.get(0)?;
                Ok((
                    local_folder_source_key(&dev.0, &path),
                    MusicSourceSnapshot::LocalFolder {
                        path,
                        origin_device_name: origin.clone(),
                        appearance: SourceAppearance {
                            nickname: row.get(1)?,
                            icon: row.get(2)?,
                            color: row.get(3)?,
                        },
                    },
                ))
            },
        )
        .optional()
    else {
        return;
    };
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key,
            source: Some(snap),
        },
    );
}

pub fn record_local_folder_removed(conn: &Connection, path: &str) {
    let Ok(dev) = device_id(conn) else {
        return;
    };
    record_best_effort(
        conn,
        LocalChange::SetMusicSource {
            source_key: local_folder_source_key(&dev.0, path),
            source: None,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE directories (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path TEXT UNIQUE NOT NULL,
                 nickname TEXT, icon TEXT, color TEXT
             );
             CREATE TABLE webdav_servers (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL, url TEXT NOT NULL, username TEXT, password TEXT,
                 remote_path TEXT NOT NULL DEFAULT '/', enabled INTEGER NOT NULL DEFAULT 1,
                 auto_sync_enabled INTEGER NOT NULL DEFAULT 1,
                 nickname TEXT, icon TEXT, color TEXT
             );
             CREATE TABLE subsonic_servers (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL, url TEXT NOT NULL, username TEXT NOT NULL, password TEXT,
                 enabled INTEGER NOT NULL DEFAULT 1, auto_sync_enabled INTEGER NOT NULL DEFAULT 1,
                 nickname TEXT, icon TEXT, color TEXT,
                 auth_mode TEXT NOT NULL DEFAULT 'token'
             );
             CREATE TABLE onedrive_sources (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 drive_id TEXT NOT NULL, item_id TEXT NOT NULL,
                 name TEXT NOT NULL, path TEXT NOT NULL DEFAULT '',
                 nickname TEXT, icon TEXT, color TEXT,
                 UNIQUE (drive_id, item_id)
             );
             CREATE TABLE sync_suggested_folders (
                 source_key TEXT PRIMARY KEY, path TEXT NOT NULL,
                 origin_device_name TEXT, nickname TEXT, icon TEXT, color TEXT,
                 dismissed INTEGER NOT NULL DEFAULT 0,
                 updated_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
             );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn remote_server_apply_never_writes_or_clears_password() {
        let conn = test_conn();
        let snap = MusicSourceSnapshot::WebDav {
            name: "NAS".into(),
            url: "https://nas.example.com".into(),
            username: Some("alice".into()),
            remote_path: "/music".into(),
            appearance: SourceAppearance {
                nickname: Some("Home".into()),
                icon: None,
                color: None,
            },
        };
        let key = webdav_source_key("https://nas.example.com", "/music");
        assert!(apply_music_source(&conn, &key, Some(&snap)).unwrap());

        let (pass, auto_sync): (Option<String>, bool) = conn
            .query_row(
                "SELECT password, auto_sync_enabled FROM webdav_servers",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(pass, None);
        assert!(
            !auto_sync,
            "passwordless synced WebDAV server must not auto-sync"
        );

        // If the user sets a local password, a remote metadata update keeps it.
        conn.execute("UPDATE webdav_servers SET password = 'local-secret'", [])
            .unwrap();
        let renamed = MusicSourceSnapshot::WebDav {
            name: "Renamed NAS".into(),
            url: "https://nas.example.com".into(),
            username: Some("alice".into()),
            remote_path: "/music".into(),
            appearance: SourceAppearance::default(),
        };
        assert!(apply_music_source(&conn, &key, Some(&renamed)).unwrap());
        let (name, pass): (String, Option<String>) = conn
            .query_row("SELECT name, password FROM webdav_servers", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(name, "Renamed NAS");
        assert_eq!(pass.as_deref(), Some("local-secret"));

        // Removal deletes the row.
        assert!(apply_music_source(&conn, &key, None).unwrap());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM webdav_servers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn onedrive_source_matches_drive_id_case_insensitively() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO onedrive_sources (drive_id, item_id, name, path)
             VALUES ('751d3edcabf3cc34', 'ITEM!1', 'Old', '/Music')",
            [],
        )
        .unwrap();
        let snap = MusicSourceSnapshot::OneDrive {
            drive_id: "751D3EDCABF3CC34".into(),
            item_id: "ITEM!1".into(),
            name: "BandCamp".into(),
            path: "/Music/BandCamp".into(),
            appearance: SourceAppearance::default(),
        };
        let key = onedrive_source_key("751D3EDCABF3CC34", "ITEM!1");
        assert!(apply_music_source(&conn, &key, Some(&snap)).unwrap());

        let (count, name, drive_id): (i64, String, String) = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM onedrive_sources), name, drive_id FROM onedrive_sources",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(name, "BandCamp");
        assert_eq!(drive_id, "751d3edcabf3cc34");
    }

    #[test]
    fn local_folder_is_suggestion_only_and_removal_never_deletes_watched_directory() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO directories (path) VALUES ('/home/alice/Music')",
            [],
        )
        .unwrap();
        let key = local_folder_source_key("dev-other", "/home/alice/Music");
        let snap = MusicSourceSnapshot::LocalFolder {
            path: "/home/alice/Music".into(),
            origin_device_name: Some("Laptop".into()),
            appearance: SourceAppearance::default(),
        };
        assert!(apply_music_source(&conn, &key, Some(&snap)).unwrap());
        // Already watched locally -> hidden from suggestions.
        assert!(list_suggested_folders(&conn).unwrap().is_empty());

        // A path not watched locally appears in suggestions, not in directories.
        let key2 = local_folder_source_key("dev-other", "C:\\Music");
        let snap2 = MusicSourceSnapshot::LocalFolder {
            path: "C:\\Music".into(),
            origin_device_name: Some("Desktop".into()),
            appearance: SourceAppearance::default(),
        };
        assert!(apply_music_source(&conn, &key2, Some(&snap2)).unwrap());
        assert_eq!(list_suggested_folders(&conn).unwrap().len(), 1);
        let dir_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM directories", [], |r| r.get(0))
            .unwrap();
        assert_eq!(dir_count, 1);

        // Dismiss hides it.
        assert!(dismiss_suggested_folder(&conn, &key2).unwrap());
        assert!(list_suggested_folders(&conn).unwrap().is_empty());

        // Removing the remote local-folder entry deletes the suggestion, never `directories`.
        assert!(apply_music_source(&conn, &key, None).unwrap());
        let dir_count_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM directories", [], |r| r.get(0))
            .unwrap();
        assert_eq!(dir_count_after, 1);
    }
}
