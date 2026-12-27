//! Realtime filesystem watcher — watches the library's directories for
//! changes while the app is running and reconciles them into the DB, as a
//! companion to `collection`'s explicit `scan_all`. Split out of
//! `collection.rs` (#577 item 17).

use crate::{
    covermanager::CoverManager,
    db::Database,
    models::{BatchPhase, BatchProgress},
};
use anyhow::Result;
use notify::Watcher;
use rusqlite::params;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager};

/// How long to keep the watcher paused *after* a guard's write is done,
/// before actually re-arming it. The OS delivers filesystem-change
/// notifications asynchronously — on a network share or a busy disk, a
/// "modified" event for a write that already returned can still land on the
/// watcher's channel a few hundred ms later. Unpausing the instant the guard
/// drops raced that delivery and let self-inflicted writes leak through as a
/// spurious watcher batch anyway (#233).
const WATCHER_UNPAUSE_GRACE: std::time::Duration = std::time::Duration::from_millis(1500);

/// Pauses the realtime file watcher for as long as it (plus its grace period)
/// is alive. Any code that writes to a file Luminous itself already knows
/// about — `scan_all`'s tag reads and cover-art writes, or an explicit
/// tag-editor save — should hold one for the duration of the write. Without
/// it, the (already-running) watcher misreads that self-inflicted activity
/// as an external change and re-reports it through its own batch-processing
/// events, producing a spurious "songs added"/"songs updated" toast for an
/// action that already has (or doesn't need) its own feedback (#233).
///
/// Backed by a depth counter rather than a bool so overlapping guards (e.g. a
/// scan and a tag-editor save close together) don't let one's release
/// re-arm the watcher while the other is still writing.
pub struct WatcherPauseGuard {
    flag: Arc<AtomicU32>,
}

impl WatcherPauseGuard {
    pub fn new(flag: Arc<AtomicU32>) -> Self {
        flag.fetch_add(1, Ordering::Relaxed);
        Self { flag }
    }
}

