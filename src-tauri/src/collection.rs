//! Collection module — library scanner, file watcher, and DB integration.

use crate::{
    covermanager::{folder_art_rank, CoverManager},
    db::Database,
    library_paths,
    models::{
        local_song_where, FileType, MusicDirectory, PruneResult, QueuePopulationMode, ScanPhase,
        ScanProgress, Song, SongSource,
    },
};
use anyhow::{Context, Result};
use luminous_metadata::{cue, dr};
use rayon::prelude::*;

use rusqlite::params;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};
use walkdir::WalkDir;

/// Chunk size for batching per-file DB writes into transactions during a
/// library scan, instead of one implicit-autocommit write per file. Also
/// bounds how many decoded `Song`s are held in memory at once.
const SCAN_WRITE_BATCH_SIZE: usize = 300;

/// How many files a scan processes between `scan-progress` events — both
/// for unchanged files skipped by the mtime check and for the parallel
/// tag-read sub-chunks within a write batch. Keeps the progress counter
/// moving steadily without flooding the frontend with events (#1243).
const SCAN_PROGRESS_INTERVAL: usize = 50;

/// Thread count for the scan's parallel tag-reading pool. Leaves headroom
/// below the machine's full core count so a scan doesn't compete with the
/// audio playback thread or background analysis for CPU.
pub(crate) fn scan_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .saturating_sub(2)
        .max(1)
}

mod folder_art;
mod query;
pub(crate) mod reconcile;
pub mod relocate;
pub mod safeguard;
mod scan_gate;
pub mod suggestions;
mod watcher;
pub(crate) use query::MISSING_CORE_TAGS_SQL;
pub(crate) use reconcile::resolve_case_insensitive_path;
pub use safeguard::{MassRemovalIncident, MassRemovalRegistry, SafeguardVerdict};
pub use scan_gate::ScanGate;
pub use watcher::{library_folders_changed, FolderWatch, SelfWriteTracker, WatcherPauseGuard};

/// What started a library scan — recorded with its timings so repeated
/// whole-library rescans (e.g. one per watcher event on a network share) are
/// visible in the diagnostics export.
#[derive(Debug, Clone, Copy)]
pub enum ScanTrigger {
    /// The frontend asked without saying why (older callers, or an unrecognised reason).
    Requested,
    /// Scan-on-startup.
    Startup,
    /// A rescan the user clicked in Settings (including force rescans).
    Manual,
    /// A watched folder was added.
    FolderAdded,
    /// A watched folder was removed.
    FolderRemoved,
    /// A watched folder was re-linked to a new location.
    FolderRelocated,
    /// The file watcher lost events (buffer overflow) and can't know what changed.
    WatcherOverflow,
    /// The file watcher saw a directory added or changed.
    WatcherDirectoryChange,
    /// "Scan this folder" in the Files view (#1841).
    Folder,
}

impl ScanTrigger {
    /// Maps the reason string the frontend sends with `scan_directories`.
    pub fn from_reason(reason: Option<&str>) -> Self {
        match reason {
            Some("startup") => Self::Startup,
            Some("manual") => Self::Manual,
            Some("folder_added") => Self::FolderAdded,
            Some("folder_removed") => Self::FolderRemoved,
            Some("folder_relocated") => Self::FolderRelocated,
            Some("folder") => Self::Folder,
            _ => Self::Requested,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Startup => "startup",
            Self::Manual => "manual",
            Self::FolderAdded => "folder added",
            Self::FolderRemoved => "folder removed",
            Self::FolderRelocated => "folder relocated",
            Self::WatcherOverflow => "watcher overflow",
            Self::WatcherDirectoryChange => "watcher directory change",
            Self::Folder => "folder",
        }
    }
}

/// Wall-clock cost and file counts of one `scan_all_core` run. `tag_read_ms`
/// covers reading tags and writing rows, which are interleaved per batch.
#[derive(Debug, Default, Clone)]
pub struct ScanReport {
    pub force: bool,
    /// The scan did nothing because a running full scan already covers it
    /// (see `ScanGate`); every count below is zero.
    pub skipped: bool,
    pub directories: usize,
    pub files_found: usize,
    pub cue_sheets: usize,
    pub unchanged: usize,
    pub reread: usize,
    pub failed: usize,
    pub marked_unavailable: usize,
    /// Number of tracks whose metadata changed outside Luminous and was
    /// recorded as `HistoryActor::Scan` tag history during this scan.
    pub external_changes: usize,
    /// Paths whose rows this scan wrote (new or re-read files), so a caller can
    /// act on exactly what the scan picked up — e.g. auto-organize.
    pub upserted_paths: Vec<String>,
    /// Playlist files (`.m3u`, `.pls`, ...) found in the walked folders, for
    /// `scan_all` to sync into file-backed playlists (#2280).
    pub playlist_files: Vec<PathBuf>,
    /// The folders this scan walked that were there to walk; a linked
    /// playlist file under one of them that the scan didn't find is gone.
    pub walked_roots: Vec<PathBuf>,
    pub artwork_albums: usize,
    pub remote_art_fetches: usize,
    pub discovery_ms: u128,
    pub partition_ms: u128,
    pub partition_reconcile_ms: u128,
    pub partition_dedup_ms: u128,
    pub partition_stamps_ms: u128,
    pub partition_stat_ms: u128,
    pub partition_fallback_stats: usize,
    pub partition_untrustworthy_mtimes: usize,
    pub tag_read_ms: u128,
    pub missing_check_ms: u128,
    pub dr_logs_ms: u128,
    pub artwork_ms: u128,
    pub total_ms: u128,
}

impl ScanReport {
    /// One line for the log and the diagnostics export.
    pub fn summary(&self, trigger: ScanTrigger) -> String {
        if self.skipped {
            return format!(
                "scan ({}): skipped, a running full scan already covers it",
                trigger.label()
            );
        }
        let partition_breakdown = if self.partition_ms > 0 {
            format!(
                " (reconcile {} ms, dedup {} ms, stamps {} ms, stat {} ms)",
                self.partition_reconcile_ms,
                self.partition_dedup_ms,
                self.partition_stamps_ms,
                self.partition_stat_ms,
            )
        } else {
            String::new()
        };
        let mut stamp_notes = Vec::new();
        if self.partition_fallback_stats > 0 {
            stamp_notes.push(format!(
                "{} fallback stat(s)",
                self.partition_fallback_stats
            ));
        }
        if self.partition_untrustworthy_mtimes > 0 {
            stamp_notes.push(format!(
                "{} untrustworthy mtime(s)",
                self.partition_untrustworthy_mtimes
            ));
        }
        let stamp_suffix = if stamp_notes.is_empty() {
            String::new()
        } else {
            format!(" [{}]", stamp_notes.join(", "))
        };
        format!(
            "scan ({}{}): total {} ms | {} dir(s), {} file(s) found, {} CUE sheet(s), \
             {} unchanged, {} re-read, {} failed, {} marked unavailable, {} external change(s) | \
             discovery {} ms, moved-file reconcile + mtime check {} ms{partition_breakdown}{stamp_suffix}, \
             tag read+write {} ms, missing check {} ms, \
             DR logs {} ms, artwork {} ms ({} album(s), {} remote fetch(es))",
            trigger.label(),
            if self.force { ", force" } else { "" },
            self.total_ms,
            self.directories,
            self.files_found,
            self.cue_sheets,
            self.unchanged,
            self.reread,
            self.failed,
            self.marked_unavailable,
            self.external_changes,
            self.discovery_ms,
            self.partition_ms,
            self.tag_read_ms,
            self.missing_check_ms,
            self.dr_logs_ms,
            self.artwork_ms,
            self.artwork_albums,
            self.remote_art_fetches,
        )
    }
}

#[derive(Debug)]
pub struct CollectionScanner {
    db: Arc<Database>,
    /// When set, a scan only looks for new and changed files inside this
    /// folder (see [`CollectionScanner::scoped_to`]).
    scope: Option<PathBuf>,
}

/// Runs a synchronous `CollectionScanner` operation (any of its non-`async`
/// methods, including the `query` submodule's) on a blocking thread rather
/// than the tokio worker calling this (#1097, #1102). Mirrors
/// `tags::with_tag_manager`: `CollectionScanner` isn't held behind a shared
/// `AppState` mutex — callers construct a fresh one per command — so this
/// offloads via `spawn_blocking` rather than `block_in_place`.
pub async fn with_collection_scanner<F, R>(db: Arc<Database>, f: F) -> Result<R>
where
    F: FnOnce(&CollectionScanner) -> Result<R> + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let scanner = CollectionScanner::new(db);
        f(&scanner)
    })
    .await
    .map_err(|e| anyhow::anyhow!("collection scanner task panicked: {e}"))?
}

#[derive(Debug, Clone)]
pub(crate) struct ConfiguredWebDavServer {
    #[allow(dead_code)]
    pub id: i64,
    pub url: String,
}

pub(crate) fn load_active_webdav_servers(
    conn: &rusqlite::Connection,
) -> (HashSet<i64>, Vec<ConfiguredWebDavServer>) {
    let mut song_ids = HashSet::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT song_id FROM webdav_cache \
         WHERE song_id IS NOT NULL \
           AND server_id IN (SELECT id FROM webdav_servers)",
    ) {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, i64>(0)) {
            for id in rows.flatten() {
                song_ids.insert(id);
            }
        }
    }

    let mut servers = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, url FROM webdav_servers") {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok(ConfiguredWebDavServer {
                id: row.get(0)?,
                url: row.get(1)?,
            })
        }) {
            for server in rows.flatten() {
                servers.push(server);
            }
        }
    }

    (song_ids, servers)
}

/// Matches a song's HTTP(S) URL against a WebDAV server's base URL.
/// Compares scheme, host, port, and URL path prefix, ignoring credentials.
pub(crate) fn song_matches_webdav_server(song_url_str: &str, server_url_str: &str) -> bool {
    let Ok(song_url) = reqwest::Url::parse(song_url_str) else {
        return false;
    };
    let Ok(server_url) = reqwest::Url::parse(server_url_str) else {
        return false;
    };

    if song_url.scheme() != server_url.scheme() {
        return false;
    }
    if song_url.host_str().map(|h| h.to_lowercase())
        != server_url.host_str().map(|h| h.to_lowercase())
    {
        return false;
    }
    if song_url.port_or_known_default() != server_url.port_or_known_default() {
        return false;
    }

    let server_path = server_url.path().trim_end_matches('/');
    if server_path.is_empty() {
        true
    } else {
        let song_path = song_url.path();
        song_path == server_path || song_path.starts_with(&format!("{server_path}/"))
    }
}

/// Checks whether a WebDAV song is orphaned because its WebDAV server was actually removed.
/// Returns false if the song belongs to any currently configured WebDAV server
/// (even if the server is offline/unavailable or disabled/detached).
pub(crate) fn is_webdav_song_orphaned(
    song_id: i64,
    song_path: Option<&str>,
    active_song_ids: &HashSet<i64>,
    active_servers: &[ConfiguredWebDavServer],
) -> bool {
    if active_servers.is_empty() {
        return true;
    }
    if active_song_ids.contains(&song_id) {
        return false;
    }
    if let Some(path) = song_path {
        if active_servers
            .iter()
            .any(|s| song_matches_webdav_server(path, &s.url))
        {
            return false;
        }
    }
    true
}

/// Ids of every configured OpenSubsonic server (enabled or not).
pub(crate) fn load_subsonic_server_ids(conn: &rusqlite::Connection) -> HashSet<i64> {
    let mut ids = HashSet::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id FROM subsonic_servers") {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, i64>(0)) {
            ids.extend(rows.flatten());
        }
    }
    ids
}

/// Checks whether an OpenSubsonic song is orphaned because its server was
/// removed. Its `subsonic://{server_id}/…` path names the server directly, so
/// unlike WebDAV there's no URL matching involved. A song whose server still
/// exists is never orphaned, even while the server is offline or disabled —
/// its availability is owned by the server sync.
pub(crate) fn is_subsonic_song_orphaned(
    song_path: Option<&str>,
    server_ids: &HashSet<i64>,
) -> bool {
    match song_path.and_then(crate::subsonic::parse_track_uri) {
        Some((server_id, _)) => !server_ids.contains(&server_id),
        None => true,
    }
}

/// Derives the display name for a watched music directory.
/// Prefers `dir.nickname` if non-empty; falls back to the folder name
/// (the last path segment of its path), or the full path if no segment.
pub fn directory_display_name(dir: &MusicDirectory) -> String {
    if let Some(ref nick) = dir.nickname {
        let trimmed = nick.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let p = Path::new(&dir.path);
    p.file_name()
        .map(|f| f.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| dir.path.clone())
}

/// Matches `path` against known `dirs` to find the owning directory's ID and display name.
/// Falls back to the parent folder's name if no watched directory matches.
pub fn resolve_path_directory(
    path: &Path,
    dirs: &[MusicDirectory],
) -> (Option<i64>, Option<String>) {
    if let Some(dir) = dirs.iter().find(|d| {
        path.starts_with(Path::new(&d.path))
            || path
                .to_string_lossy()
                .to_lowercase()
                .replace('\\', "/")
                .starts_with(&d.path.to_lowercase().replace('\\', "/"))
    }) {
        return (Some(dir.id), Some(directory_display_name(dir)));
    }
    if dirs.len() == 1 {
        return (Some(dirs[0].id), Some(directory_display_name(&dirs[0])));
    }
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|f| f.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty());
    (None, parent_name)
}

/// Optional pre-computed context from an active library scan so
/// `find_missing_song_ids_with` can skip redundant `stat()` calls for paths
/// already discovered during `WalkDir` and parallelize any remaining disk
/// checks on the scan's bounded thread pool (#2366).
#[derive(Default)]
struct MissingCheckContext<'a> {
    /// Normalized path keys (`library_paths::key`) of audio files and
    /// CUE-claimed media files seen during the current scan's discovery.
    known_keys: Option<&'a HashSet<String>>,
    /// Bounded thread pool for parallelizing fallback `Path::exists()` checks.
    pool: Option<&'a rayon::ThreadPool>,
}

