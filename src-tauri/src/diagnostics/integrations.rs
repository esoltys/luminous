//! What the diagnostics export says about connected integrations and where the
//! songs in the database come from (#3289).
//!
//! The export is shared publicly, so nothing here may name an account, server,
//! folder or file. Error messages can quote all of those, so only the category
//! from [`error_category`] is ever written.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::LazyLock;

use parking_lot::Mutex;
use rusqlite::Connection;

use crate::db::Database;
use crate::models::SongSource;
use crate::onedrive::OneDriveManager;

/// An integration whose sync failures aren't stored in the database, so this
/// session's last outcome is remembered here. The number is the server's row id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Integration {
    OneDriveMusic,
    WebDav(i64),
    Subsonic(i64),
}

/// What the OneDrive account allows right now, with nothing that identifies it.
#[derive(Debug, Clone, Copy, Default)]
pub struct OneDriveAccess {
    pub signed_in: bool,
    /// Granted what the music source needs.
    pub files: bool,
    /// Granted what settings sync and backup need.
    pub app_folder: bool,
}

impl OneDriveAccess {
    pub fn of(onedrive: &OneDriveManager) -> Self {
        Self {
            signed_in: onedrive.status().signed_in,
            files: onedrive.has_scope(luminous_remote::onedrive::FILES_READ_SCOPE),
            app_folder: onedrive.has_scope(luminous_remote::onedrive::APP_FOLDER_SCOPE),
        }
    }
}

/// The failure category of each integration whose latest sync this session failed.
static FAILURES: LazyLock<Mutex<HashMap<Integration, &'static str>>> =
    LazyLock::new(Mutex::default);

/// Remembers how a sync ended: a failure is reported until a later sync succeeds.
pub fn record_sync_outcome<T, E: Display>(integration: Integration, result: &Result<T, E>) {
    let mut failures = FAILURES.lock();
    match result {
        Ok(_) => failures.remove(&integration),
        Err(e) => failures.insert(integration, error_category(&e.to_string())),
    };
}

/// Reduces an error message to a fixed word that is safe to share.
fn error_category(message: &str) -> &'static str {
    const CATEGORIES: &[(&str, &[&str])] = &[
        (
            "sign-in or permission",
            &[
                "unauthorized",
                "forbidden",
                "authenticat",
                "password",
                "sign in",
                "consent",
                "status 401",
                "status 403",
            ],
        ),
        ("certificate", &["certificate", "tls", "ssl"]),
        ("timeout", &["timed out", "timeout"]),
        (
            "network",
            &["connect", "network", "dns", "offline", "sending request"],
        ),
        ("not found", &["not found", "status 404"]),
        (
            "server error",
            &["server error", "bad gateway", "unavailable"],
        ),
    ];
    let message = message.to_lowercase();
    CATEGORIES
        .iter()
        .find(|(_, needles)| needles.iter().any(|n| message.contains(n)))
        .map_or("other", |(category, _)| category)
}

/// The "Songs by source" and "Integrations" lines of the export. A query that
/// fails drops its own line or entry rather than the whole report.
pub(super) fn report(db: &Database, access: OneDriveAccess) -> String {
    // These two read through their own connection, so they go before ours is
    // taken: the pool is small.
    let backup = crate::onedrive::backup::read_status(db, false);
    let Ok(conn) = db.pool.get() else {
        return String::new();
    };

    let mut out = String::new();
    if let Some(line) = songs_by_source(&conn) {
        out.push_str(&line);
    }

    let mut entries = Vec::new();
    let online = crate::network_policy::is_online_enabled(&conn);
    entries.extend(onedrive_music(&conn, access, online));
    entries.extend(
        servers(
            &conn,
            "webdav_servers",
            "webdav_cache",
            "WebDAV",
            Integration::WebDav,
        )
        .unwrap_or_default(),
    );
    entries.extend(
        servers(
            &conn,
            "subsonic_servers",
            "subsonic_cache",
            "Subsonic",
            Integration::Subsonic,
        )
        .unwrap_or_default(),
    );
    let enabled = crate::sync::is_onedrive_sync_enabled(&conn);
    let status = crate::onedrive::sync::read_status_on_conn(&conn, false, false);
    entries.extend(app_folder_feature(
        "OneDrive settings sync",
        AppFolderState {
            enabled,
            last_at: status.last_sync_at_epoch,
            last_error: status.last_error,
        },
        access,
        online,
    ));
    entries.extend(app_folder_feature(
        "OneDrive backup",
        AppFolderState {
            enabled: backup.enabled,
            last_at: backup.last_backup_at_epoch,
            last_error: backup.last_error,
        },
        access,
        online,
    ));
    entries.extend(devices(&conn));

    if entries.is_empty() {
        out.push_str("Integrations: none\n");
    } else {
        out.push_str("Integrations:\n");
        for entry in entries {
            out.push_str(&format!("  {entry}\n"));
        }
    }
    out
}