impl Drop for WatcherPauseGuard {
    fn drop(&mut self) {
        let flag = Arc::clone(&self.flag);
        std::thread::spawn(move || {
            std::thread::sleep(WATCHER_UNPAUSE_GRACE);
            flag.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

/// How long a path stays "recently self-written" after [`SelfWriteTracker::mark_written`].
/// Generous relative to `WATCHER_UNPAUSE_GRACE` on purpose: this is the
/// fallback for when the OS's own change notification arrives *later* than
/// that grace window already covers (#514) — 30s comfortably covers even a
/// heavily loaded disk/AV scan without risking suppressing a genuine external
/// edit to the same file made shortly after Luminous's own write.
const SELF_WRITE_TTL: std::time::Duration = std::time::Duration::from_secs(30);

/// Tracks paths Luminous itself just wrote, independent of and in addition to
/// [`WatcherPauseGuard`]. The guard's pause window is purely time-based and
/// covers the whole watcher regardless of path — if the OS's own change
/// notification for a self-inflicted write is delayed past that window
/// (plausible under disk/AV/cloud-sync load, more likely the more files one
/// guarded operation touches), the watcher can't tell it apart from a
/// genuine external change and re-reports it, producing a spurious
/// "songs updated" toast for an edit the user already knows about (#514).
///
/// Callers that know the exact path(s) they're about to write should call
/// [`Self::mark_written`] once they've resolved them (typically right after
/// acquiring a `WatcherPauseGuard`, once the path is read from the DB); the
/// watcher thread then skips any event for a tracked path regardless of how
/// late it arrives, until the entry expires after [`SELF_WRITE_TTL`].
#[derive(Default, Debug)]
pub struct SelfWriteTracker {
    inner: parking_lot::Mutex<HashMap<PathBuf, Instant>>,
}

impl SelfWriteTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `paths` as just-written and sweeps out any previously tracked
    /// path that's aged past [`SELF_WRITE_TTL`], keeping the map from growing
    /// unbounded without needing a separate background sweep thread.
    pub fn mark_written(&self, paths: impl IntoIterator<Item = PathBuf>) {
        self.mark_written_at(paths, Instant::now());
    }

    fn mark_written_at(&self, paths: impl IntoIterator<Item = PathBuf>, now: Instant) {
        let mut map = self.inner.lock();
        for path in paths {
            map.insert(path, now);
        }
        map.retain(|_, marked_at| now.duration_since(*marked_at) < SELF_WRITE_TTL);
    }

    /// Whether `path` was marked written within the last [`SELF_WRITE_TTL`].
    pub fn contains_recent(&self, path: &Path) -> bool {
        self.contains_recent_at(path, Instant::now())
    }

    fn contains_recent_at(&self, path: &Path, now: Instant) -> bool {
        self.inner
            .lock()
            .get(path)
            .is_some_and(|marked_at| now.duration_since(*marked_at) < SELF_WRITE_TTL)
    }
}

/// Matches paths that disappeared ("removed") against paths that newly
/// appeared ("added") within the same watcher debounce window, using
/// filename + file size as the identity heuristic — the same heuristic
/// `reconcile_moved_songs` uses for a full rescan. A matched pair is
/// repointed via `UPDATE songs SET path/mtime` in place instead of being
/// deleted and reinserted, which is what preserves rating/playcount/
/// playlist membership when a file is moved between (or within) watched
/// folders while the app is running. Returns the paths that remain
/// unmatched, for the caller to fall back to normal delete/insert handling.
fn reconcile_watcher_batch(
    conn: &rusqlite::Connection,
    removed_paths: &[PathBuf],
    added_paths: &[PathBuf],
) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    if removed_paths.is_empty() || added_paths.is_empty() {
        return Ok((removed_paths.to_vec(), added_paths.to_vec()));
    }

    let mut candidates: std::collections::HashMap<(String, i64), Vec<&PathBuf>> =
        std::collections::HashMap::new();
    for path in added_paths {
        let (Some(filename), Ok(metadata)) = (
            path.file_name().map(|f| f.to_string_lossy().to_lowercase()),
            std::fs::metadata(path),
        ) else {
            continue;
        };
        candidates
            .entry((filename, metadata.len() as i64))
            .or_default()
            .push(path);
    }

    type OrphanKey = (String, i64);
    type OrphanRecord<'a> = (i64, Option<String>, &'a PathBuf);
    let mut orphans: std::collections::HashMap<OrphanKey, Vec<OrphanRecord>> =
        std::collections::HashMap::new();
    for path in removed_paths {
        let path_str = path.to_string_lossy().to_string();
        let Some(filename) = path.file_name().map(|f| f.to_string_lossy().to_lowercase()) else {
            continue;
        };
        let row: Option<(i64, i64, Option<String>)> = conn
            .query_row(
                "SELECT id, filesize, art_automatic FROM songs WHERE path = ?1 AND filesize IS NOT NULL",
                params![path_str],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok();
        if let Some((id, filesize, art_automatic)) = row {
            orphans
                .entry((filename, filesize))
                .or_default()
                .push((id, art_automatic, path));
        }
    }

    let mut matched_removed = std::collections::HashSet::new();
    let mut matched_added = std::collections::HashSet::new();

    for (key, orphan_list) in &orphans {
        if orphan_list.len() != 1 {
            continue; // ambiguous — multiple missing songs share this filename+size
        }
        let Some(candidate_list) = candidates.get(key) else {
            continue;
        };
        if candidate_list.len() != 1 {
            continue; // ambiguous — multiple new files share this filename+size
        }

        let (song_id, old_art_automatic, old_path) = &orphan_list[0];
        let new_path = candidate_list[0];

        super::reconcile::repath_song_preserving_mtime(
            conn,
            *song_id,
            new_path,
            old_art_automatic.as_deref(),
        )?;
        matched_removed.insert(*old_path);
        matched_added.insert(new_path);
    }

    let still_removed = removed_paths
        .iter()
        .filter(|p| !matched_removed.contains(p))
        .cloned()
        .collect();
    let still_added = added_paths
        .iter()
        .filter(|p| !matched_added.contains(p))
        .cloned()
        .collect();
    Ok((still_removed, still_added))
}

/// Helper to hard-delete a path and its subpaths from the SQLite database.
pub fn delete_path_and_subpaths(db: &Database, path_str: &str) -> Result<usize> {
    let conn = db.pool.get()?;
    let path_fw = path_str.replace('\\', "/");
    let path_bw = path_str.replace('/', "\\");

    let deleted = conn.execute(
        "DELETE FROM songs
         WHERE (
            path = ?1 OR path = ?2
            OR path LIKE ?1 || '/%'
            OR path LIKE ?1 || '\\%'
            OR path LIKE ?2 || '/%'
            OR path LIKE ?2 || '\\%'
         )",
        params![path_fw, path_bw],
    )?;
    if deleted > 0 {
        let _ = crate::playlist::prune_orphaned_queue_items(&conn);
    }
    Ok(deleted)
}

/// Soft-delete counterpart to `delete_path_and_subpaths`, used when `path_str`
/// falls under a watched root that's currently unreachable (see
/// `unreachable_watched_roots`) — flags matching songs `unavailable` instead
/// of removing them, so a disconnected drive observed by the realtime watcher
/// can't be mistaken for a bulk deletion the way a plain hard-delete would.
fn mark_path_and_subpaths_unavailable(db: &Database, path_str: &str) -> Result<usize> {
    let conn = db.pool.get()?;
    let path_fw = path_str.replace('\\', "/");
    let path_bw = path_str.replace('/', "\\");

    let marked = conn.execute(
        "UPDATE songs SET unavailable = 1
         WHERE unavailable = 0 AND (
            path = ?1 OR path = ?2
            OR path LIKE ?1 || '/%'
            OR path LIKE ?1 || '\\%'
            OR path LIKE ?2 || '/%'
            OR path LIKE ?2 || '\\%'
         )",
        params![path_fw, path_bw],
    )?;
    Ok(marked)
}

/// Message delivered from the notify callback to the watcher thread. A plain
/// `notify::Event` channel would silently lose whatever changes happened
/// during an `Err` (e.g. the OS's change-journal buffer overflowing during a
/// large bulk move) — `Overflow` makes that loss explicit and recoverable.
enum WatcherMsg {
    Event(notify::Event),
    Overflow,
}

/// Monotonic id distinguishing one debounced watcher batch from the next, so
/// the frontend can tell which `batch-processing-*` events belong together
/// (see #233).
static NEXT_BATCH_ID: AtomicU64 = AtomicU64::new(0);

/// Whether a raw `notify` event represents an actual filesystem mutation
/// worth waking the batch processor for. inotify's watch mask (see notify's
/// `inotify.rs`) includes OPEN/CLOSE so renames can be reported reliably,
/// but that also means every non-mutating read — a song opened for playback
/// or waveform decoding, a directory merely listed — surfaces as
/// `EventKind::Access`. Forwarding those made every play action look like an
/// external library edit and fire a spurious "song(s) updated" toast on
/// every single play.
fn is_mutating_watcher_event(kind: &notify::EventKind) -> bool {
    !matches!(kind, notify::EventKind::Access(_))
}

/// What one path of a watcher event asks the batch handler to do.
#[derive(Debug, PartialEq, Eq)]
enum WatchedPathChange {
    Removed,
    Audio,
    /// A playlist file appeared or changed (#2280).
    Playlist,
    /// A folder image appeared or changed; the songs beside it may need it.
    FolderArt,
    /// A directory appeared (created, or renamed/moved in) — its contents may
    /// never get per-file events of their own, so it needs a rescan.
    NewDir,
    Ignore,
}

fn classify_watched_path(kind: &notify::EventKind, path: &Path) -> WatchedPathChange {
    use notify::event::ModifyKind;
    use notify::EventKind;

    if !path.exists() {
        WatchedPathChange::Removed
    } else if path.is_file() && super::is_audio_file(path) {
        WatchedPathChange::Audio
    } else if path.is_file() && crate::playlist::file_sync::is_playlist_file(path) {
        WatchedPathChange::Playlist
    } else if path.is_file() && crate::covermanager::folder_art_rank(path).is_some() {
        WatchedPathChange::FolderArt
    } else if path.is_dir()
        && matches!(
            kind,
            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
        )
    {
        WatchedPathChange::NewDir
    } else {
        // A directory's own "modified" event only says a child changed (e.g.
        // a torrent client writing into it), and that child gets its own
        // event. Rescanning the whole library for it kept "Refreshing
        // library" permanently busy on an active download folder.
        WatchedPathChange::Ignore
    }
}

/// Whether a full scan would leave `path` out because it is in a reserved or
/// system-ignored folder (such as `Duplicates`, `#recycle`, or `.Trash-*`) of
/// the watched folder holding it, so the watcher must not add it either.
fn is_in_reserved_folder(path: &Path, roots: &[PathBuf]) -> bool {
    super::WatchedFolders::root_for_in(roots, path)
        .is_some_and(|root| super::is_in_reserved_folder(path, root))
}

/// The watched folders, as they are now.
fn watched_roots(conn: &rusqlite::Connection) -> Vec<PathBuf> {
    conn.prepare("SELECT path FROM directories")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<String>>>()
        })
        .map(|paths| paths.into_iter().map(PathBuf::from).collect())
        .unwrap_or_default()
}