impl CollectionScanner {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db, scope: None }
    }

    /// A scanner whose scans look for new and changed files only inside
    /// `folder`, which must be a watched folder or inside one (anywhere else,
    /// or inside a reserved folder, they find nothing). The missing-file check
    /// still covers the whole library: it asks whether each song's own file
    /// exists, never whether the scan found it, so songs outside `folder` are
    /// never taken for deleted.
    pub fn scoped_to(mut self, folder: PathBuf) -> Self {
        self.scope = Some(folder);
        self
    }

    /// Register `path` as a watched music directory. Silently a no-op (not
    /// an error) if it's already registered. Doesn't itself scan for
    /// songs — the caller (`commands::collection::add_directory`) separately
    /// (re)starts the file watcher, and the frontend triggers the initial
    /// scan.
    pub fn add_directory(&self, path: &str) -> Result<MusicDirectory> {
        let conn = self.db.pool.get()?;
        conn.execute(
            "INSERT OR IGNORE INTO directories (path) VALUES (?1)",
            params![path],
        )?;
        let id = conn.last_insert_rowid();
        Ok(MusicDirectory {
            id,
            path: path.to_string(),
            is_available: std::path::Path::new(path).exists(),
            nickname: None,
            icon: None,
            color: None,
        })
    }

    /// Remove a directory from the watched list (songs remain but are marked unavailable).
    pub fn remove_directory(&self, path: &str) -> Result<()> {
        let conn = self.db.pool.get()?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM directories WHERE path = ?1", params![path])?;

        // Mark all songs under this directory as unavailable
        let mut to_mark = Vec::new();
        {
            let sql = format!(
                "SELECT id, path FROM songs WHERE {local_where}",
                local_where = local_song_where("")
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map([], |row| {
                let id: i64 = row.get(0)?;
                let p: String = row.get(1)?;
                Ok((id, p))
            })?;

            let target_dir = std::path::Path::new(path);
            for (id, p) in rows.flatten() {
                if std::path::Path::new(&p).starts_with(target_dir) {
                    to_mark.push(id);
                }
            }
        }

        if !to_mark.is_empty() {
            let mut upd_stmt = tx.prepare("UPDATE songs SET unavailable = 1 WHERE id = ?1")?;
            for id in to_mark {
                upd_stmt.execute(params![id])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// List all watched directories.
    pub fn get_directories(&self) -> Result<Vec<MusicDirectory>> {
        let conn = self.db.pool.get()?;
        let mut stmt =
            conn.prepare("SELECT id, path, nickname, icon, color FROM directories ORDER BY path")?;
        let dirs = stmt
            .query_map([], |row| {
                let path: String = row.get(1)?;
                let is_available = std::path::Path::new(&path).exists();
                Ok(MusicDirectory {
                    id: row.get(0)?,
                    path,
                    is_available,
                    nickname: row.get(2)?,
                    icon: row.get(3)?,
                    color: row.get(4)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(dirs)
    }

    /// The folders a scan walks, each with the watched folder it belongs to:
    /// every watched folder, or for a scoped scan only the scope, under the
    /// innermost watched folder holding it. A scope that is in no watched
    /// folder, or inside a reserved one, walks nothing.
    fn walk_roots<'a>(&self, dirs: &'a [MusicDirectory]) -> Vec<(&'a MusicDirectory, PathBuf)> {
        let Some(scope) = &self.scope else {
            return dirs.iter().map(|d| (d, PathBuf::from(&d.path))).collect();
        };
        let scope_str = scope.to_string_lossy();
        let Some(dir) = dirs
            .iter()
            .filter(|d| {
                library_paths::same(scope, Path::new(&d.path))
                    || library_paths::is_under(&scope_str, &d.path)
            })
            .max_by_key(|d| d.path.len())
        else {
            return Vec::new();
        };
        if is_in_reserved_folder(scope, Path::new(&dir.path)) {
            return Vec::new();
        }
        vec![(dir, scope.clone())]
    }

    /// Update metadata (nickname, icon, color) for a watched directory.
    pub fn update_directory_metadata(
        &self,
        id: i64,
        nickname: Option<String>,
        icon: Option<String>,
        color: Option<String>,
    ) -> Result<()> {
        let conn = self.db.pool.get()?;
        conn.execute(
            "UPDATE directories SET nickname = ?1, icon = ?2, color = ?3 WHERE id = ?4",
            params![nickname, icon, color, id],
        )?;
        Ok(())
    }
    /// Returns ids of songs (from `path`) whose file no longer exists on disk, excluding
    /// any song that lives under a watched directory root which is currently unreachable.
    ///
    /// A disconnected network share or a sleeping external drive makes every file under it
    /// look identically "gone" to a plain `Path::exists()` check, so without this guard a
    /// scan that happens to run while a watched drive is unmounted would read as "the user
    /// deleted their whole library" and hard-delete every song under it. Treating "can't
    /// currently verify" as distinct from "confirmed missing" keeps that from happening.
    fn find_missing_song_ids(
        &self,
        conn: &rusqlite::Connection,
        only_available: bool,
    ) -> Result<Vec<i64>> {
        self.find_missing_song_ids_with(conn, only_available, &MissingCheckContext::default())
    }

    fn find_missing_song_ids_with(
        &self,
        conn: &rusqlite::Connection,
        only_available: bool,
        ctx: &MissingCheckContext<'_>,
    ) -> Result<Vec<i64>> {
        let watched = WatchedFolders::load(conn)?;

        let (active_webdav_song_ids, active_webdav_servers) = load_active_webdav_servers(conn);
        let subsonic_server_ids = load_subsonic_server_ids(conn);
        let onedrive_song_ids = crate::onedrive::music_source::linked_song_ids(conn);

        let query = if only_available {
            "SELECT id, path, source FROM songs WHERE path IS NOT NULL AND unavailable = 0"
        } else {
            "SELECT id, path, source FROM songs WHERE path IS NOT NULL"
        };
        let mut stmt = conn.prepare(query)?;
        let rows = stmt.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let path: String = row.get(1)?;
            let source = SongSource::from(row.get::<_, i64>(2)?);
            Ok((id, path, source))
        })?;

        let mut missing = Vec::new();
        let mut to_stat: Vec<(i64, String)> = Vec::new();
        for (id, path, source) in rows.flatten() {
            // WebDAV songs:
            // If the WebDAV server still exists (even if offline/unavailable or disabled/detached),
            // Path::exists() check must not run on their HTTP URLs and they must not be pruned.
            // But if the WebDAV server was actually removed (no matching server in webdav_servers),
            // the song is orphaned and should be cleaned up.
            if source.is_webdav() {
                if is_webdav_song_orphaned(
                    id,
                    Some(&path),
                    &active_webdav_song_ids,
                    &active_webdav_servers,
                ) {
                    missing.push(id);
                }
                continue;
            }
            // OpenSubsonic songs: same rule, keyed on the server id in their
            // `subsonic://` path rather than a URL prefix.
            if source.is_subsonic() {
                if is_subsonic_song_orphaned(Some(&path), &subsonic_server_ids) {
                    missing.push(id);
                }
                continue;
            }
            // OneDrive songs: orphaned once no drive item links to them (their
            // file left every picked folder, or the folder was removed). Signing
            // out keeps the links, so a signed-out library is never pruned.
            if source == SongSource::OneDrive {
                if !onedrive_song_ids.contains(&id) {
                    missing.push(id);
                }
                continue;
            }
            // Live internet radio stations (`radio://` URIs) never exist on disk;
            // their lifecycle is managed by `radio_directory::gc_unreferenced_stations`.
            if source.is_live_stream() || path.starts_with(crate::media_source::RADIO_URI_SCHEME) {
                continue;
            }

            let p = Path::new(&path);

            // A library file (source 1 or 2) outside every watched folder is
            // orphaned, and one inside a reserved/system-excluded folder of its
            // watched root (e.g. a pre-upgrade import from `#recycle`) should
            // likewise be retired through the normal missing-song safeguard.
            // Opened files live outside watched folders by definition and only
            // go missing when the file itself does.
            if source.is_local() {
                match watched.root_for(p) {
                    None => {
                        missing.push(id);
                        continue;
                    }
                    Some(root) if is_in_reserved_folder(p, root) => {
                        missing.push(id);
                        continue;
                    }
                    Some(_) => {}
                }
            }

            // Positive hit in the scan's discovered path set proves the file
            // exists on disk without issuing a redundant stat() (#2366).
            if let Some(known) = ctx.known_keys {
                if known.contains(&library_paths::key(&path)) {
                    continue;
                }
            }

            to_stat.push((id, path));
        }

        if !to_stat.is_empty() {
            if let Some(pool) = ctx.pool {
                let missing_from_disk: Vec<i64> = pool.install(|| {
                    to_stat
                        .par_iter()
                        .filter_map(|(id, path)| (!Path::new(path).exists()).then_some(*id))
                        .collect()
                });
                missing.extend(missing_from_disk);
            } else {
                for (id, path) in to_stat {
                    if !Path::new(&path).exists() {
                        missing.push(id);
                    }
                }
            }
        }

        Ok(missing)
    }

    /// Soft-deletes songs whose file no longer exists on disk by flagging them `unavailable`,
    /// without ever removing rows. This is the automatic counterpart run after every scan;
    /// only the explicit "Clean Up Missing Songs" action (`prune_missing_songs`) hard-deletes.
    /// Songs under a watched directory root that can't currently be verified (see
    /// `find_missing_song_ids`) are left untouched rather than flagged.
    pub fn mark_missing_unavailable(&self) -> Result<usize> {
        self.mark_missing_unavailable_ext(|_incident, _ids| {})
    }

    /// Soft-deletes songs whose file no longer exists on disk by flagging them `unavailable`,
    /// protected by the mass-removal safeguard (#1582). If missing tracks exceed safeguard
    /// thresholds (e.g. unmounted drive), automatic marking is aborted for those tracks,
    /// database records are kept intact, and `on_incident` is called.
    pub fn mark_missing_unavailable_ext(
        &self,
        on_incident: impl FnMut(MassRemovalIncident, Vec<i64>),
    ) -> Result<usize> {
        self.mark_missing_unavailable_with(&MissingCheckContext::default(), on_incident)
    }

    fn mark_missing_unavailable_with(
        &self,
        ctx: &MissingCheckContext<'_>,
        mut on_incident: impl FnMut(MassRemovalIncident, Vec<i64>),
    ) -> Result<usize> {
        let conn = self.db.pool.get()?;
        let to_mark = self.find_missing_song_ids_with(&conn, true, ctx)?;

        let verdict = safeguard::evaluate_missing_tracks(&conn, &to_mark, false)?;
        for incident in &verdict.incidents {
            let ids = verdict.blocked_ids_for_incident(&incident.id);
            on_incident(incident.clone(), ids);
        }

        let marked = verdict.safe_ids.len();
        if !verdict.safe_ids.is_empty() {
            let tx = conn.unchecked_transaction()?;
            {
                let mut upd_stmt = tx.prepare("UPDATE songs SET unavailable = 1 WHERE id = ?1")?;
                for id in &verdict.safe_ids {
                    upd_stmt.execute(params![id])?;
                }
            }
            tx.commit()?;
            log::info!("Marked {marked} song(s) unavailable (file missing on disk)");
        }
        if !verdict.blocked_ids.is_empty() {
            log::warn!(
                "Safeguard protected {} song(s) from being marked unavailable due to potential unmounted drive",
                verdict.blocked_ids.len()
            );
        }
        Ok(marked)
    }

    /// Finds a `foo_dr.txt` sidecar (case-insensitive) directly inside
    /// `dir`, parses it, and backfills matched tracks' dynamic range fields
    /// for every local album folder whose log is new or has changed since
    /// the last scan (#57). Peak/RMS become a last-resort loudness gain
    /// source (`loudness::compute_gain`) for tracks with neither R128
    /// analysis nor a ReplayGain tag.
    pub fn resolve_dynamic_range_logs(&self) -> Result<()> {
        self.resolve_dynamic_range_logs_inner(None)
    }

    /// Resolves `foo_dr.txt` DR Meter logs using paths already collected during
    /// `WalkDir` discovery, skipping the DB query and `find_dr_log` directory
    /// reads completely when no logs were found (#2367).
    pub(crate) fn resolve_dynamic_range_logs_for(
        &self,
        dr_logs: &HashMap<PathBuf, PathBuf>,
    ) -> Result<()> {
        if dr_logs.is_empty() {
            return Ok(());
        }
        self.resolve_dynamic_range_logs_inner(Some(dr_logs))
    }

    fn resolve_dynamic_range_logs_inner(
        &self,
        discovered_logs: Option<&HashMap<PathBuf, PathBuf>>,
    ) -> Result<()> {
        let conn = self.db.pool.get()?;

        // One row per local, available song, grouped below by parent
        // directory — cheaper than a query per folder for large libraries.
        let mut stmt = conn.prepare(&format!(
            "SELECT id, path, track, title, dr_log_mtime FROM songs
             WHERE {local_where} AND path IS NOT NULL",
            local_where = local_song_where("")
        ))?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i32>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        })?;

        struct SongRow {
            id: i64,
            path: PathBuf,
            track: Option<i32>,
            title: Option<String>,
            dr_log_mtime: Option<i64>,
        }

        let mut by_dir: HashMap<PathBuf, Vec<SongRow>> = HashMap::new();
        for row in rows.filter_map(|r| r.ok()) {
            let (id, path_str, track, title, dr_log_mtime) = row;
            let path = PathBuf::from(&path_str);
            if let Some(dir) = path.parent() {
                if let Some(logs) = discovered_logs {
                    if !logs.contains_key(dir) {
                        continue;
                    }
                }
                by_dir.entry(dir.to_path_buf()).or_default().push(SongRow {
                    id,
                    path,
                    track,
                    title,
                    dr_log_mtime,
                });
            }
        }
        drop(stmt);

        let mut updated_songs = 0usize;
        let mut updated_folders = 0usize;

        for (dir, songs) in by_dir {
            let log_path = match discovered_logs {
                Some(logs) => match logs.get(&dir) {
                    Some(p) => p.clone(),
                    None => continue,
                },
                None => match find_dr_log(&dir) {
                    Some(p) => p,
                    None => continue,
                },
            };
            let Some(log_mtime) = get_mtime(&log_path) else {
                continue;
            };
            // Already parsed against this exact log revision — skip. A song
            // added to the folder since the last parse has no dr_log_mtime
            // yet, so its NULL correctly forces a re-parse of the folder.
            if songs.iter().all(|s| s.dr_log_mtime == Some(log_mtime)) {
                continue;
            }

            let Ok(content) = std::fs::read_to_string(&log_path) else {
                continue;
            };
            let log = dr::parse(&content);

            let candidates: Vec<dr::SongCandidate> = songs
                .iter()
                .map(|s| dr::SongCandidate {
                    id: s.id,
                    track_number: s.track,
                    title: s.title.clone(),
                    filename_stem: s
                        .path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default(),
                })
                .collect();
            let matches = dr::match_tracks(&log.tracks, &candidates);

            let tx = conn.unchecked_transaction()?;
            for (song_id, entry) in &matches {
                tx.execute(
                    "UPDATE songs SET dynamic_range = ?1, dynamic_range_peak = ?2, dynamic_range_rms = ?3 WHERE id = ?4",
                    params![entry.dr, entry.peak_db, entry.rms_db, song_id],
                )?;
                updated_songs += 1;
            }
            // Album-wide DR and the "parsed against this log" marker apply
            // to every song in the folder, whether or not its own track row
            // was confidently matched.
            for song in &songs {
                tx.execute(
                    "UPDATE songs SET dynamic_range_album = ?1, dr_log_mtime = ?2 WHERE id = ?3",
                    params![log.album_dr, log_mtime, song.id],
                )?;
            }
            tx.commit()?;
            updated_folders += 1;
        }

        if updated_folders > 0 {
            log::info!(
                "Parsed {updated_folders} foo_dr.txt log(s), updated dynamic range for {updated_songs} song(s)"
            );
        }

        Ok(())
    }

    /// Merges `songs` rows that point to the same physical file *and* the same
    /// CUE start offset (matched by case-insensitive path + `beginning_nanosec`)
    /// into one, keeping the row with the highest id (the most recently
    /// upserted, reflecting current tags) and re-pointing playlist membership
    /// and play history from the others before deleting them. Rolls the
    /// discarded rows' rating/playcount/skipcount/lastplayed into the survivor
    /// rather than just discarding them.
    ///
    /// Grouping includes `beginning_nanosec` so that legitimate CUE sheet
    /// siblings (#78) — multiple rows that intentionally share one physical
    /// file's path, distinguished only by their CUE start offset — are never
    /// mistaken for duplicates and collapsed into one.
    ///
    /// The path-only duplicates this actually targets can arise from a
    /// case-only rename on a case-insensitive filesystem (Windows/macOS)
    /// slipping past `reconcile_moved_songs` before that was fixed to compare
    /// against the exact-cased paths a scan actually finds on disk —
    /// libraries scanned before that fix can still carry the extra rows,
    /// hence this cleanup.
    pub fn merge_duplicate_songs(&self) -> Result<usize> {
        let conn = self.db.pool.get()?;
        Self::merge_duplicate_songs_conn(&conn)
    }

    /// Finds any pairs of rows that point to the exact same file path
    /// (compared case-insensitively, e.g. from an out-of-band case rename
    /// that bypassed `reconcile_moved_songs`) and folds them together via
    /// `merge_song_rows`.
    pub fn merge_duplicate_songs_conn(conn: &rusqlite::Connection) -> Result<usize> {
        let mut stmt =
            conn.prepare("SELECT id, path, beginning_nanosec FROM songs WHERE path IS NOT NULL")?;
        let mut rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;

        // Track the first row per (lowercased path, beginning_nanosec) without
        // allocating a Vec for every unique song; only promote colliding keys
        // into `dup_groups` so the common zero-duplicate case skips Vec allocs
        // and opens no transaction.
        let mut first_seen: HashMap<(String, i64), (i64, String)> = HashMap::new();
        let mut dup_groups: HashMap<(String, i64), Vec<(i64, String)>> = HashMap::new();
        while let Some(row) = rows.next().transpose()? {
            let (id, path, beginning_nanosec) = row;
            let key = (path.to_lowercase(), beginning_nanosec);
            if let Some(group) = dup_groups.get_mut(&key) {
                group.push((id, path));
            } else if let Some(prev) = first_seen.remove(&key) {
                dup_groups.insert(key, vec![prev, (id, path)]);
            } else {
                first_seen.insert(key, (id, path));
            }
        }
        drop(rows);
        drop(stmt);
        drop(first_seen);

        if dup_groups.is_empty() {
            return Ok(0);
        }

        let mut merged = 0usize;
        let tx = conn.unchecked_transaction()?;
        for mut entries in dup_groups.into_values() {
            // Resolve the true on-disk path casing via directory walk.
            let real_path =
                reconcile::resolve_case_insensitive_path(std::path::Path::new(&entries[0].1));
            let real_path_str = real_path.as_ref().map(|p| p.to_string_lossy().to_string());

            // If an entry already matches the real on-disk casing exactly, prefer it as the survivor.
            // Otherwise, pick the entry with the highest ID (most recently scanned/inserted).
            let exact_match_idx = if let Some(ref real_str) = real_path_str {
                entries.iter().position(|(_, p)| p == real_str)
            } else {
                None
            };

            let survivor_entry = if let Some(idx) = exact_match_idx {
                entries.remove(idx)
            } else {
                entries.sort_by_key(|(id, _)| *id);
                entries.pop().expect("len >= 2 checked above")
            };

            let survivor = survivor_entry.0;
            if let Some(ref real_str) = real_path_str {
                if real_str != &survivor_entry.1 {
                    tx.execute(
                        "UPDATE songs SET path = ?1 WHERE id = ?2",
                        rusqlite::params![real_str, survivor],
                    )?;
                }
            }

            for (dup_id, _) in entries {
                reconcile::merge_song_rows(&tx, survivor, dup_id)?;
                merged += 1;
            }
        }
        tx.commit()?;

        if merged > 0 {
            log::info!("Merged {merged} duplicate song row(s) pointing to the same file");
        }
        Ok(merged)
    }

    /// Hard-deletes songs from the database when their file no longer exists on disk or are marked unavailable.
    /// Also sweeps every watched directory for empty folders and removes them.
    ///
    /// This is only ever invoked explicitly (the "Clean Up Missing Songs" action) — automatic
    /// scans call `mark_missing_unavailable` instead, which never deletes.
    pub fn prune_missing_songs(&self) -> Result<PruneResult> {
        self.prune_missing_songs_ext(false)
    }

    /// Hard-deletes songs from the database when their file no longer exists on disk or are marked unavailable.
    /// Also sweeps every watched directory for empty folders and removes them.
    ///
    /// When `force` is false, evaluates the mass-removal safeguard (#1582). If missing tracks
    /// exceed the threshold (e.g. unmounted drive), pruning aborts and returns `blocked_incident`
    /// along with `quarantined_incidents` for registry registration.
    /// When `force` is true, bypasses the safeguard and executes the deletion.
    pub fn prune_missing_songs_ext(&self, force: bool) -> Result<PruneResult> {
        let merged_duplicates = self.merge_duplicate_songs()?;

        let conn = self.db.pool.get()?;

        let (active_webdav_song_ids, active_webdav_servers) = load_active_webdav_servers(&conn);
        let onedrive_song_ids = crate::onedrive::music_source::linked_song_ids(&conn);
        let subsonic_server_ids = load_subsonic_server_ids(&conn);

        let mut to_delete = self.find_missing_song_ids(&conn, false)?;

        let mut stmt_unavail =
            conn.prepare("SELECT id, source, path FROM songs WHERE unavailable = 1")?;
        let unavail_rows = stmt_unavail.query_map([], |row| {
            let id: i64 = row.get(0)?;
            let source = SongSource::from(row.get::<_, i64>(1)?);
            let path: Option<String> = row.get(2)?;
            Ok((id, source, path))
        })?;
        for (id, source, path) in unavail_rows.flatten() {
            if source.is_webdav() {
                // If it belongs to an existing WebDAV server (even if unavailable or detached),
                // do NOT delete it!
                if is_webdav_song_orphaned(
                    id,
                    path.as_deref(),
                    &active_webdav_song_ids,
                    &active_webdav_servers,
                ) && !to_delete.contains(&id)
                {
                    to_delete.push(id);
                }
            } else if source.is_subsonic() {
                // Same rule as WebDAV: only prune once the server itself is gone.
                if is_subsonic_song_orphaned(path.as_deref(), &subsonic_server_ids)
                    && !to_delete.contains(&id)
                {
                    to_delete.push(id);
                }
            } else if source == SongSource::OneDrive {
                // Signed-out songs stay linked to their drive items: kept.
                if !onedrive_song_ids.contains(&id) && !to_delete.contains(&id) {
                    to_delete.push(id);
                }
            } else if !to_delete.contains(&id) {
                to_delete.push(id);
            }
        }

        // Safety invariant: never delete a WebDAV song that belongs to an active server
        to_delete.retain(|&id| !active_webdav_song_ids.contains(&id));

        let mut quarantined_incidents: Vec<safeguard::MassRemovalIncidentContext> = Vec::new();
        let blocked_incident = if !force {
            let mut verdict = safeguard::evaluate_missing_tracks(&conn, &to_delete, false)?;
            if !verdict.is_all_safe() {
                log::warn!(
                    "Explicit prune encountered mass-removal safeguard ({} track(s) protected across {} incident(s))",
                    verdict.blocked_ids.len(),
                    verdict.incidents.len()
                );
                to_delete = std::mem::take(&mut verdict.safe_ids);
                for incident in &verdict.incidents {
                    let missing_song_ids = verdict.blocked_ids_for_incident(&incident.id);
                    quarantined_incidents.push(safeguard::MassRemovalIncidentContext {
                        incident: incident.clone(),
                        missing_song_ids,
                    });
                }
                verdict.incidents.into_iter().next()
            } else {
                None
            }
        } else {
            None
        };

        drop(stmt_unavail);
        drop(conn);

        let deleted_count = if !to_delete.is_empty() {
            self.delete_songs_by_id(&to_delete)?
        } else {
            0
        };

        let mut removed_folders = 0;
        for dir in self.get_directories()? {
            removed_folders += crate::organizer::remove_empty_dirs_under_root(Path::new(&dir.path));
        }

        Ok(PruneResult {
            deleted_songs: deleted_count,
            removed_folders,
            merged_duplicates,
            blocked_incident,
            quarantined_incidents,
        })
    }

    /// Hard-deletes songs by ID and cleans up what referenced them: Queue items
    /// and remote cache rows go, user playlist items stay as unavailable
    /// tracks (see `MIGRATION_82` in db/migrations).
    pub fn delete_songs_by_id(&self, ids: &[i64]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let conn = self.db.pool.get()?;
        let tx = conn.unchecked_transaction()?;
        {
            let mut del_stmt = tx.prepare("DELETE FROM songs WHERE id = ?1")?;
            for id in ids {
                del_stmt.execute(params![id])?;
            }
            crate::playlist::prune_orphaned_queue_items(&tx)?;
            tx.execute_batch("DELETE FROM webdav_cache WHERE song_id IS NULL OR server_id NOT IN (SELECT id FROM webdav_servers);")?;
            // Forget cache rows for pruned Subsonic songs, so the next sync
            // re-imports the track as new if it's still on the server.
            tx.execute_batch("DELETE FROM subsonic_cache WHERE song_id IS NULL;")?;
        }
        tx.commit()?;
        log::info!("Hard-deleted {} song(s) from database", ids.len());
        Ok(ids.len())
    }

    /// Scan all watched directories, emitting progress events to the frontend.
    /// If `force` is true, skips mtime checks and re-reads metadata for all files.
    /// `silent` marks this as a watcher-triggered catch-up scan rather than an
    /// explicit user action — see `ScanProgress::silent` (#233). Thin
    /// Tauri-facing wrapper around `scan_all_core` — see that method for the
    /// actual scan logic. Only one scan runs at a time: this waits for a running
    /// scan, or returns a `ScanReport` with `skipped` set when a running full
    /// scan already covers a scoped request (see `ScanGate`).
    pub async fn scan_all(
        &self,
        app: AppHandle,
        force: bool,
        silent: bool,
        trigger: ScanTrigger,
    ) -> Result<ScanReport> {
        // A change made after a scan has passed its folder is only seen by the
        // watcher, so no scan starts until the watches are in place.
        if let Some(state) = app.try_state::<crate::AppState>() {
            state.watcher.ready().await;
        }
        let _watcher_pause_guard = app
            .try_state::<crate::AppState>()
            .map(|state| WatcherPauseGuard::new(Arc::clone(&state.watcher_paused)));

        let app_data_dir = crate::paths::resolve_app_data_dir(&app);
        let app_for_progress = app.clone();
        // Offline master toggle (#1398): don't resolve missing art online.
        let resolve_remote_art = self
            .db
            .pool
            .get()
            .map(|conn| crate::network_policy::is_online_enabled(&conn))
            .unwrap_or(true);
        let app_for_incidents = app.clone();
        let is_folder_added = matches!(trigger, ScanTrigger::FolderAdded);
        let mut report = self
            .scan_all_core_ext(
                app_data_dir,
                force,
                silent,
                resolve_remote_art,
                move |mut progress| {
                    if is_folder_added {
                        progress.external_changes = 0;
                    }
                    let _ = app_for_progress.emit("scan-progress", progress);
                },
                move |incident, ids| {
                    if let Some(state) = app_for_incidents.try_state::<crate::AppState>() {
                        state
                            .mass_removal_registry
                            .lock()
                            .register(incident.clone(), ids);
                    }
                    let _ = app_for_incidents.emit("mass-removal-detected", incident);
                },
            )
            .await?;
        if is_folder_added {
            report.external_changes = 0;
        }
        // After the songs are saved, so the playlists' entries can match them.
        // The playlists lock is taken per file, so a library with a playlist
        // in every folder doesn't hold up Play for the whole pass (#1807).
        if let Some(state) = app.try_state::<crate::AppState>() {
            let paths = self
                .db
                .pool
                .get()
                .map_err(anyhow::Error::from)
                .and_then(|conn| {
                    crate::playlist::file_sync::scanned_playlist_files(
                        &conn,
                        &report.playlist_files,
                        &report.walked_roots,
                    )
                });
            match paths {
                Ok(paths) => {
                    let mut synced = crate::playlist::file_sync::FileSyncReport::default();
                    for path in paths {
                        match crate::playlist::with_playlists(&state.playlists, move |pm| {
                            pm.sync_playlist_files(&[path])
                        })
                        .await
                        {
                            Ok(one) => synced.merge(one),
                            Err(e) => log::warn!("Couldn't sync a library playlist file: {e}"),
                        }
                    }
                    crate::playlist::file_sync::announce(&app, &synced);
                }
                Err(e) => log::warn!("Couldn't list library playlist files to sync: {e}"),
            }
        }
        let summary = report.summary(trigger);
        log::info!("{summary}");
        crate::diagnostics::record_operation(&summary);
        Ok(report)
    }

    /// Force re-reads embedded tags for exactly these files, bypassing the
    /// mtime-skip `scan_all`/`scan_all_core` use for a normal (non-`force`)
    /// scan. A file whose mtime already matches what's on record — e.g. it
    /// was edited by a different Luminous install or another tool sharing
    /// the same music folder, or manually — is otherwise invisible to any
    /// rescan short of a full `force` one. This gives targeted callers (like
    /// the album detail view's Refresh action, #956) a way to reconcile a
    /// specific set of files from disk into the DB without paying for a
    /// full-library rescan. Thin Tauri-facing wrapper around
    /// `rescan_paths_core` — see that method for the actual logic.
    pub async fn rescan_paths(&self, app: &AppHandle, paths: Vec<PathBuf>) -> Result<()> {
        let _watcher_pause_guard = app
            .try_state::<crate::AppState>()
            .map(|state| WatcherPauseGuard::new(Arc::clone(&state.watcher_paused)));

        let app_data_dir = crate::paths::resolve_app_data_dir(app);
        self.rescan_paths_core(app_data_dir, paths).await
    }

    /// Core of `rescan_paths`, decoupled from Tauri's `AppHandle` (the
    /// covers-cache directory is passed in) so it's directly callable from
    /// tests without mocking a Tauri app — see `scan_all_core`'s doc comment
    /// for the same rationale.
    pub async fn rescan_paths_core(
        &self,
        app_data_dir: PathBuf,
        paths: Vec<PathBuf>,
    ) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }

        let cover_manager =
            CoverManager::new(Arc::clone(&self.db), app_data_dir).with_per_scan_album_dedup();

        let results: Vec<(PathBuf, Result<Song>)> =
            tauri::async_runtime::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|path| {
                        let result = read_and_prepare_song(&cover_manager, &path);
                        (path, result)
                    })
                    .collect()
            })
            .await
            .context("rescan_paths task panicked")?;

        let conn = self.db.pool.get()?;
        // Targeted callers can pass any known song's path, including a file
        // opened from outside the library — re-reading it must not add it.
        let watched = WatchedFolders::load(&conn)?;
        let tx = conn.unchecked_transaction()?;
        for (path, result) in results {
            match result {
                Ok(mut song) => {
                    song.source = watched.source_for(&path);
                    if let Err(e) = upsert_song(&tx, &song) {
                        log::warn!("Failed to save rescanned tags for {}: {e}", path.display());
                    }
                }
                Err(e) => log::warn!("Failed to read tags for {}: {e}", path.display()),
            }
        }
        tx.commit()?;
        drop(conn);

        if let Err(e) = self.merge_duplicate_songs() {
            log::warn!("Failed to merge duplicates after rescanning paths: {e}");
        }

        Ok(())
    }

    /// Core of `scan_all`, decoupled from Tauri's `AppHandle` (progress
    /// emission is a plain callback, and the covers-cache directory is
    /// passed in) so it's directly callable from tests without mocking a
    /// Tauri app — see `tests/library_scan_test.rs` and
    /// `tests/cover_art_test.rs`. `resolve_remote_art` gates Phase 3's iTunes
    /// network fallback; local embedded-art/folder-art resolution always
    /// runs regardless since neither touches the network. Tests pass
    /// `false` to keep scans deterministic and offline.
    pub async fn scan_all_core(
        &self,
        app_data_dir: PathBuf,
        force: bool,
        silent: bool,
        resolve_remote_art: bool,
        on_progress: impl FnMut(ScanProgress),
    ) -> Result<ScanReport> {
        self.scan_all_core_ext(
            app_data_dir,
            force,
            silent,
            resolve_remote_art,
            on_progress,
            |_incident, _ids| {},
        )
        .await
    }

    /// Extended variant of `scan_all_core` that receives mass-removal incident events.
    ///
    /// Only the gate wait and the remote cover fetch run on the async
    /// runtime. Everything else (walk, tag reads, DB writes, local cover art)
    /// is `scan_blocking`, run on a blocking thread so a scan of a large
    /// library never occupies a runtime worker (#2030). The blocking body
    /// sends its progress and incident events over a channel and this driver
    /// calls the callbacks, in order, so they need not be `Send + 'static`.
    pub async fn scan_all_core_ext(
        &self,
        app_data_dir: PathBuf,
        force: bool,
        silent: bool,
        resolve_remote_art: bool,
        mut on_progress: impl FnMut(ScanProgress),
        mut on_incident: impl FnMut(MassRemovalIncident, Vec<i64>) + Send,
    ) -> Result<ScanReport> {
        // One scan at a time, library-wide (#1873). Held to the end of the
        // function, so across the blocking task below: callers never cancel a
        // scan, and the permit borrows the gate so it can't move into the
        // task. A skipped scan emits no `scan-progress` event: a stray
        // `done` would clear the UI's scanning state while the scan that made
        // this one redundant is still running.
        let Some(_scan_permit) = self.db.scan_gate.acquire(self.scope.is_none()).await else {
            return Ok(ScanReport {
                force,
                skipped: true,
                ..ScanReport::default()
            });
        };
        let scan_started = Instant::now();

        let (events_tx, mut events_rx) = tokio::sync::mpsc::unbounded_channel();
        let incident_tx = events_tx.clone();
        let scanner = CollectionScanner {
            db: Arc::clone(&self.db),
            scope: self.scope.clone(),
        };
        let task = tokio::task::spawn_blocking(move || {
            scanner.scan_blocking(
                app_data_dir,
                force,
                silent,
                resolve_remote_art,
                |progress| {
                    let _ = events_tx.send(ScanEvent::Progress(progress));
                },
                move |incident, ids| {
                    let _ = incident_tx.send(ScanEvent::Incident(incident, ids));
                },
            )
        });
        // Ends when the task returns (or panics) and drops both senders.
        while let Some(event) = events_rx.recv().await {
            match event {
                ScanEvent::Progress(progress) => on_progress(progress),
                ScanEvent::Incident(incident, ids) => on_incident(incident, ids),
            }
        }
        let pending = match task.await.context("library scan task panicked")?? {
            LocalScan::Finished(report) => return Ok(report),
            LocalScan::Pending(pending) => pending,
        };
        let mut report = self.finish_scan(pending, silent, &mut on_progress).await;
        report.total_ms = scan_started.elapsed().as_millis();
        Ok(report)
    }

    /// The async tail of a scan: remote cover lookups for albums the blocking
    /// pass found no local art for, the covers-cache sweep, and `Done`.
    async fn finish_scan(
        &self,
        pending: PendingScan,
        silent: bool,
        on_progress: &mut impl FnMut(ScanProgress),
    ) -> ScanReport {
        let PendingScan {
            mut report,
            cover_manager,
            remote_candidates,
            artwork_started,
            total,
            total_updating_items,
            default_dir_context,
        } = pending;

        // Progress keeps the counter at `total` so the bar never moves
        // backwards; only the label changes.
        report.remote_art_fetches = remote_candidates.len();
        for candidate in remote_candidates {
            on_progress(ScanProgress {
                phase: ScanPhase::ResolvingArtwork,
                scanned: total_updating_items,
                total: total_updating_items,
                current_path: Some(candidate.display_desc),
                silent,
                directory_name: candidate.dir_name,
                directory_id: candidate.dir_id,
                external_changes: 0,
            });
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;

            if let Ok(Some(filename)) = cover_manager.fetch_remote_cover(candidate.song_id).await {
                self.set_album_art_automatic(
                    &filename,
                    &candidate.effective_artist,
                    &candidate.comp_key,
                    &candidate.raw_key,
                );
            }
        }

        report.artwork_albums = total_updating_items as usize;
        report.artwork_ms = artwork_started.elapsed().as_millis();

        // Prune orphaned covers-cache files and shrink ones cached at full
        // resolution before #1272. The grace period spares files a concurrent
        // WebDAV/Subsonic sync has written but not yet recorded on its row.
        match tokio::task::spawn_blocking(move || {
            cover_manager.sweep_cache(std::time::Duration::from_secs(10 * 60))
        })
        .await
        {
            Ok(Ok(swept)) if swept.pruned > 0 || swept.recompressed > 0 => log::info!(
                "Covers cache sweep: pruned {} orphaned, recompressed {}, reclaimed {} bytes",
                swept.pruned,
                swept.recompressed,
                swept.bytes_reclaimed
            ),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => log::warn!("Covers cache sweep failed: {e}"),
            Err(e) => log::warn!("Covers cache sweep task failed: {e}"),
        }

        // Done
        on_progress(ScanProgress {
            phase: ScanPhase::Done,
            scanned: total,
            total,
            current_path: None,
            silent,
            directory_name: default_dir_context.1,
            directory_id: default_dir_context.0,
            external_changes: report.external_changes,
        });

        report
    }

    /// Points every song of an album at an automatically resolved cover (a
    /// best-effort write: a failure just leaves the album without art).
    fn set_album_art_automatic(&self, art: &str, artist: &str, comp_key: &str, raw_key: &str) {
        if let Ok(conn) = self.db.pool.get() {
            let _ = conn.execute(
                "UPDATE songs SET art_automatic = ?1, art_unset = 0 WHERE COALESCE(NULLIF(album_artist, ''), artist) = ?2 AND (album_key = ?3 OR album_key = ?4)",
                params![art, artist, comp_key, raw_key],
            );
        }
    }

    /// The synchronous part of a scan, run on a blocking thread by
    /// `scan_all_core_ext` with the scan permit held. Reports through the
    /// plain callbacks; the async driver finishes the scan (remote cover
    /// fetch, cache sweep, `Done`) from the returned [`LocalScan`].
    fn scan_blocking(
        &self,
        app_data_dir: PathBuf,
        force: bool,
        silent: bool,
        resolve_remote_art: bool,
        mut on_progress: impl FnMut(ScanProgress),
        on_incident: impl FnMut(MassRemovalIncident, Vec<i64>),
    ) -> Result<LocalScan> {
        let dirs = self.get_directories()?;
        let mut report = ScanReport {
            force,
            directories: dirs.len(),
            ..ScanReport::default()
        };
        if dirs.is_empty() {
            // Still tell the frontend we're done — otherwise the isScanning
            // flag it optimistically set before calling this command is
            // never cleared, permanently disabling rescan/cleanup controls.
            on_progress(ScanProgress {
                phase: ScanPhase::Done,
                scanned: 0,
                total: 0,
                current_path: None,
                silent,
                directory_name: None,
                directory_id: None,
                external_changes: 0,
            });
            return Ok(LocalScan::Finished(report));
        }

        let default_dir_context = if dirs.len() == 1 {
            (Some(dirs[0].id), Some(directory_display_name(&dirs[0])))
        } else {
            (None, None)
        };

        // Phase 1: discover all files
        on_progress(ScanProgress {
            phase: ScanPhase::Discovering,
            scanned: 0,
            total: 0,
            current_path: None,
            silent,
            directory_name: default_dir_context.1.clone(),
            directory_id: default_dir_context.0,
            external_changes: 0,
        });

        let discovery_started = Instant::now();
        let mut discovered_files: Vec<DiscoveredFile> = Vec::new();
        let mut cue_paths: Vec<PathBuf> = Vec::new();
        let mut dr_log_paths: HashMap<PathBuf, PathBuf> = HashMap::new();
        let mut folder_art_by_dir: HashMap<PathBuf, PathBuf> = HashMap::new();
        for (dir, walk_root) in self.walk_roots(&dirs) {
            if walk_root.is_dir() {
                report.walked_roots.push(walk_root.clone());
            }
            let dir_name = directory_display_name(dir);
            on_progress(ScanProgress {
                phase: ScanPhase::Discovering,
                scanned: discovered_files.len() as u64,
                total: 0,
                current_path: Some(dir.path.clone()),
                silent,
                directory_name: Some(dir_name),
                directory_id: Some(dir.id),
                external_changes: 0,
            });
            let walker = WalkDir::new(&walk_root)
                .follow_links(true)
                .into_iter()
                .filter_entry(|e| e.depth() == 0 || !is_reserved_dir_name(e.file_name()));
            for entry in walker.filter_map(|e| e.ok()) {
                // Reuse the FileType walkdir already fetched during directory
                // enumeration instead of issuing a second stat() per entry via
                // path.is_file(), and skip non-media entries before allocating
                // a PathBuf (#2353).
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path();
                if is_audio_file(path) {
                    // On Windows/SMB, `DirEntry::metadata()` reads the `WIN32_FIND_DATA`
                    // already returned by `FindFirstFile`/`FindNextFile` with zero extra
                    // network round-trips; capturing `FileStamp` here avoids thousands of
                    // per-file `stat()` calls in the partition phase (#2421).
                    let stamp = match entry.metadata() {
                        Ok(meta) => match FileStamp::cacheable_from_metadata(&meta) {
                            Some(s) => DiscoveredStamp::Valid(s),
                            None => DiscoveredStamp::Untrustworthy,
                        },
                        Err(_) => DiscoveredStamp::Unavailable,
                    };
                    discovered_files.push(DiscoveredFile {
                        path: path.to_path_buf(),
                        stamp,
                    });
                } else if is_cue_file(path) {
                    cue_paths.push(path.to_path_buf());
                } else if crate::playlist::file_sync::is_playlist_file(path) {
                    report.playlist_files.push(path.to_path_buf());
                } else if is_dr_log_file(path) {
                    if let Some(parent) = path.parent() {
                        dr_log_paths
                            .entry(parent.to_path_buf())
                            .or_insert_with(|| path.to_path_buf());
                    }
                } else if let Some(rank) = folder_art_rank(path) {
                    if let Some(parent) = path.parent() {
                        let best = folder_art_by_dir
                            .entry(parent.to_path_buf())
                            .or_insert_with(|| path.to_path_buf());
                        if folder_art_rank(best).is_some_and(|current| rank < current) {
                            *best = path.to_path_buf();
                        }
                    }
                }
            }
        }

        // Resolve CUE sheets (classic single-`FILE` case, #78) against the
        // audio files just discovered, and claim their referenced media file
        // so its standalone whole-file row is suppressed below in favor of
        // one row per CUE track (see `sync_cue_tracks`).
        let mut all_paths: Vec<PathBuf> = discovered_files.iter().map(|f| f.path.clone()).collect();
        let cue_jobs = resolve_cue_jobs(&cue_paths, &all_paths);
        if !cue_jobs.is_empty() {
            let claimed: std::collections::HashSet<PathBuf> =
                cue_jobs.iter().map(|j| j.media_path.clone()).collect();
            discovered_files.retain(|f| !claimed.contains(&f.path));
            all_paths.retain(|p| !claimed.contains(p));
        }

        let total = (discovered_files.len() + cue_jobs.len()) as u64;
        report.discovery_ms = discovery_started.elapsed().as_millis();
        report.files_found = discovered_files.len();
        report.cue_sheets = cue_jobs.len();
        log::info!(
            "Scan found {total} audio track source(s) ({} plain file(s), {} CUE sheet(s)) (force={force})",
            discovered_files.len(),
            cue_jobs.len()
        );

        // Phase 2: read tags
        on_progress(ScanProgress {
            phase: ScanPhase::ReadingTags,
            scanned: 0,
            total,
            current_path: None,
            silent,
            directory_name: default_dir_context.1.clone(),
            directory_id: default_dir_context.0,
            external_changes: 0,
        });

        let mut scanned = 0u64;
        let cover_manager =
            CoverManager::new(Arc::clone(&self.db), app_data_dir).with_per_scan_album_dedup();

        // Bounded thread pool shared across parallel mtime statting, tag reading,
        // and any fallback missing-track `exists()` checks (#2366). Capped below
        // the machine's full core count (rather than Rayon's global default) so
        // a library scan doesn't starve audio playback or background analysis.
        let scan_pool = rayon::ThreadPoolBuilder::new()
            .num_threads(scan_thread_count())
            .build()
            .context("failed to build scan thread pool")?;

        let tag_phase_started = Instant::now();
        {
            let conn = self.db.pool.get()?;
            let partition_started = Instant::now();

            // Repoint DB rows for files that moved to a different watched folder
            // (e.g. a library split/reorganization) before doing anything else,
            // so the per-file loop below and mark_missing_unavailable() both see
            // the corrected path instead of treating the move as delete+new-insert.
            let reconcile_started = Instant::now();
            match reconcile::reconcile_moved_songs(&conn, &all_paths) {
                Ok(0) => {}
                Ok(n) => log::info!("Reconciled {n} moved song(s) to their new path"),
                Err(e) => log::warn!("Failed to reconcile moved songs during scan: {e}"),
            }
            report.partition_reconcile_ms = reconcile_started.elapsed().as_millis();

            let dedup_started = Instant::now();
            match Self::merge_duplicate_songs_conn(&conn) {
                Ok(0) => {}
                Ok(n) => log::info!("Merged {n} duplicate song(s) during scan"),
                Err(e) => log::warn!("Failed to merge duplicate songs during scan: {e}"),
            }
            report.partition_dedup_ms = dedup_started.elapsed().as_millis();

            // Load every known (path -> FileStamp) pair in one query instead of
            // issuing a SELECT per file — for large libraries this turns
            // O(files) round-trips into a single read.
            // Opened-file rows are left out so a file the user opened before
            // its folder was watched is re-read and upgraded to a library
            // song, even when the file itself hasn't changed (#1842).
            let stamps_started = Instant::now();
            let known_stamps: HashMap<String, FileStamp> = if force {
                HashMap::new()
            } else {
                let mut stamps = HashMap::with_capacity(all_paths.len());
                let mut stmt = conn.prepare(
                    "SELECT path, mtime, filesize FROM songs WHERE unavailable = 0 AND source != ?1",
                )?;
                let rows = stmt.query_map([SongSource::OPENED_FILE_ID], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        FileStamp {
                            mtime: row.get::<_, i64>(1)?,
                            filesize: row.get::<_, Option<i64>>(2)?,
                        },
                    ))
                })?;
                for row in rows.filter_map(|r| r.ok()) {
                    stamps.insert(row.0, row.1);
                }
                stamps
            };
            report.partition_stamps_ms = stamps_started.elapsed().as_millis();

            // Read tags + resolve local art (and stat mtimes during partition)
            // in parallel across a bounded thread pool — these are disk-I/O/
            // CPU-bound per file and independent of the DB, so they're the
            // parts worth parallelizing. We deliberately cap the pool below
            // the machine's full core count (rather than using Rayon's global
            // default of one thread per core) so a library scan doesn't starve
            // the audio playback thread or background loudness/waveform
            // analysis of CPU. DB writes below stay on the single connection,
            // serialized in batched transactions, which also caps how many
            // decoded `Song`s are held in memory at once.
            let stat_started = Instant::now();

            // Reuse the `FileStamp` captured during `WalkDir` discovery whenever
            // `DirEntry::metadata()` succeeded, only falling back to parallel
            // `stat()` for entries whose metadata wasn't available during walk
            // (#2353, #2421).
            let mut needs_update: Vec<&DiscoveredFile> = Vec::new();
            for file in &discovered_files {
                match file.stamp {
                    DiscoveredStamp::Unavailable if !force => report.partition_fallback_stats += 1,
                    DiscoveredStamp::Untrustworthy => report.partition_untrustworthy_mtimes += 1,
                    _ => {}
                }
            }
            if force {
                needs_update.extend(discovered_files.iter());
            } else {
                let needs_fallback_stat = report.partition_fallback_stats > 0;
                let fallback_stamps: Vec<Option<FileStamp>> = if needs_fallback_stat {
                    scan_pool.install(|| {
                        discovered_files
                            .par_iter()
                            .map(|f| match f.stamp {
                                DiscoveredStamp::Valid(s) => Some(s),
                                DiscoveredStamp::Untrustworthy => None,
                                DiscoveredStamp::Unavailable => {
                                    FileStamp::cacheable_from_path(&f.path)
                                }
                            })
                            .collect()
                    })
                } else {
                    Vec::new()
                };

                for (idx, file) in discovered_files.iter().enumerate() {
                    let disk_stamp = match file.stamp {
                        DiscoveredStamp::Valid(s) => Some(s),
                        DiscoveredStamp::Untrustworthy => None,
                        DiscoveredStamp::Unavailable => fallback_stamps[idx],
                    };
                    let path_str = file.path.to_string_lossy();
                    if FileStamp::is_unchanged(known_stamps.get(path_str.as_ref()), disk_stamp) {
                        scanned += 1;
                        if scanned.is_multiple_of(SCAN_PROGRESS_INTERVAL as u64) {
                            let (dir_id, dir_name) = resolve_path_directory(&file.path, &dirs);
                            on_progress(ScanProgress {
                                phase: ScanPhase::ReadingTags,
                                scanned,
                                total,
                                current_path: Some(path_str.into_owned()),
                                silent,
                                directory_name: dir_name,
                                directory_id: dir_id,
                                external_changes: 0,
                            });
                        }
                        continue;
                    }
                    needs_update.push(file);
                }
            }
            report.partition_stat_ms = stat_started.elapsed().as_millis();

            report.partition_ms = partition_started.elapsed().as_millis();
            report.unchanged = scanned as usize;
            report.reread = needs_update.len();

            // Each write batch is read in smaller parallel sub-chunks with a
            // progress event after each, so the counter advances steadily
            // instead of jumping once per whole write batch (#1243).
            //
            // Tags are read with no transaction open; only the upserts run
            // inside one. Holding SQLite's single write lock across tag reads
            // (slow on network drives) starved every other writer — e.g.
            // saving a folder's nickname mid-scan hit `busy_timeout` and
            // failed.
            for chunk in needs_update.chunks(SCAN_WRITE_BATCH_SIZE) {
                let mut songs = Vec::with_capacity(chunk.len());
                for read_chunk in chunk.chunks(SCAN_PROGRESS_INTERVAL) {
                    let prepared: Vec<(PathBuf, Result<Song>)> = scan_pool.install(|| {
                        read_chunk
                            .par_iter()
                            .map(|file| {
                                (
                                    file.path.clone(),
                                    read_and_prepare_song_with(
                                        &cover_manager,
                                        &file.path,
                                        file.stamp.valid(),
                                        Some(&folder_art_by_dir),
                                    ),
                                )
                            })
                            .collect()
                    });

                    let mut last_path = None;
                    for (path, result) in prepared {
                        match result {
                            Ok(song) => songs.push((path.clone(), song)),
                            Err(e) => {
                                report.failed += 1;
                                log::warn!("Failed to read tags for {}: {e}", path.display())
                            }
                        }
                        scanned += 1;
                        last_path = Some(path);
                    }

                    let (dir_id, dir_name) = last_path
                        .as_ref()
                        .map(|p| resolve_path_directory(p, &dirs))
                        .unwrap_or_else(|| default_dir_context.clone());

                    on_progress(ScanProgress {
                        phase: ScanPhase::ReadingTags,
                        scanned,
                        total,
                        current_path: last_path.map(|p| p.to_string_lossy().to_string()),
                        silent,
                        directory_name: dir_name,
                        directory_id: dir_id,
                        external_changes: 0,
                    });
                }

                let tx = conn.unchecked_transaction()?;
                for (path, song) in &songs {
                    match upsert_song(&tx, song) {
                        Ok(changed) => {
                            report
                                .upserted_paths
                                .push(path.to_string_lossy().to_string());
                            if changed {
                                report.external_changes += 1;
                            }
                        }
                        Err(e) => log::warn!("Failed to save tags for {}: {e}", path.display()),
                    }
                }
                tx.commit()?;
            }

            // CUE-derived songs (#78) — a separate pass from the main per-file
            // loop above because one CUE sheet fans out into N `songs` rows
            // that all share its media file's `path`, so it can't go through
            // `read_and_prepare_song`/`upsert_song`'s one-row-per-path shape.
            // Like the main loop, the media file's tags are read outside the
            // transaction so the write lock is only held for the writes.
            for cue_chunk in cue_jobs.chunks(SCAN_PROGRESS_INTERVAL) {
                let mut built = Vec::with_capacity(cue_chunk.len());
                for job in cue_chunk {
                    let path_str = job.media_path.to_string_lossy().to_string();
                    let cue_stamp = FileStamp::for_cue(&job.media_path, &job.cue_path);
                    let combined_mtime = cue_stamp.map(|s| s.mtime);

                    if !force && FileStamp::is_unchanged(known_stamps.get(&path_str), cue_stamp) {
                        scanned += 1;
                        report.unchanged += 1;
                        continue;
                    }

                    match build_cue_songs(&cover_manager, job, combined_mtime) {
                        Ok(songs) => built.push((job, songs)),
                        Err(e) => {
                            report.failed += 1;
                            log::warn!("Failed to parse CUE sheet {}: {e}", job.cue_path.display())
                        }
                    }

                    scanned += 1;
                    if scanned.is_multiple_of(SCAN_PROGRESS_INTERVAL as u64) || scanned == total {
                        let (cue_dir_id, cue_dir_name) =
                            resolve_path_directory(&job.cue_path, &dirs);
                        on_progress(ScanProgress {
                            phase: ScanPhase::ReadingTags,
                            scanned,
                            total,
                            current_path: Some(job.cue_path.to_string_lossy().to_string()),
                            silent,
                            directory_name: cue_dir_name,
                            directory_id: cue_dir_id,
                            external_changes: 0,
                        });
                    }
                }

                if built.is_empty() {
                    continue;
                }
                let tx = conn.unchecked_transaction()?;
                for (job, songs) in &built {
                    match write_cue_tracks(&tx, job, songs) {
                        Ok(changed_tracks) => {
                            report.external_changes += changed_tracks;
                        }
                        Err(e) => {
                            log::warn!("Failed to save CUE sheet {}: {e}", job.cue_path.display())
                        }
                    }
                }
                tx.commit()?;
            }
        }

        report.tag_read_ms = tag_phase_started
            .elapsed()
            .as_millis()
            .saturating_sub(report.partition_ms);

        // Tag reading is finished — switch to the CheckingMissing phase before the
        // maintenance passes below (missing-file check, DR logs, artwork
        // query), which can take a while on a large library and would
        // otherwise run under a stale "Reading Tags" label (#1243).
        on_progress(ScanProgress {
            phase: ScanPhase::CheckingMissing,
            scanned: total,
            total,
            current_path: None,
            silent,
            directory_name: default_dir_context.1.clone(),
            directory_id: default_dir_context.0,
            external_changes: 0,
        });

        // Mark songs from these directories that no longer exist as unavailable.
        // This is a soft-delete only: automatic scans never hard-delete, so a watched
        // directory that's merely unreachable (asleep drive, disconnected network share)
        // at scan time can't cause data loss. Hard-deleting is reserved for the explicit
        // "Clean Up Missing Songs" action (`prune_missing_songs`).
        let missing_check_started = Instant::now();
        let mut known_keys: HashSet<String> =
            HashSet::with_capacity(all_paths.len() + cue_jobs.len());
        for p in &all_paths {
            known_keys.insert(library_paths::key(&p.to_string_lossy()));
        }
        for job in &cue_jobs {
            known_keys.insert(library_paths::key(&job.media_path.to_string_lossy()));
        }
        let missing_ctx = MissingCheckContext {
            known_keys: Some(&known_keys),
            pool: Some(&scan_pool),
        };
        match self.mark_missing_unavailable_with(&missing_ctx, on_incident) {
            Ok(marked) => report.marked_unavailable = marked,
            Err(e) => log::error!("Failed to mark missing songs during scan: {e}"),
        }
        report.missing_check_ms = missing_check_started.elapsed().as_millis();

        // Parse foo_dr.txt DR Meter logs (#57) and backfill dynamic range
        // fields for tracks in folders whose log is new or has changed.
        let dr_logs_started = Instant::now();
        if let Err(e) = self.resolve_dynamic_range_logs_for(&dr_log_paths) {
            log::error!("Failed to resolve foo_dr.txt logs during scan: {e}");
        }
        report.dr_logs_ms = dr_logs_started.elapsed().as_millis();

        // A deleted folder image is replaced first, since its songs would
        // otherwise keep pointing at it until they are next read.
        let replaced = self
            .db
            .pool
            .get()
            .map_err(anyhow::Error::from)
            .and_then(|conn| folder_art::replace_missing_folder_art(&conn, &cover_manager))
            .unwrap_or_else(|e| {
                log::warn!("Failed to replace deleted folder covers during scan: {e}");
                0
            });

        // A folder image added since its songs were last read replaces their
        // cached cover, as it would have on a first scan.
        let adopted = self
            .db
            .pool
            .get()
            .map_err(anyhow::Error::from)
            .and_then(|conn| folder_art::adopt_folder_art(&conn, &folder_art_by_dir));
        match adopted {
            Ok(0) => {}
            Ok(n) => log::info!("Switched {n} song(s) to a folder cover during scan"),
            Err(e) => log::warn!("Failed to apply folder covers during scan: {e}"),
        }

        // Phase 3: Resolve missing album artwork (local & remote) and backfill visualizers.
        // When nothing was re-read, no remote art is requested, and no folder cover files
        // were discovered, skip the GROUP BY query and local cover checks completely (#2367).
        log::info!("Starting artwork resolution for missing albums...");
        let artwork_started = Instant::now();
        let mut albums_to_resolve = Vec::new();
        let skip_artwork_pass = report.reread == 0
            && report.external_changes == 0
            && !resolve_remote_art
            && replaced == 0
            && folder_art_by_dir.is_empty();
        if !skip_artwork_pass {
            if let Ok(conn) = self.db.pool.get() {
                let sql = format!(
                    "SELECT
                    id,
                    path,
                    COALESCE(NULLIF(album_artist, ''), artist) AS effective_artist,
                    album,
                    art_embedded
                 FROM songs
                 WHERE {local_where}
                   AND album IS NOT NULL
                   AND (art_unset = 1 OR (art_automatic IS NULL AND art_manual IS NULL))
                 GROUP BY effective_artist, album_key",
                    local_where = local_song_where("")
                );
                if let Ok(mut stmt) = conn.prepare(&sql) {
                    if let Ok(mut rows) = stmt.query([]) {
                        while let Ok(Some(row)) = rows.next() {
                            if let (
                                Ok(id),
                                Ok(path_str),
                                Ok(effective_artist),
                                Ok(album),
                                Ok(art_embedded),
                            ) = (
                                row.get::<_, i64>(0),
                                row.get::<_, String>(1),
                                row.get::<_, String>(2),
                                row.get::<_, String>(3),
                                row.get::<_, bool>(4),
                            ) {
                                albums_to_resolve.push((
                                    id,
                                    path_str,
                                    effective_artist,
                                    album,
                                    art_embedded,
                                ));
                            }
                        }
                    }
                }
            }
        }

        let total_updating_items = albums_to_resolve.len() as u64;

        let mut remote_candidates: Vec<RemoteArtCandidate> = Vec::new();
        for (idx, (song_id, path_str, effective_artist, album, art_embedded)) in
            albums_to_resolve.into_iter().enumerate()
        {
            let updating_scanned = idx as u64 + 1;
            let display_desc = if !effective_artist.trim().is_empty() && !album.trim().is_empty() {
                format!("Cover art: {effective_artist} - {album}")
            } else if !album.trim().is_empty() {
                format!("Cover art: {album}")
            } else {
                let file_name = Path::new(&path_str)
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_else(|| path_str.clone());
                format!("Cover art: {file_name}")
            };

            let (art_dir_id, art_dir_name) = resolve_path_directory(Path::new(&path_str), &dirs);

            on_progress(ScanProgress {
                phase: ScanPhase::ResolvingArtwork,
                scanned: updating_scanned,
                total: total_updating_items,
                current_path: Some(display_desc.clone()),
                silent,
                directory_name: art_dir_name.clone(),
                directory_id: art_dir_id,
                external_changes: 0,
            });

            let path = Path::new(&path_str);
            let mut resolved = false;

            // Folder art before embedded art, except for albumless singles —
            // see the `covermanager` module docs.
            let folder_first = !album.trim().is_empty();
            let comp_key =
                crate::album_key::album_key_for(&album, None, Some(&effective_artist), false);
            let raw_key = crate::album_key::album_key(&album);
            let try_folder_art = || {
                let folder_art_path =
                    CoverManager::resolve_discovered_folder_art(path, &folder_art_by_dir)?;
                self.set_album_art_automatic(
                    &folder_art_path.to_string_lossy(),
                    &effective_artist,
                    &comp_key,
                    &raw_key,
                );
                Some(())
            };

            if folder_first {
                resolved = try_folder_art().is_some();
            }

            if !resolved && art_embedded {
                if let Ok(Some(cached_filename)) =
                    cover_manager.extract_embedded_art(path, &effective_artist, &album)
                {
                    self.set_album_art_automatic(
                        &cached_filename,
                        &effective_artist,
                        &comp_key,
                        &raw_key,
                    );
                    resolved = true;
                }
            }

            if !resolved && !folder_first {
                resolved = try_folder_art().is_some();
            }

            // Still unresolved: leave it for the async remote lookup.
            if !resolved && resolve_remote_art && remote_candidates.len() < REMOTE_ART_FETCH_LIMIT {
                remote_candidates.push(RemoteArtCandidate {
                    song_id,
                    effective_artist,
                    comp_key,
                    raw_key,
                    display_desc,
                    dir_id: art_dir_id,
                    dir_name: art_dir_name,
                });
            }
        }

        Ok(LocalScan::Pending(PendingScan {
            report,
            cover_manager,
            remote_candidates,
            artwork_started,
            total,
            total_updating_items,
            default_dir_context,
        }))
    }
}