fn songs_by_source(conn: &Connection) -> Option<String> {
    let mut stmt = conn
        .prepare("SELECT source, COUNT(*) FROM songs GROUP BY source")
        .ok()?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .ok()?;
    let mut counts: Vec<(&str, i64)> = Vec::new();
    for (source, count) in rows.flatten() {
        let label = source_label(SongSource::from(source));
        match counts.iter_mut().find(|(l, _)| *l == label) {
            Some((_, total)) => *total += count,
            None => counts.push((label, count)),
        }
    }
    if counts.is_empty() {
        return None;
    }
    let parts: Vec<String> = counts.iter().map(|(l, n)| format!("{l} {n}")).collect();
    Some(format!("Songs by source: {}\n", parts.join(", ")))
}

fn source_label(source: SongSource) -> &'static str {
    match source {
        SongSource::LocalFile | SongSource::Collection => "local files",
        SongSource::OpenedFile => "opened files",
        SongSource::OneDrive => "OneDrive",
        SongSource::WebDav => "WebDAV",
        SongSource::Subsonic => "Subsonic",
        SongSource::Stream
        | SongSource::SomaFm
        | SongSource::RadioParadise
        | SongSource::RadioBrowser => "radio and streams",
        _ => "other",
    }
}

/// Why a OneDrive feature is not syncing, ready to sit between two fields, or
/// nothing when it can. `permitted` is whether the account granted its scope.
fn blocked(enabled: bool, access: OneDriveAccess, permitted: bool, online: bool) -> String {
    let mut reasons = Vec::new();
    if !enabled {
        reasons.push("turned off");
    }
    if !access.signed_in {
        reasons.push("signed out");
    } else if !permitted {
        reasons.push("permission missing");
    }
    if !online {
        reasons.push("offline mode");
    }
    not_syncing(&reasons)
}

fn not_syncing(reasons: &[&str]) -> String {
    if reasons.is_empty() {
        String::new()
    } else {
        format!("not syncing: {}, ", reasons.join(" and "))
    }
}

struct AppFolderState {
    enabled: bool,
    last_at: Option<u64>,
    last_error: Option<String>,
}

/// Settings sync or backup. Left out only when OneDrive was never involved.
fn app_folder_feature(
    name: &str,
    state: AppFolderState,
    access: OneDriveAccess,
    online: bool,
) -> Option<String> {
    if !state.enabled && !access.signed_in && state.last_at.is_none() {
        return None;
    }
    Some(format!(
        "{name}: {}, {}{}",
        last_synced(state.last_at.and_then(|s| i64::try_from(s).ok())),
        blocked(state.enabled, access, access.app_folder, online),
        stored_error(state.last_error.as_deref()),
    ))
}

fn onedrive_music(conn: &Connection, access: OneDriveAccess, online: bool) -> Option<String> {
    let folders: i64 = conn
        .query_row("SELECT COUNT(*) FROM onedrive_sources", [], |r| r.get(0))
        .ok()?;
    if folders == 0 {
        return None;
    }
    let songs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM songs WHERE source = ?1",
            [SongSource::ONEDRIVE_ID],
            |r| r.get(0),
        )
        .ok()?;
    let synced: Option<i64> = conn
        .query_row(
            "SELECT MAX(last_synced_at) FROM onedrive_drive_state",
            [],
            |r| r.get(0),
        )
        .ok()?;
    Some(format!(
        "OneDrive music: {folders} folder(s), {songs} song(s), {}, {}{}",
        last_synced(synced),
        blocked(true, access, access.files, online),
        session_error(Integration::OneDriveMusic),
    ))
}

/// One entry per WebDAV or Subsonic server, numbered in the order they were added.
fn servers(
    conn: &Connection,
    table: &str,
    cache: &str,
    name: &str,
    integration: fn(i64) -> Integration,
) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT s.id, s.enabled, s.auto_sync_enabled, s.last_synced_at,
                (SELECT COUNT(DISTINCT song_id) FROM {cache} WHERE server_id = s.id)
         FROM {table} s ORDER BY s.id"
    ))?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, bool>(1)?,
            r.get::<_, bool>(2)?,
            r.get::<_, Option<i64>>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    rows.enumerate()
        .map(|(index, row)| {
            let (id, enabled, auto_sync, synced, songs) = row?;
            let state = match (enabled, auto_sync) {
                (false, _) => not_syncing(&["turned off"]),
                (true, false) => "automatic sync off, ".to_string(),
                (true, true) => String::new(),
            };
            Ok(format!(
                "{name} #{}: {songs} song(s), {}, {state}{}",
                index + 1,
                last_synced(synced),
                session_error(integration(id)),
            ))
        })
        .collect()
}