/// Whether the library already holds `path` exactly as it is on disk (same
/// mtime and size) — an event for it then changed nothing worth re-reading.
fn is_unchanged_on_disk(conn: &rusqlite::Connection, path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Some(mtime) = super::cacheable_mtime(path) else {
        return false;
    };
    conn.query_row(
        "SELECT mtime, filesize FROM songs WHERE path = ?1 AND unavailable = 0",
        params![path.to_string_lossy()],
        |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?)),
    )
    .map(|(db_mtime, db_size)| db_mtime == Some(mtime) && db_size == Some(meta.len() as i64))
    .unwrap_or(false)
}

/// The library folder watcher, and whether it has been set up for the current
/// set of folders. Setting one up walks every folder to add its watches, which
/// takes seconds on a network share (#3372), so it happens off the calling
/// thread: a newer setup supersedes one still walking, and library scans wait
/// for the newest one ([`FolderWatch::ready`]).
#[derive(Default)]
pub struct FolderWatch {
    slot: parking_lot::Mutex<WatchSlot>,
    /// Highest setup number that has ended, installed or not.
    settled: tokio::sync::watch::Sender<u64>,
}

#[derive(Default)]
struct WatchSlot {
    /// Number of the newest setup started.
    latest: u64,
    /// Stays in place while a newer setup walks, so changes in folders it
    /// already watches aren't lost in between.
    watcher: Option<notify::RecommendedWatcher>,
}

impl FolderWatch {
    /// Starts a setup, superseding any still running.
    fn begin(self: &Arc<Self>) -> WatchSetup {
        let mut slot = self.slot.lock();
        slot.latest += 1;
        WatchSetup {
            watch: Arc::clone(self),
            number: slot.latest,
        }
    }

    /// Waits until the newest setup has ended.
    pub async fn ready(&self) {
        let mut settled = self.settled.subscribe();
        // The sender lives in `self`, so waiting can't fail.
        let _ = settled.wait_for(|&n| n >= self.slot.lock().latest).await;
    }
}

/// One watcher setup. Dropping it, however it ends, releases anything waiting
/// in [`FolderWatch::ready`].
struct WatchSetup {
    watch: Arc<FolderWatch>,
    number: u64,
}

impl WatchSetup {
    /// Puts `watcher` in place, unless a newer setup has started since this
    /// one: then it is dropped and `false` comes back.
    fn install(self, watcher: notify::RecommendedWatcher) -> bool {
        let mut slot = self.watch.slot.lock();
        let current = slot.latest == self.number;
        if current {
            slot.watcher = Some(watcher);
        }
        current
    }
}

impl Drop for WatchSetup {
    fn drop(&mut self) {
        self.watch
            .settled
            .send_modify(|n| *n = (*n).max(self.number));
    }
}

/// Watches `dir` and everything under it. A folder renamed or removed while
/// the walk is under way (Organize Files can run during it) ends the walk
/// early, so a failed walk is retried.
fn watch_folder(watcher: &mut notify::RecommendedWatcher, dir: &Path) {
    const ATTEMPTS: u32 = 3;
    for attempt in 1..=ATTEMPTS {
        match watcher.watch(dir, notify::RecursiveMode::Recursive) {
            Ok(()) => return,
            Err(e) if attempt == ATTEMPTS => {
                log::warn!("Can't watch all of {}: {e}", dir.display())
            }
            Err(_) => {}
        }
    }
}

/// How often a batch held back by a pause looks again.
const PAUSE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// The start of the next batch of changes, or `None` once the watcher is gone.
///
/// A change reported while the watcher is paused is Luminous's own write and is
/// discarded. `backlog`, the changes that arrived while the watches were still
/// being set up, is held until the pause ends instead: a scan or an edit made
/// in the meantime may not cover them.
fn next_batch(
    rx: &std::sync::mpsc::Receiver<WatcherMsg>,
    backlog: &mut Vec<WatcherMsg>,
    paused: &AtomicU32,
) -> Option<Vec<WatcherMsg>> {
    if !backlog.is_empty() {
        while paused.load(Ordering::Relaxed) > 0 {
            std::thread::sleep(PAUSE_POLL);
        }
        return Some(std::mem::take(backlog));
    }
    loop {
        let msg = rx.recv().ok()?;
        if paused.load(Ordering::Relaxed) == 0 {
            return Some(vec![msg]);
        }
    }
}

/// Call at startup and after every change to the set of library folders
/// (added, removed, relocated): re-points the file watcher at the current
/// folders and refreshes the device list, since a drive holding a library
/// folder is library storage and is never listed as a device. Without the
/// refresh the list stays stale until the device poller's periodic rebuild.
/// Returns without waiting for the watches to be in place.
/// `start_watcher` is private so a new folder command can't restart watching
/// without also refreshing devices.
pub fn library_folders_changed(app: AppHandle, state: &crate::AppState) {
    start_watcher(app, state);
    state.devices.request_rebuild();
}

