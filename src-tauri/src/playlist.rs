//! Playlist manager — CRUD, undo/redo, UUID-keyed items.

use crate::{
    db::Database,
    models::{Playlist, PlaylistItem, QueuePopulationMode, PLAYLIST_SELECT_COLS},
};
use anyhow::{anyhow, Result};
use rusqlite::{params, OptionalExtension};
use std::sync::Arc;

mod auto_sync;
mod dynamic;
pub mod file_sync;
mod import_export;
mod mutation_undo;
mod size_limit;
mod snapshot;
mod sort;
pub mod tempo_buckets;

pub use auto_sync::daypart_bucket_for_hour;
pub use dynamic::{
    reconcile_and_sync, reconcile_each_day, DynamicPlaylistDelta, RadioStationListSpec,
};
pub use size_limit::{fit_to_limit, PlaylistSizeFit, SizeFit, SizeLimitInput};

/// SQLite treats a negative `LIMIT` as "no limit" — used when populating an
/// auto-playlist so it includes every matching song, however large the
/// library (e.g. 500+ songs in a single decade).
const NO_SONG_LIMIT: i64 = -1;

/// Names reserved for the app's single built-in Queue playlist: the literal
/// DB name ("Queue" — see `queuePlaylist` in playlists.svelte.ts, which
/// identifies it purely by this string) plus every locale's translated
/// `playerBar.queueTitle` label (see src/lib/locales/*.ts), so a playlist
/// can't be named something a user would mistake for the real Queue in any
/// supported language. Keep this list in sync with `queueTitle` across
/// locale files.
const RESERVED_PLAYLIST_NAMES: &[&str] = &[
    "queue",          // en: playerBar.queueTitle
    "file d'attente", // fr: playerBar.queueTitle
];

/// Removes Queue items whose library song is gone (`song_id` NULL), returning
/// how many were removed. Call it after hard-deleting songs. The Queue is
/// transient playback state, so a deleted song simply leaves it. User
/// playlists keep such items as unavailable tracks that can be relinked, and
/// dynamic playlists drop them already, via the `songs_bd_playlist_items`
/// trigger (see `MIGRATION_82` in db.rs). The Queue is handled here rather
/// than in that trigger because only `Playlist::is_queue_row` may identify it.
pub fn prune_orphaned_queue_items(conn: &rusqlite::Connection) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare("SELECT id, name, dynamic_enabled FROM playlists")?;
    let queue_ids: Vec<i64> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })?
        .filter_map(|r| r.ok())
        .filter(|(_, name, dynamic)| Playlist::is_queue_row(name, *dynamic))
        .map(|(id, _, _)| id)
        .collect();
    let mut removed = 0;
    for id in queue_ids {
        removed += conn.execute(
            "DELETE FROM playlist_items WHERE playlist_id = ?1 AND song_id IS NULL AND type = 0",
            params![id],
        )?;
    }
    Ok(removed)
}

/// Case/whitespace-insensitive check against `RESERVED_PLAYLIST_NAMES`.
pub fn is_reserved_playlist_name(name: &str) -> bool {
    let trimmed = name.trim().to_lowercase();
    RESERVED_PLAYLIST_NAMES.contains(&trimmed.as_str())
}

const ATOMIC_RENAME_RETRIES: u32 = 5;
const ATOMIC_RENAME_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(100);
static ATOMIC_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Temp-file path in `path`'s directory for an atomic write. Its `.tmp`
/// extension is ignored by `file_sync::is_playlist_file` and `is_audio_file`,
/// so neither the file watcher nor library scans treat it as a playlist.
fn atomic_temp_path(path: &std::path::Path) -> std::path::PathBuf {
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let pid = std::process::id();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("playlist");
    let tmp_name = format!("{name}.{pid}.{seq}.tmp");
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => std::path::PathBuf::from(tmp_name),
    }
}

/// Writes `bytes` to `path` via a same-directory temporary file, `sync_all`,
/// and atomic rename, so readers and crash recovery never see a truncated or
/// empty file.
///
/// Retries the rename briefly on Windows transient-lock errors
/// (`ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`)
/// in case another player, sync client, or scanner briefly holds the file open.
/// Cleans up the temporary file if any step fails.
pub(super) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use anyhow::Context;
    use std::io::Write;

    let tmp = atomic_temp_path(path);
    let write_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("writing {}", tmp.display()));
    }

    let mut attempt = 0;
    loop {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e)
                if attempt < ATOMIC_RENAME_RETRIES
                    && cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32 | 33)) =>
            {
                attempt += 1;
                std::thread::sleep(ATOMIC_RENAME_RETRY_DELAY * attempt);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e).with_context(|| format!("replacing {}", path.display()));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Undo/Redo stack operations
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ClearedItem {
    pub uuid: String,
    pub position: i32,
    pub song_id: Option<i64>,
    pub item_type: i32,
    pub url: Option<String>,
    pub stream_url: Option<String>,
    pub additional_metadata: Option<String>,
}