/// Most albums one scan looks up remotely, to avoid long scans and rate limits.
const REMOTE_ART_FETCH_LIMIT: usize = 50;

/// What the blocking scan hands back to the async driver.
enum LocalScan {
    /// No watched folders: nothing to do, and `Done` was already emitted.
    Finished(ScanReport),
    /// The local passes ran; the driver does the remote lookups and wraps up.
    Pending(PendingScan),
}

struct PendingScan {
    report: ScanReport,
    cover_manager: CoverManager,
    /// Albums with no local art, at most `REMOTE_ART_FETCH_LIMIT`; empty when
    /// remote art is off.
    remote_candidates: Vec<RemoteArtCandidate>,
    artwork_started: Instant,
    total: u64,
    total_updating_items: u64,
    default_dir_context: (Option<i64>, Option<String>),
}

struct RemoteArtCandidate {
    song_id: i64,
    effective_artist: String,
    comp_key: String,
    raw_key: String,
    display_desc: String,
    dir_id: Option<i64>,
    dir_name: Option<String>,
}

/// An event from the blocking scan, relayed in order to the caller's callbacks.
enum ScanEvent {
    Progress(ScanProgress),
    Incident(MassRemovalIncident, Vec<i64>),
}

// ---------------------------------------------------------------------------
// Audio file detection
// ---------------------------------------------------------------------------

/// Well-known NAS and OS recycle, trash, metadata, and sync folders that the
/// scanner and watcher must never walk into when they appear inside a watched
/// folder (matched case-insensitively).
fn is_system_ignored_dir_name(name: &std::ffi::OsStr) -> bool {
    let Some(s) = name.to_str() else {
        return false;
    };
    const EXACT_NAMES: &[&str] = &[
        "#recycle",     // Synology shared-folder recycle bin
        "@recycle",     // QNAP shared-folder recycle bin
        ".trashes",     // macOS volume trash
        "$recycle.bin", // Windows drive recycle bin
        "@eadir",       // Synology DSM metadata / thumbnails
        ".stfolder",    // Syncthing folder marker
    ];
    if EXACT_NAMES.iter().any(|n| s.eq_ignore_ascii_case(n)) {
        return true;
    }
    // FreeDesktop / Linux per-user trash folders: `.Trash-<uid>`
    const TRASH_PREFIX: &str = ".trash-";
    s.len() > TRASH_PREFIX.len()
        && s.as_bytes()[..TRASH_PREFIX.len()].eq_ignore_ascii_case(TRASH_PREFIX.as_bytes())
}

/// Whether a folder with this name is one the scanner never looks inside:
/// either Luminous's own `Duplicates` folder (where the organizer sets aside
/// colliding files) or a third-party OS/NAS system or recycle folder. The Files
/// view shows these folders as excluded.
pub(crate) fn is_reserved_dir_name(name: &std::ffi::OsStr) -> bool {
    name == "Duplicates" || is_system_ignored_dir_name(name)
}

/// Whether `path` is a reserved folder of the watched folder `root`, or lies
/// inside one. `root` itself never counts, so a watched folder that happens
/// to be named `Duplicates` or `#recycle` is scanned as usual.
pub(crate) fn is_in_reserved_folder(path: &Path, root: &Path) -> bool {
    path.components()
        .skip(root.components().count())
        .any(|c| is_reserved_dir_name(c.as_os_str()))
}

/// Extensions the scanner indexes: only formats the engine can decode and
/// `lofty` can read tags from. WavPack, Monkey's Audio, Musepack, TTA, DSD and
/// WMA/ASF are deliberately absent: Symphonia has no demuxer for them, so an
/// indexed file could never play. Adding one back means adding the decoder
/// first.
pub(crate) const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "opus", "m4a", "aac", "alac", "wav", "aiff", "aif", "m4b",
];

pub(crate) fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn is_cue_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("cue"))
        .unwrap_or(false)
}

fn mtime_from_metadata(meta: &std::fs::Metadata) -> Option<i64> {
    meta.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

pub(crate) fn get_mtime(path: &Path) -> Option<i64> {
    let meta = std::fs::metadata(path).ok()?;
    mtime_from_metadata(&meta)
}

/// Returns `path`'s mtime only when it is trustworthy for skipping re-reads.
///
/// Files with an epoch-zero mtime (`1970-01-01T00:00:00Z` — produced by some
/// archive extractors, FAT/exFAT mounts, and timestamp-zeroing tools) or an
/// unreadable/pre-epoch mtime (`None`) return `None` so scans and the watcher
/// always re-read them instead of treating `0 == 0` as unchanged (#2351).
pub(crate) fn cacheable_mtime(path: &Path) -> Option<i64> {
    get_mtime(path).filter(|&t| t > 0)
}

/// Result of reading a file's `FileStamp` from `DirEntry::metadata()` during
/// `WalkDir` discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiscoveredStamp {
    /// `DirEntry::metadata()` succeeded with a trustworthy mtime (> 0).
    Valid(FileStamp),
    /// `DirEntry::metadata()` succeeded, but mtime was <= 0 (epoch-zero, #2351).
    Untrustworthy,
    /// `DirEntry::metadata()` itself failed; fall back to `FileStamp::cacheable_from_path`.
    Unavailable,
}

impl DiscoveredStamp {
    fn valid(self) -> Option<FileStamp> {
        match self {
            Self::Valid(s) => Some(s),
            Self::Untrustworthy | Self::Unavailable => None,
        }
    }
}

/// Audio file discovered during `WalkDir`, paired with the `FileStamp`
/// extracted from `DirEntry::metadata()` when available.
struct DiscoveredFile {
    path: PathBuf,
    stamp: DiscoveredStamp,
}

/// On-disk identity of an audio file used by the scanner's unchanged check.
/// Both `mtime` (whole Unix seconds) and `filesize` (bytes) must match when
/// `filesize` is known; legacy rows with `filesize: None` fall back to
/// `mtime`-only matching so existing libraries aren't re-read wholesale on upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    mtime: i64,
    filesize: Option<i64>,
}

impl FileStamp {
    fn from_metadata(meta: &std::fs::Metadata) -> Option<Self> {
        let mtime = mtime_from_metadata(meta)?;
        Some(Self {
            mtime,
            filesize: Some(meta.len() as i64),
        })
    }

    /// Returns a stamp from `meta` only when its mtime is trustworthy for
    /// skipping re-reads (see [`cacheable_mtime`], #2351).
    fn cacheable_from_metadata(meta: &std::fs::Metadata) -> Option<Self> {
        Self::from_metadata(meta).filter(|s| s.mtime > 0)
    }

    fn from_path(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Self::from_metadata(&meta)
    }

    /// Returns `path`'s stamp only when its mtime is trustworthy for skipping
    /// re-reads (see [`cacheable_mtime`], #2351).
    fn cacheable_from_path(path: &Path) -> Option<Self> {
        Self::from_path(path).filter(|s| s.mtime > 0)
    }

    fn is_unchanged(stored: Option<&Self>, disk: Option<Self>) -> bool {
        matches!((stored, disk), (Some(s), Some(d)) if s.matches(d))
    }

    /// Combined stamp for a `(media_path, cue_path)` pair: requires both files
    /// to have a trustworthy [`cacheable_mtime`] (#2351) and pairs the newer
    /// mtime with `media_path`'s `filesize`.
    fn for_cue(media_path: &Path, cue_path: &Path) -> Option<Self> {
        let media = Self::cacheable_from_path(media_path)?;
        let cue_mtime = cacheable_mtime(cue_path)?;
        Some(Self {
            mtime: media.mtime.max(cue_mtime),
            filesize: media.filesize,
        })
    }

    fn matches(self, disk: Self) -> bool {
        if self.mtime != disk.mtime {
            return false;
        }
        match (self.filesize, disk.filesize) {
            (Some(stored), Some(actual)) => stored == actual,
            (None, _) => true,
            (Some(_), None) => false,
        }
    }
}

fn is_dr_log_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("foo_dr.txt"))
}

/// Finds a `foo_dr.txt` DR Meter log directly inside `dir` (#57), matching
/// case-insensitively since foobar2000 writes it with whatever casing the
/// user's OS/plugin defaults to.
fn find_dr_log(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .find_map(|entry| {
            let path = entry.path();
            (path.is_file() && is_dr_log_file(&path)).then_some(path)
        })
}

/// The file type a track is recorded under: the codec its stream declares
/// when lofty could read one, otherwise a guess from the extension (for
/// formats lofty can't parse, such as DSD). The extension alone is wrong for
/// ALAC in `.m4a` and Opus/Speex in `.ogg` (#1866).
fn filetype_for(path: &Path, codec: Option<luminous_metadata::AudioCodec>) -> FileType {
    use luminous_metadata::AudioCodec;
    match codec {
        Some(AudioCodec::Mp3) => FileType::Mp3,
        Some(AudioCodec::Aac) => FileType::Aac,
        Some(AudioCodec::Alac) => FileType::Alac,
        Some(AudioCodec::Flac) => FileType::Flac,
        Some(AudioCodec::Vorbis) => FileType::OggVorbis,
        Some(AudioCodec::Opus) => FileType::OggOpus,
        Some(AudioCodec::Speex) => FileType::OggSpeex,
        Some(AudioCodec::Wav) => FileType::Wav,
        Some(AudioCodec::Aiff) => FileType::Aiff,
        Some(AudioCodec::WavPack) => FileType::WavPack,
        Some(AudioCodec::Musepack) => FileType::Mpc,
        Some(AudioCodec::Ape) => FileType::Ape,
        None => filetype_from_extension(path),
    }
}

fn filetype_from_extension(path: &Path) -> FileType {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("mp3") => FileType::Mp3,
        Some("flac") => FileType::Flac,
        Some("ogg") => FileType::OggVorbis,
        Some("opus") => FileType::OggOpus,
        Some("m4a") | Some("aac") => FileType::Aac,
        Some("alac") => FileType::Alac,
        Some("wav") => FileType::Wav,
        Some("aiff") | Some("aif") => FileType::Aiff,
        Some("wv") => FileType::WavPack,
        Some("mpc") => FileType::Mpc,
        Some("ape") => FileType::Ape,
        Some("tta") => FileType::TrueAudio,
        Some("dsf") => FileType::Dsf,
        Some("dff") => FileType::Dsdiff,
        Some("asf") | Some("wma") => FileType::Asf,
        _ => FileType::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Tag reading via luminous-metadata
// ---------------------------------------------------------------------------

/// Reads embedded lyrics directly from an audio file on disk, inspecting both native
/// Vorbis comments (for Vorbis-based containers) and candidate ID3/generic tags.
pub(crate) fn read_embedded_lyrics_from_path(path: &Path) -> Option<String> {
    luminous_metadata::audio::read_embedded_lyrics_from_path(path)
}

pub(crate) fn read_tags(path: &Path) -> Result<Song> {
    read_tags_with_stamp(path, None)
}

fn read_tags_with_stamp(path: &Path, discovered_stamp: Option<FileStamp>) -> Result<Song> {
    let meta = luminous_metadata::audio::read_tags(path)?;

    let path_str = path.to_string_lossy().to_string();
    let stamp = discovered_stamp.or_else(|| FileStamp::from_path(path));
    let mtime = stamp.map(|s| s.mtime);
    let filesize = stamp.and_then(|s| s.filesize);
    let filetype = filetype_for(path, meta.properties.codec);

    let mut song = Song {
        source: SongSource::LocalFile,
        filetype,
        path: Some(path_str),
        length_nanosec: Some(meta.properties.duration_nanosec),
        bitrate: meta.properties.bitrate,
        samplerate: meta.properties.samplerate,
        channels: meta.properties.channels,
        bitdepth: meta.properties.bitdepth,
        filesize,
        mtime,
        is_vbr: meta.properties.is_vbr,
        title: meta.title,
        titlesort: meta.titlesort,
        artist: meta.artist,
        artistsort: meta.artistsort,
        album: meta.album,
        albumsort: meta.albumsort,
        album_artist: meta.album_artist,
        album_artist_sort: meta.album_artist_sort,
        composer: meta.composer,
        composersort: meta.composersort,
        genre: meta.genre,
        comment: meta.comment,
        year: meta.year,
        originalyear: meta.originalyear,
        track: meta.track,
        disc: meta.disc,
        disc_subtitle: meta.disc_subtitle,
        language: meta.language,
        compilation: meta.compilation,
        grouping: meta.grouping,
        bpm: meta.bpm,
        initial_key: meta.initial_key,
        replaygain_track_gain: meta.replaygain_track_gain,
        replaygain_album_gain: meta.replaygain_album_gain,
        musicbrainz_artist_id: meta.musicbrainz_artist_id,
        musicbrainz_album_artist_id: meta.musicbrainz_album_artist_id,
        musicbrainz_album_id: meta.musicbrainz_album_id,
        musicbrainz_release_group_id: meta.musicbrainz_release_group_id,
        musicbrainz_recording_id: meta.musicbrainz_recording_id,
        musicbrainz_track_id: meta.musicbrainz_track_id,
        musicbrainz_work_id: meta.musicbrainz_work_id,
        musicbrainz_release_type: meta.musicbrainz_release_type,
        musicbrainz_release_country: meta.musicbrainz_release_country,
        barcode: meta.barcode,
        catalog_number: meta.catalog_number,
        lyrics: meta.lyrics.clone(),
        art_embedded: meta.art_embedded,
        lyrics_source: if meta.lyrics.is_some() {
            Some("embedded".to_string())
        } else {
            None
        },
        ..Default::default()
    };

    // Check for sidecar .lrc/.vtt/.srt lyrics next to the audio file (#155, #1190).
    // Sidecar files take precedence over embedded tags because they are
    // typically high-confidence synced lyrics intentionally placed by the user.
    if let Some(sidecar) =
        crate::lyrics::read_sidecar_lyrics(path, song.title.as_deref(), song.track)
    {
        song.lyrics = Some(sidecar);
        song.lyrics_source = Some("sidecar".to_string());
    }

    Ok(song)
}

/// `app_state` key recording that [`reprobe_container_codecs`] has run.
const CODEC_REPROBE_DONE_KEY: &str = "codec_reprobe_1866_done";

/// One-off correction for rows scanned before the file type came from the
/// stream (#1866): those recorded every `.m4a` as AAC and every `.m4b` as
/// Unknown, and the scanner's mtime skip never revisits an unchanged file.
/// Re-reads just the codec of each local `.m4a`/`.m4b`/`.ogg` row and fixes
/// `filetype` where it differs, leaving tags and every other column alone.
/// Runs once per library: the marker is written only after a full pass, so
/// an interrupted pass repeats on the next launch. Returns how many rows
/// changed.
pub(crate) fn reprobe_container_codecs(db: &Database) -> Result<usize> {
    let rows: Vec<(String, i64)> = {
        let conn = db.pool.get()?;
        let done: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = ?1",
                [CODEC_REPROBE_DONE_KEY],
                |r| r.get(0),
            )
            .ok();
        if done.is_some() {
            return Ok(0);
        }
        // One row per file: CUE tracks sharing a media file share its path.
        let mut stmt = conn.prepare(&format!(
            "SELECT path, MIN(filetype) FROM songs
             WHERE {local_where} AND path IS NOT NULL
               AND (path LIKE '%.m4a' OR path LIKE '%.m4b' OR path LIKE '%.ogg')
             GROUP BY path",
            local_where = local_song_where("")
        ))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        rows
    };

    // Probe without holding a pooled connection: the files may sit on a slow
    // share, and the scanner and UI need the pool meanwhile.
    let corrections: Vec<(String, FileType)> = rows
        .into_par_iter()
        .filter_map(|(path, stored)| {
            let codec = match luminous_metadata::read_codec(Path::new(&path)) {
                Ok(codec) => codec?,
                Err(e) => {
                    log::debug!("Codec re-probe skipped {path}: {e:#}");
                    return None;
                }
            };
            let actual = filetype_for(Path::new(&path), Some(codec));
            (FileType::from(stored) != actual).then_some((path, actual))
        })
        .collect();

    let conn = db.pool.get()?;
    let tx = conn.unchecked_transaction()?;
    let mut changed = 0;
    for (path, filetype) in &corrections {
        changed += tx.execute(
            "UPDATE songs SET filetype = ?1 WHERE path = ?2",
            params![*filetype as i32, path],
        )?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, '1')",
        [CODEC_REPROBE_DONE_KEY],
    )?;
    tx.commit()?;
    Ok(changed)
}