/// Start background directory watching using notify. The watches are set up
/// on the watcher's own thread, which then handles its events.
fn start_watcher(app: AppHandle, state: &crate::AppState) {
    let db_for_thread = Arc::clone(&state.db);
    let app_clone = app.clone();
    let setup = state.watcher.begin();
    let watcher_paused = Arc::clone(&state.watcher_paused);
    let self_writes = Arc::clone(&state.self_writes);
    std::thread::Builder::new()
        .name("luminous-watcher".to_string())
        .spawn(move || {
            let (tx, rx) = std::sync::mpsc::channel::<WatcherMsg>();

            let watcher = notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
                match res {
                    Ok(event) => {
                        if is_mutating_watcher_event(&event.kind) {
                            let _ = tx.send(WatcherMsg::Event(event));
                        }
                    }
                    Err(e) => {
                        // The OS-level change buffer (e.g. Windows' ReadDirectoryChangesW)
                        // has a fixed size and can overflow during a large bulk move
                        // (splitting a library across folders). When that happens notify
                        // reports an error instead of the individual events, so we can't
                        // know what changed — fall back to a full rescan instead of
                        // silently going stale.
                        log::warn!("File watcher error (possible missed events): {e}");
                        let _ = tx.send(WatcherMsg::Overflow);
                    }
                }
            });

            let mut watcher = match watcher {
                Ok(w) => w,
                Err(e) => {
                    log::error!("Failed to create file watcher: {e}");
                    return;
                }
            };

            // Watch all monitored directories
            if let Ok(conn) = db_for_thread.pool.get() {
                let mut stmt = match conn.prepare("SELECT path FROM directories") {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let dirs = stmt.query_map([], |row| row.get::<_, String>(0));
                if let Ok(dirs) = dirs {
                    for dir_path in dirs.flatten() {
                        let p = PathBuf::from(dir_path);
                        if p.exists() {
                            watch_folder(&mut watcher, &p);
                        }
                    }
                }
            }

            // Keep the watcher alive; events that arrived during the walk are queued
            // in `rx`. A superseded one is dropped unheard, as its folders are out of
            // date.
            if !setup.install(watcher) {
                return;
            }

            let cover_manager = Some(CoverManager::new(
                Arc::clone(&db_for_thread),
                crate::paths::resolve_app_data_dir(&app_clone),
            ));

            let mut backlog: Vec<WatcherMsg> = rx.try_iter().collect();
            while let Some(mut batch) = next_batch(&rx, &mut backlog, &watcher_paused) {
                // Check if real-time folder watching is disabled in app settings
                let realtime_enabled = if let Ok(conn) = db_for_thread.pool.get() {
                    conn.query_row(
                        "SELECT value FROM app_state WHERE key = 'watch_folders_realtime'",
                        [],
                        |row| row.get::<_, String>(0),
                    )
                    .map(|v| v != "false")
                    .unwrap_or(true)
                } else {
                    true
                };

                if !realtime_enabled {
                    continue;
                }

                // A file move surfaces as a separate "removed" event for the old
                // path and "added" event for the new one — sometimes in the same
                // notify::Event, sometimes as two events in quick succession.
                // Collect everything that arrives within a short debounce window
                // so both halves of a move can be reconciled together below,
                // instead of being handled independently as a delete + a fresh
                // insert (which would reset rating/playcount/added-date on the
                // "new" row).
                //
                // The window slides: it resets on every new event instead of
                // expiring a fixed delay after the *first* one. A real folder
                // copy or extraction can spread its filesystem events over
                // several seconds (disk I/O, antivirus scanning, etc), and a
                // fixed deadline would chop that single logical operation into
                // many separate batches — each emitting its own
                // "batch-processing-*" events and its own "songs added" toast
                // instead of one (#233). 400ms wasn't enough slack for an
                // external tagger like Picard saving a whole album: each
                // track's write/rename lands as its own notify event, and the
                // per-track gap (disk flush, embedded-cover-art write) regularly
                // exceeded 400ms, splitting one album edit into several
                // "Processing songs" toasts instead of one.
                // `max_batch_duration` bounds the worst case so a folder that's
                // never quiet (e.g. continuously written to) still flushes
                // periodically instead of buffering forever.
                let debounce = std::time::Duration::from_millis(2000);
                let max_batch_duration = std::time::Duration::from_secs(20);
                let batch_started_at = std::time::Instant::now();
                loop {
                    let elapsed = batch_started_at.elapsed();
                    if elapsed >= max_batch_duration {
                        break;
                    }
                    match rx.recv_timeout(debounce.min(max_batch_duration - elapsed)) {
                        Ok(next) => batch.push(next),
                        Err(_) => break,
                    }
                }

                if batch.iter().any(|m| matches!(m, WatcherMsg::Overflow)) {
                    // We don't know what changed — a full rescan (which also
                    // reconciles moved files) is the only reliable recovery.
                    log::warn!("Recovering from a watcher error with a full library rescan");
                    let scanner = super::CollectionScanner::new(Arc::clone(&db_for_thread));
                    let app_handle_scan = app_clone.clone();
                    let report = tauri::async_runtime::block_on(async move {
                        let report = scanner
                            .scan_all(
                                app_handle_scan.clone(),
                                false,
                                true,
                                super::ScanTrigger::WatcherOverflow,
                            )
                            .await;
                        let _ = app_handle_scan.emit("library-changed", ());
                        report
                    });
                    auto_organize_scan_report(
                        &app_clone,
                        &db_for_thread,
                        &watcher_paused,
                        &self_writes,
                        cover_manager.as_ref(),
                        report.ok(),
                    );
                    continue;
                }

                let mut removed_paths = std::collections::HashSet::new();
                let mut added_paths = std::collections::HashSet::new();
                let mut dir_paths = std::collections::HashSet::new();
                let mut playlist_paths = std::collections::HashSet::new();
                let mut folder_images = std::collections::HashSet::new();
                let mut folder_image_removed = false;
                let roots = db_for_thread
                    .pool
                    .get()
                    .map(|conn| watched_roots(&conn))
                    .unwrap_or_default();
                for msg in batch {
                    let WatcherMsg::Event(event) = msg else {
                        continue;
                    };
                    for path in event.paths {
                        // A late-arriving OS notification for a path Luminous
                        // itself just wrote (tag edit, cover art, organize
                        // move, ...) — skip it regardless of whether the
                        // coarse `watcher_paused` window above has already
                        // elapsed, since that's exactly the race this exists
                        // to close (#514).
                        // Playlist files are exempt: their sync compares
                        // contents with what Luminous last wrote, so a late
                        // notice for its own write is already a no-op, and
                        // skipping by path would also hide an edit made
                        // elsewhere moments later (#2280).
                        if self_writes.contains_recent(&path)
                            && !crate::playlist::file_sync::is_playlist_file(&path)
                        {
                            continue;
                        }
                        match classify_watched_path(&event.kind, &path) {
                            WatchedPathChange::Removed => {
                                if crate::playlist::file_sync::is_playlist_file(&path) {
                                    playlist_paths.insert(path.clone());
                                }
                                folder_image_removed |=
                                    crate::covermanager::folder_art_rank(&path).is_some();
                                removed_paths.insert(path);
                            }
                            WatchedPathChange::Audio
                            | WatchedPathChange::NewDir
                            | WatchedPathChange::Playlist
                            | WatchedPathChange::FolderArt
                                if is_in_reserved_folder(&path, &roots) => {}
                            WatchedPathChange::Playlist => {
                                playlist_paths.insert(path);
                            }
                            WatchedPathChange::Audio => {
                                added_paths.insert(path);
                            }
                            WatchedPathChange::NewDir => {
                                dir_paths.insert(path);
                            }
                            WatchedPathChange::FolderArt => {
                                folder_images.insert(path);
                            }
                            WatchedPathChange::Ignore => {}
                        }
                    }
                }
                let removed_paths: Vec<PathBuf> = removed_paths.into_iter().collect();
                let added_paths: Vec<PathBuf> = added_paths.into_iter().collect();
                if !playlist_paths.is_empty() {
                    let playlist_paths: Vec<PathBuf> = playlist_paths.into_iter().collect();
                    let app = app_clone.clone();
                    tauri::async_runtime::spawn(async move {
                        let state = app.state::<crate::AppState>();
                        match crate::playlist::with_playlists(&state.playlists, move |pm| {
                            pm.sync_playlist_files(&playlist_paths)
                        })
                        .await
                        {
                            Ok(report) => crate::playlist::file_sync::announce(&app, &report),
                            Err(e) => log::warn!("Couldn't sync changed playlist files: {e}"),
                        }
                    });
                }

                if let Ok(conn) = db_for_thread.pool.get() {
                    let (still_removed, still_added) =
                        match reconcile_watcher_batch(&conn, &removed_paths, &added_paths) {
                            Ok(r) => r,
                            Err(e) => {
                                log::error!("Failed to reconcile watcher batch: {e}");
                                (removed_paths.clone(), added_paths.clone())
                            }
                        };
                    // Seeding, indexing or antivirus touching a file can raise a
                    // "modified" event without changing it; re-reading it would
                    // only flash a "Processing songs (0/1)" toast.
                    let still_added: Vec<PathBuf> = still_added
                        .into_iter()
                        .filter(|p| !is_unchanged_on_disk(&conn, p))
                        .collect();

                    let reconciled_count = removed_paths.len() - still_removed.len();
                    if reconciled_count > 0 {
                        log::info!(
                            "Watcher reconciled {} moved song(s) in place (rating/playcount preserved)",
                            reconciled_count
                        );
                        let _ = app_clone.emit("library-changed", ());
                    }

                    // Emit a single batch-lifecycle notification covering every file this
                    // debounce window collected, instead of one signal per file — a
                    // multi-file drag-and-drop or folder import would otherwise "avalanche"
                    // the frontend toast queue (#233). `still_removed` can include
                    // non-audio companion paths (cover art, playlists, Thumbs.db) and bare
                    // directory paths swept up by a recursive move/delete — only count
                    // actual audio files toward the "songs" total so those don't inflate
                    // it (`still_added` is already audio-only, per `added_paths`' filter).
                    let removed_song_count =
                        still_removed.iter().filter(|p| super::is_audio_file(p)).count();
                    let total_count = removed_song_count + still_added.len();
                    let batch_id = NEXT_BATCH_ID.fetch_add(1, Ordering::Relaxed);
                    let mut processed_count = 0usize;
                    if total_count > 0 {
                        let _ = app_clone.emit(
                            "batch-processing-started",
                            BatchProgress {
                                batch_id,
                                current_count: 0,
                                total_count,
                                phase: BatchPhase::Removing,
                            },
                        );
                    }

                    // A disconnected drive makes `notify` report every path under it as
                    // "removed" the same as an actual deletion would. Songs under a root
                    // that's currently unreachable get soft-flagged instead of
                    // hard-deleted here, mirroring the scan-time protection in
                    // `find_missing_song_ids` — otherwise unplugging a watched USB drive
                    // mid-session would permanently wipe every song on it from the library.
                    let unreachable_roots = super::reconcile::unreachable_watched_roots(&conn);
                    let safeguard_verdict =
                        match super::safeguard::evaluate_watcher_removals(&conn, &still_removed) {
                            Ok(v) => {
                                for incident in &v.incidents {
                                    if let Some(state) = app_clone.try_state::<crate::AppState>() {
                                        state
                                            .mass_removal_registry
                                            .lock()
                                            .register(incident.clone(), Vec::new());
                                    }
                                    let _ = app_clone.emit("mass-removal-detected", incident.clone());
                                }
                                v
                            }
                            Err(e) => {
                                log::error!(
                                    "Failed to evaluate watcher removals against safeguard: {e}"
                                );
                                super::safeguard::WatcherSafeguardVerdict::default()
                            }
                        };

                    for path in &still_removed {
                        let path_str = path.to_string_lossy().to_string();
                        let is_song = super::is_audio_file(path);

                        if safeguard_verdict.blocked_paths.contains(path) {
                            log::warn!(
                                "Watcher saw '{}' disappear, but directory triggered mass-removal safeguard (unmounted drive?) — preserving database records",
                                path_str
                            );
                            if is_song {
                                processed_count += 1;
                                let _ = app_clone.emit(
                                    "batch-processing-progress",
                                    BatchProgress {
                                        batch_id,
                                        current_count: processed_count,
                                        total_count,
                                        phase: BatchPhase::Removing,
                                    },
                                );
                            }
                            continue;
                        }

                        if unreachable_roots.iter().any(|root| path.starts_with(root)) {
                            log::warn!(
                                "Watcher saw '{}' disappear, but its watched root is currently \
                                 unreachable (disconnected drive or network share?) — marking \
                                 unavailable instead of deleting",
                                path_str
                            );
                            match mark_path_and_subpaths_unavailable(&db_for_thread, &path_str) {
                                Ok(marked) => {
                                    if marked > 0 {
                                        log::info!(
                                            "Marked {} song(s) unavailable under unreachable root",
                                            marked
                                        );
                                        let _ = app_clone.emit("library-changed", ());
                                    }
                                }
                                Err(e) => {
                                    log::error!("Failed to mark path unavailable in db: {e}");
                                }
                            }
                            if is_song {
                                processed_count += 1;
                                let _ = app_clone.emit(
                                    "batch-processing-progress",
                                    BatchProgress {
                                        batch_id,
                                        current_count: processed_count,
                                        total_count,
                                        phase: BatchPhase::Removing,
                                    },
                                );
                            }
                            continue;
                        }

                        log::info!("Watcher detected deletion: {}", path_str);
                        match delete_path_and_subpaths(&db_for_thread, &path_str) {
                            Ok(deleted) => {
                                if deleted > 0 {
                                    log::info!("Pruned {} deleted song(s) from db", deleted);
                                    let _ = app_clone.emit("library-changed", ());
                                }
                            }
                            Err(e) => {
                                log::error!("Failed to delete path from db: {e}");
                            }
                        }
                        if !is_song {
                            continue;
                        }
                        processed_count += 1;
                        let _ = app_clone.emit(
                            "batch-processing-progress",
                            BatchProgress {
                                batch_id,
                                current_count: processed_count,
                                total_count,
                                phase: BatchPhase::Removing,
                            },
                        );
                    }

                    let mut newly_added_song_ids = Vec::new();
                    for path in &still_added {
                        log::info!(
                            "Watcher detected file addition/change: {}",
                            path.to_string_lossy()
                        );
                        let result = match &cover_manager {
                            Some(cm) => super::read_and_upsert_song(&conn, cm, path),
                            None => super::read_tags(path).and_then(|song| super::upsert_song(&conn, &song)),
                        };
                        if result.is_ok() {
                            let path_str = path.to_string_lossy().to_string();
                            if let Ok(id) = conn.query_row(
                                "SELECT id FROM songs WHERE path = ?1",
                                rusqlite::params![path_str],
                                |row| row.get::<_, i64>(0),
                            ) {
                                newly_added_song_ids.push(id);
                            }
                            let _ = app_clone.emit("library-changed", ());
                        }
                        processed_count += 1;
                        let _ = app_clone.emit(
                            "batch-processing-progress",
                            BatchProgress {
                                batch_id,
                                current_count: processed_count,
                                total_count,
                                phase: BatchPhase::Adding,
                            },
                        );
                    }

                    if total_count > 0 {
                        let _ = app_clone.emit(
                            "batch-processing-completed",
                            BatchProgress {
                                batch_id,
                                current_count: total_count,
                                total_count,
                                phase: BatchPhase::Done,
                            },
                        );
                    }

                    if let Some(cm) = cover_manager.as_ref().filter(|_| folder_image_removed) {
                        match super::folder_art::replace_missing_folder_art(&conn, cm) {
                            Ok(0) => {}
                            Ok(n) => {
                                log::info!("Watcher replaced a deleted folder cover on {n} song(s)");
                                let _ = app_clone.emit("library-changed", ());
                            }
                            Err(e) => log::warn!("Failed to replace a deleted folder cover: {e}"),
                        }
                    }

                    // After the additions above, so songs that arrived with the
                    // image are already in the library.
                    match super::folder_art::adopt_changed_folder_art(&conn, &folder_images) {
                        Ok(0) => {}
                        Ok(n) => {
                            log::info!("Watcher switched {n} song(s) to a new folder cover");
                            let _ = app_clone.emit("library-changed", ());
                        }
                        Err(e) => log::warn!("Failed to apply a new folder cover: {e}"),
                    }

                    // Continuous auto-organization hook for newly detected files (#1468)
                    run_auto_organize(
                        &app_clone,
                        &db_for_thread,
                        &watcher_paused,
                        &self_writes,
                        cover_manager.as_ref(),
                        &newly_added_song_ids,
                    );
                }

                // `scan_all` already walks every watched directory in one pass, so a
                // batch with several new/changed subdirectories (e.g. dropping a folder
                // of albums, each its own subdir) must trigger it only once — looping
                // per-directory here re-scanned the whole library once per subfolder,
                // each emitting its own `scan-progress` "done" phase and thus its own
                // "X tracks added" toast (#233). It's marked `silent` because the
                // still_added/still_removed handling above (or the per-file watcher
                // events feeding it) already produced its own batch-processing toast
                // for this same directory change — this rescan is just a safety-net
                // catch-up for files the granular per-file watcher may have missed,
                // not a separate user-facing event.
                if !dir_paths.is_empty() {
                    log::info!(
                        "Watcher detected {} director{} added/changed",
                        dir_paths.len(),
                        if dir_paths.len() == 1 { "y" } else { "ies" }
                    );
                    let scanner = super::CollectionScanner::new(Arc::clone(&db_for_thread));
                    let app_handle_scan = app_clone.clone();
                    let report = tauri::async_runtime::block_on(async move {
                        let report = scanner
                            .scan_all(
                                app_handle_scan.clone(),
                                false,
                                true,
                                super::ScanTrigger::WatcherDirectoryChange,
                            )
                            .await;
                        let _ = app_handle_scan.emit("library-changed", ());
                        report
                    });
                    // The catch-up scan indexes files the per-file events missed
                    // (common while a large folder is still copying onto a network
                    // drive), so it must auto-organize them too — otherwise an
                    // album ends up split between the old and organized folders.
                    auto_organize_scan_report(
                        &app_clone,
                        &db_for_thread,
                        &watcher_paused,
                        &self_writes,
                        cover_manager.as_ref(),
                        report.ok(),
                    );
                }
            }
        })
        .expect("failed to spawn watcher thread");
}