#[derive(Debug, Clone)]
enum PlaylistOp {
    Insert {
        playlist_id: i64,
        items: Vec<(i32, i64)>, // (position, song_id)
    },
    Remove {
        playlist_id: i64,
        items: Vec<ClearedItem>,
    },
    Clear {
        playlist_id: i64,
        items: Vec<ClearedItem>,
    },
    Move {
        playlist_id: i64,
        from: i32,
        to: i32,
    },
    BatchMove {
        playlist_id: i64,
        moves: Vec<(String, i32, i32)>, // (uuid, old_pos, new_pos)
    },
    /// A move that may also have turned a sorted playlist's order into its
    /// manual order: the manual order (uuids by position) and sort before
    /// and after.
    Rearrange {
        playlist_id: i64,
        before: (Vec<String>, Option<String>, bool),
        after: (Vec<String>, Option<String>, bool),
    },
}

impl PlaylistOp {
    fn playlist_id(&self) -> i64 {
        match self {
            PlaylistOp::Insert { playlist_id, .. }
            | PlaylistOp::Remove { playlist_id, .. }
            | PlaylistOp::Clear { playlist_id, .. }
            | PlaylistOp::Move { playlist_id, .. }
            | PlaylistOp::BatchMove { playlist_id, .. }
            | PlaylistOp::Rearrange { playlist_id, .. } => *playlist_id,
        }
    }
}

/// Playlist CRUD, item mutation, import/export, and auto-playlist sync, all
/// backed by SQLite. Mutating item operations (`add_songs_to_playlist`,
/// `remove_from_playlist`, `clear_playlist`, the `reorder_*` methods) record a
/// `PlaylistOp`, so `undo`/`redo` can step through each playlist's own
/// history (see `PlaylistManager::undo`) — this history is in-memory only
/// (held for the lifetime of the single long-lived `PlaylistManager` in app state), not
/// persisted, so it resets on app restart.
#[derive(Debug)]
pub struct PlaylistManager {
    db: Arc<Database>,
    undo_stack: Vec<PlaylistOp>,
    redo_stack: Vec<PlaylistOp>,
    /// Writes edited file-backed playlists to their files (#2280). `None`
    /// in tests, which call `write_edited_playlist_files` directly.
    file_writer: Option<file_sync::PlaylistFileWriter>,
}

/// Runs a synchronous `PlaylistManager` operation while `playlists`'s async
/// mutex is held, via `block_in_place` rather than directly — every
/// `PlaylistManager` method does rusqlite work, and running that straight on
/// the tokio worker would both stall the runtime and block every other
/// task waiting on the same mutex for the duration (#1097). The one place
/// that wrap lives; callers (IPC command handlers, the dynamic-playlist
/// reconcile listener) just state their intent.
pub async fn with_playlists<F, R>(
    playlists: &tokio::sync::Mutex<PlaylistManager>,
    f: F,
) -> Result<R>
where
    F: FnOnce(&mut PlaylistManager) -> Result<R>,
{
    let mut pm = playlists.lock().await;
    tokio::task::block_in_place(move || f(&mut pm))
}

/// Startup delay before running initial auto-playlist sync, allowing initial window
/// setup, user navigation, and playback requests to proceed without lock contention (#1807).
pub const STARTUP_AUTO_SYNC_DELAY: std::time::Duration = std::time::Duration::from_secs(20);

/// Startup delay before running daily reconciliation, staggered after auto-sync (#1807).
pub const STARTUP_RECONCILE_DELAY: std::time::Duration = std::time::Duration::from_secs(30);

/// Synchronizes every auto-playlist (genre, decade, BPM, artist tag, metadata,
/// Daypart Mix), then announces it with `playlists-changed`, so open views pick
/// up the auto-playlists the sync created, pruned or refilled. The startup pass
/// runs after the UI has already loaded its playlist list, so without the event
/// new auto-playlists stayed hidden until something else reloaded it (#1968).
/// The event names every dynamic playlist, since the sync doesn't report which
/// it changed.
pub async fn sync_all_auto_playlists_and_notify(app: &tauri::AppHandle) -> Result<()> {
    use tauri::{Emitter, Manager};

    let state = app.state::<crate::AppState>();
    sync_all_auto_playlists_cooperative(&state.playlists).await?;
    let dynamic_ids = crate::db::run_blocking(&state.db, |conn| {
        let mut stmt = conn.prepare("SELECT id FROM playlists WHERE dynamic_enabled = 1")?;
        let ids = stmt
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(ids)
    })
    .await?;
    let _ = app.emit("playlists-changed", dynamic_ids);
    Ok(())
}