/// Runs [`reprobe_container_codecs`] and announces `library-changed` if it
/// corrected anything. Run once at startup by the background-read runner, after
/// the library has settled (`crate::background_reads`), since it reads file
/// headers across the library.
pub fn reprobe_codecs_and_announce(app: &AppHandle, db: &Database) {
    match reprobe_container_codecs(db) {
        Ok(0) => {}
        Ok(changed) => {
            log::info!("Corrected the recorded codec of {changed} tracks (#1866)");
            let _ = app.emit("library-changed", ());
        }
        Err(e) => log::warn!("Codec re-probe failed: {e:#}"),
    }
}

/// Reads tags for `path`, resolves embedded/folder cover art via `cover_manager`,
/// and upserts the resulting row. `read_tags()` alone never populates
/// `art_automatic` (only the `art_embedded` flag) — that cache lookup/write is
/// a separate step, so any caller that skips it and upserts read_tags()'s
/// output directly ends up nulling out an already-cached art_automatic via
/// upsert_song()'s unconditional overwrite. Shared by the initial scan and
/// the realtime file watcher so both keep it populated correctly.
/// Read tags + resolve local art for a single file, without touching the DB.
/// Split out from [`read_and_upsert_song`] so the (disk-I/O-heavy, CPU-light)
/// tag-reading work can be run in parallel across a thread pool while DB
/// writes stay serialized on one connection (see `scan_all` phase 2).
pub(crate) fn read_and_prepare_song(cover_manager: &CoverManager, path: &Path) -> Result<Song> {
    read_and_prepare_song_with(cover_manager, path, None, None)
}

/// Like [`read_and_prepare_song`], but reuses the `FileStamp` and folder-art
/// map already collected during `WalkDir` discovery so scans don't re-stat or
/// re-list parent directories for every updated track (#2421).
fn read_and_prepare_song_with(
    cover_manager: &CoverManager,
    path: &Path,
    discovered_stamp: Option<FileStamp>,
    folder_art_by_dir: Option<&HashMap<PathBuf, PathBuf>>,
) -> Result<Song> {
    let mut song = read_tags_with_stamp(path, discovered_stamp)?;

    // Folder art before embedded art for album tracks — see the
    // `covermanager` module docs for the order and the singles exception.
    let has_album = song.album.as_deref().is_some_and(|a| !a.trim().is_empty());
    if has_album {
        use_folder_art_with(cover_manager, path, &mut song, folder_art_by_dir);
    }

    if song.art_automatic.is_none() && song.art_embedded {
        let artist = song
            .album_artist
            .as_deref()
            .unwrap_or(song.artist.as_deref().unwrap_or(""));
        // A loose single (no album tag) has no release name to key the cache
        // on — falling back to "" would hash every such single by the same
        // artist to the identical cache filename, so the last one scanned
        // silently overwrites the rest's cached art (#106). The title is the
        // closest thing a single has to its own "release name".
        let album = song
            .album
            .as_deref()
            .filter(|a| !a.trim().is_empty())
            .or(song.title.as_deref())
            .unwrap_or("");
        if let Ok(Some(cached_filename)) = cover_manager.extract_embedded_art(path, artist, album) {
            song.art_automatic = Some(cached_filename);
            song.art_unset = false;
        }
    }

    if song.art_automatic.is_none() && !has_album {
        use_folder_art_with(cover_manager, path, &mut song, folder_art_by_dir);
    }

    Ok(song)
}

fn use_folder_art_with(
    cover_manager: &CoverManager,
    path: &Path,
    song: &mut Song,
    folder_art_by_dir: Option<&HashMap<PathBuf, PathBuf>>,
) {
    let found = match folder_art_by_dir {
        Some(map) => CoverManager::resolve_discovered_folder_art(path, map).cloned(),
        None => cover_manager.scan_folder_art(path),
    };
    if let Some(folder_art_path) = found {
        song.art_automatic = Some(folder_art_path.to_string_lossy().to_string());
        song.art_unset = false;
    }
}

// ---------------------------------------------------------------------------
// CUE sheet support (#78) — classic single-media-file case only. A CUE sheet
// with more than one `FILE` line (one physical file per track) is a
// different, far more common shape in the wild — ordinary per-file tagged
// rips that happen to ship a CUE alongside them — and is left to be scanned
// as plain per-file tracks; see `luminous_metadata::cue::parse_single_file_cue`.
// ---------------------------------------------------------------------------

/// A CUE sheet resolved against the files an audio-directory walk actually
/// found: `media_path` is the real, correctly-cased path of the file it
/// claims (case-insensitive match against the CUE's own `FILE` line, since
/// rips in the wild frequently disagree with the filesystem's exact casing).
pub(crate) struct CueJob {
    pub cue_path: PathBuf,
    pub media_path: PathBuf,
    pub sheet: cue::CueSheet,
}

/// Parses every CUE sheet in `cue_paths` and resolves each classic
/// single-`FILE` sheet's referenced media file against `audio_paths` (the
/// audio files a scan already discovered) by case-insensitive path match.
/// Sheets that fail to parse, aren't the classic single-file case, or whose
/// media file wasn't itself found as an audio file are silently skipped —
/// they're left to be scanned as ordinary standalone files.
pub(crate) fn resolve_cue_jobs(cue_paths: &[PathBuf], audio_paths: &[PathBuf]) -> Vec<CueJob> {
    let audio_by_lower: HashMap<String, &PathBuf> = audio_paths
        .iter()
        .map(|p| (p.to_string_lossy().to_lowercase(), p))
        .collect();

    let mut jobs = Vec::new();
    for cue_path in cue_paths {
        let Some(dir) = cue_path.parent() else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(cue_path) else {
            continue;
        };
        let Some(sheet) = cue::parse_single_file_cue(&text) else {
            continue;
        };
        let candidate = dir.join(&sheet.media_file);
        let Some(media_path) = audio_by_lower.get(&candidate.to_string_lossy().to_lowercase())
        else {
            continue;
        };
        jobs.push(CueJob {
            cue_path: cue_path.clone(),
            media_path: (**media_path).clone(),
            sheet,
        });
    }
    jobs
}

/// Builds one `Song` per track in `job.sheet`, based on the media file's own
/// whole-file tags (album art, genre, MusicBrainz IDs, ReplayGain, audio
/// properties, etc. — all shared across every track cut from the same file)
/// with per-track title/performer/track-number/offsets from the CUE sheet
/// layered on top.
fn build_cue_songs(
    cover_manager: &CoverManager,
    job: &CueJob,
    mtime: Option<i64>,
) -> Result<Vec<Song>> {
    let base = read_and_prepare_song(cover_manager, &job.media_path)?;
    let cue_path_str = job.cue_path.to_string_lossy().to_string();
    let album = job.sheet.album_title.clone().or_else(|| base.album.clone());
    let album_artist = job
        .sheet
        .album_performer
        .clone()
        .or_else(|| base.album_artist.clone());

    let tracks = &job.sheet.tracks;
    let mut songs = Vec::with_capacity(tracks.len());
    for (i, track) in tracks.iter().enumerate() {
        // The next track's INDEX 01 is this track's end boundary; the final
        // track has none, so it plays to the end of the file (end_nanosec = 0
        // means "no cutoff", consistent with plain, non-CUE songs).
        let end_nanosec = tracks
            .get(i + 1)
            .map(|next| next.start_nanosec)
            .unwrap_or(0);
        let length_nanosec = if end_nanosec > 0 {
            Some(end_nanosec - track.start_nanosec)
        } else {
            base.length_nanosec
                .map(|len| (len - track.start_nanosec).max(0))
        };

        songs.push(Song {
            title: track
                .title
                .clone()
                .or_else(|| Some(format!("Track {:02}", track.number))),
            artist: track
                .performer
                .clone()
                .or_else(|| album_artist.clone())
                .or_else(|| base.artist.clone()),
            album_artist: album_artist.clone(),
            album: album.clone(),
            track: Some(track.number),
            beginning_nanosec: track.start_nanosec,
            end_nanosec,
            length_nanosec,
            cue_path: Some(cue_path_str.clone()),
            mtime,
            ..base.clone()
        });
    }
    Ok(songs)
}

/// Upserts one row per track built by `build_cue_songs`, deleting any
/// previously-stored CUE track for this (media file, CUE sheet) pair whose
/// start offset no longer appears in the freshly parsed sheet — e.g. the CUE
/// was hand-edited to merge or drop a track since the last scan.
/// Returns the number of CUE tracks whose tags were updated from external changes.
fn write_cue_tracks(conn: &rusqlite::Connection, job: &CueJob, songs: &[Song]) -> Result<usize> {
    let path_str = job.media_path.to_string_lossy().to_string();
    let cue_path_str = job.cue_path.to_string_lossy().to_string();

    let starts: Vec<i64> = songs.iter().map(|s| s.beginning_nanosec).collect();
    if !starts.is_empty() {
        let placeholders = vec!["?"; starts.len()].join(",");
        let sql = format!(
            "DELETE FROM songs WHERE path = ? AND cue_path = ? AND beginning_nanosec NOT IN ({placeholders})"
        );
        let mut sql_params: Vec<&dyn rusqlite::ToSql> = vec![&path_str, &cue_path_str];
        for start in &starts {
            sql_params.push(start);
        }
        conn.execute(&sql, sql_params.as_slice())?;
    }

    let mut changed_count = 0;
    for song in songs {
        if upsert_song(conn, song)? {
            changed_count += 1;
        }
    }
    Ok(changed_count)
}

/// The watched music folders, loaded once so a caller classifying many paths
/// doesn't re-query them per path.
pub(crate) struct WatchedFolders(Vec<PathBuf>);

impl WatchedFolders {
    pub(crate) fn load(conn: &rusqlite::Connection) -> Result<Self> {
        let mut stmt = conn.prepare("SELECT path FROM directories")?;
        let roots = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .map(|r| r.map(PathBuf::from))
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self(roots))
    }

    /// The deepest watched root holding `path` (matched case- and
    /// separator-insensitively on Windows), or `None` if `path` is outside
    /// every watched folder (#1842).
    pub(crate) fn root_for_in<'a>(roots: &'a [PathBuf], path: &Path) -> Option<&'a Path> {
        roots
            .iter()
            .filter(|root| relocate::is_under_root(path, root))
            .max_by_key(|root| root.as_os_str().len())
            .map(PathBuf::as_path)
    }

    pub(crate) fn root_for(&self, path: &Path) -> Option<&Path> {
        Self::root_for_in(&self.0, path)
    }

    /// The source a local file at `path` belongs to: `LocalFile` inside a
    /// watched folder (matched case- and separator-insensitively on
    /// Windows), `OpenedFile` anywhere else (#1842).
    pub(crate) fn source_for(&self, path: &Path) -> SongSource {
        if self.root_for(path).is_some() {
            SongSource::LocalFile
        } else {
            SongSource::OpenedFile
        }
    }
}

pub(crate) fn read_and_upsert_song(
    conn: &rusqlite::Connection,
    cover_manager: &CoverManager,
    path: &Path,
) -> Result<bool> {
    let song = read_and_prepare_song(cover_manager, path)?;
    upsert_song(conn, &song)
}

// ---------------------------------------------------------------------------
// Database upsert
// ---------------------------------------------------------------------------

/// Inserts `song`, or refreshes the row already stored for its path (and CUE
/// offset) from it, keeping play stats, ratings and playlist membership.
/// Returns whether the row already existed and had tag changes recorded as
/// [`HistoryActor::Scan`] history events (i.e. external changes detected).
///
/// `song.source` is taken as the truth about library membership (#1842): any
/// source other than `OpenedFile` promotes an existing opened-file row into the
/// library and restamps its `added`, while an `OpenedFile` song never demotes
/// a library row. So a caller upserting a path that didn't come from a
/// watched-folder scan must classify it with [`WatchedFolders::source_for`]
/// first, or it would add the file to the library.
pub(crate) fn upsert_song(conn: &rusqlite::Connection, song: &Song) -> Result<bool> {
    let before = if let Some(path) = song.path.as_deref() {
        crate::tag_history::snapshot_by_path(conn, path, song.beginning_nanosec)?
    } else {
        None
    };

    conn.execute(
        &format!(
            "INSERT INTO songs ({}) VALUES ({})
                  ON CONFLICT(path, beginning_nanosec) DO UPDATE SET
                    title=excluded.title, titlesort=excluded.titlesort,
                    artist=excluded.artist, artistsort=excluded.artistsort,
                    album=excluded.album, album_key=excluded.album_key, albumsort=excluded.albumsort,
                    album_artist=excluded.album_artist, album_artist_sort=excluded.album_artist_sort,
                    composer=excluded.composer, composersort=excluded.composersort,
                    lyrics=excluded.lyrics, comment=excluded.comment,
                    track=excluded.track, disc=excluded.disc, disc_subtitle=excluded.disc_subtitle,
                    year=excluded.year, originalyear=excluded.originalyear,
                    genre=excluded.genre, genresort=excluded.genresort,
                    compilation=excluded.compilation,
                    grouping=excluded.grouping, bpm=excluded.bpm, initial_key=excluded.initial_key,
                    length_nanosec=excluded.length_nanosec,
                    end_nanosec=excluded.end_nanosec,
                    bitrate=excluded.bitrate, samplerate=excluded.samplerate,
                    channels=excluded.channels, bitdepth=excluded.bitdepth,
                    filesize=excluded.filesize, mtime=excluded.mtime,
                    art_embedded=excluded.art_embedded,
                    art_automatic=COALESCE(
                        excluded.art_automatic,
                        CASE
                            WHEN excluded.source NOT IN ({local_sources}) AND songs.art_unset = 0
                            THEN songs.art_automatic
                            ELSE NULL
                        END
                    ),
                    art_unset=CASE
                        WHEN excluded.art_automatic IS NOT NULL THEN 0
                        WHEN excluded.source NOT IN ({local_sources}) AND excluded.art_unset = 0
                        THEN songs.art_unset
                        ELSE excluded.art_unset
                    END,
                    cue_path=excluded.cue_path,
                    filetype=excluded.filetype,
                    -- An opened file joins the library when a scan finds it
                    -- (counted as newly added from then on), but a library
                    -- row never drops back to an opened file (#1842).
                    added=CASE
                        WHEN songs.source = {opened} AND excluded.source != {opened}
                        THEN strftime('%s', 'now')
                        ELSE songs.added
                    END,
                    source=CASE
                        WHEN excluded.source = {opened} AND songs.source != {opened}
                        THEN songs.source
                        ELSE excluded.source
                    END,
                    replaygain_track_gain=excluded.replaygain_track_gain,
                    replaygain_album_gain=excluded.replaygain_album_gain,
                    is_vbr=excluded.is_vbr,
                    musicbrainz_artist_id=excluded.musicbrainz_artist_id,
                    musicbrainz_album_artist_id=excluded.musicbrainz_album_artist_id,
                    musicbrainz_album_id=excluded.musicbrainz_album_id,
                    musicbrainz_release_group_id=excluded.musicbrainz_release_group_id,
                    musicbrainz_recording_id=excluded.musicbrainz_recording_id,
                    musicbrainz_track_id=excluded.musicbrainz_track_id,
                    musicbrainz_work_id=excluded.musicbrainz_work_id,
                    musicbrainz_release_type=excluded.musicbrainz_release_type,
                    musicbrainz_release_country=excluded.musicbrainz_release_country,
                    barcode=excluded.barcode,
                    catalog_number=excluded.catalog_number,
                    lyrics_source=excluded.lyrics_source,
                    disc_subtitle=excluded.disc_subtitle,
                    language=excluded.language,
                    unavailable=0",
            SONG_INSERT_COLS,
            SONG_INSERT_PLACEHOLDERS,
            // Art comes from the file on disk for opened files too.
            local_sources = *crate::models::FILE_SOURCES_SQL,
            opened = SongSource::OPENED_FILE_ID
        ),
        params![
            song.source as i32,
            song.filetype as i32,
            song.path,
            song.title,
            song.titlesort,
            song.artist,
            song.artistsort,
            song.album,
            song.albumsort,
            song.album_artist,
            song.album_artist_sort,
            song.composer,
            song.composersort,
            song.lyrics,
            song.comment,
            song.track,
            song.disc,
            song.year,
            song.originalyear,
            song.genre,
            song.genresort,
            song.compilation,
            song.grouping,
            song.bpm,
            song.initial_key,
            song.length_nanosec,
            song.beginning_nanosec,
            song.end_nanosec,
            song.bitrate,
            song.samplerate,
            song.channels,
            song.bitdepth,
            song.filesize,
            song.mtime,
            song.art_embedded,
            song.art_automatic,
            song.art_unset,
            song.cue_path,
            song.replaygain_track_gain,
            song.replaygain_album_gain,
            song.is_vbr,
            song.musicbrainz_artist_id,
            song.musicbrainz_album_artist_id,
            song.musicbrainz_album_id,
            song.musicbrainz_release_group_id,
            song.musicbrainz_recording_id,
            song.musicbrainz_track_id,
            song.musicbrainz_work_id,
            song.musicbrainz_release_type,
            song.musicbrainz_release_country,
            song.barcode,
            song.catalog_number,
            song.album.as_deref().map(|alb| {
                crate::album_key::album_key_for(
                    alb,
                    song.album_artist.as_deref(),
                    song.artist.as_deref(),
                    song.compilation,
                )
            }),
            song.lyrics_source.as_deref(),
            song.disc_subtitle.as_deref(),
            song.language.as_deref(),
        ],
    )?;

    crate::sync_key::sync_remote_song_key(conn, song)?;

    let changed = crate::tag_history::record_diff_after_update(
        conn,
        before.as_ref(),
        crate::tag_history::HistoryActor::Scan,
        None,
    )? > 0;

    Ok(changed)
}

// ---------------------------------------------------------------------------
// Queue population mode (#120, #2291, #2292, #2293) — weighted-random selection
// ---------------------------------------------------------------------------

/// Rolling window (90 days in seconds) for recent-listening emphasis in
/// `Familiar`, `Discover`, and `DeepCuts` (#2292, #2293).
const RECENT_PLAYS_WINDOW_SECS: i64 = 90 * 86_400;

/// Per-song play counts aggregated from `play_history` across the recent
/// 90-day window and all time.
#[derive(Clone, Copy, Default)]
pub(crate) struct PlayWindowCounts {
    pub(crate) plays_90d: i64,
    pub(crate) plays_all: i64,
}

/// Loads per-song `(plays_90d, plays_all)` counts from `play_history` in a
/// single grouped query (covered by `idx_play_history_song_played_at`).
fn load_play_window_counts(
    conn: &rusqlite::Connection,
    cutoff_90d: i64,
) -> Result<HashMap<i64, PlayWindowCounts>> {
    let mut stmt = conn.prepare(
        "SELECT song_id,
                COUNT(*) AS plays_all,
                SUM(CASE WHEN played_at >= ?1 THEN 1 ELSE 0 END) AS plays_90d
         FROM play_history
         GROUP BY song_id",
    )?;
    let rows = stmt.query_map(params![cutoff_90d], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            PlayWindowCounts {
                plays_all: row.get(1)?,
                plays_90d: row.get(2)?,
            },
        ))
    })?;
    let mut counts = HashMap::new();
    for row in rows {
        let (song_id, entry) = row?;
        counts.insert(song_id, entry);
    }
    Ok(counts)
}