/// Auto-organizes `song_ids` (a no-op when the setting is off) and tells the
/// frontend what happened.
fn run_auto_organize(
    app: &tauri::AppHandle,
    db: &Arc<Database>,
    watcher_paused: &Arc<AtomicU32>,
    self_writes: &Arc<super::SelfWriteTracker>,
    cover_manager: Option<&CoverManager>,
    song_ids: &[i64],
) {
    if song_ids.is_empty() {
        return;
    }
    if let Ok(auto_res) = crate::organizer::auto_organize_song_ids(
        db,
        watcher_paused,
        self_writes,
        cover_manager,
        song_ids,
    ) {
        if auto_res.moved_count > 0 || auto_res.duplicates_count > 0 || !auto_res.errors.is_empty()
        {
            let _ = app.emit("auto-organize-result", &auto_res);
        }
        if auto_res.moved_count > 0 {
            let _ = app.emit("library-changed", ());
        }
    }
}

/// Auto-organizes the songs a watcher-triggered catch-up scan just indexed.
fn auto_organize_scan_report(
    app: &tauri::AppHandle,
    db: &Arc<Database>,
    watcher_paused: &Arc<AtomicU32>,
    self_writes: &Arc<super::SelfWriteTracker>,
    cover_manager: Option<&CoverManager>,
    report: Option<super::ScanReport>,
) {
    let Some(report) = report else { return };
    let ids = song_ids_for_paths(db, &report.upserted_paths);
    run_auto_organize(app, db, watcher_paused, self_writes, cover_manager, &ids);
}