fn devices(conn: &Connection) -> Option<String> {
    let (count, synced): (i64, Option<i64>) = conn
        .query_row(
            "SELECT COUNT(*), MAX(last_synced_at) FROM device_profiles",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    (count > 0).then(|| {
        format!(
            "Device sync: {count} saved device(s), {}",
            last_synced(synced)
        )
    })
}

fn last_synced(epoch_secs: Option<i64>) -> String {
    match epoch_secs.and_then(|s| jiff::Timestamp::from_second(s).ok()) {
        Some(at) => format!("last synced {}", crate::clock::local_rfc3339_at(at)),
        None => "never synced".to_string(),
    }
}

/// For errors an integration stores itself.
fn stored_error(message: Option<&str>) -> String {
    match message.filter(|m| !m.is_empty()) {
        Some(m) => format!("last error: {}", error_category(m)),
        None => "last error: none".to_string(),
    }
}

fn session_error(integration: Integration) -> String {
    match FAILURES.lock().get(&integration) {
        Some(category) => format!("last error: {category}"),
        None => "last error: none this session".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categorises_without_quoting_the_message() {
        for (message, category) in [
            (
                "401 Unauthorized for https://alice@nas-box/dav",
                "sign-in or permission",
            ),
            ("invalid peer certificate: UnknownIssuer", "certificate"),
            ("operation timed out", "timeout"),
            (
                "error sending request for url (http://192.168.1.50/)",
                "network",
            ),
            ("folder /Music/Private not found", "not found"),
            ("502 Bad Gateway", "server error"),
            ("something about C:\\Users\\alice", "other"),
        ] {
            assert_eq!(error_category(message), category, "{message}");
        }
    }

    #[test]
    fn lists_connected_integrations_without_identifying_details() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("luminous.db")).unwrap();
        {
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "INSERT INTO webdav_servers (id, name, url, username, enabled, last_synced_at)
                     VALUES (901, 'Secret NAS', 'https://nas-box/dav', 'alice', 1, 0);
                 INSERT INTO subsonic_servers (id, name, url, username, enabled)
                     VALUES (902, 'Alice Navidrome', 'https://music.alice.example', 'alice', 0);
                 INSERT INTO songs (id, path, source) VALUES (1, 'a', 1), (2, 'b', 11), (3, 'c', 12);
                 INSERT INTO webdav_cache (server_id, remote_path, song_id) VALUES (901, '/x', 2);",
            )
            .unwrap();
        }
        record_sync_outcome::<(), _>(Integration::WebDav(901), &Err("401 from https://nas-box"));

        let text = report(&db, OneDriveAccess::default());
        let epoch = crate::clock::local_rfc3339_at(jiff::Timestamp::UNIX_EPOCH);

        assert!(text.contains("Songs by source: local files 1, WebDAV 1, opened files 1\n"));
        assert!(text.contains(&format!(
            "  WebDAV #1: 1 song(s), last synced {epoch}, last error: other\n"
        )));
        assert!(text.contains(
            "  Subsonic #1: 0 song(s), never synced, not syncing: turned off, \
             last error: none this session\n"
        ));
        for forbidden in ["alice", "Alice", "nas-box", "Secret", "https"] {
            assert!(!text.contains(forbidden), "leaked {forbidden}: {text}");
        }

        record_sync_outcome::<_, String>(Integration::WebDav(901), &Ok(()));
        assert!(report(&db, OneDriveAccess::default())
            .contains(&format!("{epoch}, last error: none this session")));
    }

    #[test]
    fn says_why_a_onedrive_feature_is_not_syncing() {
        let access = |signed_in, permitted| OneDriveAccess {
            signed_in,
            files: permitted,
            app_folder: permitted,
        };
        for (enabled, access, online, expected) in [
            (true, access(true, true), true, ""),
            (
                true,
                access(false, false),
                true,
                "not syncing: signed out, ",
            ),
            (
                true,
                access(true, false),
                true,
                "not syncing: permission missing, ",
            ),
            (
                true,
                access(true, true),
                false,
                "not syncing: offline mode, ",
            ),
            (
                false,
                access(false, false),
                true,
                "not syncing: turned off and signed out, ",
            ),
        ] {
            assert_eq!(blocked(enabled, access, access.files, online), expected);
        }
    }

    #[test]
    fn says_when_nothing_is_connected() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("luminous.db")).unwrap();
        assert_eq!(
            report(&db, OneDriveAccess::default()),
            "Integrations: none\n"
        );
    }
}