/// Starts dynamic-playlist and auto-playlist background reconciliation.
///
/// Requires `AppState` to already be managed on `app` (enforced by `_state`),
/// because the spawned listeners and timers resolve `app.state::<AppState>()`.
pub fn start_reconcile(app: &tauri::AppHandle, _state: &crate::AppState) {
    use tauri::Listener;

    // Keep every dynamic playlist's membership in line with its definition the
    // moment the library or song stats change — additions from scans/tag edits
    // and stat-driven moves (favourite/unfavourite, deep-cut played) all land
    // immediately. `reconcile_and_sync` coalesces event bursts into at most one
    // follow-up pass, and holds the playlists mutex only to apply.
    let handle = app.clone();
    for event in [
        "library-changed",
        "song-stats-changed",
        crate::radio_directory::EVENT_RADIO_DIRECTORY_CHANGED,
    ] {
        let handle = handle.clone();
        app.listen(event, move |_| {
            tauri::async_runtime::spawn(reconcile_and_sync(handle.clone()));
        });
    }

    // Relative-date rules ("played in the last 30 days") change with the clock
    // alone, so also reconcile at startup and at each local midnight.
    tauri::async_runtime::spawn(reconcile_each_day(handle));

    // Rebuild curated-tag ("tag:") genre auto-playlists in the background once
    // right after migrations run (see db.rs migration 19, #548), deferred so
    // startup setup, window render, and initial playback requests proceed
    // without lock contention (#1807).
    let auto_sync_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_AUTO_SYNC_DELAY).await;
        if let Err(e) = sync_all_auto_playlists_and_notify(&auto_sync_handle).await {
            log::error!("Failed to sync auto-playlists at startup: {e}");
        }
    });
}

/// Synchronizes all auto-playlists in the background cooperatively, ensuring user
/// interactions and playback commands (`replace_queue`, `play_song`) take precedence
/// and are never starved by background maintenance (#1807).
async fn sync_all_auto_playlists_cooperative(
    playlists: &tokio::sync::Mutex<PlaylistManager>,
) -> Result<()> {
    // Run each category pass in a separate lock acquisition, yielding with a short
    // pause to ensure any pending user commands waiting on `playlists` acquire the lock next.
    // The genre pass is one acquisition per curated tag: a large library has hundreds,
    // and holding the lock for all of them kept Play waiting for minutes (#1968).
    // `tokio::sync::Mutex` is FIFO, so a waiting command gets the lock at the next release.
    // The Daypart Mix leads: it is the one pass that depends on the clock, so it
    // is what the Home greeting can visibly disagree with ("Good Evening" over
    // "Afternoon Mix"), and a large library's genre pass takes long enough to
    // show it. It is a no-op when the bucket hasn't changed (#2172).
    with_playlists(playlists, |pm| pm.sync_daypart_auto_playlist()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    let genre_tags = with_playlists(playlists, |pm| pm.genre_auto_playlist_tags()).await?;
    for name in genre_tags {
        with_playlists(playlists, move |pm| pm.sync_genre_auto_playlist(&name)).await?;
    }
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_decade_auto_playlists()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_bpm_auto_playlists()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_artist_tag_auto_playlists()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_missing_metadata_auto_playlist()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_missing_musicbrainz_auto_playlist()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_language_auto_playlists()).await?;
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    with_playlists(playlists, |pm| pm.sync_country_auto_playlists()).await?;
    Ok(())
}

impl PlaylistManager {
    pub fn new(db: Arc<Database>) -> Result<Self> {
        Ok(Self {
            db,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            file_writer: None,
        })
    }

    /// Connects this manager to the playlist file writer, so edits to
    /// file-backed playlists reach their files (#2280).
    pub fn attach_file_sync(&mut self, writer: file_sync::PlaylistFileWriter) {
        self.file_writer = Some(writer);
    }

    // -----------------------------------------------------------------------
    // Playlist CRUD
    // -----------------------------------------------------------------------

    pub fn create_playlist(&self, name: &str) -> Result<Playlist> {
        self.insert_playlist(name, None)
    }

    /// Creates an empty manual station list (#2474).
    pub fn create_station_list(&self, name: &str) -> Result<Playlist> {
        self.insert_playlist(name, Some(crate::models::MANUAL_RADIO_SPEC))
    }