/// Resolves song ids for exact `songs.path` values, in chunks to stay under
/// SQLite's bound-parameter limit.
pub(crate) fn song_ids_for_paths(db: &Database, paths: &[String]) -> Vec<i64> {
    let Ok(conn) = db.pool.get() else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for chunk in paths.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!("SELECT id FROM songs WHERE path IN ({placeholders})");
        let Ok(mut stmt) = conn.prepare(&sql) else {
            continue;
        };
        let rows = stmt.query_map(rusqlite::params_from_iter(chunk.iter()), |r| {
            r.get::<_, i64>(0)
        });
        if let Ok(rows) = rows {
            ids.extend(rows.flatten());
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Song, SongSource};
    use std::sync::Arc;

    fn idle_watcher() -> notify::RecommendedWatcher {
        notify::recommended_watcher(|_: notify::Result<notify::Event>| {}).unwrap()
    }

    #[test]
    fn a_superseded_watcher_setup_installs_nothing() {
        let watch = Arc::new(FolderWatch::default());
        let older = watch.begin();
        let newer = watch.begin();

        assert!(newer.install(idle_watcher()));
        assert!(!older.install(idle_watcher()));
    }

    #[test]
    fn a_backlog_waits_out_a_pause_but_a_live_change_is_discarded() {
        let (tx, rx) = std::sync::mpsc::channel();
        let paused = Arc::new(AtomicU32::new(1));
        let mut backlog = vec![WatcherMsg::Overflow];
        let unpause = std::thread::spawn({
            let paused = Arc::clone(&paused);
            move || {
                std::thread::sleep(PAUSE_POLL);
                paused.store(0, Ordering::Relaxed);
            }
        });

        let held = next_batch(&rx, &mut backlog, &paused).unwrap();
        assert_eq!(held.len(), 1);
        assert_eq!(paused.load(Ordering::Relaxed), 0);
        unpause.join().unwrap();

        paused.store(1, Ordering::Relaxed);
        tx.send(WatcherMsg::Overflow).unwrap();
        drop(tx);
        assert!(next_batch(&rx, &mut backlog, &paused).is_none());
    }

    #[tokio::test]
    async fn ready_waits_for_the_newest_watcher_setup() {
        use std::time::Duration;
        let watch = Arc::new(FolderWatch::default());
        watch.ready().await; // nothing started yet

        let older = watch.begin();
        let waiter = tokio::spawn({
            let watch = Arc::clone(&watch);
            async move { watch.ready().await }
        });
        let newer = watch.begin();
        older.install(idle_watcher());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiter.is_finished());

        // A setup that ends without installing still releases the waiter.
        drop(newer);
        tokio::time::timeout(Duration::from_secs(5), waiter)
            .await
            .expect("still waiting")
            .unwrap();
    }

    #[test]
    fn test_watcher_ignores_non_mutating_access_events() {
        use notify::event::{AccessKind, AccessMode};
        use notify::EventKind;

        assert!(!is_mutating_watcher_event(&EventKind::Access(
            AccessKind::Open(AccessMode::Read)
        )));
        assert!(!is_mutating_watcher_event(&EventKind::Access(
            AccessKind::Close(AccessMode::Read)
        )));
        assert!(!is_mutating_watcher_event(&EventKind::Access(
            AccessKind::Any
        )));
    }

    #[test]
    fn test_watcher_forwards_real_change_events() {
        use notify::event::{CreateKind, ModifyKind, RemoveKind};
        use notify::EventKind;

        assert!(is_mutating_watcher_event(&EventKind::Create(
            CreateKind::File
        )));
        assert!(is_mutating_watcher_event(&EventKind::Modify(
            ModifyKind::Any
        )));
        assert!(is_mutating_watcher_event(&EventKind::Remove(
            RemoveKind::File
        )));
        assert!(is_mutating_watcher_event(&EventKind::Any));
    }

    #[test]
    fn test_self_write_tracker_suppresses_recent_path() {
        let tracker = SelfWriteTracker::new();
        let path = PathBuf::from("/music/song.mp3");
        tracker.mark_written(std::iter::once(path.clone()));
        assert!(tracker.contains_recent(&path));
    }

    #[test]
    fn test_self_write_tracker_ignores_unmarked_path() {
        let tracker = SelfWriteTracker::new();
        tracker.mark_written(std::iter::once(PathBuf::from("/music/a.mp3")));
        assert!(!tracker.contains_recent(&PathBuf::from("/music/b.mp3")));
    }

    #[test]
    fn test_self_write_tracker_expires_after_ttl() {
        let tracker = SelfWriteTracker::new();
        let path = PathBuf::from("/music/song.mp3");
        let now = Instant::now();
        let marked_at = now - (SELF_WRITE_TTL + std::time::Duration::from_secs(1));
        tracker.mark_written_at(std::iter::once(path.clone()), marked_at);
        assert!(!tracker.contains_recent_at(&path, now));
    }

    #[test]
    fn test_self_write_tracker_mark_written_sweeps_expired_entries() {
        let tracker = SelfWriteTracker::new();
        let stale_path = PathBuf::from("/music/stale.mp3");
        let fresh_path = PathBuf::from("/music/fresh.mp3");
        let now = Instant::now();
        let stale_at = now - (SELF_WRITE_TTL + std::time::Duration::from_secs(1));
        tracker.mark_written_at(std::iter::once(stale_path.clone()), stale_at);

        // A later mark_written call should sweep the stale entry out.
        tracker.mark_written_at(std::iter::once(fresh_path.clone()), now);

        assert!(!tracker.contains_recent_at(&stale_path, now));
        assert!(tracker.contains_recent_at(&fresh_path, now));
    }

    #[test]
    fn test_files_in_reserved_folders_are_not_added() {
        let music = PathBuf::from("/music");
        let nested = PathBuf::from("/music/Rock");
        let roots = vec![music.clone(), nested];

        assert!(is_in_reserved_folder(
            Path::new("/music/Duplicates/01.flac"),
            &roots
        ));
        assert!(is_in_reserved_folder(
            Path::new("/music/Rock/Album/Duplicates"),
            &roots
        ));
        assert!(!is_in_reserved_folder(
            Path::new("/music/Rock/Album/01.flac"),
            &roots
        ));
        // A watched folder named like a reserved one is still scanned.
        assert!(!is_in_reserved_folder(
            Path::new("/Duplicates/Album/01.flac"),
            &[PathBuf::from("/Duplicates")]
        ));
        // Outside every watched folder there is nothing to keep out.
        assert!(!is_in_reserved_folder(
            Path::new("/elsewhere/Duplicates/01.flac"),
            &[music]
        ));
    }

    #[test]
    fn test_files_in_system_trash_folders_are_not_added() {
        let roots = vec![PathBuf::from("/nas/music")];

        for excluded in [
            "/nas/music/#recycle/01.flac",
            "/nas/music/Rock/@Recycle/01.flac",
            "/nas/music/.Trash-1000/files/01.flac",
            "/nas/music/.Trashes/501/01.flac",
            "/nas/music/$RECYCLE.BIN/S-1-5-21/01.flac",
            "/nas/music/Album/@eaDir/01.flac",
            "/nas/music/.stfolder/01.flac",
        ] {
            assert!(
                is_in_reserved_folder(Path::new(excluded), &roots),
                "expected watcher to ignore {excluded}"
            );
        }

        // A watched folder whose own root is named like a system folder is still watched.
        assert!(!is_in_reserved_folder(
            Path::new("/nas/#recycle/Album/01.flac"),
            &[PathBuf::from("/nas/#recycle")]
        ));
    }

    #[test]
    fn test_directory_modify_events_do_not_trigger_a_rescan() {
        use notify::event::{CreateKind, DataChange, ModifyKind, RenameMode};
        use notify::EventKind;

        let dir = tempfile::tempdir().unwrap();
        let album = dir.path().join("Album");
        std::fs::create_dir(&album).unwrap();
        let track = album.join("01.flac");
        std::fs::write(&track, b"x").unwrap();
        let partial = album.join("02.flac.part");
        std::fs::write(&partial, b"x").unwrap();

        let classify = |kind, path: &Path| classify_watched_path(&kind, path);

        assert_eq!(
            classify(EventKind::Create(CreateKind::Folder), &album),
            WatchedPathChange::NewDir
        );
        assert_eq!(
            classify(EventKind::Modify(ModifyKind::Name(RenameMode::To)), &album),
            WatchedPathChange::NewDir
        );
        // A child being written bumps the directory's own mtime — not a new folder.
        assert_eq!(
            classify(EventKind::Modify(ModifyKind::Any), &album),
            WatchedPathChange::Ignore
        );
        assert_eq!(
            classify(
                EventKind::Modify(ModifyKind::Data(DataChange::Content)),
                &album
            ),
            WatchedPathChange::Ignore
        );
        assert_eq!(
            classify(EventKind::Modify(ModifyKind::Any), &track),
            WatchedPathChange::Audio
        );
        assert_eq!(
            classify(EventKind::Modify(ModifyKind::Any), &partial),
            WatchedPathChange::Ignore
        );
        let cover = album.join("Cover.JPG");
        std::fs::write(&cover, b"x").unwrap();
        assert_eq!(
            classify(EventKind::Create(CreateKind::File), &cover),
            WatchedPathChange::FolderArt
        );
        let other_image = album.join("booklet.jpg");
        std::fs::write(&other_image, b"x").unwrap();
        assert_eq!(
            classify(EventKind::Create(CreateKind::File), &other_image),
            WatchedPathChange::Ignore
        );
        assert_eq!(
            classify(EventKind::Any, &album.join("gone.flac")),
            WatchedPathChange::Removed
        );
    }

    #[test]
    fn test_is_unchanged_on_disk_matches_mtime_and_size() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let track = dir.path().join("01.flac");
        std::fs::write(&track, b"abc").unwrap();

        // Not in the library yet: a genuine addition.
        assert!(!is_unchanged_on_disk(&conn, &track));

        let song = Song {
            path: Some(track.to_string_lossy().to_string()),
            source: SongSource::LocalFile,
            mtime: super::super::get_mtime(&track),
            filesize: Some(3),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();
        assert!(is_unchanged_on_disk(&conn, &track));

        // Same mtime second, different size — a write in progress.
        std::fs::write(&track, b"abcdef").unwrap();
        conn.execute(
            "UPDATE songs SET mtime = ?1",
            params![super::super::get_mtime(&track)],
        )
        .unwrap();
        assert!(!is_unchanged_on_disk(&conn, &track));

        // An unavailable row (drive was offline) must be re-read when it returns.
        conn.execute("UPDATE songs SET filesize = 6, unavailable = 1", [])
            .unwrap();
        assert!(!is_unchanged_on_disk(&conn, &track));
    }

    #[test]
    fn test_is_unchanged_on_disk_rejects_epoch_zero_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let track = dir.path().join("epoch.flac");
        std::fs::write(&track, b"abc").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&track)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .expect("failed to set epoch-zero mtime");

        let song = Song {
            path: Some(track.to_string_lossy().to_string()),
            source: SongSource::LocalFile,
            mtime: Some(0),
            filesize: Some(3),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();

        // Even with matching mtime = 0 and matching filesize, epoch-zero files
        // must never be treated as unchanged (#2351).
        assert!(!is_unchanged_on_disk(&conn, &track));
    }

    #[test]
    fn test_delete_path_and_subpaths_windows_separators() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_prune_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let insert_test_song = |p: &str| {
            let song = Song {
                path: Some(p.to_string()),
                title: Some("Test Track".to_string()),
                source: SongSource::LocalFile,
                ..Default::default()
            };
            super::super::upsert_song(&conn, &song).unwrap();
        };

        insert_test_song(r"C:\Music\ArtistName\AlbumOne\song1.mp3");
        insert_test_song(r"C:\Music\ArtistName\AlbumOne\song2.mp3");
        insert_test_song(r"C:\Music\OtherArtist\song3.mp3");

        let pruned = delete_path_and_subpaths(&db, r"C:\Music\ArtistName").unwrap();
        assert_eq!(pruned, 2);

        let scanner = super::super::CollectionScanner::new(db.clone());
        let songs = scanner.get_songs(100, 0).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(
            songs[0].path.as_deref(),
            Some(r"C:\Music\OtherArtist\song3.mp3")
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_reconcile_watcher_batch_refreshes_folder_cover_art() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_watcher_reconcile_art_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let old_dir = temp_dir.join("old");
        let new_dir = temp_dir.join("new");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let old_path = old_dir.join("track.mp3");
        let old_cover = old_dir.join("cover.jpg");
        let new_path = new_dir.join("track.mp3");
        let new_cover = new_dir.join("cover.jpg");
        let content = b"audio bytes for watcher folder art test";
        std::fs::write(&new_path, content).unwrap();
        std::fs::write(&new_cover, b"new image bytes").unwrap();

        let song = Song {
            path: Some(old_path.to_string_lossy().to_string()),
            title: Some("Watcher Art Track".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(content.len() as i64),
            art_automatic: Some(old_cover.to_string_lossy().to_string()),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();

        let (unmatched_removed, unmatched_added) = reconcile_watcher_batch(
            &conn,
            std::slice::from_ref(&old_path),
            std::slice::from_ref(&new_path),
        )
        .unwrap();
        assert!(unmatched_removed.is_empty());
        assert!(unmatched_added.is_empty());

        let (path, art_automatic): (String, Option<String>) = conn
            .query_row("SELECT path, art_automatic FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(path, new_path.to_string_lossy().to_string());
        assert!(art_automatic.is_some());
        let art_path = art_automatic.unwrap();
        assert!(
            art_path.starts_with(&new_dir.to_string_lossy().to_string()),
            "art_automatic must point to the new folder's cover image, got: {art_path}"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