/// Loads per-artist 90-day play counts from `play_history` joined with `songs`
/// (using `idx_play_history_played_at`), keyed by [`crate::models::effective_artist_key`].
fn load_artist_recent_plays(
    conn: &rusqlite::Connection,
    cutoff_90d: i64,
) -> Result<HashMap<String, i64>> {
    let mut stmt = conn.prepare(
        "SELECT s.album_artist, s.artist, COUNT(*)
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
         GROUP BY s.album_artist, s.artist",
    )?;
    let rows = stmt.query_map(params![cutoff_90d], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    let mut counts = HashMap::new();
    for row in rows {
        let (album_artist, artist, plays) = row?;
        if let Some(key) =
            crate::models::effective_artist_key(album_artist.as_deref(), artist.as_deref())
        {
            *counts.entry(key).or_insert(0) += plays;
        }
    }
    Ok(counts)
}

/// SQL `WHERE`-clause fragment, optional `ORDER BY` clause, and SQL `LIMIT`
/// for a `QueuePopulationMode` query. Spliced onto a base scope filter by
/// `TagManager` and `CollectionScanner` query methods; binds no parameters of
/// its own.
///
/// Unweighted modes (`All`, `Favourites`) sort and limit directly in SQL via
/// `ORDER BY RANDOM()`. `Familiar`, `Discover`, and `DeepCuts` return no
/// `ORDER BY` and `-1` for the SQL limit; callers must pass the resulting rows
/// through [`apply_mode_order`] to apply exact weighted sampling and `limit` in
/// Rust.
pub(crate) fn mode_query_sql(
    mode: QueuePopulationMode,
    limit: i64,
) -> (&'static str, &'static str, i64) {
    match mode {
        QueuePopulationMode::All => ("", "ORDER BY RANDOM()", limit),
        QueuePopulationMode::Favourites => (" AND loved = 1", "ORDER BY RANDOM()", limit),
        // Bundled SQLite (libsqlite3-sys) disables SQLITE_ENABLE_MATH_FUNCTIONS
        // so LN() is unavailable in SQL; sample and truncate in Rust instead.
        QueuePopulationMode::DeepCuts => (" AND (playcount = 0 OR lastplayed IS NULL)", "", -1),
        QueuePopulationMode::Familiar | QueuePopulationMode::Discover => {
            (" AND playcount > 0", "", -1)
        }
    }
}

/// Artist-affinity weight for `DeepCuts` (#2293): `1 + ln(1 + plays_90d)` so
/// unplayed songs by artists in heavy recent rotation come first while keeping
/// weights strictly positive and finite.
pub(crate) fn deep_cuts_artist_weight(artist_plays_90d: i64) -> f64 {
    1.0 + (1.0 + artist_plays_90d.max(0) as f64).ln()
}

/// Recency-blended damped weight for `Familiar` and `Discover` modes (#2291, #2292).
///
/// `Familiar` uses `1 + 2·ln(1 + plays_90d) + ln(1 + plays_all)` and `Discover`
/// uses its reciprocal `1 / (1 + 2·ln(1 + plays_90d) + ln(1 + plays_all))`, so
/// current favourites lead without erasing older favourites, while keeping
/// weights strictly positive and finite.
pub(crate) fn weighted_mode_weight(
    plays_90d: i64,
    plays_all: i64,
    mode: QueuePopulationMode,
) -> f64 {
    let damped =
        1.0 + 2.0 * (1.0 + plays_90d.max(0) as f64).ln() + (1.0 + plays_all.max(0) as f64).ln();
    match mode {
        QueuePopulationMode::Familiar => damped,
        QueuePopulationMode::Discover => 1.0 / damped,
        _ => 1.0,
    }
}

/// Weighted sampling for `Familiar` and `Discover` using per-song play-window counts.
pub(crate) fn sample_weighted_songs(
    songs: Vec<Song>,
    counts: &HashMap<i64, PlayWindowCounts>,
    mode: QueuePopulationMode,
    rng: &mut impl rand::Rng,
) -> Vec<Song> {
    crate::weighted_shuffle::weighted_shuffle(
        songs,
        |song| {
            let entry = counts.get(&song.id).copied().unwrap_or_default();
            // Fall back to `songs.playcount` when `play_history` has fewer/no rows
            // (e.g. imported or pre-history play counts) so lifetime weight isn't lost.
            let plays_all = (song.playcount as i64).max(entry.plays_all);
            weighted_mode_weight(entry.plays_90d, plays_all, mode)
        },
        rng,
    )
}

/// Weighted sampling for `DeepCuts` using per-artist 90-day play counts.
pub(crate) fn sample_deep_cuts_songs(
    songs: Vec<Song>,
    artist_plays: &HashMap<String, i64>,
    rng: &mut impl rand::Rng,
) -> Vec<Song> {
    crate::weighted_shuffle::weighted_shuffle(
        songs,
        |song| {
            let plays_90d = crate::models::effective_artist_key(
                song.album_artist.as_deref(),
                song.artist.as_deref(),
            )
            .and_then(|k| artist_plays.get(&k).copied())
            .unwrap_or(0);
            deep_cuts_artist_weight(plays_90d)
        },
        rng,
    )
}

/// Finalizes ordering and `limit` for a query prepared with [`mode_query_sql`].
/// For `Familiar` and `Discover`, loads per-song play-window counts once for the
/// pass; for `DeepCuts`, loads per-artist 90-day play counts once; both perform
/// exact weighted sampling in Rust. Always truncates to `limit` when `limit >= 0`
/// (negative means no limit), so callers that don't apply `LIMIT` in SQL can
/// rely on this unconditionally.
pub(crate) fn apply_mode_order(
    conn: &rusqlite::Connection,
    mut songs: Vec<Song>,
    mode: QueuePopulationMode,
    limit: i64,
) -> Result<Vec<Song>> {
    if !songs.is_empty() {
        match mode {
            QueuePopulationMode::Familiar | QueuePopulationMode::Discover => {
                let cutoff_90d = crate::clock::unix_now() - RECENT_PLAYS_WINDOW_SECS;
                let counts = load_play_window_counts(conn, cutoff_90d)?;
                songs = sample_weighted_songs(songs, &counts, mode, &mut rand::rng());
            }
            QueuePopulationMode::DeepCuts => {
                let cutoff_90d = crate::clock::unix_now() - RECENT_PLAYS_WINDOW_SECS;
                let artist_plays = load_artist_recent_plays(conn, cutoff_90d)?;
                songs = sample_deep_cuts_songs(songs, &artist_plays, &mut rand::rng());
            }
            QueuePopulationMode::All | QueuePopulationMode::Favourites => {}
        }
    }
    if limit >= 0 {
        songs.truncate(limit as usize);
    }
    Ok(songs)
}

// ---------------------------------------------------------------------------
// SQL column helpers
// ---------------------------------------------------------------------------

// Note: the `song_musical_analysis` correlated subqueries below mirror `db::sql_stamp_fresh`
// so `bpm_detected`/`key_detected` stay invalid if the file changes on disk.
pub(crate) const SONG_SELECT_COLS: &str = "
    id, source, filetype, path, url, stream_url,
    title, titlesort, artist, artistsort,
    album, albumsort, album_artist, album_artist_sort,
    composer, composersort, performer, performersort,
    grouping, comment, lyrics,
    track, disc, year, originalyear, genre, genresort, compilation,
    bpm, initial_key,
    length_nanosec, beginning_nanosec, end_nanosec,
    bitrate, samplerate, bitdepth, channels, filesize, mtime,
    rating, loved, playcount, skipcount, lastplayed, lastseen,
    art_embedded, art_automatic, art_manual, art_unset,
    cue_path,
    ebur128_integrated_loudness_lufs, ebur128_loudness_range_lu,
    unavailable,
    replaygain_track_gain, replaygain_album_gain,
    is_vbr, is_instrumental, not_included, added,
    musicbrainz_artist_id, musicbrainz_album_artist_id, musicbrainz_album_id,
    musicbrainz_release_group_id, musicbrainz_recording_id, musicbrainz_track_id,
    musicbrainz_work_id,
    musicbrainz_release_type, musicbrainz_release_country, barcode, catalog_number,
    dynamic_range, dynamic_range_peak, dynamic_range_rms, dynamic_range_album,
    lyrics_source, disc_subtitle, language,
    COALESCE((SELECT a.bpm_detected FROM song_musical_analysis a WHERE a.song_id = songs.id AND a.mtime IS songs.mtime AND (a.filesize IS NULL OR songs.filesize IS NULL OR a.filesize = songs.filesize)), 0),
    COALESCE((SELECT a.key_detected FROM song_musical_analysis a WHERE a.song_id = songs.id AND a.mtime IS songs.mtime AND (a.filesize IS NULL OR songs.filesize IS NULL OR a.filesize = songs.filesize)), 0)
";

/// Same columns as `SONG_SELECT_COLS`, in the same order, qualified with the
/// `s` alias for use in joined queries. Keep in sync with `SONG_SELECT_COLS`
/// and `row_to_song_at`'s field order — `cargo test` in `collection.rs`
/// exercises every column through `row_to_song`, so a mismatch fails loudly
/// there instead of silently defaulting a field at a call site.
pub(crate) const SONG_SELECT_COLS_QUALIFIED: &str =
    "s.id, s.source, s.filetype, s.path, s.url, s.stream_url,
    s.title, s.titlesort, s.artist, s.artistsort,
    s.album, s.albumsort, s.album_artist, s.album_artist_sort,
    s.composer, s.composersort, s.performer, s.performersort,
    s.grouping, s.comment, s.lyrics,
    s.track, s.disc, s.year, s.originalyear, s.genre, s.genresort, s.compilation,
    s.bpm, s.initial_key,
    s.length_nanosec, s.beginning_nanosec, s.end_nanosec,
    s.bitrate, s.samplerate, s.bitdepth, s.channels, s.filesize, s.mtime,
    s.rating, s.loved, s.playcount, s.skipcount, s.lastplayed, s.lastseen,
    s.art_embedded, s.art_automatic, s.art_manual, s.art_unset,
    s.cue_path,
    s.ebur128_integrated_loudness_lufs, s.ebur128_loudness_range_lu,
    s.unavailable, s.replaygain_track_gain, s.replaygain_album_gain,
    s.is_vbr, s.is_instrumental, s.not_included, s.added,
    s.musicbrainz_artist_id, s.musicbrainz_album_artist_id, s.musicbrainz_album_id,
    s.musicbrainz_release_group_id, s.musicbrainz_recording_id, s.musicbrainz_track_id,
    s.musicbrainz_work_id,
    s.musicbrainz_release_type, s.musicbrainz_release_country, s.barcode, s.catalog_number,
    s.dynamic_range, s.dynamic_range_peak, s.dynamic_range_rms, s.dynamic_range_album,
    s.lyrics_source, s.disc_subtitle, s.language,
    COALESCE((SELECT a.bpm_detected FROM song_musical_analysis a WHERE a.song_id = s.id AND a.mtime IS s.mtime AND (a.filesize IS NULL OR s.filesize IS NULL OR a.filesize = s.filesize)), 0),
    COALESCE((SELECT a.key_detected FROM song_musical_analysis a WHERE a.song_id = s.id AND a.mtime IS s.mtime AND (a.filesize IS NULL OR s.filesize IS NULL OR a.filesize = s.filesize)), 0)";

pub(crate) const SONG_SELECT_COL_COUNT: usize = 79;

const SONG_INSERT_COLS: &str = "
    source, filetype, path, title, titlesort, artist, artistsort, album, albumsort, album_artist, album_artist_sort,
    composer, composersort, lyrics, comment, track, disc, year, originalyear, genre, genresort, compilation,
    grouping, bpm, initial_key,
    length_nanosec, beginning_nanosec, end_nanosec, bitrate, samplerate, channels, bitdepth,
    filesize, mtime, art_embedded, art_automatic, art_unset,
    cue_path,
    replaygain_track_gain, replaygain_album_gain, is_vbr,
    musicbrainz_artist_id, musicbrainz_album_artist_id, musicbrainz_album_id,
    musicbrainz_release_group_id, musicbrainz_recording_id, musicbrainz_track_id,
    musicbrainz_work_id,
    musicbrainz_release_type, musicbrainz_release_country, barcode, catalog_number,
    album_key, lyrics_source, disc_subtitle, language
";

const SONG_INSERT_PLACEHOLDERS: &str =
    "?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36,?37,?38,?39,?40,?41,?42,?43,?44,?45,?46,?47,?48,?49,?50,?51,?52,?53,?54,?55,?56";

pub(crate) fn row_to_song(row: &rusqlite::Row) -> rusqlite::Result<Song> {
    row_to_song_at(row, 0)
}

/// Maps the `SONG_SELECT_COLS`/`SONG_SELECT_COLS_QUALIFIED` block of a row to
/// a `Song`, starting at `offset` — for queries that select other columns
/// (e.g. a join table's own fields) before the song columns. This is the
/// single place that knows the column order those two constants promise;
/// callers should never hand-roll their own `row.get(n)` mapping, since that
/// duplication is exactly what lets a new/reordered song column silently
/// default at one call site while every other stays correct (see the queue
/// "Date Added" regression this replaced).
pub(crate) fn row_to_song_at(row: &rusqlite::Row, offset: usize) -> rusqlite::Result<Song> {
    let col = |i: usize| offset + i;
    Ok(Song {
        id: row.get::<_, Option<i64>>(col(0))?.unwrap_or(0),
        source: row.get::<_, i64>(col(1)).map(SongSource::from)?,
        filetype: row.get::<_, i64>(col(2)).map(FileType::from)?,
        path: row.get(col(3))?,
        url: row.get(col(4))?,
        stream_url: row.get(col(5))?,
        title: row.get(col(6))?,
        titlesort: row.get(col(7))?,
        artist: row.get(col(8))?,
        artistsort: row.get(col(9))?,
        album: row.get(col(10))?,
        albumsort: row.get(col(11))?,
        album_artist: row.get(col(12))?,
        album_artist_sort: row.get(col(13))?,
        composer: row.get(col(14))?,
        composersort: row.get(col(15))?,
        performer: row.get(col(16))?,
        performersort: row.get(col(17))?,
        grouping: row.get(col(18))?,
        comment: row.get(col(19))?,
        lyrics: row.get(col(20))?,
        track: row.get(col(21))?,
        disc: row.get(col(22))?,
        year: row.get(col(23))?,
        originalyear: row.get(col(24))?,
        genre: row.get(col(25))?,
        genresort: row.get(col(26))?,
        compilation: row.get(col(27))?,
        bpm: row.get(col(28))?,
        initial_key: row.get(col(29))?,
        length_nanosec: row.get(col(30))?,
        beginning_nanosec: row.get::<_, Option<i64>>(col(31))?.unwrap_or(0),
        end_nanosec: row.get::<_, Option<i64>>(col(32))?.unwrap_or(0),
        bitrate: row.get(col(33))?,
        samplerate: row.get(col(34))?,
        bitdepth: row.get(col(35))?,
        channels: row.get(col(36))?,
        filesize: row.get(col(37))?,
        mtime: row.get(col(38))?,
        rating: row.get::<_, Option<f32>>(col(39))?.unwrap_or(-1.0),
        loved: row.get::<_, Option<i32>>(col(40))?.unwrap_or(0),
        playcount: row.get::<_, Option<i32>>(col(41))?.unwrap_or(0),
        skipcount: row.get::<_, Option<i32>>(col(42))?.unwrap_or(0),
        lastplayed: row.get(col(43))?,
        lastseen: row.get(col(44))?,
        art_embedded: row.get(col(45))?,
        art_automatic: row.get(col(46))?,
        art_manual: row.get(col(47))?,
        art_unset: row.get(col(48))?,
        cue_path: row.get(col(49))?,
        ebur128_integrated_loudness_lufs: row.get(col(50))?,
        ebur128_loudness_range_lu: row.get(col(51))?,
        unavailable: row.get::<_, Option<bool>>(col(52))?.unwrap_or(false),
        replaygain_track_gain: row.get(col(53))?,
        replaygain_album_gain: row.get(col(54))?,
        is_vbr: row.get(col(55))?,
        is_instrumental: row.get::<_, Option<bool>>(col(56))?.unwrap_or(false),
        not_included: row.get::<_, Option<bool>>(col(57))?.unwrap_or(false),
        added: row.get(col(58))?,
        musicbrainz_artist_id: row.get(col(59))?,
        musicbrainz_album_artist_id: row.get(col(60))?,
        musicbrainz_album_id: row.get(col(61))?,
        musicbrainz_release_group_id: row.get(col(62))?,
        musicbrainz_recording_id: row.get(col(63))?,
        musicbrainz_track_id: row.get(col(64))?,
        musicbrainz_work_id: row.get(col(65))?,
        musicbrainz_release_type: row.get(col(66))?,
        musicbrainz_release_country: row.get(col(67))?,
        barcode: row.get(col(68))?,
        catalog_number: row.get(col(69))?,
        dynamic_range: row.get(col(70))?,
        dynamic_range_peak: row.get(col(71))?,
        dynamic_range_rms: row.get(col(72))?,
        dynamic_range_album: row.get(col(73))?,
        lyrics_source: row.get(col(74))?,
        disc_subtitle: row.get(col(75))?,
        language: row.get(col(76))?,
        bpm_detected: row.get::<_, i64>(col(77))? != 0,
        key_detected: row.get::<_, i64>(col(78))? != 0,
        ..Default::default()
    }
    .with_derived_fields())
}

/// Parse a decade label like `"1990s"`/`"1990"` into its inclusive year
/// bounds `(1990, 1999)` for a decade auto-playlist's year filter. The
/// input year is floored to its decade regardless of which year within the
/// decade was passed (e.g. `"1995"` also yields `(1990, 1999)`).
pub fn parse_decade_range(decade: &str) -> Option<(i32, i32)> {
    let clean = decade.trim().trim_end_matches(['s', 'S']);
    let year: i32 = clean.parse().ok()?;
    let start = (year / 10) * 10;
    let end = start + 9;
    Some((start, end))
}

/// Parses a `bpmrange:` dynamic-spec suffix (e.g. `"60-90"` or the
/// open-ended `"150-"`) into a `(min, max)` pair for
/// [`CollectionScanner::get_songs_by_bpm_range`], which reads it as the
/// half-open range `[min, max)`.
pub fn parse_bpm_range_spec(spec: &str) -> Option<(f64, Option<f64>)> {
    let (min_str, max_str) = spec.split_once('-')?;
    let min: f64 = min_str.trim().parse().ok()?;
    let max = if max_str.trim().is_empty() {
        None
    } else {
        Some(max_str.trim().parse().ok()?)
    };
    Some((min, max))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{FileType, Song, SongSource};
    use lofty::prelude::*;

    /// The engine (Symphonia + libopus + the platform AAC decoder) has no
    /// demuxer for these, and lofty can't read TTA, DSD or ASF tags, so an
    /// indexed file could never play (#3073). Add the decoder before the extension.
    #[test]
    fn test_scanner_skips_formats_the_engine_cannot_decode() {
        for ext in ["wv", "ape", "mpc", "tta", "dsf", "dff", "asf", "wma"] {
            assert!(
                !is_audio_file(Path::new(&format!("song.{ext}"))),
                ".{ext} has no decoder and must not be scanned"
            );
            assert!(
                !is_audio_file(Path::new(&format!("SONG.{}", ext.to_uppercase()))),
                ".{ext} must be rejected case-insensitively"
            );
        }
        for ext in ["mp3", "flac", "ogg", "opus", "m4a", "wav", "aiff", "m4b"] {
            assert!(is_audio_file(Path::new(&format!("song.{ext}"))));
        }
    }
    use lofty::probe::Probe;
    use lofty::tag::{Accessor, ItemKey, Tag};
    use luminous_metadata::audio::{
        detect_mp3_vbr, read_embedded_lyrics, read_multi_value, write_tags, TagWriteRequest,
    };
    use std::sync::Arc;

    #[test]
    fn test_is_reserved_dir_name_matches_system_and_recycle_folders() {
        use std::ffi::OsStr;

        for name in [
            "Duplicates",
            "#recycle",
            "#RECYCLE",
            "@Recycle",
            "@recycle",
            ".Trash-1000",
            ".trash-0",
            ".Trashes",
            ".TRASHES",
            "$RECYCLE.BIN",
            "$Recycle.Bin",
            "@eaDir",
            "@EADIR",
            ".stfolder",
            ".STFOLDER",
        ] {
            assert!(
                is_reserved_dir_name(OsStr::new(name)),
                "expected {name} to be reserved"
            );
        }

        for name in [
            "duplicates",
            ".Trash-",
            ".Trash",
            "Trash",
            "Recycle",
            "Music",
        ] {
            assert!(
                !is_reserved_dir_name(OsStr::new(name)),
                "expected {name} not to be reserved"
            );
        }
    }

    #[test]
    fn test_is_in_reserved_folder_skips_watched_root() {
        assert!(is_in_reserved_folder(
            Path::new("/nas/music/#recycle/Artist/01.flac"),
            Path::new("/nas/music")
        ));
        assert!(is_in_reserved_folder(
            Path::new("/nas/music/.Trash-1000/files/01.flac"),
            Path::new("/nas/music")
        ));
        // A watched folder whose own name matches a system folder is scanned as usual.
        assert!(!is_in_reserved_folder(
            Path::new("/nas/#recycle/Artist/01.flac"),
            Path::new("/nas/#recycle")
        ));
    }

    #[test]
    fn test_read_multi_value_uses_multivalue_items_directly() {
        // Simulates a file lofty already split into multiple ItemKey items
        // on read (e.g. ID3v2.4's null-separated TCON/TPE1/TPE2/TCOM, or
        // Vorbis Comments' native repeated fields) — no further splitting
        // should occur.
        let mut tag = Tag::new(lofty::tag::TagType::VorbisComments);
        tag.push(lofty::tag::TagItem::new(
            ItemKey::Genre,
            lofty::tag::ItemValue::Text("Rock".to_string()),
        ));
        tag.push(lofty::tag::TagItem::new(
            ItemKey::Genre,
            lofty::tag::ItemValue::Text("Jazz Fusion".to_string()),
        ));

        assert_eq!(
            read_multi_value(&tag, ItemKey::Genre).as_deref(),
            Some("Rock; Jazz Fusion")
        );
    }

    #[test]
    fn test_read_multi_value_splits_legacy_semicolon_joined_string() {
        // Simulates a file tagged by Mp3tag/Winamp (`;`-joined) — lofty
        // hands back a single item containing the joined string, which
        // read_multi_value must still split into a proper multi-value list.
        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        tag.push(lofty::tag::TagItem::new(
            ItemKey::Genre,
            lofty::tag::ItemValue::Text("Rock; Blues".to_string()),
        ));
        tag.push(lofty::tag::TagItem::new(
            ItemKey::TrackArtist,
            lofty::tag::ItemValue::Text("Artist A; Artist B".to_string()),
        ));

        assert_eq!(
            read_multi_value(&tag, ItemKey::Genre).as_deref(),
            Some("Rock; Blues")
        );
        assert_eq!(
            read_multi_value(&tag, ItemKey::TrackArtist).as_deref(),
            Some("Artist A; Artist B")
        );
    }

    #[test]
    fn test_read_multi_value_does_not_split_slash_joined_legacy_string() {
        // Regression test: TPE1's own long-standing "Lead performer(s)/
        // Soloist(s)" convention (and Picard's default `id3v23_join_with =
        // "/"` for ID3v2.3) is a real legacy multi-value join, but auto-
        // splitting on `/` collides with slash-containing values that are
        // one legitimate name, not a join — most visibly a real band name
        // like "AC/DC", which must read back as a single artist rather than
        // being torn into "AC" and "DC".
        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        tag.push(lofty::tag::TagItem::new(
            ItemKey::TrackArtist,
            lofty::tag::ItemValue::Text("AC/DC".to_string()),
        ));
        tag.push(lofty::tag::TagItem::new(
            ItemKey::Genre,
            lofty::tag::ItemValue::Text("Hip-Hop/Rap".to_string()),
        ));

        assert_eq!(
            read_multi_value(&tag, ItemKey::TrackArtist).as_deref(),
            Some("AC/DC")
        );
        assert_eq!(
            read_multi_value(&tag, ItemKey::Genre).as_deref(),
            Some("Hip-Hop/Rap")
        );
    }

    #[test]
    fn test_read_multi_value_none_when_no_item() {
        let tag = Tag::new(lofty::tag::TagType::Id3v2);
        assert_eq!(read_multi_value(&tag, ItemKey::Genre), None);
        assert_eq!(read_multi_value(&tag, ItemKey::AlbumArtist), None);
        assert_eq!(read_multi_value(&tag, ItemKey::Composer), None);
    }

    /// Writes a minimal valid WAV file, so tests don't need a binary audio
    /// fixture checked into the repo. WAV's default primary tag is ID3v2
    /// (see lofty's `FileType::Wav => TagType::Id3v2` mapping), so this
    /// exercises a genuine TCON round-trip.
    fn write_test_wav(path: &Path) {
        let sample_rate = 8_000u32;
        let channels = 1u16;
        let bits_per_sample = 16u16;
        let data = vec![0u8; (sample_rate / 10) as usize * 2]; // 100ms of silence

        let byte_rate = sample_rate * channels as u32 * (bits_per_sample / 8) as u32;
        let block_align = channels * (bits_per_sample / 8);

        let mut wav = Vec::with_capacity(44 + data.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&bits_per_sample.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);

        std::fs::write(path, wav).expect("failed to write test wav fixture");
    }

    #[test]
    fn test_read_tags_end_to_end_multi_genre_round_trip() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);

        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                genre: "Rock; Jazz Fusion; Live",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(song.genre.as_deref(), Some("Rock; Jazz Fusion; Live"));
    }

    fn codec_fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/codec")
            .join(name)
    }

    /// ALAC shares `.m4a` with AAC; the recorded type must come from the
    /// stream so the track counts as lossless (#1866).
    #[test]
    fn test_read_tags_records_alac_in_m4a_as_alac() {
        let song = read_tags(&codec_fixture("alac.m4a")).expect("read_tags should succeed");
        assert_eq!(song.filetype, FileType::Alac);
        assert!(song.filetype.is_lossless());
    }

    #[test]
    fn test_read_tags_records_opus_in_ogg_as_opus() {
        let song = read_tags(&codec_fixture("opus.ogg")).expect("read_tags should succeed");
        assert_eq!(song.filetype, FileType::OggOpus);
    }

    #[test]
    fn test_reprobe_container_codecs_fixes_stale_rows_once() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let alac = codec_fixture("alac.m4a").to_string_lossy().to_string();
        let gone = temp_dir
            .path()
            .join("gone.m4a")
            .to_string_lossy()
            .to_string();
        {
            let conn = db.pool.get().unwrap();
            for path in [&alac, &gone] {
                upsert_song(
                    &conn,
                    &Song {
                        source: SongSource::LocalFile,
                        filetype: FileType::Aac,
                        path: Some(path.clone()),
                        title: Some("t".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            }
            conn.execute("UPDATE songs SET unavailable = 1 WHERE path = ?1", [&gone])
                .unwrap();
        }
        let filetype_of = |path: &str| -> FileType {
            let conn = db.pool.get().unwrap();
            conn.query_row("SELECT filetype FROM songs WHERE path = ?1", [path], |r| {
                r.get::<_, i64>(0)
            })
            .map(FileType::from)
            .unwrap()
        };

        assert_eq!(reprobe_container_codecs(&db).unwrap(), 1);
        assert_eq!(filetype_of(&alac), FileType::Alac);
        assert_eq!(filetype_of(&gone), FileType::Aac);

        // The pass runs once: a row reverted afterwards is left for the scanner.
        db.pool
            .get()
            .unwrap()
            .execute(
                "UPDATE songs SET filetype = ?1 WHERE path = ?2",
                params![FileType::Aac as i32, alac],
            )
            .unwrap();
        assert_eq!(reprobe_container_codecs(&db).unwrap(), 0);
        assert_eq!(filetype_of(&alac), FileType::Aac);
    }

    #[tokio::test]
    async fn test_rescan_paths_core_reconciles_out_of_band_genre_edit() {
        // Regression test for #956: a normal scan skips a file whose mtime
        // already matches what's on record, so an edit made by another
        // Luminous install (or any other tool) sharing the same music
        // folder is invisible to it. `rescan_paths_core` must always
        // re-read the files it's explicitly given, with no mtime check.
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);
        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                genre: "Synthwave; Retrowave",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner
            .add_directory(&temp_dir.path().to_string_lossy())
            .unwrap();
        scanner
            .scan_all_core(temp_dir.path().to_path_buf(), true, true, false, |_| {})
            .await
            .unwrap();

        let genre_after_scan: String = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT genre FROM songs WHERE path = ?1",
                params![path.to_string_lossy()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(genre_after_scan, "Synthwave; Retrowave");

        // Simulate an out-of-band edit (another install/tool) changing the
        // embedded genre without Luminous's own write path being involved.
        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                genre: "Synthwave; Electronic",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        scanner
            .rescan_paths_core(temp_dir.path().to_path_buf(), vec![path.clone()])
            .await
            .unwrap();

        let genre_after_rescan: String = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT genre FROM songs WHERE path = ?1",
                params![path.to_string_lossy()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(genre_after_rescan, "Synthwave; Electronic");
    }

    fn write_tagged_test_wav(path: &Path, title: &str) {
        write_test_wav(path);
        write_tags(
            path,
            &TagWriteRequest {
                title,
                artist: "Lorde",
                album: "Pure Heroine",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");
    }

    fn open_paths(db: &Arc<Database>, app_data_dir: &Path, paths: Vec<PathBuf>) -> Vec<Song> {
        let cover_manager = CoverManager::new(Arc::clone(db), app_data_dir.to_path_buf());
        let conn = db.pool.get().unwrap();
        crate::commands::player::resolve_songs_from_paths(&conn, &cover_manager, paths).unwrap()
    }

    fn song_source_and_added(db: &Database, id: i64) -> (SongSource, i64) {
        db.pool
            .get()
            .unwrap()
            .query_row(
                "SELECT source, added FROM songs WHERE id = ?1",
                params![id],
                |r| Ok((SongSource::from(r.get::<_, i64>(0)?), r.get(1)?)),
            )
            .unwrap()
    }

    /// #1842: opening a device copy of a library song plays the copy from its
    /// own row without touching the library (the library album must not jump
    /// into Recently Added), still counts as listened, and joins the library
    /// only once a scan finds it in a watched folder.
    #[tokio::test]
    async fn test_opened_file_stays_out_of_library_until_scanned() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().to_path_buf();
        let music_dir = temp_dir.path().join("music");
        let device_dir = temp_dir.path().join("device");
        std::fs::create_dir_all(&music_dir).unwrap();
        std::fs::create_dir_all(&device_dir).unwrap();
        let library_copy = music_dir.join("tennis.wav");
        let device_copy = device_dir.join("tennis.wav");
        write_tagged_test_wav(&library_copy, "Tennis Court");
        write_tagged_test_wav(&device_copy, "Tennis Court");

        let db = Arc::new(Database::new(app_data_dir.clone()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();
        scanner
            .scan_all_core(app_data_dir.clone(), false, false, false, |_| {})
            .await
            .unwrap();
        let added_ids = |scanner: &CollectionScanner| -> Vec<i64> {
            scanner
                .get_recently_added_songs(10)
                .unwrap()
                .iter()
                .map(|s| s.id)
                .collect()
        };
        let library = added_ids(&scanner);
        assert_eq!(library.len(), 1);
        let library_id = library[0];

        let opened = open_paths(&db, &app_data_dir, vec![device_copy.clone()]);
        assert_eq!(opened.len(), 1);
        let opened_id = opened[0].id;
        assert_ne!(
            opened_id, library_id,
            "the opened copy plays from its own row"
        );
        assert_eq!(opened[0].source, SongSource::OpenedFile);
        assert_eq!(added_ids(&scanner), vec![library_id]);
        assert_eq!(scanner.get_recently_added(10).unwrap().len(), 1);

        // Listening history counts what was played, library or not.
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, 1)",
                params![opened_id],
            )
            .unwrap();
        let played: Vec<i64> = scanner
            .get_recently_played_songs(10)
            .unwrap()
            .iter()
            .map(|s| s.id)
            .collect();
        assert_eq!(played, vec![opened_id]);

        // Re-opening finds the same row instead of inserting another.
        let reopened = open_paths(&db, &app_data_dir, vec![device_copy.clone()]);
        assert_eq!(reopened[0].id, opened_id);

        // An opened-file upsert never downgrades a library row.
        let cover_manager = CoverManager::new(Arc::clone(&db), app_data_dir.clone());
        let mut downgrade = read_and_prepare_song(&cover_manager, &library_copy).unwrap();
        downgrade.source = SongSource::OpenedFile;
        upsert_song(&db.pool.get().unwrap(), &downgrade).unwrap();
        assert_eq!(
            song_source_and_added(&db, library_id).0,
            SongSource::LocalFile
        );

        // A targeted re-read (the album view's Refresh) keeps it out too.
        db.pool
            .get()
            .unwrap()
            .execute(
                "UPDATE songs SET added = 1 WHERE id = ?1",
                params![opened_id],
            )
            .unwrap();
        scanner
            .rescan_paths_core(app_data_dir.clone(), vec![device_copy.clone()])
            .await
            .unwrap();
        assert_eq!(
            song_source_and_added(&db, opened_id),
            (SongSource::OpenedFile, 1)
        );

        // Once its folder is watched, the unchanged file is upgraded in place
        // and counts as newly added.
        scanner
            .add_directory(&device_dir.to_string_lossy())
            .unwrap();
        scanner
            .scan_all_core(app_data_dir.clone(), false, false, false, |_| {})
            .await
            .unwrap();
        let (source, added) = song_source_and_added(&db, opened_id);
        assert_eq!(source, SongSource::LocalFile);
        assert!(added > 1, "upgrade must refresh `added`, got {added}");
        assert!(added_ids(&scanner).contains(&opened_id));
    }

    /// The orphan check matches watched folders the same way as opened-file
    /// classification: a library row stored with different casing or slashes
    /// than its folder is still in the library, not "outside every folder".
    #[cfg(windows)]
    #[test]
    fn test_missing_check_matches_watched_folders_case_insensitively() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let music_dir = temp_dir.path().join("Music");
        std::fs::create_dir_all(&music_dir).unwrap();
        let file = music_dir.join("a.wav");
        write_test_wav(&file);

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();
        let stored = file.to_string_lossy().to_uppercase().replace('\\', "/");
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (path, source) VALUES (?1, ?2)",
            params![stored, SongSource::LOCAL_FILE_ID],
        )
        .unwrap();
        drop(conn);

        assert_eq!(scanner.mark_missing_unavailable().unwrap(), 0);
    }

    /// #1842: opening an unscanned file that is already inside a watched
    /// folder makes it a library song — the scan just hasn't reached it yet.
    #[tokio::test]
    async fn test_opening_an_unscanned_file_in_a_watched_folder_adds_it_to_the_library() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().to_path_buf();
        let music_dir = temp_dir.path().join("music");
        std::fs::create_dir_all(&music_dir).unwrap();
        let db = Arc::new(Database::new(app_data_dir.clone()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();

        let path = music_dir.join("new.wav");
        write_tagged_test_wav(&path, "New");
        let opened = open_paths(&db, &app_data_dir, vec![path]);
        assert_eq!(opened[0].source, SongSource::LocalFile);
    }

    /// #1842: a moved-file match must never repath an opened file onto a newly
    /// scanned library file — that file would stay hidden as an opened file.
    #[tokio::test]
    async fn test_reconcile_never_repaths_an_opened_file() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().to_path_buf();
        let music_dir = temp_dir.path().join("music");
        let device_dir = temp_dir.path().join("device");
        std::fs::create_dir_all(&music_dir).unwrap();
        std::fs::create_dir_all(&device_dir).unwrap();
        let device_copy = device_dir.join("tennis.wav");
        write_tagged_test_wav(&device_copy, "Tennis Court");

        let db = Arc::new(Database::new(app_data_dir.clone()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();
        let opened_id = open_paths(&db, &app_data_dir, vec![device_copy.clone()])[0].id;

        // Same filename and size turn up in the library while the device
        // copy is gone — exactly the moved-file heuristic's match key.
        let library_copy = music_dir.join("tennis.wav");
        std::fs::rename(&device_copy, &library_copy).unwrap();
        scanner
            .scan_all_core(app_data_dir.clone(), false, false, false, |_| {})
            .await
            .unwrap();

        let opened_path: String = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT path FROM songs WHERE id = ?1",
                params![opened_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(opened_path, device_copy.to_string_lossy());
        let library = scanner.get_recently_added_songs(10).unwrap();
        assert_eq!(library.len(), 1);
        assert_ne!(library[0].id, opened_id);
        assert_eq!(
            library[0].path.as_deref(),
            Some(&*library_copy.to_string_lossy())
        );
    }

    #[tokio::test]
    async fn test_scan_reports_intermediate_reading_tags_progress() {
        // Regression test for #1243: a scan emitted `ReadingTags` at 0/N and
        // then nothing until the phase changed — unchanged files were
        // counted silently and tag reads only reported per 300-file batch.
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let music_dir = temp_dir.path().join("music");
        std::fs::create_dir_all(&music_dir).unwrap();
        let file_count = 120u64;
        for i in 0..file_count {
            write_test_wav(&music_dir.join(format!("song{i:03}.wav")));
        }

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();

        let reading_tags_counts = |events: &[ScanProgress]| -> Vec<u64> {
            events
                .iter()
                .filter(|p| p.phase == ScanPhase::ReadingTags && p.scanned > 0)
                .map(|p| p.scanned)
                .collect()
        };

        // First scan: every file needs a tag read.
        let mut first = Vec::new();
        scanner
            .scan_all_core(temp_dir.path().to_path_buf(), false, false, false, |p| {
                first.push(p)
            })
            .await
            .unwrap();
        assert_eq!(reading_tags_counts(&first), vec![50, 100, 120]);

        // Second scan: every file is unchanged and skipped by the mtime check.
        let mut second = Vec::new();
        scanner
            .scan_all_core(temp_dir.path().to_path_buf(), false, false, false, |p| {
                second.push(p)
            })
            .await
            .unwrap();
        assert_eq!(reading_tags_counts(&second), vec![50, 100]);

        // Both scans leave Reading Tags before the maintenance passes and
        // finish with Done, with phases never going backwards.
        for events in [&first, &second] {
            let phases: Vec<ScanPhase> = events.iter().map(|p| p.phase).collect();
            let rank = |p: &ScanPhase| *p as u8;
            assert!(phases.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])));
            assert!(phases.contains(&ScanPhase::CheckingMissing));
            assert_eq!(phases.last(), Some(&ScanPhase::Done));
            assert!(events
                .iter()
                .any(|p| p.directory_name.as_deref() == Some("music")));
        }
    }

    /// #1873: two scans started together must not interleave, and a scoped
    /// scan inside a running full scan is skipped without emitting events.
    #[tokio::test]
    async fn test_scans_never_overlap() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let music_dir = temp_dir.path().join("music");
        std::fs::create_dir_all(&music_dir).unwrap();
        for i in 0..20 {
            write_test_wav(&music_dir.join(format!("song{i}.wav")));
        }

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();

        // Every event from both scans lands in one log, tagged by scan.
        let log = Arc::new(parking_lot::Mutex::new(Vec::<(u8, ScanPhase)>::new()));
        let run = |id: u8, scanner: CollectionScanner, scoped: bool| {
            let log = Arc::clone(&log);
            let app_data = temp_dir.path().to_path_buf();
            let music = music_dir.clone();
            async move {
                let scanner = if scoped {
                    scanner.scoped_to(music)
                } else {
                    scanner
                };
                scanner
                    .scan_all_core(app_data, false, false, false, move |p| {
                        log.lock().push((id, p.phase))
                    })
                    .await
                    .unwrap()
            }
        };

        let (a, b) = tokio::join!(
            run(1, CollectionScanner::new(Arc::clone(&db)), false),
            run(2, CollectionScanner::new(Arc::clone(&db)), false),
        );
        assert!(!a.skipped && !b.skipped, "full scans wait, never skip");
        let events = log.lock().clone();
        let last_of_first = events
            .iter()
            .rposition(|(id, _)| *id == events[0].0)
            .unwrap();
        let first_of_second = events
            .iter()
            .position(|(id, _)| *id != events[0].0)
            .unwrap();
        assert!(
            last_of_first < first_of_second,
            "scans interleaved: {events:?}"
        );
        assert_eq!(events[last_of_first].1, ScanPhase::Done);

        // A scoped scan requested while a full scan runs is skipped, without
        // events. The test holds the full scan's permit itself: racing a real
        // full scan with `join!` only overlaps when the scan happens to yield
        // before finishing, which depends on thread timing.
        log.lock().clear();
        let full_scan = db.scan_gate.acquire(true).await.unwrap();
        let scoped = run(2, CollectionScanner::new(Arc::clone(&db)), true).await;
        assert!(scoped.skipped);
        assert!(log.lock().is_empty(), "a skipped scan emits nothing");
        drop(full_scan);
        let scoped = run(2, CollectionScanner::new(Arc::clone(&db)), true).await;
        assert!(!scoped.skipped, "runs once no full scan holds the gate");
    }

    /// #2030: a scan must not hold the runtime thread while it works. On the
    /// single-threaded test runtime, a task spawned before the scan can only
    /// run if the scan yields; scanning inline delivered every progress event
    /// before the task ever got a turn.
    #[tokio::test]
    async fn test_scan_lets_other_tasks_run() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let music_dir = temp_dir.path().join("music");
        std::fs::create_dir_all(&music_dir).unwrap();
        for i in 0..5 {
            write_test_wav(&music_dir.join(format!("song{i}.wav")));
        }

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();

        let other_task_ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&other_task_ran);
        let other_task = tokio::spawn(async move {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });

        let mut ran_before_first_event = None;
        scanner
            .scan_all_core(temp_dir.path().to_path_buf(), false, false, false, |_| {
                ran_before_first_event.get_or_insert_with(|| {
                    other_task_ran.load(std::sync::atomic::Ordering::SeqCst)
                });
            })
            .await
            .unwrap();
        other_task.await.unwrap();

        assert_eq!(
            ran_before_first_event,
            Some(true),
            "the scan ran inline instead of yielding the runtime thread"
        );
    }

    #[tokio::test]
    async fn test_scan_report_counts_reread_and_unchanged_files() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let music_dir = temp_dir.path().join("music");
        std::fs::create_dir_all(&music_dir).unwrap();
        for i in 0..5 {
            write_test_wav(&music_dir.join(format!("song{i}.wav")));
        }

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();

        let first = scanner
            .scan_all_core(temp_dir.path().to_path_buf(), false, false, false, |_| {})
            .await
            .unwrap();
        assert_eq!(first.files_found, 5);
        assert_eq!((first.unchanged, first.reread, first.failed), (0, 5, 0));
        // The watcher auto-organizes exactly the songs a catch-up scan wrote.
        let mut upserted = first.upserted_paths.clone();
        upserted.sort();
        let expected: Vec<String> = (0..5)
            .map(|i| {
                music_dir
                    .join(format!("song{i}.wav"))
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        assert_eq!(upserted, expected);
        assert_eq!(
            super::watcher::song_ids_for_paths(&db, &first.upserted_paths).len(),
            5
        );

        let second = scanner
            .scan_all_core(temp_dir.path().to_path_buf(), false, false, false, |_| {})
            .await
            .unwrap();
        assert_eq!((second.unchanged, second.reread, second.failed), (5, 0, 0));
        assert!(second.upserted_paths.is_empty());

        let summary = second.summary(ScanTrigger::WatcherDirectoryChange);
        assert!(summary.starts_with("scan (watcher directory change): total "));
        assert!(summary.contains("5 file(s) found"));
        assert!(summary.contains("5 unchanged, 0 re-read"));
    }

    #[test]
    fn test_scan_trigger_from_reason_maps_known_reasons_and_falls_back() {
        assert_eq!(ScanTrigger::from_reason(Some("startup")).label(), "startup");
        assert_eq!(ScanTrigger::from_reason(Some("manual")).label(), "manual");
        assert_eq!(
            ScanTrigger::from_reason(Some("folder_relocated")).label(),
            "folder relocated"
        );
        assert_eq!(ScanTrigger::from_reason(Some("bogus")).label(), "requested");
        assert_eq!(ScanTrigger::from_reason(None).label(), "requested");
    }

    #[test]
    fn test_directory_display_name_and_resolution() {
        let dir_with_nickname = MusicDirectory {
            id: 1,
            path: "/path/to/my_music".to_string(),
            is_available: true,
            nickname: Some("Fast SSD".to_string()),
            icon: None,
            color: None,
        };
        assert_eq!(directory_display_name(&dir_with_nickname), "Fast SSD");

        let dir_with_empty_nickname = MusicDirectory {
            id: 2,
            path: "/path/to/ambient".to_string(),
            is_available: true,
            nickname: Some("   ".to_string()),
            icon: None,
            color: None,
        };
        assert_eq!(directory_display_name(&dir_with_empty_nickname), "ambient");

        let dir_without_nickname = MusicDirectory {
            id: 3,
            path: "/path/to/nas_storage".to_string(),
            is_available: true,
            nickname: None,
            icon: None,
            color: None,
        };
        assert_eq!(directory_display_name(&dir_without_nickname), "nas_storage");

        let dirs = vec![dir_with_nickname, dir_without_nickname];
        let (id1, name1) =
            resolve_path_directory(Path::new("/path/to/my_music/album/song.flac"), &dirs);
        assert_eq!(id1, Some(1));
        assert_eq!(name1, Some("Fast SSD".to_string()));

        let (id2, name2) =
            resolve_path_directory(Path::new("/path/to/nas_storage/artist/track.mp3"), &dirs);
        assert_eq!(id2, Some(3));
        assert_eq!(name2, Some("nas_storage".to_string()));

        let (id_orphan, name_orphan) =
            resolve_path_directory(Path::new("/other/folder/external.wav"), &dirs);
        assert_eq!(id_orphan, None);
        assert_eq!(name_orphan, Some("folder".to_string()));
    }

    #[tokio::test]
    async fn test_scan_does_not_hold_write_lock_while_reading_tags() {
        // Regression test: the scan used to open its write transaction before
        // reading a batch's tags, so on a slow drive every other writer — e.g.
        // saving a folder's nickname mid-scan — waited out `busy_timeout` and
        // failed. Each progress event fires between tag reads, so a write
        // attempted from inside the callback must not contend with the scan.
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let music_dir = temp_dir.path().join("music");
        std::fs::create_dir_all(&music_dir).unwrap();
        for i in 0..120 {
            write_test_wav(&music_dir.join(format!("song{i:03}.wav")));
        }

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music_dir.to_string_lossy()).unwrap();
        let dir_id = scanner.get_directories().unwrap()[0].id;

        let mut write_results = Vec::new();
        scanner
            .scan_all_core(temp_dir.path().to_path_buf(), false, false, false, |p| {
                if p.phase == ScanPhase::ReadingTags && p.scanned > 0 {
                    write_results.push(scanner.update_directory_metadata(
                        dir_id,
                        Some(format!("Library {}", p.scanned)),
                        None,
                        None,
                    ));
                }
            })
            .await
            .unwrap();

        assert_eq!(write_results.len(), 3);
        for result in write_results {
            result.expect("folder metadata write blocked by scan");
        }
        assert_eq!(
            scanner.get_directories().unwrap()[0].nickname.as_deref(),
            Some("Library 120")
        );
    }

    #[test]
    fn test_read_tags_end_to_end_multi_artist_album_artist_composer_round_trip() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);

        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist A; Artist B",
                album: "Album",
                album_artist: "Album Artist A; Album Artist B",
                composer: "Composer A; Composer B",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(song.artist.as_deref(), Some("Artist A; Artist B"));
        assert_eq!(
            song.album_artist.as_deref(),
            Some("Album Artist A; Album Artist B")
        );
        assert_eq!(song.composer.as_deref(), Some("Composer A; Composer B"));
    }

    /// Covers `MusicBrainzArtistId`/`MusicBrainzReleaseArtistId` — the two
    /// MusicBrainz keys confirmed (both here and via `exiftool` against a
    /// real Picard-tagged file, Def Leppard's *Hysteria*, 1991) to round-trip
    /// cleanly through ID3v2. The other five `musicbrainz_*` `read_tags()`
    /// reads (`MusicBrainzReleaseId`/`ReleaseGroupId`/`RecordingId`/
    /// `TrackId`/`WorkId`) aren't exercised by a round-trip test here: lofty
    /// 0.25's ID3v2 *write* path doesn't reliably re-serialize a `Tag` that
    /// was only mutated in memory via `insert_text` for those keys (observed
    /// empirically — e.g. `MusicBrainzWorkId` and `MusicBrainzRecordingId`
    /// silently vanish on save despite being set), even though its read path
    /// parses an already-on-disk frame for any of them the same way it does
    /// for `MusicBrainzArtistId` (see `item::init_key_map`'s unconditional
    /// ID3v2 TXXX/UFID table). Since Luminous only *reads* these fields (no
    /// tag-editor support for writing them), that write-side gap doesn't
    /// affect the scanner — it's just not practically testable via lofty's
    /// public write API without hand-building raw ID3v2 frames (#752).
    #[test]
    fn test_read_tags_musicbrainz_ids_round_trip() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);
        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        let mut tagged_file = Probe::open(&path)
            .expect("probe")
            .read()
            .expect("read tagged file");
        let tag = tagged_file.primary_tag_mut().expect("primary tag");
        tag.insert_text(ItemKey::MusicBrainzArtistId, "artist-uuid".to_string());
        tag.insert_text(
            ItemKey::MusicBrainzReleaseArtistId,
            "album-artist-uuid".to_string(),
        );
        tagged_file
            .save_to_path(&path, lofty::config::WriteOptions::default())
            .expect("save tagged file");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(song.musicbrainz_artist_id.as_deref(), Some("artist-uuid"));
        assert_eq!(
            song.musicbrainz_album_artist_id.as_deref(),
            Some("album-artist-uuid")
        );
    }

    /// `write_tags()` has no support for these (Luminous's tag editor doesn't
    /// expose them for editing), so — like the MusicBrainz IDs test above —
    /// this hand-inserts the tag items directly to simulate a file already
    /// tagged by Picard, and only exercises `read_tags()` (#752).
    #[test]
    fn test_read_tags_release_metadata_round_trip() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);
        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        let mut tagged_file = Probe::open(&path)
            .expect("probe")
            .read()
            .expect("read tagged file");
        let tag = tagged_file.primary_tag_mut().expect("primary tag");
        tag.insert_text(ItemKey::MusicBrainzReleaseType, "album".to_string());
        tag.insert_text(ItemKey::ReleaseCountry, "JP".to_string());
        tag.insert_text(ItemKey::Barcode, "4988011329586".to_string());
        tag.insert_text(ItemKey::CatalogNumber, "PHCR-1144".to_string());
        tagged_file
            .save_to_path(&path, lofty::config::WriteOptions::default())
            .expect("save tagged file");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(song.musicbrainz_release_type.as_deref(), Some("album"));
        assert_eq!(song.musicbrainz_release_country.as_deref(), Some("JP"));
        assert_eq!(song.barcode.as_deref(), Some("4988011329586"));
        assert_eq!(song.catalog_number.as_deref(), Some("PHCR-1144"));
    }

    #[test]
    fn test_read_tags_id3v2_year_round_trip_via_recording_date() {
        // Regression test for #433: the lofty 0.21->0.25 bump switched year
        // writes to ItemKey::Year directly, which has no ID3v2 mapping and
        // silently produced no frame at all for ID3v2-tagged files (nearly
        // every MP3/WAV). write_tags now goes through set_date(), which
        // writes ItemKey::RecordingDate (ID3v2 TDRC) — verify the full
        // write -> read round trip actually preserves the year instead of
        // silently dropping it, since a subsequent library rescan reading
        // back None would wipe the year in the database too.
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);

        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                year: Some(1995),
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(
            song.year,
            Some(1995),
            "year written via write_tags must survive an ID3v2 write/read round trip"
        );
    }

    #[test]
    fn test_read_tags_id3v2_year_cleared_removes_recording_date() {
        // Companion to the round-trip test above: write_tags's None branch
        // must clear both ItemKey::RecordingDate (via remove_date()) and the
        // legacy ItemKey::Year key, or a previously-set year would survive
        // an edit that's supposed to clear it.
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);

        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                year: Some(1995),
                ..Default::default()
            },
        )
        .expect("write_tags should succeed");
        write_tags(
            &path,
            &TagWriteRequest {
                title: "Title",
                artist: "Artist",
                album: "Album",
                ..Default::default()
            },
        )
        .expect("second write_tags (clearing year) should succeed");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(
            song.year, None,
            "clearing the year must remove it, not leave the old value"
        );
    }

    #[test]
    fn test_read_tags_originalyear_from_original_release_date() {
        // Regression test for #433's second fix: songs.originalyear is read
        // by decade auto-playlists (COALESCE(NULLIF(originalyear, 0),
        // NULLIF(year, 0))), but read_tags() never assigned it before this fix
        // — it was permanently NULL for every scanned song regardless of
        // what the file actually had tagged. ID3v2's TDOR frame surfaces
        // through lofty as ItemKey::OriginalReleaseDate; write it directly
        // (write_tags has no originalyear param) and confirm read_tags
        // actually populates song.originalyear from it.
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let path = temp_dir.path().join("song.wav");
        write_test_wav(&path);

        {
            let mut tagged_file = Probe::open(&path)
                .expect("probe open")
                .read()
                .expect("probe read");
            let tag_type = tagged_file.primary_tag_type();
            if tagged_file.primary_tag().is_none() {
                tagged_file.insert_tag(Tag::new(tag_type));
            }
            let tag = tagged_file.primary_tag_mut().expect("primary tag");
            tag.insert_text(ItemKey::OriginalReleaseDate, "1969".to_string());
            tagged_file
                .save_to_path(&path, lofty::config::WriteOptions::default())
                .expect("save");
        }

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(
            song.originalyear,
            Some(1969),
            "originalyear must be populated from ItemKey::OriginalReleaseDate"
        );
    }

    #[test]
    fn test_detect_mp3_vbr_finds_xing_header() {
        let path = write_temp_file("vbr_xing", &[b"\xFF\xFB\x90\x00", b"Xing", &[0u8; 100]]);
        assert_eq!(detect_mp3_vbr(&path), Some(true));
    }

    #[test]
    fn test_detect_mp3_vbr_finds_vbri_header() {
        let path = write_temp_file("vbr_vbri", &[b"\xFF\xFB\x90\x00", b"VBRI", &[0u8; 100]]);
        assert_eq!(detect_mp3_vbr(&path), Some(true));
    }

    #[test]
    fn test_detect_mp3_vbr_no_header_is_cbr() {
        let path = write_temp_file("cbr_plain", &[b"\xFF\xFB\x90\x00", &[0u8; 200]]);
        assert_eq!(detect_mp3_vbr(&path), Some(false));
    }

    #[test]
    fn test_detect_mp3_vbr_info_marker_is_cbr() {
        let path = write_temp_file("cbr_info", &[b"\xFF\xFB\x90\x00", b"Info", &[0u8; 100]]);
        assert_eq!(detect_mp3_vbr(&path), Some(false));
    }

    #[test]
    fn test_detect_mp3_vbr_skips_id3v2_tag_content() {
        // A synchsafe ID3v2 header claiming a 4-byte tag whose body is "Xing" —
        // detection must skip past it and not mistake tag text for the real header.
        let id3_header: &[u8] = &[b'I', b'D', b'3', 3, 0, 0, 0, 0, 0, 4];
        let path = write_temp_file(
            "cbr_id3_xing_text",
            &[id3_header, b"Xing", b"\xFF\xFB\x90\x00", &[0u8; 100]],
        );
        assert_eq!(detect_mp3_vbr(&path), Some(false));
    }

    fn write_temp_file(name: &str, chunks: &[&[u8]]) -> tempfile::TempPath {
        let path = tempfile::Builder::new()
            .prefix(&format!("luminous_vbr_test_{name}_"))
            .tempfile()
            .unwrap()
            .into_temp_path();
        let mut data = Vec::new();
        for chunk in chunks {
            data.extend_from_slice(chunk);
        }
        std::fs::write(&path, data).unwrap();
        path
    }

    #[test]
    fn test_read_tags_id3v1() {
        let path = tempfile::Builder::new()
            .prefix("luminous_id3v1_test_")
            .suffix(".mp3")
            .tempfile()
            .unwrap()
            .into_temp_path();

        // Create 10 valid MPEG-1 Layer 3 frames (128kbps, 44.1kHz, stereo = 417 bytes each)
        let mut mp3_bytes = Vec::new();
        let frame_header = [0xFF, 0xFB, 0x90, 0x00];
        for _ in 0..10 {
            mp3_bytes.extend_from_slice(&frame_header);
            mp3_bytes.resize(mp3_bytes.len() + 413, 0);
        }

        // 128-byte ID3v1.1 tag
        let mut id3v1 = [0u8; 128];
        id3v1[0..3].copy_from_slice(b"TAG");
        // Title (30 bytes)
        let title = b"Bohemian Rhapsody";
        id3v1[3..3 + title.len()].copy_from_slice(title);
        // Artist (30 bytes)
        let artist = b"Queen";
        id3v1[33..33 + artist.len()].copy_from_slice(artist);
        // Album (30 bytes)
        let album = b"Greatest Hits";
        id3v1[63..63 + album.len()].copy_from_slice(album);
        // Year (4 bytes)
        id3v1[93..97].copy_from_slice(b"1981");
        // Comment (28 bytes)
        let comment = b"Rock Classic";
        id3v1[97..97 + comment.len()].copy_from_slice(comment);
        // Zero byte separator for ID3v1.1 track number
        id3v1[125] = 0;
        // Track number
        id3v1[126] = 1;
        // Genre index (17 = Rock)
        id3v1[127] = 17;

        mp3_bytes.extend_from_slice(&id3v1);
        std::fs::write(&path, &mp3_bytes).expect("failed to write test mp3 fixture");

        let song = read_tags(&path).expect("read_tags should succeed for ID3v1 MP3");
        assert_eq!(song.title.as_deref(), Some("Bohemian Rhapsody"));
        assert_eq!(song.artist.as_deref(), Some("Queen"));
        assert_eq!(song.album.as_deref(), Some("Greatest Hits"));
        assert_eq!(song.year, Some(1981));
        assert_eq!(song.comment.as_deref(), Some("Rock Classic"));
        assert_eq!(song.track, Some(1));
        assert_eq!(song.genre.as_deref(), Some("Rock"));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_read_tags_fallback_to_secondary_tags() {
        let path = tempfile::Builder::new()
            .prefix("luminous_id3v1_fallback_test_")
            .suffix(".mp3")
            .tempfile()
            .unwrap()
            .into_temp_path();

        // Create 10 valid MPEG-1 Layer 3 frames
        let mut mp3_bytes = Vec::new();
        let frame_header = [0xFF, 0xFB, 0x90, 0x00];
        for _ in 0..10 {
            mp3_bytes.extend_from_slice(&frame_header);
            mp3_bytes.resize(mp3_bytes.len() + 413, 0);
        }

        // 128-byte ID3v1.1 tag with year and album
        let mut id3v1 = [0u8; 128];
        id3v1[0..3].copy_from_slice(b"TAG");
        let album = b"Night at the Opera";
        id3v1[63..63 + album.len()].copy_from_slice(album);
        id3v1[93..97].copy_from_slice(b"1975");
        mp3_bytes.extend_from_slice(&id3v1);

        std::fs::write(&path, &mp3_bytes).expect("failed to write test mp3 fixture");

        // Write an ID3v2 tag that has Title and Artist but no Album and no Year
        let mut id3v2_tag = Tag::new(lofty::tag::TagType::Id3v2);
        id3v2_tag.set_title("Love of My Life".to_string());
        id3v2_tag.set_artist("Queen".to_string());
        id3v2_tag
            .save_to_path(&path, lofty::config::WriteOptions::default())
            .expect("should save ID3v2 tag");

        let song = read_tags(&path).expect("read_tags should succeed");
        assert_eq!(song.title.as_deref(), Some("Love of My Life"));
        assert_eq!(song.artist.as_deref(), Some("Queen"));
        // Album and Year fall back to ID3v1
        assert_eq!(song.album.as_deref(), Some("Night at the Opera"));
        assert_eq!(song.year, Some(1975));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_upsert_song_round_trips_compilation_flag() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_compilation_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let song = Song {
            path: Some("path/comp.mp3".to_string()),
            title: Some("Comp Track".to_string()),
            artist: Some("Artist A".to_string()),
            album: Some("Now That's What I Call Tests".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            unavailable: false,
            compilation: true,
            ..Default::default()
        };
        upsert_song(&conn, &song).unwrap();

        let stored: bool = conn
            .query_row(
                "SELECT compilation FROM songs WHERE path = ?1",
                params!["path/comp.mp3"],
                |row| row.get(0),
            )
            .unwrap();
        assert!(stored, "compilation flag should persist through upsert");

        // Re-upserting the same path with compilation=false should clear it
        // (SONG_INSERT_COLS previously omitted this column entirely, so it
        // could only ever stay 0 — this guards against that regression).
        let song_updated = Song {
            compilation: false,
            ..song
        };
        upsert_song(&conn, &song_updated).unwrap();
        let stored: bool = conn
            .query_row(
                "SELECT compilation FROM songs WHERE path = ?1",
                params!["path/comp.mp3"],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!stored, "compilation flag should update on re-scan");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_parse_decade_range() {
        assert_eq!(parse_decade_range("1980s"), Some((1980, 1989)));
        assert_eq!(parse_decade_range("1990S"), Some((1990, 1999)));
        assert_eq!(parse_decade_range("2000"), Some((2000, 2009)));
        assert_eq!(parse_decade_range("2020s"), Some((2020, 2029)));
        assert_eq!(parse_decade_range("invalid"), None);
    }

    #[test]
    fn test_get_songs_by_tag_population_modes() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_population_mode_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let genre = "Test Genre";
        let base = Song {
            genre: Some(genre.to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };

        // upsert_song() deliberately never touches rating/playcount/lastplayed
        // (those are owned by the stats.rs write path, preserved across
        // rescans) — so seed songs via upsert_song(), then set stats directly.
        let seed =
            |path: &str, title: &str, rating: f32, playcount: i32, lastplayed: Option<i64>| {
                upsert_song(
                    &conn,
                    &Song {
                        title: Some(title.to_string()),
                        path: Some(path.to_string()),
                        ..base.clone()
                    },
                )
                .unwrap();
                conn.execute(
                    "UPDATE songs SET rating = ?1, playcount = ?2, lastplayed = ?3 WHERE path = ?4",
                    params![rating, playcount, lastplayed, path],
                )
                .unwrap();
            };

        // Loved, rated 5 stars, never played — should surface under Favourites, and
        // under Deep Cuts (playcount = 0).
        seed("/music/fav.mp3", "Fav", 5.0, 0, None);
        conn.execute(
            "UPDATE songs SET loved = 1 WHERE path = '/music/fav.mp3'",
            [],
        )
        .unwrap();

        // Heavily played, unrated — should surface under Discover (playcount > 0)
        // but not Favourites or Deep Cuts.
        seed(
            "/music/familiar.mp3",
            "Familiar",
            0.0,
            50,
            Some(1_700_000_000),
        );

        // Lightly played, unrated — should surface under Discover, not
        // Favourites or Deep Cuts.
        seed(
            "/music/discover.mp3",
            "Discover",
            0.0,
            2,
            Some(1_700_000_000),
        );

        // Never played, no lastplayed timestamp — should surface under Deep
        // Cuts, not Favourites or Discover.
        seed("/music/deepcut.mp3", "DeepCut", 0.0, 0, None);

        // Played once, low rating — excluded from all three biased modes.
        seed("/music/neutral.mp3", "Neutral", 2.0, 1, Some(1_700_000_000));

        let tag_manager = crate::tags::TagManager::new(db);

        fn titles(mut songs: Vec<Song>) -> Vec<String> {
            let mut out: Vec<String> = songs.drain(..).filter_map(|s| s.title).collect();
            out.sort();
            out
        }

        let all = tag_manager
            .get_songs_by_tag(genre, 10, QueuePopulationMode::All)
            .unwrap();
        assert_eq!(
            titles(all),
            vec!["DeepCut", "Discover", "Familiar", "Fav", "Neutral"]
        );

        let familiar = tag_manager
            .get_songs_by_tag(genre, 10, QueuePopulationMode::Familiar)
            .unwrap();
        assert_eq!(
            titles(familiar),
            vec!["Discover", "Familiar", "Neutral"],
            "Familiar excludes never-played songs (playcount > 0), then biases order by \
             playcount among the rest"
        );

        let favourites = tag_manager
            .get_songs_by_tag(genre, 10, QueuePopulationMode::Favourites)
            .unwrap();
        assert_eq!(titles(favourites), vec!["Fav"]);

        let discover = tag_manager
            .get_songs_by_tag(genre, 10, QueuePopulationMode::Discover)
            .unwrap();
        assert_eq!(titles(discover), vec!["Discover", "Familiar", "Neutral"]);

        let deep_cuts = tag_manager
            .get_songs_by_tag(genre, 10, QueuePopulationMode::DeepCuts)
            .unwrap();
        assert_eq!(titles(deep_cuts), vec!["DeepCut", "Fav"]);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_weighted_sampling_proportional_and_damped() {
        use rand::{rngs::StdRng, SeedableRng};

        let make_song = |id: i64, playcount: i32| Song {
            id,
            playcount,
            ..Default::default()
        };

        // Verify log-damping keeps extreme playcounts bounded relative to
        // moderate playcounts in both Familiar and Discover, and that recent
        // 90-day plays carry double log weight over lifetime plays.
        let w_fam_10 = weighted_mode_weight(0, 10, QueuePopulationMode::Familiar);
        let w_fam_1000 = weighted_mode_weight(0, 1000, QueuePopulationMode::Familiar);
        assert!((w_fam_10 - (1.0 + 11.0_f64.ln())).abs() < 1e-12);
        assert!((w_fam_1000 - (1.0 + 1001.0_f64.ln())).abs() < 1e-12);
        assert!(
            w_fam_1000 / w_fam_10 < 3.0,
            "100x more plays should yield <3x weight ratio under log damping, got {}",
            w_fam_1000 / w_fam_10
        );

        // A song played 20 times in the last 90 days must outweigh a song
        // played 300 times long ago (0 recent plays) in Familiar, and have
        // lower weight in Discover.
        let w_recent_fam = weighted_mode_weight(20, 20, QueuePopulationMode::Familiar);
        let w_stale_fam = weighted_mode_weight(0, 300, QueuePopulationMode::Familiar);
        assert!(
            w_recent_fam > w_stale_fam,
            "20 recent plays ({w_recent_fam:.3}) should outweigh 300 stale plays ({w_stale_fam:.3})"
        );
        let w_recent_disc = weighted_mode_weight(20, 20, QueuePopulationMode::Discover);
        let w_stale_disc = weighted_mode_weight(0, 300, QueuePopulationMode::Discover);
        assert!(w_recent_disc < w_stale_disc);

        let w_disc_1 = weighted_mode_weight(0, 1, QueuePopulationMode::Discover);
        let w_disc_50 = weighted_mode_weight(0, 50, QueuePopulationMode::Discover);
        assert!((w_disc_1 - 1.0 / (1.0 + 2.0_f64.ln())).abs() < 1e-12);
        assert!((w_disc_50 - 1.0 / (1.0 + 51.0_f64.ln())).abs() < 1e-12);
        assert!(w_disc_1 > w_disc_50);

        // Over many seeded draws, how often a song comes first must track its
        // damped weight ratio w_i / sum(w_j) within tolerance.
        let mut counts_map = HashMap::new();
        counts_map.insert(
            1,
            PlayWindowCounts {
                plays_90d: 0,
                plays_all: 1,
            },
        );
        counts_map.insert(
            2,
            PlayWindowCounts {
                plays_90d: 5,
                plays_all: 10,
            },
        );
        counts_map.insert(
            3,
            PlayWindowCounts {
                plays_90d: 25,
                plays_all: 100,
            },
        );
        let draws = 10_000;
        for (mode, seed) in [
            (QueuePopulationMode::Familiar, 42_u64),
            (QueuePopulationMode::Discover, 99_u64),
        ] {
            let mut rng = StdRng::seed_from_u64(seed);
            let songs = vec![make_song(1, 1), make_song(2, 10), make_song(3, 100)];
            let weights: Vec<f64> = songs
                .iter()
                .map(|s| {
                    let c = counts_map[&s.id];
                    weighted_mode_weight(c.plays_90d, c.plays_all, mode)
                })
                .collect();
            let total_w: f64 = weights.iter().sum();

            let mut first_counts = [0_usize; 3];
            for _ in 0..draws {
                let ordered = sample_weighted_songs(songs.clone(), &counts_map, mode, &mut rng);
                let idx = (ordered[0].id - 1) as usize;
                first_counts[idx] += 1;
            }

            for i in 0..3 {
                let observed = first_counts[i] as f64 / draws as f64;
                let expected = weights[i] / total_w;
                assert!(
                    (observed - expected).abs() < 0.02,
                    "{mode:?} song {i}: observed {observed:.4} vs expected {expected:.4}"
                );
            }
        }
    }

    #[test]
    fn test_play_window_counts_and_lifetime_fallback() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_play_window_counts_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let now = crate::clock::unix_now();
        let recent_ts = now - 5 * 86_400; // 5 days ago (inside 90d window)
        let stale_ts = now - 180 * 86_400; // 180 days ago (outside 90d window)

        let insert_song = |path: &str, title: &str, playcount: i32| -> i64 {
            upsert_song(
                &conn,
                &Song {
                    path: Some(path.to_string()),
                    title: Some(title.to_string()),
                    year: Some(2005),
                    source: SongSource::LocalFile,
                    filetype: FileType::Mp3,
                    ..Default::default()
                },
            )
            .unwrap();
            conn.execute(
                "UPDATE songs SET playcount = ?1, lastplayed = ?2 WHERE path = ?3",
                params![playcount, recent_ts, path],
            )
            .unwrap();
            conn.query_row("SELECT id FROM songs WHERE path = ?1", params![path], |r| {
                r.get(0)
            })
            .unwrap()
        };

        let recent_id = insert_song("/music/recent.mp3", "Recent", 20);
        let stale_id = insert_song("/music/stale.mp3", "Stale", 300);
        let legacy_id = insert_song("/music/legacy.mp3", "Legacy", 40);

        for _ in 0..20 {
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, ?2)",
                params![recent_id, recent_ts],
            )
            .unwrap();
        }
        for _ in 0..300 {
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, ?2)",
                params![stale_id, stale_ts],
            )
            .unwrap();
        }
        // `legacy_id` intentionally has no `play_history` rows.

        let counts = load_play_window_counts(&conn, now - RECENT_PLAYS_WINDOW_SECS).unwrap();
        assert_eq!(counts[&recent_id].plays_90d, 20);
        assert_eq!(counts[&recent_id].plays_all, 20);
        assert_eq!(counts[&stale_id].plays_90d, 0);
        assert_eq!(counts[&stale_id].plays_all, 300);
        assert!(!counts.contains_key(&legacy_id));

        // Verify apply_mode_order preserves all matching songs and respects limit.
        let songs: Vec<Song> = [recent_id, stale_id, legacy_id]
            .into_iter()
            .map(|id| Song {
                id,
                playcount: if id == recent_id {
                    20
                } else if id == stale_id {
                    300
                } else {
                    40
                },
                ..Default::default()
            })
            .collect();
        let ordered = apply_mode_order(&conn, songs, QueuePopulationMode::Familiar, -1).unwrap();
        assert_eq!(ordered.len(), 3);

        // Verify the `songs.playcount` fallback when `play_history` has no rows:
        // with an empty counts map, `playcount = 100` must still win first place
        // significantly more often than `playcount = 1` under Familiar.
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let empty_counts = HashMap::new();
        let fallback_songs = vec![
            Song {
                id: 1001,
                playcount: 1,
                ..Default::default()
            },
            Song {
                id: 1002,
                playcount: 100,
                ..Default::default()
            },
        ];
        let mut high_first = 0_usize;
        for _ in 0..1000 {
            let res = sample_weighted_songs(
                fallback_songs.clone(),
                &empty_counts,
                QueuePopulationMode::Familiar,
                &mut rng,
            );
            if res[0].id == 1002 {
                high_first += 1;
            }
        }
        assert!(
            high_first > 700,
            "expected playcount=100 to lead >70% via lifetime fallback, got {high_first}/1000"
        );

        // Verify the covering index exists in SQLite.
        let has_index: bool = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_play_history_song_played_at'",
            )
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_index);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_deep_cuts_artist_weight_properties() {
        assert!((deep_cuts_artist_weight(0) - 1.0).abs() < 1e-12);
        assert!((deep_cuts_artist_weight(-5) - 1.0).abs() < 1e-12);
        let w_10 = deep_cuts_artist_weight(10);
        let w_100 = deep_cuts_artist_weight(100);
        assert!(w_10 > 1.0 && w_10.is_finite());
        assert!(w_100 > w_10 && w_100.is_finite());
    }

    #[test]
    fn test_deep_cuts_favours_recently_played_artists_and_preserves_membership() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_deep_cuts_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let now = crate::clock::unix_now();
        let recent_ts = now - 5 * 86_400;
        let stale_ts = now - 120 * 86_400;

        let insert = |path: &str,
                      title: &str,
                      artist: &str,
                      album_artist: Option<&str>,
                      playcount: i32,
                      lastplayed: Option<i64>| {
            let song = Song {
                path: Some(path.to_string()),
                title: Some(title.to_string()),
                artist: Some(artist.to_string()),
                album_artist: album_artist.map(str::to_string),
                genre: Some("Indie".to_string()),
                source: SongSource::LocalFile,
                filetype: FileType::Mp3,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
            conn.execute(
                "UPDATE songs SET playcount = ?1, lastplayed = ?2 WHERE path = ?3",
                params![playcount, lastplayed, path],
            )
            .unwrap();
            conn.query_row("SELECT id FROM songs WHERE path = ?1", params![path], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };

        // Played tracks establishing 90d vs stale (>90d) artist affinity.
        let fav_played = insert(
            "/music/fav_hit.mp3",
            "Fav Hit",
            "Favorite Band; Guest",
            Some("Favorite Band"),
            50,
            Some(recent_ts),
        );
        let stale_played = insert(
            "/music/stale_hit.mp3",
            "Stale Hit",
            "Old Band",
            None,
            50,
            Some(stale_ts),
        );

        // Unplayed Deep Cuts candidates.
        let fav_unplayed_multi = insert(
            "/music/fav_deep_1.mp3",
            "Fav Deep Multi",
            "Favorite Band; Other Artist",
            None,
            0,
            None,
        );
        let fav_unplayed_album_artist = insert(
            "/music/fav_deep_2.mp3",
            "Fav Deep AlbumArtist",
            "Side Project",
            Some("Favorite Band"),
            0,
            None,
        );
        let unknown_unplayed = insert(
            "/music/unknown_deep.mp3",
            "Unknown Deep",
            "Never Played Band",
            None,
            0,
            None,
        );

        for _ in 0..50 {
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, ?2)",
                params![fav_played, recent_ts],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, ?2)",
                params![stale_played, stale_ts],
            )
            .unwrap();
        }

        let artist_plays = load_artist_recent_plays(&conn, now - RECENT_PLAYS_WINDOW_SECS).unwrap();
        assert_eq!(artist_plays.get("favorite band").copied(), Some(50));
        assert!(!artist_plays.contains_key("old band"));

        // Statistical bias check: unplayed song by Favorite Band (via first artist
        // fallback or album_artist) comes first far more often than Never Played Band.
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);
        let candidates = vec![
            Song {
                id: fav_unplayed_multi,
                artist: Some("Favorite Band; Other Artist".to_string()),
                ..Default::default()
            },
            Song {
                id: unknown_unplayed,
                artist: Some("Never Played Band".to_string()),
                ..Default::default()
            },
        ];
        let mut fav_first = 0_usize;
        for _ in 0..1000 {
            let ordered = sample_deep_cuts_songs(candidates.clone(), &artist_plays, &mut rng);
            if ordered[0].id == fav_unplayed_multi {
                fav_first += 1;
            }
        }
        assert!(
            fav_first > 750,
            "expected unplayed song by 50-play artist (w={:.2}) to lead >75% over 0-play artist (w=1.0), got {fav_first}/1000",
            deep_cuts_artist_weight(50)
        );

        // End-to-end query via get_songs_by_tag: membership is strictly the 3 unplayed tracks.
        let tag_mgr = crate::tags::TagManager::new(db.clone());
        let results = tag_mgr
            .get_songs_by_tag("Indie", 10, QueuePopulationMode::DeepCuts)
            .unwrap();
        let mut ids: Vec<i64> = results.iter().map(|s| s.id).collect();
        ids.sort();
        let mut expected = vec![
            fav_unplayed_multi,
            fav_unplayed_album_artist,
            unknown_unplayed,
        ];
        expected.sort();
        assert_eq!(ids, expected, "DeepCuts membership must remain unchanged");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_mode_limit_honored_for_weighted_modes() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_mode_limit_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        for i in 1..=5 {
            let path = format!("/music/track_{i}.mp3");
            let song = Song {
                path: Some(path.clone()),
                title: Some(format!("Track {i}")),
                artist: Some("Artist".to_string()),
                year: Some(1995),
                source: SongSource::LocalFile,
                filetype: FileType::Mp3,
                unavailable: false,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
            conn.execute(
                "UPDATE songs SET playcount = ?1, lastplayed = 1700000000 WHERE path = ?2",
                params![i * 10, path],
            )
            .unwrap();
        }
        drop(conn);

        let scanner = CollectionScanner::new(db);
        for mode in [QueuePopulationMode::Familiar, QueuePopulationMode::Discover] {
            let limited = scanner.get_songs_by_decade("1990s", 2, mode).unwrap();
            assert_eq!(limited.len(), 2, "{mode:?} should respect positive limit");

            let unlimited = scanner.get_songs_by_decade("1990s", -1, mode).unwrap();
            assert_eq!(
                unlimited.len(),
                5,
                "{mode:?} should return all matching songs when limit is -1"
            );
        }

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_prune_missing_songs_hard_deletes() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_hard_delete_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![temp_dir.to_string_lossy()],
        )
        .unwrap();

        let real_file = temp_dir.join("real.mp3");
        std::fs::write(&real_file, b"audio").unwrap();

        let song_real = Song {
            path: Some(real_file.to_string_lossy().to_string()),
            title: Some("Real Track".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        upsert_song(&conn, &song_real).unwrap();

        let song_missing = Song {
            path: Some(temp_dir.join("missing.mp3").to_string_lossy().to_string()),
            title: Some("Missing Track".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        upsert_song(&conn, &song_missing).unwrap();

        let scanner = CollectionScanner::new(db.clone());
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(pruned.deleted_songs, 1);

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let remaining_path: String = conn
            .query_row("SELECT path FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining_path, real_file.to_string_lossy().to_string());

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_delete_songs_by_id_keeps_user_playlist_items_and_prunes_queue() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_delete_keeps_playlists_")
            .tempdir()
            .unwrap();
        let db = Arc::new(Database::new(temp_dir_guard.path().to_path_buf()).unwrap());
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO songs (id, path, title, artist, source) VALUES (1, '/m/gone.flac', 'Gone', 'Band', 2);
             INSERT INTO playlists (id, name, dynamic_enabled) VALUES (1, 'Mine', 0), (2, 'Queue', 0);
             INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES
                 (1, 1, 0, 'mine'), (2, 1, 0, 'queued');",
        )
        .unwrap();

        CollectionScanner::new(db.clone())
            .delete_songs_by_id(&[1])
            .unwrap();

        let uuids: Vec<String> = conn
            .prepare("SELECT uuid FROM playlist_items")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(uuids, vec!["mine".to_string()]);

        let items =
            crate::playlist::PlaylistManager::get_playlist_tracks_from_conn(&conn, 1).unwrap();
        let song = items[0].song.as_ref().expect("snapshot renders as a song");
        assert_eq!(song.title.as_deref(), Some("Gone"));
        assert_eq!(song.artist.as_deref(), Some("Band"));
        assert!(song.unavailable);
    }

    #[test]
    fn test_prune_missing_songs_skips_unreachable_watched_root() {
        // Simulates a watched directory that lives on a drive that's disconnected or
        // unmounted at scan time: the root itself can't be read, so every song under it
        // must NOT be treated as user-deleted, even though a plain `Path::exists()` check
        // on each song's path would say "gone" just the same as if the folder were removed.
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_unreachable_root_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // A watched directory root that never exists on disk (stand-in for an
        // unmounted network share or a sleeping external drive).
        let unreachable_root = temp_dir.join("unreachable_share");
        let scanner = CollectionScanner::new(db.clone());
        scanner
            .add_directory(&unreachable_root.to_string_lossy())
            .unwrap();

        let song_under_unreachable_root = Song {
            path: Some(
                unreachable_root
                    .join("track.mp3")
                    .to_string_lossy()
                    .to_string(),
            ),
            title: Some("On The Unreachable Share".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        upsert_song(&conn, &song_under_unreachable_root).unwrap();

        // A song whose path is missing but isn't under any watched root at all —
        // reachability doesn't apply to it, so it should still be treated as missing.
        let song_orphaned = Song {
            path: Some(
                temp_dir
                    .join("not_under_any_watched_dir.mp3")
                    .to_string_lossy()
                    .to_string(),
            ),
            title: Some("Orphaned Track".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        upsert_song(&conn, &song_orphaned).unwrap();

        // Automatic path: mark_missing_unavailable must leave the song under the
        // unreachable root alone, while still flagging the orphaned one.
        let marked = scanner.mark_missing_unavailable().unwrap();
        assert_eq!(
            marked, 1,
            "only the orphaned song should be flagged missing"
        );

        let unavailable_flags: Vec<(String, bool)> = {
            let mut stmt = conn.prepare("SELECT path, unavailable FROM songs").unwrap();
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .flatten()
                .collect()
        };
        for (path, unavailable) in &unavailable_flags {
            if path.contains("unreachable_share") {
                assert!(
                    !unavailable,
                    "song under unreachable watched root must not be flagged missing"
                );
            } else {
                assert!(*unavailable, "orphaned missing song should be flagged");
            }
        }

        // Explicit path: prune_missing_songs must not hard-delete the song under the
        // unreachable root either, even though its file path fails Path::exists().
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(
            pruned.deleted_songs, 1,
            "only the already-flagged orphaned song should be hard-deleted"
        );

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            count, 1,
            "song under the unreachable watched root must survive the prune"
        );

        let remaining_path: String = conn
            .query_row("SELECT path FROM songs", [], |r| r.get(0))
            .unwrap();
        assert!(remaining_path.contains("unreachable_share"));

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_mass_removal_safeguard_blocks_purge_and_unforced_prune() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_safeguard_prune_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // The mount directory exists on disk as an empty directory (simulating an unmounted external drive
        // where the mount point remains present on Linux/macOS).
        let usb_mount = temp_dir.join("usb_drive");
        std::fs::create_dir_all(&usb_mount).unwrap();

        let scanner = CollectionScanner::new(db.clone());
        scanner.add_directory(&usb_mount.to_string_lossy()).unwrap();

        // Seed 20 songs under the USB mount in the database
        for i in 0..20 {
            let p = usb_mount.join(format!("track_{i}.mp3"));
            let song = Song {
                path: Some(p.to_string_lossy().to_string()),
                title: Some(format!("Track {i}")),
                source: SongSource::LocalFile,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
        }

        // 1. Automatic scan path: mark_missing_unavailable must NOT mark them unavailable
        let marked = scanner.mark_missing_unavailable().unwrap();
        assert_eq!(
            marked, 0,
            "mass removal safeguard must block automatic flagging"
        );

        let unavailable_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE unavailable = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            unavailable_count, 0,
            "songs must remain available in the database"
        );

        // 2. Explicit prune without force: must be blocked and return blocked_incident
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(
            pruned.deleted_songs, 0,
            "safeguard must prevent hard deletion"
        );
        assert!(
            pruned.blocked_incident.is_some(),
            "safeguard must return a blocked incident"
        );
        let incident = pruned.blocked_incident.unwrap();
        assert_eq!(incident.missing_count, 20);
        assert_eq!(incident.total_count, 20);

        let total_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            total_count, 20,
            "all 20 tracks must still exist in the database"
        );

        // 3. Explicit prune with force: bypasses safeguard and purges
        let forced_prune = scanner.prune_missing_songs_ext(true).unwrap();
        assert_eq!(
            forced_prune.deleted_songs, 20,
            "forced prune must delete the missing tracks"
        );
        assert!(forced_prune.blocked_incident.is_none());

        let remaining_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining_count, 0, "database should now have 0 tracks");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_prune_missing_songs_ext_quarantines_for_resolution() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_safeguard_prune_registry_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let watched_dir = temp_dir.join("music");
        std::fs::create_dir_all(&watched_dir).unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![watched_dir.to_string_lossy().to_string()],
        )
        .unwrap();

        for i in 0..15 {
            let p = watched_dir.join(format!("track_{i}.flac"));
            let song = Song {
                path: Some(p.to_string_lossy().to_string()),
                title: Some(format!("Track {i}")),
                source: SongSource::LocalFile,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
        }

        let scanner = CollectionScanner::new(db.clone());
        let pruned = scanner.prune_missing_songs_ext(false).unwrap();
        let blocked = pruned
            .blocked_incident
            .expect("safeguard must return a blocked incident");
        assert_eq!(pruned.quarantined_incidents.len(), 1);
        assert_eq!(pruned.quarantined_incidents[0].incident.id, blocked.id);
        assert_eq!(pruned.quarantined_incidents[0].missing_song_ids.len(), 15);

        let mut registry = MassRemovalRegistry::new();
        for ctx in pruned.quarantined_incidents {
            registry.register(ctx.incident, ctx.missing_song_ids);
        }

        let ctx = registry
            .remove(&blocked.id)
            .expect("blocked incident must be registered for resolve_mass_removal");
        let deleted = scanner.delete_songs_by_id(&ctx.missing_song_ids).unwrap();
        assert_eq!(deleted, 15);

        let remaining_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining_count, 0, "all quarantined songs must be deleted");
    }

    #[test]
    fn test_mass_removal_safeguard_unreachable_directory_triggers_incident() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_safeguard_unreachable_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // The mount directory does NOT exist on disk (simulating a detached external drive)
        let disconnected_drive = temp_dir.join("disconnected_usb");
        let scanner = CollectionScanner::new(db.clone());
        scanner
            .add_directory(&disconnected_drive.to_string_lossy())
            .unwrap();

        // Seed 15 songs under the disconnected drive in the database
        for i in 0..15 {
            let p = disconnected_drive.join(format!("track_{i}.mp3"));
            let song = Song {
                path: Some(p.to_string_lossy().to_string()),
                title: Some(format!("Track {i}")),
                source: SongSource::LocalFile,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
        }

        // 1. Automatic scan path: must capture incident and NOT mark tracks unavailable
        let mut recorded_incidents = Vec::new();
        let marked = scanner
            .mark_missing_unavailable_ext(|incident, _ids| {
                recorded_incidents.push(incident);
            })
            .unwrap();
        assert_eq!(marked, 0);
        assert_eq!(recorded_incidents.len(), 1);
        assert_eq!(recorded_incidents[0].missing_count, 15);
        assert_eq!(recorded_incidents[0].total_count, 15);
        assert_eq!(
            recorded_incidents[0].directory_path,
            disconnected_drive.to_string_lossy().to_string()
        );

        let unavailable_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE unavailable = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unavailable_count, 0, "tracks must remain untouched");

        // 2. Explicit prune without force: blocked and returns incident
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(pruned.deleted_songs, 0);
        assert!(pruned.blocked_incident.is_some());

        // 3. Forced prune: deletes tracks
        let forced = scanner.prune_missing_songs_ext(true).unwrap();
        assert_eq!(forced.deleted_songs, 15);
        assert_eq!(
            conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
                .unwrap(),
            0
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_merge_duplicate_songs_by_case_insensitive_path() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_merge_dup_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let song_a = Song {
            path: Some("C:/Music/HERO/track.mp3".to_string()),
            title: Some("Sugar".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        upsert_song(&conn, &song_a).unwrap();
        let id_a: i64 = conn
            .query_row("SELECT id FROM songs", [], |r| r.get(0))
            .unwrap();
        conn.execute(
            "UPDATE songs SET playcount = 3, rating = 0.8 WHERE id = ?1",
            params![id_a],
        )
        .unwrap();

        // Same physical file, re-scanned after the folder was renamed to "Hero" —
        // differs only by case from song_a's path.
        let song_b = Song {
            path: Some("C:/Music/Hero/track.mp3".to_string()),
            title: Some("Sugar".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        upsert_song(&conn, &song_b).unwrap();
        let id_b: i64 = conn
            .query_row("SELECT id FROM songs WHERE id != ?1", params![id_a], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute(
            "UPDATE songs SET playcount = 2 WHERE id = ?1",
            params![id_b],
        )
        .unwrap();

        let scanner = CollectionScanner::new(db.clone());
        let merged = scanner.merge_duplicate_songs().unwrap();
        assert_eq!(merged, 1);

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            count, 1,
            "duplicate rows for the same file must collapse into one"
        );

        let (remaining_id, playcount, rating): (i64, i32, f64) = conn
            .query_row("SELECT id, playcount, rating FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(
            remaining_id, id_b,
            "the most recently upserted row (higher id) survives"
        );
        assert_eq!(
            playcount, 5,
            "playcounts from both rows must be summed, not discarded"
        );
        assert_eq!(
            rating, 0.8,
            "a real rating from the discarded row must not be lost to an unset -1"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_resolve_dynamic_range_logs_parses_and_matches_by_track_number() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_dr_log_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let album_dir = temp_dir.join("album");
        std::fs::create_dir_all(&album_dir).unwrap();

        std::fs::write(
            album_dir.join("foo_dr.txt"),
            "foobar2000 2.24.1 / Dynamic Range Meter 1.1.1\n\
DR         Peak         RMS     Duration Track\n\
--------------------------------------------------------------------------------\n\
DR14      -0.80 dB   -17.46 dB      4:16 01-Free Fallin'\n\
DR13      -0.70 dB   -17.56 dB      2:58 02-I Won't Back Down\n\
--------------------------------------------------------------------------------\n\
Official DR value: DR13\n",
        )
        .unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        {
            let conn = db.pool.get().unwrap();
            for (track, title) in [(1, "Free Fallin'"), (2, "I Won't Back Down")] {
                let song = Song {
                    path: Some(
                        album_dir
                            .join(format!("{track:02} - {title}.flac"))
                            .to_string_lossy()
                            .to_string(),
                    ),
                    title: Some(title.to_string()),
                    track: Some(track),
                    source: SongSource::LocalFile,
                    filetype: FileType::Flac,
                    unavailable: false,
                    ..Default::default()
                };
                upsert_song(&conn, &song).unwrap();
            }
        }

        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.resolve_dynamic_range_logs().unwrap();

        let conn = db.pool.get().unwrap();
        let (dr, peak, rms, album_dr): (i32, f64, f64, i32) = conn
            .query_row(
                "SELECT dynamic_range, dynamic_range_peak, dynamic_range_rms, dynamic_range_album
                 FROM songs WHERE track = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(dr, 14);
        assert_eq!(peak, -0.80);
        assert_eq!(rms, -17.46);
        assert_eq!(album_dr, 13);

        // Re-running against the same unchanged log is a no-op fast path —
        // shouldn't error, and values stay as-is.
        scanner.resolve_dynamic_range_logs().unwrap();
        let dr_again: i32 = conn
            .query_row(
                "SELECT dynamic_range FROM songs WHERE track = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(dr_again, 14);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[tokio::test]
    async fn test_rescan_replaces_a_deleted_folder_cover() {
        let temp = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp.path().join("app_data");
        let music = temp.path().join("music");
        let album_dir = music.join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();
        let track = album_dir.join("01.wav");
        write_test_wav_with_embedded_art(&track, Some("Album"));
        let cover = album_dir.join("cover.jpg");
        let other = album_dir.join("folder.jpg");
        std::fs::write(&cover, b"image").unwrap();
        std::fs::write(&other, b"image").unwrap();

        let db = Arc::new(Database::new(temp.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music.to_string_lossy()).unwrap();
        let rescan = || scanner.scan_all_core(app_data_dir.clone(), false, false, false, |_| {});
        let art = || -> Option<String> {
            db.pool
                .get()
                .unwrap()
                .query_row("SELECT art_automatic FROM songs", [], |row| row.get(0))
                .unwrap()
        };

        rescan().await.unwrap();
        assert_eq!(art().as_deref(), Some(cover.to_string_lossy().as_ref()));

        // Another cover file takes over.
        std::fs::remove_file(&cover).unwrap();
        rescan().await.unwrap();
        assert_eq!(art().as_deref(), Some(other.to_string_lossy().as_ref()));

        // With none left, the song's own picture does.
        std::fs::remove_file(&other).unwrap();
        rescan().await.unwrap();
        assert!(art()
            .unwrap()
            .starts_with(crate::covermanager::CACHED_ART_PREFIX));

        // A folder that's gone altogether, as on an unplugged drive, changes nothing.
        std::fs::write(&cover, b"image").unwrap();
        rescan().await.unwrap();
        std::fs::rename(&album_dir, temp.path().join("away")).unwrap();
        rescan().await.unwrap();
        assert_eq!(art().as_deref(), Some(cover.to_string_lossy().as_ref()));
    }

    #[tokio::test]
    async fn test_scan_gives_a_later_folder_cover_to_songs_without_an_album() {
        let temp = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp.path().join("app_data");
        let music = temp.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        write_test_wav(&music.join("bare.wav"));
        write_test_wav_with_embedded_art(&music.join("embedded.wav"), None);

        let db = Arc::new(Database::new(temp.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music.to_string_lossy()).unwrap();
        let rescan = || scanner.scan_all_core(app_data_dir.clone(), false, false, false, |_| {});
        let art = |file: &str| -> Option<String> {
            db.pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT art_automatic FROM songs WHERE path = ?1",
                    params![music.join(file).to_string_lossy()],
                    |row| row.get(0),
                )
                .unwrap()
        };

        rescan().await.unwrap();
        assert_eq!(art("bare.wav"), None);
        let own = art("embedded.wav").expect("the embedded picture");

        let cover = music.join("cover.jpg");
        std::fs::write(&cover, b"image").unwrap();
        rescan().await.unwrap();

        assert_eq!(
            art("bare.wav").as_deref(),
            Some(cover.to_string_lossy().as_ref())
        );
        assert_eq!(art("embedded.wav"), Some(own));
    }

    #[tokio::test]
    async fn test_scan_picks_up_user_added_folder_art_when_reread_is_zero() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().join("app_data");
        let album_dir = temp_dir.path().join("music").join("Pure Heroine");
        std::fs::create_dir_all(&album_dir).unwrap();
        let track_path = album_dir.join("01 - Tennis Court.wav");
        write_tagged_test_wav(&track_path, "Tennis Court");

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner
            .add_directory(&temp_dir.path().join("music").to_string_lossy())
            .unwrap();

        let initial = scanner
            .scan_all_core(app_data_dir.clone(), false, false, false, |_| {})
            .await
            .unwrap();
        assert_eq!(initial.files_found, 1);

        let art_before: Option<String> = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT art_automatic FROM songs WHERE path = ?1",
                params![track_path.to_string_lossy()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            art_before.is_none(),
            "expected no artwork before cover.jpg is added"
        );

        // Drop cover.jpg into the album directory without modifying the audio file.
        let cover_path = album_dir.join("cover.jpg");
        std::fs::write(&cover_path, b"fake-jpeg-bytes").unwrap();

        let second = scanner
            .scan_all_core(app_data_dir, false, false, false, |_| {})
            .await
            .unwrap();
        assert_eq!(second.reread, 0, "audio file was untouched");

        let art_after: Option<String> = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT art_automatic FROM songs WHERE path = ?1",
                params![track_path.to_string_lossy()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            art_after.as_deref(),
            Some(cover_path.to_string_lossy().as_ref())
        );
    }

    /// A multi-disc album scanned with embedded covers, then given a
    /// `cover.jpg` in one disc's folder only: that disc switches, as on a
    /// first scan, and a cover the user chose stays.
    #[tokio::test]
    async fn test_scan_switches_cached_covers_to_a_later_folder_image() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().join("app_data");
        let music = temp_dir.path().join("music");
        let disc_one = music.join("Album").join("CD1");
        let disc_two = music.join("Album").join("CD2");
        std::fs::create_dir_all(&disc_one).unwrap();
        std::fs::create_dir_all(&disc_two).unwrap();
        let first = disc_one.join("01.wav");
        let second = disc_two.join("01.wav");
        write_test_wav_with_embedded_art(&first, Some("Album"));
        write_test_wav_with_embedded_art(&second, Some("Album"));

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music.to_string_lossy()).unwrap();
        scanner
            .scan_all_core(app_data_dir.clone(), false, false, false, |_| {})
            .await
            .unwrap();
        db.pool
            .get()
            .unwrap()
            .execute("UPDATE songs SET art_manual = 'chosen.jpg'", [])
            .unwrap();

        let cover = disc_one.join("cover.jpg");
        std::fs::write(&cover, b"fake-jpeg-bytes").unwrap();
        let rescan = scanner
            .scan_all_core(app_data_dir, false, false, false, |_| {})
            .await
            .unwrap();
        assert_eq!(rescan.reread, 0, "audio files were untouched");

        let art_of = |path: &Path| -> (String, String) {
            db.pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT art_automatic, art_manual FROM songs WHERE path = ?1",
                    params![path.to_string_lossy()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap()
        };
        let (switched, manual) = art_of(&first);
        assert_eq!(switched, cover.to_string_lossy());
        assert_eq!(manual, "chosen.jpg");
        let (kept, _) = art_of(&second);
        assert!(kept.starts_with("album-"), "got {kept}");
    }

    #[tokio::test]
    async fn test_scan_keeps_cached_covers_in_a_mixed_album_folder() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().join("app_data");
        let music = temp_dir.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        write_test_wav_with_embedded_art(&music.join("one.wav"), Some("Album One"));
        write_test_wav_with_embedded_art(&music.join("two.wav"), Some("Album Two"));

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&music.to_string_lossy()).unwrap();
        scanner
            .scan_all_core(app_data_dir.clone(), false, false, false, |_| {})
            .await
            .unwrap();

        std::fs::write(music.join("cover.jpg"), b"fake-jpeg-bytes").unwrap();
        scanner
            .scan_all_core(app_data_dir, false, false, false, |_| {})
            .await
            .unwrap();

        let switched: i64 = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE art_automatic NOT LIKE 'album-%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(switched, 0);
    }

    #[tokio::test]
    async fn test_scan_discovers_and_applies_dr_log_from_walkdir() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let app_data_dir = temp_dir.path().join("app_data");
        let album_dir = temp_dir.path().join("music").join("Pure Heroine");
        std::fs::create_dir_all(&album_dir).unwrap();
        let track_path = album_dir.join("01 - Tennis Court.wav");
        write_tagged_test_wav(&track_path, "Tennis Court");
        std::fs::write(
            album_dir.join("FOO_DR.TXT"),
            "foobar2000 2.24.1 / Dynamic Range Meter 1.1.1\n\
DR         Peak         RMS     Duration Track\n\
--------------------------------------------------------------------------------\n\
DR11      -0.50 dB   -13.20 dB      3:18 01-Tennis Court\n\
--------------------------------------------------------------------------------\n\
Official DR value: DR11\n",
        )
        .unwrap();

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner
            .add_directory(&temp_dir.path().join("music").to_string_lossy())
            .unwrap();

        scanner
            .scan_all_core(app_data_dir, false, false, false, |_| {})
            .await
            .unwrap();

        let album_dr: Option<i32> = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT dynamic_range_album FROM songs WHERE path = ?1",
                params![track_path.to_string_lossy()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(album_dr, Some(11));
    }

    #[test]
    fn test_read_and_prepare_song_falls_back_to_folder_art() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_prep_song_art_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("track.wav");
        let folder_art_path = temp_dir.join("folder.jpg");

        write_test_wav(&audio_path);
        std::fs::write(&folder_art_path, b"JPEG image content").unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let cover_manager = CoverManager::new(db, temp_dir.clone());

        let song = read_and_prepare_song(&cover_manager, &audio_path).unwrap();

        assert!(song.art_automatic.is_some());
        assert_eq!(
            song.art_automatic.unwrap(),
            folder_art_path.to_string_lossy().to_string()
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    /// A test WAV carrying an embedded CoverFront picture, tagged with
    /// `album` when given (an albumless single otherwise).
    fn write_test_wav_with_embedded_art(path: &Path, album: Option<&str>) {
        use lofty::{
            config::WriteOptions,
            picture::{MimeType, Picture, PictureType},
        };
        write_test_wav(path);
        let mut tagged_file = Probe::open(path).unwrap().read().unwrap();
        let mut tag = Tag::new(tagged_file.primary_tag_type());
        tag.set_artist("Artist".to_string());
        tag.set_title("Title".to_string());
        if let Some(album) = album {
            tag.set_album(album.to_string());
        }
        tag.push_picture(
            Picture::unchecked(vec![0xFF, 0xD8, 0xFF, 0xE0])
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Jpeg)
                .build(),
        );
        tagged_file.insert_tag(tag);
        tagged_file
            .save_to_path(path, WriteOptions::default())
            .unwrap();
    }

    #[test]
    fn test_read_and_prepare_song_prefers_folder_art_over_embedded_for_album_tracks() {
        let temp_dir = tempfile::tempdir().unwrap();
        let audio_path = temp_dir.path().join("track.wav");
        let folder_art_path = temp_dir.path().join("cover.jpg");
        write_test_wav_with_embedded_art(&audio_path, Some("Album"));
        std::fs::write(&folder_art_path, b"JPEG image content").unwrap();

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let cover_manager = CoverManager::new(db, temp_dir.path().to_path_buf());

        let song = read_and_prepare_song(&cover_manager, &audio_path).unwrap();

        assert!(song.art_embedded);
        // Stored verbatim, in the same form as the song's own path — never
        // canonicalized, which on Windows turns a mapped drive into `UNC\...`.
        assert_eq!(
            song.art_automatic.as_deref(),
            Some(folder_art_path.to_string_lossy().as_ref())
        );
        assert_eq!(
            std::fs::read_dir(cover_manager.covers_dir())
                .unwrap()
                .count(),
            0,
            "embedded art must not be copied into the cache when folder art exists"
        );
    }

    /// A flat folder shared by several albums: its one `cover.jpg` is no
    /// album's cover, so each track keeps its own embedded picture.
    #[test]
    fn test_read_and_prepare_song_ignores_folder_art_in_mixed_album_folder() {
        let temp_dir = tempfile::tempdir().unwrap();
        let first = temp_dir.path().join("one.wav");
        let second = temp_dir.path().join("two.wav");
        write_test_wav_with_embedded_art(&first, Some("Album One"));
        write_test_wav_with_embedded_art(&second, Some("Album Two"));
        std::fs::write(temp_dir.path().join("cover.jpg"), b"JPEG image content").unwrap();

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let cover_manager = CoverManager::new(db, temp_dir.path().to_path_buf());

        for path in [&first, &second] {
            let song = read_and_prepare_song(&cover_manager, path).unwrap();
            let art = song.art_automatic.expect("embedded art should be cached");
            assert!(art.starts_with("album-"), "got {art}");
        }
    }

    /// Several tracks of one album still share the folder's cover.
    #[test]
    fn test_read_and_prepare_song_keeps_folder_art_for_single_album_folder() {
        let temp_dir = tempfile::tempdir().unwrap();
        let first = temp_dir.path().join("one.wav");
        let second = temp_dir.path().join("two.wav");
        write_test_wav_with_embedded_art(&first, Some("Same Album"));
        write_test_wav_with_embedded_art(&second, Some("same album "));
        let folder_art_path = temp_dir.path().join("cover.jpg");
        std::fs::write(&folder_art_path, b"JPEG image content").unwrap();

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let cover_manager = CoverManager::new(db, temp_dir.path().to_path_buf());

        for path in [&first, &second] {
            let song = read_and_prepare_song(&cover_manager, path).unwrap();
            assert_eq!(
                song.art_automatic.as_deref(),
                Some(folder_art_path.to_string_lossy().as_ref())
            );
        }
    }

    #[test]
    fn test_read_and_prepare_song_prefers_embedded_art_for_albumless_singles() {
        let temp_dir = tempfile::tempdir().unwrap();
        let audio_path = temp_dir.path().join("single.wav");
        write_test_wav_with_embedded_art(&audio_path, None);
        std::fs::write(temp_dir.path().join("cover.jpg"), b"JPEG image content").unwrap();

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let cover_manager = CoverManager::new(db, temp_dir.path().to_path_buf());

        let song = read_and_prepare_song(&cover_manager, &audio_path).unwrap();

        let cached = song.art_automatic.expect("embedded art should be cached");
        assert!(cached.starts_with("album-"), "got {cached}");
        assert!(cover_manager.covers_dir().join(&cached).exists());
    }

    #[test]
    fn test_read_tags_loads_sidecar_lrc() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_sidecar_lrc_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("track.wav");
        let lrc_path = temp_dir.join("track.lrc");

        write_test_wav(&audio_path);
        std::fs::write(&lrc_path, b"[00:05.00] Sidecar lyric line").unwrap();

        let song = read_tags(&audio_path).unwrap();

        assert_eq!(
            song.lyrics,
            Some("[00:05.00] Sidecar lyric line".to_string())
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_scan_classic_cue_sheet_produces_one_row_per_track_and_suppresses_whole_file_row()
    {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_cue_scan_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("album.wav");
        write_test_wav(&audio_path);

        let cue_path = temp_dir.join("album.cue");
        std::fs::write(
            &cue_path,
            concat!(
                "PERFORMER \"Test Artist\"\n",
                "TITLE \"Test Album\"\n",
                "FILE \"album.wav\" WAVE\n",
                "  TRACK 01 AUDIO\n",
                "    TITLE \"First\"\n",
                "    INDEX 01 00:00:00\n",
                "  TRACK 02 AUDIO\n",
                "    TITLE \"Second\"\n",
                "    INDEX 01 00:05:00\n",
            ),
        )
        .unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let scanner = CollectionScanner::new(Arc::clone(&db));
        scanner.add_directory(&temp_dir.to_string_lossy()).unwrap();

        scanner
            .scan_all_core(temp_dir.clone(), true, true, false, |_| {})
            .await
            .unwrap();

        let conn = db.pool.get().unwrap();
        let path_str = audio_path.to_string_lossy().to_string();
        let mut stmt = conn
            .prepare(
                "SELECT title, track, beginning_nanosec, end_nanosec, cue_path, artist, album
                 FROM songs WHERE path = ?1 ORDER BY beginning_nanosec",
            )
            .unwrap();
        #[allow(clippy::type_complexity)]
        let rows: Vec<(
            Option<String>,
            Option<i32>,
            i64,
            i64,
            Option<String>,
            Option<String>,
            Option<String>,
        )> = stmt
            .query_map(params![path_str], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();

        assert_eq!(
            rows.len(),
            2,
            "expected exactly the two CUE tracks, no standalone whole-file row"
        );

        assert_eq!(rows[0].0.as_deref(), Some("First"));
        assert_eq!(rows[0].1, Some(1));
        assert_eq!(rows[0].2, 0);
        assert_eq!(rows[0].3, 5_000_000_000); // next track's INDEX 01 (5s)
        assert_eq!(
            rows[0].4.as_deref(),
            Some(cue_path.to_string_lossy().to_string().as_str())
        );
        assert_eq!(rows[0].5.as_deref(), Some("Test Artist"));
        assert_eq!(rows[0].6.as_deref(), Some("Test Album"));

        assert_eq!(rows[1].0.as_deref(), Some("Second"));
        assert_eq!(rows[1].1, Some(2));
        assert_eq!(rows[1].2, 5_000_000_000);
        assert_eq!(rows[1].3, 0, "last track should play to EOF (no cutoff)");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_song_matches_webdav_server() {
        assert!(song_matches_webdav_server(
            "https://user:pass@example.com:5005/webdav/Music/song.mp3",
            "https://example.com:5005/webdav"
        ));
        assert!(song_matches_webdav_server(
            "http://nas.local/Music/song.flac",
            "http://nas.local/"
        ));
        assert!(song_matches_webdav_server(
            "https://example.com/remote.php/webdav/track.opus",
            "https://example.com/remote.php/webdav"
        ));
        // Different host
        assert!(!song_matches_webdav_server(
            "https://other.com/webdav/song.mp3",
            "https://example.com/webdav"
        ));
        // Different port
        assert!(!song_matches_webdav_server(
            "https://example.com:5006/webdav/song.mp3",
            "https://example.com:5005/webdav"
        ));
        // Different path prefix
        assert!(!song_matches_webdav_server(
            "https://example.com/webdav2/song.mp3",
            "https://example.com/webdav"
        ));
    }

    #[test]
    fn test_prune_missing_songs_removes_songs_from_removed_webdav_server() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_webdav_prune_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // WebDAV song whose server has been removed (no rows in webdav_servers)
        let orphaned_webdav_song = Song {
            path: Some("https://nas.example.com:5005/webdav/song1.mp3".to_string()),
            title: Some("Orphaned Remote Track".to_string()),
            source: SongSource::WebDav,
            ..Default::default()
        };
        upsert_song(&conn, &orphaned_webdav_song).unwrap();

        let scanner = CollectionScanner::new(db.clone());
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(
            pruned.deleted_songs, 1,
            "orphaned WebDAV song should be cleaned up"
        );

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "no songs should remain");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_prune_missing_songs_preserves_songs_from_existing_webdav_server() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_webdav_preserve_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // Add a WebDAV server
        conn.execute(
            "INSERT INTO webdav_servers (id, name, url, remote_path, enabled) VALUES (1, 'My NAS', 'https://nas.example.com:5005/webdav', '/', 1)",
            [],
        )
        .unwrap();

        // WebDAV song matching the server
        let webdav_song = Song {
            path: Some("https://user:pass@nas.example.com:5005/webdav/song1.mp3".to_string()),
            title: Some("Remote Track".to_string()),
            source: SongSource::WebDav,
            ..Default::default()
        };
        upsert_song(&conn, &webdav_song).unwrap();
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![webdav_song.path],
                |r| r.get(0),
            )
            .unwrap();

        conn.execute(
            "INSERT INTO webdav_cache (server_id, remote_path, size, song_id) VALUES (1, '/song1.mp3', 1000, ?1)",
            params![song_id],
        )
        .unwrap();

        let scanner = CollectionScanner::new(db.clone());
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(
            pruned.deleted_songs, 0,
            "active WebDAV song must not be pruned"
        );

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "active WebDAV song should survive");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_prune_missing_songs_preserves_unavailable_song_from_existing_webdav_server() {
        // Verifies the user requirement: "Not unavailable or detached, but the WebDAV was actually removed."
        // A song from an existing server that is unavailable or detached (e.g. disabled or marked unavailable)
        // must NOT be pruned.
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_webdav_unavailable_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // Existing WebDAV server that is disabled/detached
        conn.execute(
            "INSERT INTO webdav_servers (id, name, url, remote_path, enabled) VALUES (1, 'Detached NAS', 'https://detached.example.com/webdav', '/', 0)",
            [],
        )
        .unwrap();

        let webdav_song = Song {
            path: Some("https://detached.example.com/webdav/track.mp3".to_string()),
            title: Some("Detached Track".to_string()),
            source: SongSource::WebDav,
            ..Default::default()
        };
        upsert_song(&conn, &webdav_song).unwrap();
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![webdav_song.path],
                |r| r.get(0),
            )
            .unwrap();

        conn.execute(
            "INSERT INTO webdav_cache (server_id, remote_path, size, song_id) VALUES (1, '/track.mp3', 2000, ?1)",
            params![song_id],
        )
        .unwrap();

        // Simulate song being marked unavailable (e.g. transient offline or detached state)
        conn.execute(
            "UPDATE songs SET unavailable = 1 WHERE id = ?1",
            params![song_id],
        )
        .unwrap();

        let scanner = CollectionScanner::new(db.clone());
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(
            pruned.deleted_songs, 0,
            "unavailable/detached song from existing server must not be pruned"
        );

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "song must be preserved");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_is_subsonic_song_orphaned() {
        let ids: HashSet<i64> = [1, 3].into_iter().collect();
        assert!(!is_subsonic_song_orphaned(Some("subsonic://1/abc"), &ids));
        assert!(!is_subsonic_song_orphaned(Some("subsonic://3/tr-9"), &ids));
        assert!(is_subsonic_song_orphaned(Some("subsonic://2/abc"), &ids));
        assert!(is_subsonic_song_orphaned(Some("https://host/x.mp3"), &ids));
        assert!(is_subsonic_song_orphaned(None, &ids));
        assert!(is_subsonic_song_orphaned(
            Some("subsonic://1/abc"),
            &HashSet::new()
        ));
    }

    /// Subsonic songs follow the WebDAV rule: prune only when their server was
    /// removed — never for a song that is merely unavailable, and never via a
    /// `Path::exists()` check on their `subsonic://` path.
    #[test]
    fn test_prune_missing_songs_subsonic_only_removes_orphans() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_subsonic_prune_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        conn.execute(
            "INSERT INTO subsonic_servers (id, name, url, username, enabled) VALUES (1, 'Home', 'https://music.example.com', 'alice', 0)",
            [],
        )
        .unwrap();

        let song = |path: &str, title: &str| Song {
            path: Some(path.to_string()),
            title: Some(title.to_string()),
            source: SongSource::Subsonic,
            ..Default::default()
        };
        upsert_song(&conn, &song("subsonic://1/live", "Available")).unwrap();
        upsert_song(&conn, &song("subsonic://1/gone", "Unavailable")).unwrap();
        upsert_song(&conn, &song("subsonic://2/orphan", "Orphaned")).unwrap();
        conn.execute(
            "UPDATE songs SET unavailable = 1 WHERE path = 'subsonic://1/gone'",
            [],
        )
        .unwrap();
        let orphan_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = 'subsonic://2/orphan'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO subsonic_servers (id, name, url, username) VALUES (2, 'Old', 'https://old.example.com', 'bob')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO subsonic_cache (server_id, remote_id, song_id) VALUES (2, 'orphan', ?1)",
            params![orphan_id],
        )
        .unwrap();
        // Removing server 2 cascades its cache row away and orphans its song.
        conn.execute("DELETE FROM subsonic_servers WHERE id = 2", [])
            .unwrap();

        let scanner = CollectionScanner::new(db.clone());
        assert_eq!(
            scanner.mark_missing_unavailable().unwrap(),
            1,
            "only the orphan is flagged; the available song on server 1 is left alone"
        );
        let pruned = scanner.prune_missing_songs().unwrap();
        assert_eq!(pruned.deleted_songs, 1, "only the orphan is pruned");

        let mut remaining: Vec<String> = conn
            .prepare("SELECT path FROM songs ORDER BY path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .flatten()
            .collect();
        remaining.sort();
        assert_eq!(remaining, vec!["subsonic://1/gone", "subsonic://1/live"]);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_read_embedded_lyrics_id3v2_unsync_lyrics() {
        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        tag.push(lofty::tag::TagItem::new(
            ItemKey::UnsyncLyrics,
            lofty::tag::ItemValue::Text("Plain text lyrics without timestamps".to_string()),
        ));

        let candidate_tags = vec![&tag];
        let lyrics = read_embedded_lyrics(
            Path::new("dummy.mp3"),
            lofty::file::FileType::Mpeg,
            &candidate_tags,
        );
        assert_eq!(
            lyrics.as_deref(),
            Some("Plain text lyrics without timestamps")
        );
    }

    #[test]
    fn test_read_embedded_lyrics_id3v2_synced_lrc_in_uslt() {
        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        let lrc = "[00:12.34] Line one\n[00:15.67] Line two";
        tag.push(lofty::tag::TagItem::new(
            ItemKey::UnsyncLyrics,
            lofty::tag::ItemValue::Text(lrc.to_string()),
        ));

        let candidate_tags = vec![&tag];
        let lyrics = read_embedded_lyrics(
            Path::new("dummy.mp3"),
            lofty::file::FileType::Mpeg,
            &candidate_tags,
        );
        assert_eq!(lyrics.as_deref(), Some(lrc));
    }

    #[test]
    fn test_read_embedded_lyrics_precedence_synced_over_plain() {
        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        let lrc = "[00:01.00] Synced line";
        tag.push(lofty::tag::TagItem::new(
            ItemKey::Lyrics,
            lofty::tag::ItemValue::Text("Plain text fallback".to_string()),
        ));
        tag.push(lofty::tag::TagItem::new(
            ItemKey::UnsyncLyrics,
            lofty::tag::ItemValue::Text(lrc.to_string()),
        ));

        let candidate_tags = vec![&tag];
        let lyrics = read_embedded_lyrics(
            Path::new("dummy.mp3"),
            lofty::file::FileType::Mpeg,
            &candidate_tags,
        );
        // Even though ItemKey::Lyrics was plain, the timestamped UnsyncLyrics wins as Tier 1!
        assert_eq!(lyrics.as_deref(), Some(lrc));
    }

    #[test]
    fn test_read_embedded_lyrics_empty_whitespace_ignored() {
        let mut tag = Tag::new(lofty::tag::TagType::Id3v2);
        tag.push(lofty::tag::TagItem::new(
            ItemKey::Lyrics,
            lofty::tag::ItemValue::Text("   \n\t  ".to_string()),
        ));

        let candidate_tags = vec![&tag];
        let lyrics = read_embedded_lyrics(
            Path::new("dummy.mp3"),
            lofty::file::FileType::Mpeg,
            &candidate_tags,
        );
        assert_eq!(lyrics, None);
    }

    #[test]
    fn test_read_embedded_lyrics_flac_vorbis_syncedlyrics() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let flac_path = temp_dir.path().join("test_synced.flac");
        std::fs::copy("tests/fixtures/audio/song_gamma.flac", &flac_path).unwrap();

        // Write VorbisComments containing SYNCEDLYRICS (timed LRC) and LYRICS (plain text)
        let mut file = std::fs::File::open(&flac_path).unwrap();
        let mut flac_file =
            lofty::flac::FlacFile::read_from(&mut file, lofty::config::ParseOptions::default())
                .unwrap();
        drop(file);

        let mut vorbis = lofty::ogg::tag::VorbisComments::default();
        let synced = "[00:10.00] Synced FLAC lyric";
        vorbis.insert(String::from("SYNCEDLYRICS"), synced.to_string());
        vorbis.insert(String::from("LYRICS"), "Plain text FLAC lyric".to_string());
        flac_file.set_vorbis_comments(vorbis);
        flac_file
            .save_to_path(&flac_path, lofty::config::WriteOptions::default())
            .unwrap();

        // read_tags should prioritize SYNCEDLYRICS over LYRICS
        let song = read_tags(&flac_path).unwrap();
        assert_eq!(song.lyrics.as_deref(), Some(synced));
    }

    #[test]
    fn test_read_embedded_lyrics_flac_only_syncedlyrics() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let flac_path = temp_dir.path().join("test_only_synced.flac");
        std::fs::copy("tests/fixtures/audio/song_gamma.flac", &flac_path).unwrap();

        let mut file = std::fs::File::open(&flac_path).unwrap();
        let mut flac_file =
            lofty::flac::FlacFile::read_from(&mut file, lofty::config::ParseOptions::default())
                .unwrap();
        drop(file);

        let mut vorbis = lofty::ogg::tag::VorbisComments::default();
        let synced = "[00:05.50] Only synced lyric";
        vorbis.insert(String::from("SYNCEDLYRICS"), synced.to_string());
        flac_file.set_vorbis_comments(vorbis);
        flac_file
            .save_to_path(&flac_path, lofty::config::WriteOptions::default())
            .unwrap();

        // read_tags should ingest SYNCEDLYRICS even when LYRICS is absent
        let song = read_tags(&flac_path).unwrap();
        assert_eq!(song.lyrics.as_deref(), Some(synced));
    }

    #[test]
    fn test_upsert_song_preserves_remote_art_automatic_when_excluded_is_null() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        // 1. Insert a WebDAV song that initially has no automatic cover, then simulate
        // fetch_remote_cover populating art_automatic in SQLite.
        let mut webdav_song = Song {
            source: SongSource::WebDav,
            filetype: FileType::Flac,
            path: Some("webdav://1/Album/01.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            art_automatic: None,
            art_unset: false,
            ..Default::default()
        };
        upsert_song(&conn, &webdav_song).unwrap();
        conn.execute(
            "UPDATE songs SET art_automatic = 'itunes_cached.jpg' WHERE path = ?1",
            params![&webdav_song.path],
        )
        .unwrap();

        // Re-upserting the WebDAV song during a resync with art_automatic = None must preserve
        // the previously fetched cover rather than wiping it out (#1823).
        webdav_song.title = Some("Track 1 Remastered".to_string());
        upsert_song(&conn, &webdav_song).unwrap();

        let (art_auto, art_unset): (Option<String>, bool) = conn
            .query_row(
                "SELECT art_automatic, art_unset FROM songs WHERE path = ?1",
                params![&webdav_song.path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(art_auto.as_deref(), Some("itunes_cached.jpg"));
        assert!(!art_unset);

        // If the user explicitly unset the cover (art_unset = 1, art_automatic = NULL),
        // a subsequent WebDAV re-upsert with art_automatic = None must preserve art_unset = 1.
        conn.execute(
            "UPDATE songs SET art_automatic = NULL, art_unset = 1 WHERE path = ?1",
            params![&webdav_song.path],
        )
        .unwrap();
        upsert_song(&conn, &webdav_song).unwrap();
        let (art_auto_after_unset, art_unset_after): (Option<String>, bool) = conn
            .query_row(
                "SELECT art_automatic, art_unset FROM songs WHERE path = ?1",
                params![&webdav_song.path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(art_auto_after_unset, None);
        assert!(art_unset_after);

        // 2. By contrast, a local file whose folder cover was removed on disk re-upserts with
        // art_automatic = None and SHOULD clear the stale art_automatic column.
        let mut local_song = Song {
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            path: Some("/music/Album/01.flac".to_string()),
            title: Some("Local Track".to_string()),
            art_automatic: Some("folder_cached.jpg".to_string()),
            ..Default::default()
        };
        upsert_song(&conn, &local_song).unwrap();
        local_song.art_automatic = None;
        upsert_song(&conn, &local_song).unwrap();
        let local_art_auto: Option<String> = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE path = ?1",
                params![&local_song.path],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(local_art_auto, None);
    }

    #[test]
    fn find_missing_song_ids_skips_live_radio_stations() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
        let mgr = CollectionScanner::new(db.clone());
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (source, filetype, path, stream_url, title, unavailable)
             VALUES (?1, ?2, 'radio://station-1', 'https://example.com/1.mp3', 'Station 1', 0),
                    (?3, ?2, 'radio://custom-1', 'https://example.com/2.mp3', 'Custom 1', 0)",
            params![
                SongSource::RADIO_BROWSER_ID,
                FileType::Stream as i32,
                SongSource::STREAM_ID
            ],
        )
        .unwrap();
        let missing = mgr.find_missing_song_ids(&conn, false).unwrap();
        assert!(missing.is_empty());
    }

    #[test]
    fn find_missing_song_ids_skips_disk_stat_for_known_keys_and_parallelizes_misses() {
        let dir = tempfile::tempdir().unwrap();
        let watched_dir = dir.path().join("music");
        std::fs::create_dir_all(&watched_dir).unwrap();

        let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
        let scanner = CollectionScanner::new(db.clone());
        scanner
            .add_directory(&watched_dir.to_string_lossy())
            .unwrap();
        let conn = db.pool.get().unwrap();

        // Neither file exists on disk: `known_ghost` is in `known_keys` (so it must
        // be trusted without statting), while `missing_track` is not in `known_keys`
        // (so fallback disk stat detects it as missing).
        let known_ghost = watched_dir.join("known_ghost.mp3");
        let missing_track = watched_dir.join("missing_track.mp3");
        let orphan_local = dir.path().join("outside_local.mp3");
        std::fs::write(&orphan_local, b"exists-on-disk").unwrap();

        for (path, source) in [
            (&known_ghost, SongSource::LocalFile),
            (&missing_track, SongSource::LocalFile),
            (&orphan_local, SongSource::LocalFile),
        ] {
            let song = Song {
                source,
                filetype: FileType::Mp3,
                path: Some(path.to_string_lossy().to_string()),
                title: Some("Track".to_string()),
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
        }

        let id_for = |p: &Path| -> i64 {
            conn.query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![p.to_string_lossy().as_ref()],
                |r| r.get(0),
            )
            .unwrap()
        };
        let known_ghost_id = id_for(&known_ghost);
        let missing_track_id = id_for(&missing_track);
        let orphan_local_id = id_for(&orphan_local);

        let mut known_keys = HashSet::new();
        known_keys.insert(library_paths::key(&known_ghost.to_string_lossy()));
        // Even if a path outside watched folders were somehow in known_keys,
        // the LocalFile-outside-watched-folders orphan rule must run first.
        known_keys.insert(library_paths::key(&orphan_local.to_string_lossy()));

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap();
        let ctx = MissingCheckContext {
            known_keys: Some(&known_keys),
            pool: Some(&pool),
        };

        let missing = scanner
            .find_missing_song_ids_with(&conn, true, &ctx)
            .unwrap();
        assert!(
            !missing.contains(&known_ghost_id),
            "known_keys hit should skip disk stat"
        );
        assert!(
            missing.contains(&missing_track_id),
            "miss in known_keys should fall back to disk stat"
        );
        assert!(
            missing.contains(&orphan_local_id),
            "local file outside watched folders should still be flagged as orphaned"
        );
    }

    #[test]
    fn test_file_stamp_from_walkdir_metadata_matches_path_and_rejects_epoch_zero() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("track.flac");
        std::fs::write(&file_path, b"dummy audio bytes").unwrap();

        let entry = WalkDir::new(temp_dir.path())
            .into_iter()
            .filter_map(|e| e.ok())
            .find(|e| e.path() == file_path)
            .expect("WalkDir should find track.flac");
        let walk_meta = entry.metadata().unwrap();

        let from_walk = FileStamp::cacheable_from_metadata(&walk_meta);
        let from_path = FileStamp::cacheable_from_path(&file_path);
        assert!(from_walk.is_some());
        assert_eq!(from_walk, from_path);

        // Epoch-zero mtime must be rejected by cacheable_from_metadata too (#2351).
        let file = std::fs::File::options()
            .write(true)
            .open(&file_path)
            .unwrap();
        file.set_modified(UNIX_EPOCH).unwrap();
        drop(file);
        let zero_meta = std::fs::metadata(&file_path).unwrap();
        assert_eq!(FileStamp::cacheable_from_metadata(&zero_meta), None);
    }

    #[test]
    fn test_read_and_prepare_song_with_reuses_discovered_stamp_and_folder_art() {
        let temp_dir = tempfile::tempdir().unwrap();
        let audio_path = temp_dir.path().join("track.wav");
        let folder_art_path = temp_dir.path().join("cover.jpg");
        write_test_wav_with_embedded_art(&audio_path, Some("Album"));
        std::fs::write(&folder_art_path, b"JPEG image content").unwrap();

        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let cover_manager = CoverManager::new(db, temp_dir.path().to_path_buf());

        let synthetic_stamp = FileStamp {
            mtime: 1_700_000_123,
            filesize: Some(999),
        };
        let mut folder_art_by_dir = HashMap::new();
        folder_art_by_dir.insert(temp_dir.path().to_path_buf(), folder_art_path.clone());

        let song = read_and_prepare_song_with(
            &cover_manager,
            &audio_path,
            Some(synthetic_stamp),
            Some(&folder_art_by_dir),
        )
        .unwrap();

        assert_eq!(song.mtime, Some(1_700_000_123));
        assert_eq!(song.filesize, Some(999));
        assert_eq!(
            song.art_automatic.as_deref(),
            Some(folder_art_path.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn scan_report_summary_includes_partition_sub_timings_and_stamp_fallbacks() {
        let mut report = ScanReport {
            total_ms: 500,
            partition_ms: 120,
            partition_reconcile_ms: 10,
            partition_dedup_ms: 5,
            partition_stamps_ms: 30,
            partition_stat_ms: 75,
            partition_fallback_stats: 4,
            partition_untrustworthy_mtimes: 2,
            ..ScanReport::default()
        };

        let summary = report.summary(ScanTrigger::Requested);
        assert!(summary.contains(
            "moved-file reconcile + mtime check 120 ms (reconcile 10 ms, dedup 5 ms, stamps 30 ms, stat 75 ms)"
        ));
        assert!(summary.contains("[4 fallback stat(s), 2 untrustworthy mtime(s)]"));

        // Zero partition_ms and zero stamp fallbacks omit the extra details.
        report.partition_ms = 0;
        report.partition_fallback_stats = 0;
        report.partition_untrustworthy_mtimes = 0;
        let quiet = report.summary(ScanTrigger::Startup);
        assert!(!quiet.contains("reconcile 10 ms"));
        assert!(!quiet.contains("fallback stat"));
        assert!(!quiet.contains("untrustworthy mtime"));
    }
}