    fn insert_playlist(&self, name: &str, spec: Option<&str>) -> Result<Playlist> {
        let conn = self.db.pool.get()?;
        // The one legitimate "Queue" playlist is bootstrapped through this same
        // method (see ensureQueuePlaylist in playlists.svelte.ts) — allow that
        // single creation, but reject it (and any other reserved name) once a
        // Queue playlist already exists, so users can't create a duplicate.
        if is_reserved_playlist_name(name) {
            let queue_exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM playlists WHERE LOWER(TRIM(name)) = 'queue')",
                [],
                |row| row.get(0),
            )?;
            if queue_exists || !name.trim().eq_ignore_ascii_case("queue") {
                return Err(anyhow!(
                    "\"{}\" is reserved for the app's built-in Queue playlist",
                    name.trim()
                ));
            }
        }
        let now = crate::clock::unix_now();
        let sync_id = uuid::Uuid::new_v4().to_string();
        let next_position: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlists",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        conn.execute(
            "INSERT INTO playlists (name, updated, sync_id, dynamic_spec, position) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, now, sync_id, spec, next_position],
        )?;
        let id = conn.last_insert_rowid();
        let kind = crate::models::Playlist::classify_row(name, false, false, spec, false);
        if kind != crate::models::PlaylistKind::Queue {
            crate::sync::record_playlist_snapshot(&conn, id);
        }
        Ok(Playlist {
            id,
            name: name.to_string(),
            dynamic_enabled: false,
            dynamic_spec: spec.map(str::to_string),
            population_mode: QueuePopulationMode::default(),
            last_played_row: None,
            created: now,
            updated: now,
            track_count: 0,
            is_queue: kind == crate::models::PlaylistKind::Queue,
            kind,
            station_list_spec: None,
            size_limit_bytes: None,
            size_limit_device: None,
            sort_field: None,
            sort_asc: true,
            is_system: false,
            source_path: None,
            source_conflict: false,
        })
    }

    /// The app's built-in Queue playlist. Creates it on first use, so callers
    /// can rely on it existing — "no Queue" is not a representable state.
    pub fn queue(&self) -> Result<Playlist> {
        if let Some(pl) = self.get_playlists()?.into_iter().find(|p| p.is_queue) {
            return Ok(pl);
        }
        self.create_playlist("Queue")
    }

    /// Replace the Queue's contents with `song_ids` and return the queue id
    /// plus its fresh items. Goes through remove/add (rather than a raw
    /// DELETE) so the replacement stays undoable like any other edit.
    pub fn replace_queue(&mut self, song_ids: &[i64]) -> Result<(i64, Vec<PlaylistItem>)> {
        let queue = self.queue()?;
        // Checked before the Queue is emptied, so a song that can't be added
        // leaves it as it was.
        let unknown: i64 = self.db.pool.get()?.query_row(
            "SELECT COUNT(*) FROM json_each(?1) AS wanted
             WHERE NOT EXISTS(SELECT 1 FROM songs WHERE id = wanted.value)",
            params![serde_json::to_string(song_ids)?],
            |r| r.get(0),
        )?;
        if unknown > 0 {
            return Err(anyhow!("{unknown} of these songs are not in the library"));
        }
        let existing = self.get_playlist_tracks(queue.id)?;
        if !existing.is_empty() {
            let uuids: Vec<String> = existing.into_iter().map(|i| i.uuid).collect();
            self.remove_from_playlist(queue.id, &uuids)?;
        }
        self.add_songs_to_playlist(queue.id, song_ids)?;
        let items = self.get_playlist_tracks(queue.id)?;
        Ok((queue.id, items))
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        // Renaming never legitimately produces the Queue playlist (it's only
        // ever created directly, see create_playlist above), so any reserved
        // name is rejected outright here.
        if is_reserved_playlist_name(name) {
            return Err(anyhow!(
                "\"{}\" is reserved for the app's built-in Queue playlist",
                name.trim()
            ));
        }
        let conn = self.db.pool.get()?;
        // Not `touch_updated`: a rename leaves the tracks alone, so an
        // `.m3u` only needs its file renamed, not rewritten.
        conn.execute(
            "UPDATE playlists SET name = ?1, updated = ?2 WHERE id = ?3",
            params![name, crate::clock::unix_now(), id],
        )?;
        crate::sync::record_playlist_snapshot(&conn, id);
        self.rename_linked_file(&conn, id, name)
    }

    /// Deletes the playlist; a file-backed one's file goes to the trash
    /// first (see `file_sync`), and if that fails nothing is deleted.
    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        let conn = self.db.pool.get()?;
        let info: Option<(Option<String>, bool, String, bool)> = conn
            .query_row(
                "SELECT sync_id, dynamic_enabled, name, COALESCE(is_system, 0) FROM playlists WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();
        self.trash_linked_file(&conn, id)?;
        // Cascade deletes playlist_items too (via FK)
        let deleted = conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
        if deleted > 0 {
            // Must run after `DELETE FROM playlists` so the deleted row's id is
            // no longer present when pruning orphan playlist pins. Uses the raw
            // DELETE helper rather than `pins::unpin` so no redundant unpin op
            // is recorded alongside `record_playlist_deleted`.
            if let Err(e) = crate::pins::prune_orphan_playlist_pins(&conn) {
                log::warn!(
                    "Failed to prune orphan playlist pins after deleting playlist {id}: {e}"
                );
            }
            if let Some((Some(sync_id), is_dynamic, name, is_system)) = info {
                if crate::models::Playlist::is_syncable_row(&name, is_dynamic, is_system) {
                    crate::sync::record_playlist_deleted(&conn, &sync_id, is_dynamic);
                }
            }
        }
        Ok(())
    }

    /// Persists a new display order for the given playlist IDs in a single
    /// transaction. Accepts any subset of playlist IDs (e.g. only station
    /// lists): omitted playlists remain in their existing slots, unknown or
    /// deleted IDs are ignored, and duplicate IDs keep their first occurrence.
    /// Only rows whose `position` actually changed are updated (matching
    /// `pins::reorder`).
    pub fn reorder_playlists(&self, order: &[i64]) -> Result<()> {
        if order.is_empty() {
            return Ok(());
        }
        let mut conn = self.db.pool.get()?;
        let tx = conn.transaction()?;
        let rows: Vec<(i64, i64)> = {
            let mut stmt = tx.prepare(
                "SELECT id, position FROM playlists ORDER BY position ASC, created ASC, id ASC",
            )?;
            let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };

        let known_ids: std::collections::HashSet<i64> = rows.iter().map(|(id, _)| *id).collect();
        let mut seen = std::collections::HashSet::new();
        let ordered_valid: Vec<i64> = order
            .iter()
            .copied()
            .filter(|id| known_ids.contains(id) && seen.insert(*id))
            .collect();

        if ordered_valid.len() <= 1 {
            return Ok(());
        }

        // Slot-preserving subset reorder: omitted playlists keep their existing
        // slots while the requested IDs permute through the slots they occupied.
        let mut iter = ordered_valid.into_iter();
        let new_order: Vec<i64> = rows
            .iter()
            .map(|(id, _)| {
                if seen.contains(id) {
                    iter.next().unwrap_or(*id)
                } else {
                    *id
                }
            })
            .collect();

        let old_positions: std::collections::HashMap<i64, i64> = rows.iter().copied().collect();
        for (new_pos, id) in new_order.into_iter().enumerate() {
            let new_pos = new_pos as i64;
            if old_positions.get(&id).copied() != Some(new_pos) {
                tx.execute(
                    "UPDATE playlists SET position = ?1 WHERE id = ?2",
                    params![new_pos, id],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_playlists(&self) -> Result<Vec<Playlist>> {
        let conn = self.db.pool.get()?;
        let cols = &*PLAYLIST_SELECT_COLS;
        let mut stmt = conn.prepare(&format!(
            "SELECT {cols}, COUNT(pi.id) as track_count
                 FROM playlists p
                 LEFT JOIN playlist_items pi ON pi.playlist_id = p.id
                 GROUP BY p.id
                 ORDER BY p.position ASC, p.created ASC, p.id ASC"
        ))?;
        let playlists = stmt
            .query_map([], Playlist::from_row)?
            .filter_map(|r| r.ok())
            .collect();
        Ok(playlists)
    }

    /// Playlists that *contain* at least one available track by `artist`
    /// (effective artist, album_artist falling back to artist) — not
    /// playlists named after the artist.
    pub fn get_playlists_by_artist(&self, artist: &str) -> Result<Vec<Playlist>> {
        let conn = self.db.pool.get()?;
        let cols = &*PLAYLIST_SELECT_COLS;
        let mut stmt = conn.prepare(
            &format!(
                "SELECT {cols},
                        (SELECT COUNT(*) FROM playlist_items pi2 WHERE pi2.playlist_id = p.id) as track_count
                 FROM playlists p
                 WHERE EXISTS (
                     SELECT 1 FROM playlist_items pi
                     JOIN songs s ON s.id = pi.song_id
                     WHERE pi.playlist_id = p.id
                       AND COALESCE(NULLIF(s.album_artist, ''), s.artist, '') = ?1
                       AND s.unavailable = 0
                 )
                 ORDER BY p.position ASC, p.created ASC, p.id ASC"
            ),
        )?;
        let playlists = stmt
            .query_map(params![artist], Playlist::from_row)?
            .filter_map(|r| r.ok())
            .collect();
        Ok(playlists)
    }

    /// The kind of playlist `id`, or `None` when it doesn't exist.
    pub fn kind_from_conn(
        conn: &rusqlite::Connection,
        id: i64,
    ) -> Result<Option<crate::models::PlaylistKind>> {
        let cols = &*PLAYLIST_SELECT_COLS;
        let playlist = conn
            .query_row(
                &format!("SELECT {cols}, 0 FROM playlists p WHERE p.id = ?1"),
                params![id],
                Playlist::from_row,
            )
            .optional()?;
        Ok(playlist.map(|p| p.kind))
    }

    /// Whether `id` is the built-in Queue playlist (`false` if it doesn't exist).
    fn is_queue_id(&self, id: i64) -> Result<bool> {
        let conn = self.db.pool.get()?;
        Ok(Self::kind_from_conn(&conn, id)? == Some(crate::models::PlaylistKind::Queue))
    }

    fn renumber_positions(&self, conn: &rusqlite::Connection, playlist_id: i64) -> Result<()> {
        conn.execute_batch(&format!(
            "WITH ranked AS (
                SELECT id, ROW_NUMBER() OVER (ORDER BY position) - 1 AS new_pos
                FROM playlist_items WHERE playlist_id = {playlist_id}
             )
             UPDATE playlist_items SET position = (SELECT new_pos FROM ranked WHERE ranked.id = playlist_items.id)
             WHERE playlist_id = {playlist_id}"
        ))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn setup_test_db() -> (tempfile::TempDir, Database) {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_playlist_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        (temp_dir, db)
    }

    #[test]
    fn test_reserved_playlist_names() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        let manager = PlaylistManager::new(db_arc.clone()).unwrap();

        // Bootstrapping the real Queue playlist (as ensureQueuePlaylist does) succeeds once.
        let queue = manager.create_playlist("Queue").unwrap();

        // A second attempt at any reserved name (any case/whitespace, any locale) is rejected.
        assert!(manager.create_playlist("queue").is_err());
        assert!(manager.create_playlist("  QUEUE  ").is_err());
        assert!(manager.create_playlist("File d'attente").is_err());

        // Renaming another playlist to a reserved name is always rejected.
        let other = manager.create_playlist("Chill Mix").unwrap();
        assert!(manager.rename_playlist(other.id, "Queue").is_err());
        assert!(manager.rename_playlist(other.id, "File D'Attente").is_err());
        let playlists = manager.get_playlists().unwrap();
        assert_eq!(
            playlists.iter().find(|p| p.id == other.id).unwrap().name,
            "Chill Mix"
        );

        // The real Queue playlist itself is untouched.
        assert_eq!(
            playlists.iter().find(|p| p.id == queue.id).unwrap().name,
            "Queue"
        );
    }

    #[test]
    fn test_queue_is_idempotent_and_flagged() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        let manager = PlaylistManager::new(db_arc.clone()).unwrap();

        let q1 = manager.queue().unwrap();
        let q2 = manager.queue().unwrap();
        assert_eq!(q1.id, q2.id, "queue() must not create duplicates");
        assert!(q1.is_queue);
        assert_eq!(manager.get_playlists().unwrap().len(), 1);

        // Ordinary playlists are never flagged as the Queue.
        let other = manager.create_playlist("Road Trip").unwrap();
        assert!(!other.is_queue);
        let listed = manager.get_playlists().unwrap();
        assert!(listed.iter().find(|p| p.id == q1.id).unwrap().is_queue);
        assert!(!listed.iter().find(|p| p.id == other.id).unwrap().is_queue);
    }

    #[test]
    fn test_replace_queue_swaps_contents_and_is_undoable() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        {
            let conn = db_arc.pool.get().unwrap();
            for i in 1..=3 {
                conn.execute(
                    "INSERT INTO songs (title, artist, path) VALUES (?1, 'A', ?2)",
                    params![format!("Song {i}"), format!("/s{i}.mp3")],
                )
                .unwrap();
            }
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let (queue_id, items) = manager.replace_queue(&[1, 2]).unwrap();
        assert_eq!(items.len(), 2);

        let (queue_id_2, items) = manager.replace_queue(&[3]).unwrap();
        assert_eq!(
            queue_id, queue_id_2,
            "replace must reuse the same Queue row"
        );
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].song.as_ref().unwrap().title.as_deref(),
            Some("Song 3")
        );

        // The replacement went through the normal edit ops, so undoing the
        // add restores the pre-replace state step by step.
        manager.undo(queue_id_2).unwrap(); // undo add of [3]
        manager.undo(queue_id_2).unwrap(); // undo removal of [1, 2]
        let tracks = manager.get_playlist_tracks(queue_id).unwrap();
        assert_eq!(tracks.len(), 2);
    }

    #[test]
    fn test_playlist_crud() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        let manager = PlaylistManager::new(db_arc.clone()).unwrap();

        let pl = manager.create_playlist("Chill Mix").unwrap();
        let pl_id = pl.id;
        assert!(pl_id > 0);

        let playlists = manager.get_playlists().unwrap();
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].name, "Chill Mix");

        manager.rename_playlist(pl_id, "Chill Beats").unwrap();
        let playlists = manager.get_playlists().unwrap();
        assert_eq!(playlists[0].name, "Chill Beats");

        manager.delete_playlist(pl_id).unwrap();
        let playlists = manager.get_playlists().unwrap();
        assert_eq!(playlists.len(), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_sync_all_auto_playlists_cooperative_allows_concurrent_queue_replace() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        {
            let conn = db_arc.pool.get().unwrap();
            for i in 1..=5 {
                conn.execute(
                    "INSERT INTO songs (title, artist, path) VALUES (?1, 'Artist', ?2)",
                    params![format!("Track {i}"), format!("/t{i}.mp3")],
                )
                .unwrap();
            }
        }

        let manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let playlists = std::sync::Arc::new(tokio::sync::Mutex::new(manager));

        // Spawn cooperative sync
        let playlists_clone = playlists.clone();
        let sync_handle =
            tokio::spawn(
                async move { sync_all_auto_playlists_cooperative(&playlists_clone).await },
            );

        // Concurrently replace queue
        let (queue_id, items) = with_playlists(&playlists, |pm| pm.replace_queue(&[1, 2]))
            .await
            .unwrap();
        assert_eq!(items.len(), 2);
        assert!(queue_id > 0);

        let res = sync_handle.await.unwrap();
        assert!(res.is_ok());
    }

    /// The Daypart Mix must be written before the genre pass starts, so the
    /// pinned tile never trails the Home greeting while hundreds of genre
    /// playlists are built (#2172).
    #[tokio::test(flavor = "multi_thread")]
    async fn test_daypart_mix_syncs_before_the_genre_pass() {
        const GENRES: i64 = 40;
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        {
            let mut conn = db_arc.pool.get().unwrap();
            let tx = conn.transaction().unwrap();
            for genre in 0..GENRES {
                for track in 0..auto_sync::MIN_LIBRARY_SONGS_FOR_AUTO_PLAYLIST {
                    tx.execute(
                        "INSERT INTO songs (title, artist, path, genre, source) VALUES (?1, 'Artist', ?2, ?3, 1)",
                        params![
                            format!("Track {genre}-{track}"),
                            format!("/g{genre}/t{track}.mp3"),
                            format!("Genre {genre}")
                        ],
                    )
                    .unwrap();
                }
            }
            tx.commit().unwrap();
        }
        let count = |like: &'static str| -> i64 {
            db_arc
                .pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM playlists WHERE dynamic_spec LIKE ?1",
                    [like],
                    |r| r.get(0),
                )
                .unwrap()
        };

        let manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let playlists = std::sync::Arc::new(tokio::sync::Mutex::new(manager));
        let playlists_clone = playlists.clone();
        let sync_handle =
            tokio::spawn(
                async move { sync_all_auto_playlists_cooperative(&playlists_clone).await },
            );

        let started = std::time::Instant::now();
        while count("tag:%") == 0 {
            assert!(started.elapsed().as_secs() < 60, "genre pass never started");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        assert_eq!(
            count("daypart:%"),
            1,
            "the genre pass started before the Daypart Mix was written"
        );

        sync_handle.await.unwrap().unwrap();
    }

    /// A large library's genre pass must not hold the playlists lock for all
    /// of its tags: Play (`replace_queue`) has to get in between them rather
    /// than wait for the whole pass (#1968).
    #[tokio::test(flavor = "multi_thread")]
    async fn test_genre_sync_lets_queue_replace_in_between_tags() {
        const GENRES: i64 = 40;
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        {
            let mut conn = db_arc.pool.get().unwrap();
            let tx = conn.transaction().unwrap();
            for genre in 0..GENRES {
                for track in 0..auto_sync::MIN_LIBRARY_SONGS_FOR_AUTO_PLAYLIST {
                    tx.execute(
                        "INSERT INTO songs (title, artist, path, genre, source) VALUES (?1, 'Artist', ?2, ?3, 1)",
                        params![
                            format!("Track {genre}-{track}"),
                            format!("/g{genre}/t{track}.mp3"),
                            format!("Genre {genre}")
                        ],
                    )
                    .unwrap();
                }
            }
            tx.commit().unwrap();
        }
        let genre_playlists = || -> i64 {
            db_arc
                .pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM playlists WHERE dynamic_spec LIKE 'tag:%'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };

        let manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let playlists = std::sync::Arc::new(tokio::sync::Mutex::new(manager));
        let playlists_clone = playlists.clone();
        let sync_handle =
            tokio::spawn(
                async move { sync_all_auto_playlists_cooperative(&playlists_clone).await },
            );

        // Wait until the genre pass is under way, then ask for the queue.
        let started = std::time::Instant::now();
        while genre_playlists() == 0 {
            assert!(started.elapsed().as_secs() < 60, "genre pass never started");
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        let (_, items) = with_playlists(&playlists, |pm| pm.replace_queue(&[1, 2]))
            .await
            .unwrap();
        assert_eq!(items.len(), 2);
        let built_when_queue_replaced = genre_playlists();
        assert!(
            built_when_queue_replaced < GENRES,
            "replace_queue waited for the whole genre pass ({built_when_queue_replaced} of {GENRES} built)"
        );

        sync_handle.await.unwrap().unwrap();
        assert_eq!(
            genre_playlists(),
            GENRES,
            "the pass still builds every genre"
        );
    }

    #[test]
    fn write_atomic_replaces_file_and_cleans_up_temp() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Mix.m3u8");
        std::fs::write(&target, b"old-content").unwrap();

        write_atomic(&target, b"new-content").unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"new-content");
        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["Mix.m3u8"]);
    }

    #[test]
    fn write_atomic_failure_leaves_existing_state_intact_and_cleans_temp() {
        let dir = tempfile::tempdir().unwrap();

        // Missing parent directory: File::create fails before rename.
        let missing = dir.path().join("no_such_dir").join("Mix.m3u");
        assert!(write_atomic(&missing, b"data").is_err());

        // Target is a directory: temp write succeeds, rename fails, temp is cleaned up.
        let target_dir = dir.path().join("ExistingDir.m3u");
        std::fs::create_dir(&target_dir).unwrap();
        assert!(write_atomic(&target_dir, b"data").is_err());
        assert!(target_dir.is_dir());
        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["ExistingDir.m3u"]);
    }

    #[test]
    fn atomic_temp_path_is_ignored_by_playlist_and_audio_filters() {
        let tmp = atomic_temp_path(std::path::Path::new("library/Mix.m3u8"));
        assert!(!file_sync::is_playlist_file(&tmp));
        assert!(!crate::collection::is_audio_file(&tmp));
    }

    #[test]
    fn a_station_that_lost_its_song_row_gets_one_back_when_listed() {
        let (_dir, db) = setup_test_db();
        let db = Arc::new(db);
        let mut manager = PlaylistManager::new(Arc::clone(&db)).unwrap();
        let list = manager.create_playlist("Stations").unwrap();
        db.pool
            .get()
            .unwrap()
            .execute_batch(&format!(
                "INSERT INTO radio_directory (stationuuid, name, url_resolved)
                 VALUES ('uuid-1', 'Orphan', 'https://example.com/uuid-1');
                 INSERT INTO playlist_items (playlist_id, position, uuid, url)
                 VALUES ({}, 0, 'item', 'radio://uuid-1');",
                list.id
            ))
            .unwrap();

        let items = manager.get_playlist_tracks(list.id).unwrap();
        let song_id = items[0].song.as_ref().unwrap().id;
        assert!(song_id > 0);
        manager.replace_queue(&[song_id]).unwrap();
    }

    #[test]
    fn a_song_that_cannot_be_queued_leaves_the_queue_as_it_was() {
        let (_dir, db) = setup_test_db();
        let db = Arc::new(db);
        let mut manager = PlaylistManager::new(Arc::clone(&db)).unwrap();
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT INTO songs (id, path, source) VALUES (1, '/a.flac', 2)",
                [],
            )
            .unwrap();
        manager.replace_queue(&[1]).unwrap();

        assert!(manager.replace_queue(&[1, 0]).is_err());

        let queue = manager.queue().unwrap();
        let items = manager.get_playlist_tracks(queue.id).unwrap();
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn reorder_playlists_preserves_omitted_slots_and_ignores_unknown_or_duplicate_ids() {
        let (_dir, db) = setup_test_db();
        let db = Arc::new(db);
        let manager = PlaylistManager::new(Arc::clone(&db)).unwrap();

        let a = manager.create_playlist("Custom A").unwrap();
        let r1 = manager.create_station_list("Radio 1").unwrap();
        let b = manager.create_playlist("Custom B").unwrap();
        let r2 = manager.create_station_list("Radio 2").unwrap();
        let r3 = manager.create_station_list("Radio 3").unwrap();

        // Newly created playlists append in order after the bootstrapped Queue.
        let names = |pm: &PlaylistManager| -> Vec<String> {
            pm.get_playlists()
                .unwrap()
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(
            names(&manager),
            vec!["Custom A", "Radio 1", "Custom B", "Radio 2", "Radio 3"]
        );

        // Reordering only the station lists swaps them within their own slots;
        // Custom A and Custom B never move. Unknown and duplicate IDs are ignored.
        manager
            .reorder_playlists(&[r3.id, 999999, r1.id, r3.id, r2.id])
            .unwrap();
        assert_eq!(
            names(&manager),
            vec!["Custom A", "Radio 3", "Custom B", "Radio 1", "Radio 2"]
        );

        // Empty or single-ID reorder is a no-op.
        manager.reorder_playlists(&[]).unwrap();
        manager.reorder_playlists(&[r1.id]).unwrap();
        assert_eq!(
            names(&manager),
            vec!["Custom A", "Radio 3", "Custom B", "Radio 1", "Radio 2"]
        );

        // Unused bindings check
        let _ = (a, b);
    }
}
