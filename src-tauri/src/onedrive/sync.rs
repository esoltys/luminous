//! Library state sync between PCs through Microsoft OneDrive AppFolder (#2825).
//!
//! Each device writes immutable gzipped change-log batches (`ops-*.json.gz`)
//! and periodic compacted snapshots (`snapshot-*.json.gz`) exclusively under its
//! own `sync/<device-id>/` folder, and pulls all other devices' folders on a
//! ~60s + startup poll. Corrupt or half-synced files are skipped and retried.

use crate::user_error::UserError;
#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use luminous_remote::onedrive::{BoxFuture, GraphClient, APP_FOLDER_SCOPE};
use luminous_sync::{
    cover_file_path, device_folder_path, is_valid_cover_filename, merge, ops_file_path,
    parse_sync_file_kind, plan_compaction, snapshot_file_path, DbVersion, DecodedEnvelope,
    DeviceId, LocalChange, MergeSession, RemoteSyncFile, SyncEnvelope, SyncEnvelopePayload,
    SyncError, SyncFileKind, SyncOp, SyncedState, DEFAULT_COMPACT_MAX_OPS_BYTES,
    DEFAULT_COMPACT_MAX_OPS_FILES, MAX_SYNC_COVER_BYTES, SYNC_COVERS_DIR, SYNC_ROOT_DIR,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

use crate::db::{run_blocking, Database};
use crate::onedrive::{format_graph_error, OneDriveManager};
use crate::sync;
use crate::sync::preferences::{repair_preferences, DeviceHistory};

const KEY_LAST_SYNC_AT: &str = "onedrive_sync_last_at";
const KEY_LAST_ERROR: &str = "onedrive_sync_last_error";
const KEY_REMOTE_BYTES: &str = "onedrive_sync_bytes_used";
const KEY_PREFERENCE_REPAIR: &str = "preference_repair_done";
const LOCAL_STATE_FILE: &str = "onedrive-sync-state.json.gz";
const PUSH_BATCH_LIMIT: usize = 500;
const STARTUP_DELAY: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_secs(60);
/// Number of queued local ops or pulled remote changes at which a scheduled
/// background sync promotes from quiet to showing a task toast (#3028).
const LARGE_SYNC_OP_THRESHOLD: usize = 50;

/// What initiated a OneDrive sync cycle (#3028).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncTrigger {
    /// User-initiated ("Sync now"): always shows the task toast.
    Manual,
    /// Background poll or automatic startup/post-sign-in sync: runs quietly
    /// unless the cycle performs an initial export, compaction, snapshot merge,
    /// or reaches `LARGE_SYNC_OP_THRESHOLD`.
    Scheduled,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveSyncStatus {
    pub enabled: bool,
    pub syncing: bool,
    #[serde(default)]
    pub show_notification: bool,
    pub paid_sync_active: bool,
    pub last_sync_at_epoch: Option<u64>,
    pub last_error: Option<String>,
    pub pending_ops_count: usize,
    pub remote_bytes_used: u64,
}

#[derive(Clone, Debug)]
pub struct RemoteFolderEntry {
    pub id: String,
    pub name: String,
    pub size: u64,
    /// When the item was last modified. It tells a changed file from one
    /// already merged.
    pub modified_marker: Option<String>,
    pub is_folder: bool,
}

/// Abstract AppFolder transport so production (`GraphClient`) and two-profile
/// convergence tests (`MockAppFolderStore`) share the exact sync coordinator.
pub trait SyncAppFolderStore: Send + Sync {
    fn list_children<'a>(
        &'a self,
        folder_path: &'a str,
    ) -> BoxFuture<'a, Result<Vec<RemoteFolderEntry>, String>>;

    fn upload_bytes<'a>(
        &'a self,
        item_path: &'a str,
        data: &'a [u8],
    ) -> BoxFuture<'a, Result<RemoteFolderEntry, String>>;

    fn download_bytes<'a>(&'a self, item_id: &'a str) -> BoxFuture<'a, Result<Vec<u8>, String>>;

    fn delete_item<'a>(&'a self, item_id: &'a str) -> BoxFuture<'a, Result<(), String>>;
}

struct GraphAppFolderStore<'a> {
    client: &'a GraphClient,
}

impl<'a> GraphAppFolderStore<'a> {
    fn new(client: &'a GraphClient) -> Self {
        Self { client }
    }
}

impl SyncAppFolderStore for GraphAppFolderStore<'_> {
    fn list_children<'b>(
        &'b self,
        folder_path: &'b str,
    ) -> BoxFuture<'b, Result<Vec<RemoteFolderEntry>, String>> {
        Box::pin(async move {
            let items = self
                .client
                .list_approot_children(folder_path)
                .await
                .map_err(|e| format_graph_error(&e))?;
            Ok(items
                .into_iter()
                .map(|item| RemoteFolderEntry {
                    id: item.id,
                    name: item.name,
                    size: item.size,
                    modified_marker: item.last_modified_date_time,
                    is_folder: item.folder.is_some(),
                })
                .collect())
        })
    }

    fn upload_bytes<'b>(
        &'b self,
        item_path: &'b str,
        data: &'b [u8],
    ) -> BoxFuture<'b, Result<RemoteFolderEntry, String>> {
        Box::pin(async move {
            let item = self
                .client
                .upload_approot_bytes(item_path, data)
                .await
                .map_err(|e| format_graph_error(&e))?;
            Ok(RemoteFolderEntry {
                id: item.id,
                name: item.name,
                size: item.size,
                modified_marker: item.last_modified_date_time,
                is_folder: item.folder.is_some(),
            })
        })
    }

    fn download_bytes<'b>(&'b self, item_id: &'b str) -> BoxFuture<'b, Result<Vec<u8>, String>> {
        Box::pin(async move {
            self.client
                .download_item(item_id)
                .await
                .map_err(|e| format_graph_error(&e))
        })
    }

    fn delete_item<'b>(&'b self, item_id: &'b str) -> BoxFuture<'b, Result<(), String>> {
        Box::pin(async move {
            self.client
                .delete_item(item_id)
                .await
                .map_err(|e| format_graph_error(&e))
        })
    }
}

/// Coordinates OneDrive AppFolder sync cycles, compaction, and status.
pub struct SyncCoordinator {
    busy: Arc<AtomicBool>,
    show_notification: Arc<AtomicBool>,
    sync_lock: Arc<Mutex<()>>,
    compact_max_ops_files: usize,
    compact_max_ops_bytes: u64,
    /// This build's database version; anything stamped above it is held.
    build: DbVersion,
}

impl Default for SyncCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncCoordinator {
    pub fn new() -> Self {
        Self {
            busy: Arc::new(AtomicBool::new(false)),
            show_notification: Arc::new(AtomicBool::new(false)),
            sync_lock: Arc::new(Mutex::new(())),
            compact_max_ops_files: DEFAULT_COMPACT_MAX_OPS_FILES,
            compact_max_ops_bytes: DEFAULT_COMPACT_MAX_OPS_BYTES,
            build: sync::BUILD,
        }
    }

    #[cfg(test)]
    fn with_compaction_thresholds(max_ops_files: usize, max_ops_bytes: u64) -> Self {
        Self {
            compact_max_ops_files: max_ops_files,
            compact_max_ops_bytes: max_ops_bytes,
            ..Self::new()
        }
    }

    /// The coordinator as another version of Luminous would run it.
    #[cfg(test)]
    fn with_build(self, build: DbVersion) -> Self {
        Self { build, ..self }
    }

    fn promote_notification(&self, app: Option<&AppHandle>, db: &Database) {
        if !self.show_notification.swap(true, Ordering::Relaxed) {
            if let Some(handle) = app {
                let _ = handle.emit("onedrive-sync-updated", self.status(db));
            }
        }
    }

    pub fn status(&self, db: &Database) -> OneDriveSyncStatus {
        let Ok(conn) = db.pool.get() else {
            return OneDriveSyncStatus {
                enabled: false,
                syncing: self.busy.load(Ordering::Relaxed),
                show_notification: self.show_notification.load(Ordering::Relaxed),
                paid_sync_active: false,
                last_sync_at_epoch: None,
                last_error: None,
                pending_ops_count: 0,
                remote_bytes_used: 0,
            };
        };
        read_status_on_conn(
            &conn,
            self.busy.load(Ordering::Relaxed),
            self.show_notification.load(Ordering::Relaxed),
        )
    }

    pub async fn set_enabled(
        &self,
        app: &AppHandle,
        db: &Arc<Database>,
        onedrive: &OneDriveManager,
        enabled: bool,
    ) -> Result<OneDriveSyncStatus, String> {
        if enabled {
            onedrive.ensure_scope(app, APP_FOLDER_SCOPE).await?;
        }

        let status = run_db(db, move |conn| {
            sync::set_onedrive_sync_enabled(conn, enabled)?;
            if enabled {
                let _ = crate::ui_preferences::enable_background_sync_key_hashing(conn);
            }
            let _ = sync::delete_meta(conn, KEY_LAST_ERROR);
            Ok(read_status_on_conn(conn, false, false))
        })
        .await?;

        let _ = app.emit("onedrive-sync-updated", &status);
        Ok(status)
    }

    pub async fn sync_now(
        &self,
        app: Option<&AppHandle>,
        db: &Arc<Database>,
        onedrive: &OneDriveManager,
        app_data_dir: &Path,
        trigger: SyncTrigger,
    ) -> Result<OneDriveSyncStatus, String> {
        require_writable(db)?;
        if !onedrive.status().signed_in {
            return Err(UserError::OneDriveSignInRequired.into());
        }
        if !onedrive.has_scope(APP_FOLDER_SCOPE) {
            match app {
                Some(handle) => {
                    onedrive.ensure_scope(handle, APP_FOLDER_SCOPE).await?;
                }
                None => {
                    return Err(UserError::OneDrivePermissionRequired.into());
                }
            }
        }
        let store = GraphAppFolderStore::new(onedrive.graph());
        self.run_sync_with_store_and_trigger(app, db, &store, app_data_dir, trigger)
            .await
    }

    /// Executes one full push → pull → compact cycle against `store`.
    #[cfg(test)]
    async fn run_sync_with_store<S: SyncAppFolderStore>(
        &self,
        app: Option<&AppHandle>,
        db: &Arc<Database>,
        store: &S,
        app_data_dir: &Path,
    ) -> Result<OneDriveSyncStatus, String> {
        self.run_sync_with_store_and_trigger(app, db, store, app_data_dir, SyncTrigger::Scheduled)
            .await
    }

    /// Executes one full push → pull → compact cycle with an explicit trigger.
    async fn run_sync_with_store_and_trigger<S: SyncAppFolderStore>(
        &self,
        app: Option<&AppHandle>,
        db: &Arc<Database>,
        store: &S,
        app_data_dir: &Path,
        trigger: SyncTrigger,
    ) -> Result<OneDriveSyncStatus, String> {
        require_writable(db)?;
        let _guard = self.sync_lock.lock().await;
        let initial_notify = trigger == SyncTrigger::Manual;
        self.show_notification
            .store(initial_notify, Ordering::Relaxed);
        self.busy.store(true, Ordering::Relaxed);
        if let Some(handle) = app {
            let _ = handle.emit("onedrive-sync-updated", self.status(db));
        }

        let res = self.run_sync_inner(app, db, store, app_data_dir).await;

        // Clear the live flag before emitting so concurrent `status()` reads see
        // `false`, while the terminal event reports whether this cycle announced.
        let announced = self.show_notification.swap(false, Ordering::Relaxed);
        self.busy.store(false, Ordering::Relaxed);
        match res {
            Ok(()) => {
                let mut status = self.status(db);
                status.show_notification = announced;
                if let Some(handle) = app {
                    let _ = handle.emit("onedrive-sync-updated", &status);
                }
                Ok(status)
            }
            Err(err) => {
                let msg = err.clone();
                let _ = run_blocking(db, move |conn| {
                    let _ = sync::set_meta(conn, KEY_LAST_ERROR, &msg);
                    Ok(())
                })
                .await;
                if let Some(handle) = app {
                    let mut status = self.status(db);
                    status.show_notification = announced;
                    let _ = handle.emit("onedrive-sync-updated", &status);
                }
                Err(err)
            }
        }
    }

    async fn run_sync_inner<S: SyncAppFolderStore>(
        &self,
        app: Option<&AppHandle>,
        db: &Arc<Database>,
        store: &S,
        app_data_dir: &Path,
    ) -> Result<(), String> {
        let (enabled, paid_active, device_id) = run_db(db, |conn| {
            let enabled = sync::is_onedrive_sync_enabled(conn);
            let paid = sync::is_paid_sync_enabled(conn);
            let dev = sync::device_id(conn)?;
            Ok((enabled, paid, dev))
        })
        .await?;

        if !enabled || paid_active {
            return Ok(());
        }

        // Ensure initial library export has queued existing local data into sync_pending_ops.
        let export_done = run_db(db, sync::export::is_initial_export_completed).await?;
        if !export_done {
            self.promote_notification(app, db);
            sync::export::export_initial_state(
                db.clone(),
                sync::export::DEFAULT_BATCH_SIZE,
                |_| {},
            )
            .await
            .map_err(|e| format!("Initial sync export failed: {e}"))?;
        }

        SyncCycle::open(self, app, db, store, app_data_dir, device_id)
            .await
            .run()
            .await
    }

    /// Forgets the last failure, telling the UI.
    pub fn clear_last_error(&self, app: &AppHandle, db: &Database) {
        if let Ok(conn) = db.pool.get() {
            let _ = sync::delete_meta(&conn, KEY_LAST_ERROR);
            let status = read_status_on_conn(&conn, false, false);
            let _ = app.emit("onedrive-sync-updated", &status);
        }
    }
}

/// One push → pull → compact pass over the sync folder.
struct SyncCycle<'a, S> {
    coordinator: &'a SyncCoordinator,
    app: Option<&'a AppHandle>,
    db: &'a Arc<Database>,
    store: &'a S,
    device_id: DeviceId,
    state_path: PathBuf,
    covers_dir: PathBuf,
    /// What this PC knows of the synced state, merged into as the cycle goes.
    session: MergeSession,
    /// `sync/covers/`, listed once so upload, byte accounting and download
    /// reuse it.
    /// `None` when the listing failed: no covers move this cycle, and the
    /// storage used figure isn't complete.
    remote_covers: Option<HashMap<String, RemoteFolderEntry>>,
    total_remote_bytes: u64,
}

/// One device's folder under the sync root, with everything in it.
struct DeviceFolder {
    name: String,
    path: String,
    files: Vec<RemoteFolderEntry>,
}

/// Lists every device's folder, and the size of the files loose in the sync root.
async fn list_device_folders<S: SyncAppFolderStore>(
    store: &S,
) -> Result<(u64, Vec<DeviceFolder>), String> {
    let mut loose_bytes = 0u64;
    let mut folders = Vec::new();
    for entry in store.list_children(SYNC_ROOT_DIR).await? {
        if !entry.is_folder {
            loose_bytes = loose_bytes.saturating_add(entry.size);
            continue;
        }
        let path = format!("{SYNC_ROOT_DIR}/{}", entry.name);
        if path == SYNC_COVERS_DIR {
            continue;
        }
        let files = store.list_children(&path).await?;
        folders.push(DeviceFolder {
            name: entry.name,
            path,
            files,
        });
    }
    Ok((loose_bytes, folders))
}

/// What pulling the other devices' folders found.
#[derive(Default)]
struct Pulled {
    files: Vec<PulledFile>,
    /// Some files wait for a newer build.
    holding_files: bool,
    download_failed: bool,
    saw_snapshot: bool,
}

impl<'a, S: SyncAppFolderStore> SyncCycle<'a, S> {
    async fn open(
        coordinator: &'a SyncCoordinator,
        app: Option<&'a AppHandle>,
        db: &'a Arc<Database>,
        store: &'a S,
        app_data_dir: &Path,
        device_id: DeviceId,
    ) -> Self {
        let state_path = app_data_dir.join(LOCAL_STATE_FILE);
        let state = load_local_state(&state_path, coordinator.build);
        let mut total_remote_bytes = 0u64;
        let remote_covers = match store.list_children(SYNC_COVERS_DIR).await {
            Ok(entries) => Some(
                entries
                    .into_iter()
                    .filter(|e| !e.is_folder)
                    .map(|e| {
                        total_remote_bytes = total_remote_bytes.saturating_add(e.size);
                        (e.name.clone(), e)
                    })
                    .collect(),
            ),
            Err(e) => {
                log::warn!("OneDrive sync failed to list synced covers: {e}");
                None
            }
        };
        Self {
            coordinator,
            app,
            db,
            store,
            device_id,
            state_path,
            covers_dir: app_data_dir.join("covers"),
            session: MergeSession::new(state, coordinator.build),
            remote_covers,
            total_remote_bytes,
        }
    }

    async fn run(mut self) -> Result<(), String> {
        let db = self.db;
        self.upload_missing_covers().await;
        self.push_pending_ops().await?;
        let backfills = run_db(db, sync::export::PendingBackfills::capture_before_pull).await?;
        let pulled = self.pull_remote_devices().await?;

        // Nothing pulled is saved or marked seen until its changes are in the
        // library, so a cycle that fails part-way pulls it all again.
        let mut changes = self.session.take_changes();
        let downloaded = self.download_missing_covers(&changes).await;
        let retries = self
            .session
            .state()
            .cover_retry_changes(&changes, &downloaded);
        changes.extend(retries);

        let state = self.session.state();
        if pulled.saw_snapshot && !state.sync_key_hints.is_empty() {
            let hints = state.sync_key_hints.clone();
            run_db(db, move |conn| {
                crate::sync_key::store_sync_key_hints(conn, &hints)?;
                Ok(())
            })
            .await?;
        }
        // Before the changes land, so an edit made on top of one is stamped later.
        if let Some(seen) = state.max_hlc() {
            run_db(db, move |conn| sync::observe_clock(conn, &seen)).await?;
        }
        if !changes.is_empty() {
            sync::apply::apply_changes_batched(
                db,
                self.app,
                changes,
                crate::sync::apply::ApplyOptions {
                    covers_dir: Some(self.covers_dir.clone()),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| format!("Failed to apply remote sync changes: {e}"))?;
        }
        save_local_state(
            &self.state_path,
            &self.device_id,
            now_epoch_ms(),
            self.session.state(),
        )?;
        let files = pulled.files;
        run_db(db, move |conn| mark_files_seen(conn, &files)).await?;

        // Only once every remote change is in, held ones included: publishing
        // first would bring back a list another PC has deleted, or undo its
        // newer edits. A damaged file doesn't defer this, as it may never be
        // readable.
        if pulled.holding_files || self.session.state().is_holding(self.coordinator.build) {
            log::debug!("OneDrive sync is holding changes until Luminous is updated");
        } else if pulled.download_failed {
            log::debug!("OneDrive sync deferred publishing: a file could not be downloaded");
        } else {
            self.repair_overwritten_preferences().await?;
            let remote = self.session.state().clone();
            run_db(db, move |conn| backfills.publish_after_pull(conn, &remote)).await?;
        }
        self.push_pending_ops().await?;
        self.compact_own_folder().await?;

        let now_secs = now_epoch_secs();
        let total_remote_bytes = self.remote_covers.map(|_| self.total_remote_bytes);
        run_db(db, move |conn| {
            let _ = sync::set_meta(conn, KEY_LAST_SYNC_AT, &now_secs.to_string());
            if let Some(bytes) = total_remote_bytes {
                let _ = sync::set_meta(conn, KEY_REMOTE_BYTES, &bytes.to_string());
            }
            let _ = sync::delete_meta(conn, KEY_LAST_ERROR);
            Ok(())
        })
        .await
    }

    fn promote_notification(&self) {
        self.coordinator.promote_notification(self.app, self.db);
    }

    /// Merges what the other devices' folders hold that this PC hasn't merged.
    async fn pull_remote_devices(&mut self) -> Result<Pulled, String> {
        let store = self.store;
        let build = self.coordinator.build;
        let own_folder = device_folder_path(&self.device_id).map_err(|e| e.to_string())?;
        let seen = run_db(self.db, |conn| Ok(seen_files(conn)?)).await?;
        let mut pulled = Pulled::default();

        let (loose_bytes, folders) = list_device_folders(store).await?;
        self.total_remote_bytes = self.total_remote_bytes.saturating_add(loose_bytes);
        for DeviceFolder { name, path, files } in folders {
            for f in &files {
                self.total_remote_bytes = self.total_remote_bytes.saturating_add(f.size);
            }
            if path == own_folder {
                continue;
            }

            let mut parsed: Vec<(bool, u64, RemoteFolderEntry)> = files
                .into_iter()
                .filter(|f| !f.is_folder)
                .filter_map(|f| match parse_sync_file_kind(&f.name)? {
                    SyncFileKind::Snapshot { timestamp_ms } => Some((false, timestamp_ms, f)),
                    SyncFileKind::Ops { timestamp_ms } => Some((true, timestamp_ms, f)),
                })
                .collect();
            // Apply snapshots before ops, oldest-to-newest within each tier.
            parsed.sort_by_key(|(is_ops, ts, _)| (*is_ops, *ts));

            // A device's ops add to its snapshot's counters, which merge with
            // `max`: ops merged without the snapshot would be swallowed once it
            // is read. So once a file is held for a newer build the rest wait,
            // and while the newest snapshot can't be read the ops do. The
            // device's next compaction replaces a snapshot that never can be.
            let mut holding_device = false;
            let mut snapshot_unread = false;
            for (is_ops, _, file) in parsed {
                let modified_marker = file
                    .modified_marker
                    .clone()
                    .unwrap_or_else(|| file.size.to_string());
                let seen_marker = seen.get(&(name.clone(), file.name.clone()));
                match file_state(seen_marker, &modified_marker, build) {
                    FileState::Merged => {
                        // A later snapshot covers an earlier one that failed.
                        if !is_ops {
                            snapshot_unread = false;
                        }
                        continue;
                    }
                    FileState::Held => holding_device = true,
                    FileState::New => {}
                }
                if holding_device || (is_ops && snapshot_unread) {
                    continue;
                }

                let fetched = fetch_sync_file(store, &file.id, build).await;
                if !is_ops {
                    snapshot_unread = !matches!(fetched, FetchedFile::Read(_));
                }
                let decoded = match fetched {
                    FetchedFile::Read(decoded) => *decoded,
                    FetchedFile::NeedsNewerBuild => {
                        log::info!(
                            "OneDrive sync holding {} until Luminous is updated",
                            file.name
                        );
                        holding_device = true;
                        pulled.files.push(PulledFile {
                            device: name.clone(),
                            name: file.name,
                            modified_marker,
                            held_by: Some(build),
                        });
                        continue;
                    }
                    FetchedFile::Unavailable(e) => {
                        log::warn!("OneDrive sync skipping unreadable file {}: {e}", file.name);
                        pulled.download_failed = true;
                        continue;
                    }
                    FetchedFile::Damaged(e) => {
                        log::warn!(
                            "OneDrive sync skipping corrupt/half-synced file {}: {e}",
                            file.name
                        );
                        continue;
                    }
                };

                match decoded.payload {
                    SyncEnvelopePayload::Ops { ops } => {
                        self.session.merge_ops(&ops);
                    }
                    SyncEnvelopePayload::Snapshot { state } => {
                        pulled.saw_snapshot = true;
                        self.promote_notification();
                        self.session
                            .merge_snapshot(&state, &decoded.header.device_id)
                            .map_err(|e| e.to_string())?;
                    }
                }
                if self.session.changes().len() >= LARGE_SYNC_OP_THRESHOLD {
                    self.promote_notification();
                }

                pulled.files.push(PulledFile {
                    device: name.clone(),
                    name: file.name,
                    modified_marker,
                    held_by: None,
                });
            }
            pulled.holding_files |= holding_device;
        }
        Ok(pulled)
    }

    /// Uploads queued local ops to this PC's own folder, promoting the cycle's
    /// notification if the total ops pushed reaches `LARGE_SYNC_OP_THRESHOLD`.
    async fn push_pending_ops(&mut self) -> Result<(), String> {
        let db = self.db;
        let mut pushed = 0usize;
        loop {
            let batch = run_db(db, |conn| sync::pending_ops(conn, PUSH_BATCH_LIMIT)).await?;
            if batch.is_empty() {
                break;
            }
            pushed = pushed.saturating_add(batch.len());
            if pushed >= LARGE_SYNC_OP_THRESHOLD {
                self.promote_notification();
            }
            let max_seq = batch.last().map(|(seq, _)| *seq).unwrap_or(0);
            let ops: Vec<SyncOp> = batch.into_iter().map(|(_, op)| op).collect();
            let now_ms = now_epoch_ms();
            let batch_id = uuid::Uuid::new_v4().simple().to_string();
            let path =
                ops_file_path(&self.device_id, now_ms, &batch_id).map_err(|e| e.to_string())?;
            let bytes = SyncEnvelope::encode_ops(&self.device_id, now_ms, &ops)
                .map_err(|e| e.to_string())?;

            self.store.upload_bytes(&path, &bytes).await?;

            // Uploaded in queue order, which is clock order.
            self.session.merge_uploaded(&ops);
            save_local_state(
                &self.state_path,
                &self.device_id,
                now_ms,
                self.session.state(),
            )?;

            run_db(db, move |conn| {
                sync::clear_pending_through(conn, max_seq)?;
                Ok(())
            })
            .await?;
        }
        Ok(())
    }

    /// Replaces this PC's own folder with one snapshot once it outgrows its
    /// budget.
    async fn compact_own_folder(&mut self) -> Result<(), String> {
        let own_folder = device_folder_path(&self.device_id).map_err(|e| e.to_string())?;
        let own_files: Vec<RemoteSyncFile> = self
            .store
            .list_children(&own_folder)
            .await?
            .into_iter()
            .filter(|f| !f.is_folder)
            .map(|f| RemoteSyncFile {
                item_id: f.id,
                name: f.name,
                size_bytes: f.size,
            })
            .collect();

        let Some(plan) = plan_compaction(
            &own_files,
            self.coordinator.compact_max_ops_files,
            self.coordinator.compact_max_ops_bytes,
        ) else {
            return Ok(());
        };
        self.promote_notification();
        let now_ms = now_epoch_ms();
        let snap_path = snapshot_file_path(&self.device_id, now_ms).map_err(|e| e.to_string())?;
        let state = self.session.state();
        let mut compacted_state = state.to_published_snapshot(&self.device_id);
        let referenced_aud = state.referenced_audio_keys();
        compacted_state.sync_key_hints = run_db(self.db, move |conn| {
            crate::sync_key::collect_sync_key_hints(conn, &referenced_aud)
                .map_err(|e| anyhow::anyhow!("Failed to collect sync_key_hints: {e}"))
        })
        .await?;
        let snap_bytes = SyncEnvelope::encode_snapshot(&self.device_id, now_ms, &compacted_state)
            .map_err(|e| e.to_string())?;
        let snap_entry = self.store.upload_bytes(&snap_path, &snap_bytes).await?;

        for old_id in plan.delete_item_ids {
            if let Err(e) = self.store.delete_item(&old_id).await {
                log::warn!("OneDrive sync compaction delete failed for {old_id}: {e}");
            }
        }
        self.total_remote_bytes = self
            .total_remote_bytes
            .saturating_sub(plan.superseded_total_bytes)
            .saturating_add(snap_entry.size);
        Ok(())
    }

    /// Once per install, puts back preferences that a new PC's first sync replaced
    /// with its defaults (#2979), and queues them for every other PC. While a file
    /// can't be downloaded the repair stays due, without holding up the sync.
    async fn repair_overwritten_preferences(&self) -> Result<(), String> {
        let (db, store) = (self.db, self.store);
        let done = run_db(db, |conn| {
            Ok(sync::get_meta(conn, KEY_PREFERENCE_REPAIR)?.is_some())
        })
        .await?;
        if done {
            return Ok(());
        }

        let build = self.coordinator.build;
        let mut devices = Vec::new();
        let mut download_failed = false;
        for folder in list_device_folders(store).await?.1 {
            let mut history = DeviceHistory::default();
            for file in folder.files {
                if file.is_folder || parse_sync_file_kind(&file.name).is_none() {
                    continue;
                }
                let skipped = match fetch_sync_file(store, &file.id, build).await {
                    FetchedFile::Read(decoded) => {
                        match decoded.payload {
                            SyncEnvelopePayload::Ops { ops } => history
                                .ops
                                .extend(ops.into_iter().map(|op| op.interpreted_for(build))),
                            SyncEnvelopePayload::Snapshot { state } => {
                                history.snapshots.push(*state)
                            }
                        }
                        continue;
                    }
                    FetchedFile::Unavailable(e) => {
                        download_failed = true;
                        e
                    }
                    FetchedFile::NeedsNewerBuild => SyncError::NeedsNewerBuild.to_string(),
                    FetchedFile::Damaged(e) => e.to_string(),
                };
                log::warn!("Preference repair skipping {}: {skipped}", file.name);
                history.incomplete = true;
            }
            devices.push(history);
        }

        let changes = repair_preferences(&devices);
        if !changes.is_empty() {
            log::info!(
                "Restoring {} preference(s) overwritten by a new PC",
                changes.len()
            );
            sync::apply::apply_changes_batched(db, self.app, changes.clone(), Default::default())
                .await
                .map_err(|e| format!("Failed to restore synced preferences: {e}"))?;
        }
        run_db(db, move |conn| {
            for change in changes {
                sync::record(conn, change)?;
            }
            if !download_failed {
                sync::set_meta(conn, KEY_PREFERENCE_REPAIR, "1")?;
            }
            Ok(())
        })
        .await
    }
}

impl<S: SyncAppFolderStore> SyncCycle<'_, S> {
    /// Uploads any locally referenced album, artist, playlist or radio station
    /// custom covers that are not yet present in `remote_covers`. Best-effort per
    /// file so a single oversized or transient cover error never blocks library sync.
    async fn upload_missing_covers(&mut self) {
        let Some(remote_covers) = self.remote_covers.as_mut() else {
            return;
        };
        let (store, covers_dir) = (self.store, self.covers_dir.as_path());
        let local_names = match run_db(self.db, crate::custom_cover::synced_filenames).await {
            Ok(names) if !names.is_empty() => names,
            Ok(_) => return,
            Err(e) => {
                log::warn!("OneDrive sync failed to list local custom covers: {e}");
                return;
            }
        };

        let mut names: Vec<String> = local_names.into_iter().collect();
        names.sort();
        for name in names {
            if remote_covers.contains_key(&name) {
                continue;
            }
            let Ok(remote_path) = cover_file_path(&name) else {
                continue;
            };
            let local_path = covers_dir.join(&name);
            let Ok(meta) = std::fs::metadata(&local_path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            if meta.len() > MAX_SYNC_COVER_BYTES {
                log::warn!(
                    "OneDrive sync skipping oversized custom cover {} ({} bytes > {} limit)",
                    name,
                    meta.len(),
                    MAX_SYNC_COVER_BYTES
                );
                continue;
            }
            let Ok(bytes) = std::fs::read(&local_path) else {
                continue;
            };
            match store.upload_bytes(&remote_path, &bytes).await {
                Ok(entry) => {
                    self.total_remote_bytes = self.total_remote_bytes.saturating_add(entry.size);
                    remote_covers.insert(name, entry);
                }
                Err(e) => log::warn!("OneDrive sync failed to upload custom cover {name}: {e}"),
            }
        }
    }

    /// Downloads the custom covers that `changes` or the synced state refer to and
    /// this PC lacks, returning the filenames newly written to disk.
    async fn download_missing_covers(&self, changes: &[LocalChange]) -> BTreeSet<String> {
        let Some(remote_covers) = &self.remote_covers else {
            return BTreeSet::new();
        };
        let (store, covers_dir) = (self.store, self.covers_dir.as_path());
        let mut wanted = self.session.state().referenced_cover_hashes();
        wanted.extend(
            changes
                .iter()
                .flat_map(LocalChange::referenced_cover_hashes)
                .map(str::to_string),
        );
        wanted.retain(|name| is_valid_cover_filename(name) && !covers_dir.join(name).is_file());

        if wanted.is_empty() {
            return BTreeSet::new();
        }

        let mut downloaded = BTreeSet::new();
        for name in wanted {
            let Some(entry) = remote_covers.get(&name) else {
                continue;
            };
            if entry.size > MAX_SYNC_COVER_BYTES {
                log::warn!(
                    "OneDrive sync skipping oversized remote cover {} ({} bytes > {} limit)",
                    name,
                    entry.size,
                    MAX_SYNC_COVER_BYTES
                );
                continue;
            }
            let bytes = match store.download_bytes(&entry.id).await {
                Ok(b) => b,
                Err(e) => {
                    log::warn!("OneDrive sync failed to download custom cover {name}: {e}");
                    continue;
                }
            };
            if bytes.len() as u64 > MAX_SYNC_COVER_BYTES {
                log::warn!(
                    "OneDrive sync rejecting downloaded cover {} ({} bytes > {} limit)",
                    name,
                    bytes.len(),
                    MAX_SYNC_COVER_BYTES
                );
                continue;
            }
            if std::fs::create_dir_all(covers_dir).is_err() {
                continue;
            }
            let dest = covers_dir.join(&name);
            let tmp = covers_dir.join(format!(".{name}.tmp"));
            if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &dest).is_ok() {
                downloaded.insert(name);
            } else {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        downloaded
    }
}

/// Sync writes on both sides, so a library this build may only read (#3010)
/// takes no part in it.
fn require_writable(db: &Database) -> Result<(), String> {
    if db.access.is_full() {
        Ok(())
    } else {
        Err(UserError::LibraryNeedsUpdate.into())
    }
}

/// Whether the background loop may sync, going by the stored settings.
fn should_poll(conn: &Connection) -> bool {
    crate::network_policy::is_online_enabled(conn)
        && sync::is_onedrive_sync_enabled(conn)
        && !sync::is_paid_sync_enabled(conn)
}

/// Spawns the startup + 60-second background OneDrive sync polling loop.
pub fn spawn_scheduler(
    app: AppHandle,
    db: Arc<Database>,
    onedrive: Arc<OneDriveManager>,
    coordinator: Arc<SyncCoordinator>,
) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        loop {
            let should_run = onedrive.status().signed_in
                && onedrive.has_scope(APP_FOLDER_SCOPE)
                && db.pool.get().ok().is_some_and(|c| should_poll(&c));

            if should_run {
                let app_dir = crate::paths::resolve_app_data_dir(&app);
                if let Err(e) = coordinator
                    .sync_now(Some(&app), &db, &onedrive, &app_dir, SyncTrigger::Scheduled)
                    .await
                {
                    log::warn!("Scheduled OneDrive sync failed: {e}");
                }
            }

            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });
}

async fn run_db<T, F>(db: &Arc<Database>, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&Connection) -> anyhow::Result<T> + Send + 'static,
{
    run_blocking(db, f).await.map_err(|e| e.to_string())
}

pub(crate) fn read_status_on_conn(
    conn: &Connection,
    syncing: bool,
    show_notification: bool,
) -> OneDriveSyncStatus {
    let enabled = sync::is_onedrive_sync_enabled(conn);
    let paid_sync_active = sync::is_paid_sync_enabled(conn);
    let last_sync_at_epoch = sync::get_meta(conn, KEY_LAST_SYNC_AT)
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok());
    let last_error = sync::get_meta(conn, KEY_LAST_ERROR)
        .ok()
        .flatten()
        .filter(|s| !s.is_empty());
    let pending_ops_count = sync::pending_count(conn).unwrap_or(0);
    let remote_bytes_used = sync::get_meta(conn, KEY_REMOTE_BYTES)
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    OneDriveSyncStatus {
        enabled,
        syncing,
        show_notification,
        paid_sync_active,
        last_sync_at_epoch,
        last_error,
        pending_ops_count,
        remote_bytes_used,
    }
}

/// What became of one remote sync file.
enum FetchedFile {
    Read(Box<DecodedEnvelope>),
    NeedsNewerBuild,
    /// The download failed, so a later cycle may well succeed.
    Unavailable(String),
    /// The bytes arrived but don't decode.
    Damaged(SyncError),
}

async fn fetch_sync_file<S: SyncAppFolderStore>(
    store: &S,
    item_id: &str,
    build: DbVersion,
) -> FetchedFile {
    let raw = match store.download_bytes(item_id).await {
        Ok(bytes) => bytes,
        Err(e) => return FetchedFile::Unavailable(e),
    };
    match SyncEnvelope::decode(&raw, build) {
        Ok(decoded) => FetchedFile::Read(Box::new(decoded)),
        Err(SyncError::NeedsNewerBuild) => FetchedFile::NeedsNewerBuild,
        Err(e) => FetchedFile::Damaged(e),
    }
}

/// A remote file this cycle dealt with, to remember in
/// `sync_onedrive_seen_files`.
struct PulledFile {
    device: String,
    name: String,
    modified_marker: String,
    /// The build that had to leave the file for a later version; `None` once
    /// merged.
    held_by: Option<DbVersion>,
}

enum FileState {
    New,
    Merged,
    /// Found unreadable by this same build, so not worth downloading again.
    Held,
}

/// Stored in place of the marker for a file `build` had to leave. It matches no
/// marker and no other build, so the file counts as new again after an update.
fn held_marker(modified_marker: &str, build: DbVersion) -> String {
    format!("held:{build}:{modified_marker}")
}

fn file_state(seen: Option<&String>, modified_marker: &str, build: DbVersion) -> FileState {
    match seen {
        Some(seen) if seen == modified_marker => FileState::Merged,
        Some(seen) if *seen == held_marker(modified_marker, build) => FileState::Held,
        _ => FileState::New,
    }
}

/// Every remote file already dealt with, keyed by device folder and file name.
fn seen_files(conn: &Connection) -> rusqlite::Result<HashMap<(String, String), String>> {
    conn.prepare("SELECT device_id, file_name, etag FROM sync_onedrive_seen_files")?
        .query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?
        .collect()
}

fn mark_files_seen(conn: &Connection, files: &[PulledFile]) -> anyhow::Result<()> {
    let now = now_epoch_secs() as i64;
    let tx = conn.unchecked_transaction()?;
    for file in files {
        let marker = match file.held_by {
            Some(build) => held_marker(&file.modified_marker, build),
            None => file.modified_marker.clone(),
        };
        tx.execute(
            "INSERT INTO sync_onedrive_seen_files (device_id, file_name, etag, seen_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(device_id, file_name) DO UPDATE SET etag = excluded.etag, seen_at = excluded.seen_at",
            params![file.device, file.name, marker, now],
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn load_local_state(path: &Path, build: DbVersion) -> SyncedState {
    let Ok(bytes) = std::fs::read(path) else {
        return SyncedState::default();
    };
    match SyncEnvelope::decode(&bytes, build) {
        Ok(decoded) => match decoded.payload {
            SyncEnvelopePayload::Snapshot { state } => *state,
            SyncEnvelopePayload::Ops { ops } => merge(&SyncedState::default(), &ops, build).state,
        },
        Err(e) => {
            log::warn!("Ignoring unreadable local OneDrive sync state cache: {e}");
            SyncedState::default()
        }
    }
}

fn save_local_state(
    path: &Path,
    device_id: &DeviceId,
    now_ms: u64,
    state: &SyncedState,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create state dir: {e}"))?;
    }
    let bytes =
        SyncEnvelope::encode_snapshot(device_id, now_ms, state).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Failed to write sync state tmp: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Failed to commit sync state file: {e}"))?;
    Ok(())
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats;
    use luminous_sync::LocalChange;
    use std::collections::HashSet;

    #[derive(Default)]
    struct MockAppFolderStore {
        files: parking_lot::Mutex<BTreeMap<String, Vec<u8>>>,
        failing_downloads: parking_lot::Mutex<HashSet<String>>,
        failing_listings: parking_lot::Mutex<HashSet<String>>,
    }

    impl MockAppFolderStore {
        fn insert_raw(&self, path: &str, data: Vec<u8>) {
            self.files.lock().insert(path.to_string(), data);
        }

        fn list_all_paths(&self) -> Vec<String> {
            self.files.lock().keys().cloned().collect()
        }

        /// The one file whose name starts with `prefix`.
        fn path_of(&self, prefix: &str) -> String {
            let mut found = self.list_all_paths();
            found.retain(|p| p.rsplit('/').next().unwrap().starts_with(prefix));
            assert_eq!(found.len(), 1, "{prefix}: {found:?}");
            found.remove(0)
        }

        fn fail_next_listing(&self, folder: &str) {
            self.failing_listings.lock().insert(folder.to_string());
        }

        fn fail_next_download(&self, path: &str) {
            self.failing_downloads.lock().insert(path.to_string());
        }
    }

    impl SyncAppFolderStore for MockAppFolderStore {
        fn list_children<'a>(
            &'a self,
            folder_path: &'a str,
        ) -> BoxFuture<'a, Result<Vec<RemoteFolderEntry>, String>> {
            Box::pin(async move {
                if self.failing_listings.lock().remove(folder_path) {
                    return Err("connection reset".to_string());
                }
                let prefix = format!("{}/", folder_path.trim_matches('/'));
                let guard = self.files.lock();
                let mut folders = std::collections::BTreeSet::new();
                let mut out = Vec::new();
                for (path, data) in guard.iter() {
                    if let Some(rest) = path.strip_prefix(&prefix) {
                        if let Some((dir, _)) = rest.split_once('/') {
                            if folders.insert(dir.to_string()) {
                                out.push(RemoteFolderEntry {
                                    id: format!("{prefix}{dir}"),
                                    name: dir.to_string(),
                                    size: 0,
                                    modified_marker: None,
                                    is_folder: true,
                                });
                            }
                        } else {
                            out.push(RemoteFolderEntry {
                                id: path.clone(),
                                name: rest.to_string(),
                                size: data.len() as u64,
                                modified_marker: Some(format!("len:{}", data.len())),
                                is_folder: false,
                            });
                        }
                    }
                }
                Ok(out)
            })
        }

        fn upload_bytes<'a>(
            &'a self,
            item_path: &'a str,
            data: &'a [u8],
        ) -> BoxFuture<'a, Result<RemoteFolderEntry, String>> {
            Box::pin(async move {
                let norm = item_path.trim_matches('/').to_string();
                let name = norm.rsplit('/').next().unwrap_or(&norm).to_string();
                self.files.lock().insert(norm.clone(), data.to_vec());
                Ok(RemoteFolderEntry {
                    id: norm,
                    name,
                    size: data.len() as u64,
                    modified_marker: Some(format!("len:{}", data.len())),
                    is_folder: false,
                })
            })
        }

        fn download_bytes<'a>(
            &'a self,
            item_id: &'a str,
        ) -> BoxFuture<'a, Result<Vec<u8>, String>> {
            Box::pin(async move {
                if self.failing_downloads.lock().remove(item_id) {
                    return Err("connection reset".to_string());
                }
                self.files
                    .lock()
                    .get(item_id)
                    .cloned()
                    .ok_or_else(|| format!("missing mock item {item_id}"))
            })
        }

        fn delete_item<'a>(&'a self, item_id: &'a str) -> BoxFuture<'a, Result<(), String>> {
            Box::pin(async move {
                self.files.lock().remove(item_id);
                Ok(())
            })
        }
    }

    fn seed_profile_with_song(dir: &Path, name: &str, sync_key: &str) -> (Arc<Database>, i64) {
        let db = Arc::new(Database::new(dir.join(format!("{name}.db"))).unwrap());
        let conn = db.pool.get().unwrap();
        let path = format!("/music/{name}/track.flac");
        conn.execute(
            "INSERT INTO songs (path, title, artist, album_artist, album, sync_key, source, unavailable)
             VALUES (?1, 'Track One', 'Artist A', 'Artist A', 'Album A', ?2, ?3, 0)",
            params![path, sync_key, crate::models::SongSource::LocalFile as i32],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();
        sync::set_onedrive_sync_enabled(&conn, true).unwrap();
        sync::set_meta(&conn, "initial_export_completed", "1").unwrap();
        (db, song_id)
    }

    /// A profile as first launch leaves it, with sync just switched on.
    fn seed_joining_profile(dir: &Path, name: &str, chosen: Option<&str>) -> Arc<Database> {
        let db = Arc::new(Database::new(dir.join(format!("{name}.db"))).unwrap());
        let conn = db.pool.get().unwrap();
        crate::pins::init_default_pins(&conn).unwrap();
        for (key, value) in [
            ("detected_language", "en-US"),
            ("language_tags", "1"),
            ("welcome_seen", "true"),
        ] {
            sync::persist_and_record_setting(&conn, key, value).unwrap();
        }
        if let Some(language) = chosen {
            sync::persist_and_record_setting(&conn, "language", language).unwrap();
        }
        sync::set_onedrive_sync_enabled(&conn, true).unwrap();
        db
    }

    async fn sync_profile(db: &Arc<Database>, store: &MockAppFolderStore, dir: &Path) {
        SyncCoordinator::new()
            .run_sync_with_store(None, db, store, dir)
            .await
            .unwrap();
    }

    fn preferences(db: &Database) -> (String, bool, Vec<(String, String)>) {
        let conn = db.pool.get().unwrap();
        let language = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'language'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let loudness = crate::loudness::settings_on(&conn).unwrap().enabled;
        (language, loudness, crate::pins::pinned_refs(&conn).unwrap())
    }

    fn turn_loudness_on(db: &Database) {
        let settings = crate::models::LoudnessSettings {
            enabled: true,
            ..Default::default()
        };
        crate::loudness::save_settings(db, &settings).unwrap();
    }

    #[tokio::test]
    async fn a_new_pc_takes_the_synced_preferences_instead_of_replacing_them() {
        let tmp = tempfile::tempdir().unwrap();
        let db_a = seed_joining_profile(tmp.path(), "pc_a", Some("en-CA"));
        turn_loudness_on(&db_a);
        crate::pins::unpin(&db_a.pool.get().unwrap(), "auto_playlist", "favourites").unwrap();
        let db_b = seed_joining_profile(tmp.path(), "pc_b", None);
        let store = MockAppFolderStore::default();
        sync_profile(&db_a, &store, &tmp.path().join("a")).await;
        sync_profile(&db_b, &store, &tmp.path().join("b")).await;
        sync_profile(&db_a, &store, &tmp.path().join("a")).await;

        let chosen = ("en-CA".to_string(), true, Vec::new());
        assert_eq!(preferences(&db_a), chosen);
        assert_eq!(preferences(&db_b), chosen);
    }

    #[tokio::test]
    async fn a_fresh_pc_that_syncs_first_publishes_no_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let db_b = seed_joining_profile(tmp.path(), "pc_b", None);
        let db_a = seed_joining_profile(tmp.path(), "pc_a", Some("en-CA"));
        turn_loudness_on(&db_a);
        let store = MockAppFolderStore::default();
        sync_profile(&db_b, &store, &tmp.path().join("b")).await;
        sync_profile(&db_a, &store, &tmp.path().join("a")).await;
        sync_profile(&db_b, &store, &tmp.path().join("b")).await;

        for db in [&db_a, &db_b] {
            let (language, loudness, _) = preferences(db);
            assert_eq!((language.as_str(), loudness), ("en-CA", true));
        }
    }

    /// Uploads what a version before #2979 queued on first sync.
    async fn upload_legacy_export(
        store: &MockAppFolderStore,
        device: &str,
        wall_ms: u64,
        language: &str,
        loudness_on: bool,
    ) {
        let changes = [
            LocalChange::SetSetting {
                key: "language_tags".into(),
                value: "1".into(),
            },
            LocalChange::SetSetting {
                key: "language".into(),
                value: language.into(),
            },
            LocalChange::SetLoudnessSettings {
                settings: crate::loudness::sync_snapshot(&crate::models::LoudnessSettings {
                    enabled: loudness_on,
                    ..Default::default()
                }),
            },
        ];
        let device = DeviceId::new(device);
        let ops: Vec<SyncOp> = changes
            .iter()
            .map(|change| {
                SyncOp::new(
                    luminous_sync::OpId::generate(),
                    device.clone(),
                    luminous_sync::Hlc::new(wall_ms, 0, device.clone()),
                    luminous_sync::SyncPayload::from_local_change(change).unwrap(),
                )
            })
            .collect();
        let path = ops_file_path(&device, wall_ms, "export").unwrap();
        let bytes = SyncEnvelope::encode_ops(&device, wall_ms, &ops).unwrap();
        store.upload_bytes(&path, &bytes).await.unwrap();
    }

    #[tokio::test]
    async fn preferences_an_older_new_pc_overwrote_are_restored_everywhere() {
        let tmp = tempfile::tempdir().unwrap();
        let store = MockAppFolderStore::default();
        upload_legacy_export(&store, "real", 1_000, "en-CA", true).await;
        upload_legacy_export(&store, "fresh", 2_000, "en-US", false).await;

        let db_c = seed_joining_profile(tmp.path(), "pc_c", None);
        let db_d = seed_joining_profile(tmp.path(), "pc_d", None);
        sync_profile(&db_c, &store, &tmp.path().join("c")).await;
        sync_profile(&db_d, &store, &tmp.path().join("d")).await;

        for db in [&db_c, &db_d] {
            let (language, loudness, _) = preferences(db);
            assert_eq!((language.as_str(), loudness), ("en-CA", true));
        }
    }

    #[test]
    fn saving_publishes_only_what_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let db = seed_joining_profile(tmp.path(), "pc", Some("en-CA"));
        let conn = db.pool.get().unwrap();
        for (key, value) in [("rating_style", "heart"), ("language", "en-CA")] {
            sync::persist_and_record_setting(&conn, key, value).unwrap();
        }
        crate::loudness::save_settings(&db, &Default::default()).unwrap();
        assert_eq!(sync::pending_count(&conn).unwrap(), 0);

        sync::persist_and_record_setting(&conn, "rating_style", "stars").unwrap();
        sync::persist_and_record_setting(&conn, "rating_style", "heart").unwrap();
        assert_eq!(sync::pending_count(&conn).unwrap(), 2);
    }

    #[tokio::test]
    async fn an_edit_made_after_a_sync_beats_a_change_from_a_pc_with_a_faster_clock() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, song_a) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, song_b) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let store = MockAppFolderStore::default();

        // PC A's change carries a clock far ahead of PC B's.
        {
            let conn = db_a.pool.get().unwrap();
            sync::set_meta(&conn, "hlc_last_wall_ms", &(u64::MAX / 2).to_string()).unwrap();
            stats::set_rating(&conn, song_a, 2.0).unwrap();
        }
        sync_profile(&db_a, &store, &tmp.path().join("a")).await;
        sync_profile(&db_b, &store, &tmp.path().join("b")).await;

        // PC B has seen that rating and replaces it.
        stats::set_rating(&db_b.pool.get().unwrap(), song_b, 4.0).unwrap();
        sync_profile(&db_b, &store, &tmp.path().join("b")).await;
        sync_profile(&db_a, &store, &tmp.path().join("a")).await;

        for (db, song) in [(&db_a, song_a), (&db_b, song_b)] {
            let rating: f64 = db
                .pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT rating FROM songs WHERE id = ?1",
                    params![song],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(rating, 4.0);
        }
    }

    #[tokio::test]
    async fn two_profiles_converge_with_corrupt_and_truncated_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, song_a) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, song_b) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let dir_a = tmp.path().join("state_a");
        let dir_b = tmp.path().join("state_b");

        let store = MockAppFolderStore::default();
        let coord_a = SyncCoordinator::new();
        let coord_b = SyncCoordinator::new();

        // Inject a truncated/half-synced file and an unrelated file into a third gone device folder.
        store.insert_raw(
            "sync/gone-pc/ops-0000000000000001-bad.json.gz",
            b"LSYN1\ntruncated".to_vec(),
        );

        // Profile A rates the song 4.5 stars and records 2 plays.
        {
            let conn = db_a.pool.get().unwrap();
            stats::set_rating(&conn, song_a, 4.5).unwrap();
            sync::record(
                &conn,
                LocalChange::AddPlays {
                    sync_key: "aud:same_song".into(),
                    delta: 2,
                },
            )
            .unwrap();
        }
        // Profile B records 1 play independently.
        {
            let conn = db_b.pool.get().unwrap();
            sync::record(
                &conn,
                LocalChange::AddPlays {
                    sync_key: "aud:same_song".into(),
                    delta: 1,
                },
            )
            .unwrap();
        }

        // Sync A -> B -> A -> B in arbitrary order.
        coord_a
            .run_sync_with_store(None, &db_a, &store, &dir_a)
            .await
            .unwrap();
        coord_b
            .run_sync_with_store(None, &db_b, &store, &dir_b)
            .await
            .unwrap();
        coord_a
            .run_sync_with_store(None, &db_a, &store, &dir_a)
            .await
            .unwrap();

        let (rating_a, plays_a): (f64, i64) = db_a
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT rating, playcount FROM songs WHERE id = ?1",
                params![song_a],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let (rating_b, plays_b): (f64, i64) = db_b
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT rating, playcount FROM songs WHERE id = ?1",
                params![song_b],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();

        assert_eq!(rating_a, 4.5);
        assert_eq!(rating_b, 4.5);
        assert_eq!(plays_a, 3);
        assert_eq!(plays_b, 3);
    }

    #[tokio::test]
    async fn compaction_keeps_folder_bounded_for_long_play_history() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let dir = tmp.path().join("state_a");
        let store = MockAppFolderStore::default();
        let coord = SyncCoordinator::with_compaction_thresholds(3, 1024 * 1024);

        for i in 0..5 {
            {
                let conn = db.pool.get().unwrap();
                sync::record(
                    &conn,
                    LocalChange::AddPlayHistory {
                        sync_key: "aud:same_song".into(),
                        played_at_ms: 1_700_000_000_000 + i * 1000,
                        duration_played_ms: Some(180_000),
                    },
                )
                .unwrap();
            }
            coord
                .run_sync_with_store(None, &db, &store, &dir)
                .await
                .unwrap();
        }

        let paths = store.list_all_paths();
        assert!(
            paths.len() <= 3,
            "compaction should bound folder files, got: {paths:?}"
        );
        assert!(paths.iter().any(|p| p.contains("snapshot-")));
    }

    #[tokio::test]
    async fn a_new_pc_counts_each_play_once_whichever_folder_it_reads_first() {
        for (m_id, n_id) in [("pc-1", "pc-2"), ("pc-2", "pc-1")] {
            let tmp = tempfile::tempdir().unwrap();
            let store = MockAppFolderStore::default();
            let pc = |name: &str, device_id: &str| {
                let (db, song) = seed_profile_with_song(tmp.path(), name, "aud:same_song");
                sync::set_meta(&db.pool.get().unwrap(), "device_id", device_id).unwrap();
                (db, song, tmp.path().join(format!("{name}-data")))
            };
            let compact = SyncCoordinator::with_compaction_thresholds(1, u64::MAX);

            let (m, _, m_dir) = pc("m", m_id);
            add_plays(&m, 5);
            sync_profile(&m, &store, &m_dir).await;
            let m_ops: Vec<(String, Vec<u8>)> = store
                .files
                .lock()
                .iter()
                .filter(|(path, _)| path.contains("/ops-"))
                .map(|(path, data)| (path.clone(), data.clone()))
                .collect();
            assert!(!m_ops.is_empty());

            // N reads M's plays and compacts, then M compacts.
            let (n, _, n_dir) = pc("n", n_id);
            add_plays(&n, 2);
            compact
                .run_sync_with_store(None, &n, &store, &n_dir)
                .await
                .unwrap();
            compact
                .run_sync_with_store(None, &m, &store, &m_dir)
                .await
                .unwrap();
            // M's old ops are still beside its snapshot, as when a delete fails.
            for (path, data) in m_ops {
                store.insert_raw(&path, data);
            }

            let (joiner, song, joiner_dir) = pc("j", "pc-3");
            sync_profile(&joiner, &store, &joiner_dir).await;
            assert_eq!(rating_and_plays(&joiner, song).1, 7, "M is {m_id}");
        }
    }

    const NEWER: DbVersion = sync::BUILD + 1;

    /// Marks `db` as changed by a migration only build `NEWER` knows.
    fn raise_writer_floor(db: &Database) {
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('min_writer_version', ?1)",
                params![NEWER],
            )
            .unwrap();
    }

    async fn sync_as(build: DbVersion, db: &Arc<Database>, store: &MockAppFolderStore, dir: &Path) {
        SyncCoordinator::new()
            .with_build(build)
            .run_sync_with_store(None, db, store, dir)
            .await
            .unwrap();
    }

    fn add_plays(db: &Database, delta: u64) {
        let change = LocalChange::AddPlays {
            sync_key: "aud:same_song".into(),
            delta,
        };
        sync::record(&db.pool.get().unwrap(), change).unwrap();
    }

    fn rate(db: &Database, song_id: i64, rating: f32) {
        stats::set_rating(&db.pool.get().unwrap(), song_id, rating).unwrap();
    }

    fn rating_and_plays(db: &Database, song_id: i64) -> (f64, i64) {
        db.pool
            .get()
            .unwrap()
            .query_row(
                "SELECT rating, playcount FROM songs WHERE id = ?1",
                params![song_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    #[tokio::test]
    async fn changes_from_a_newer_database_wait_until_this_pc_updates() {
        let tmp = tempfile::tempdir().unwrap();
        let (new_pc, new_song) = seed_profile_with_song(tmp.path(), "new", "aud:same_song");
        let (old_pc, old_song) = seed_profile_with_song(tmp.path(), "old", "aud:same_song");
        let (new_dir, old_dir) = (tmp.path().join("n"), tmp.path().join("o"));
        let store = MockAppFolderStore::default();

        // Changed before the migration, so any build may apply it.
        add_plays(&new_pc, 1);
        raise_writer_floor(&new_pc);
        rate(&new_pc, new_song, 4.5);
        add_plays(&new_pc, 2);
        sync_as(NEWER, &new_pc, &store, &new_dir).await;

        for _ in 0..2 {
            sync_as(sync::BUILD, &old_pc, &store, &old_dir).await;
            assert_eq!(rating_and_plays(&old_pc, old_song), (-1.0, 1));
        }

        sync_as(NEWER, &old_pc, &store, &old_dir).await;
        assert_eq!(rating_and_plays(&old_pc, old_song), (4.5, 3));
    }

    #[tokio::test]
    async fn an_edit_made_while_a_change_was_held_still_wins_after_the_update() {
        let tmp = tempfile::tempdir().unwrap();
        let (new_pc, new_song) = seed_profile_with_song(tmp.path(), "new", "aud:same_song");
        let (old_pc, old_song) = seed_profile_with_song(tmp.path(), "old", "aud:same_song");
        let (new_dir, old_dir) = (tmp.path().join("n"), tmp.path().join("o"));
        let store = MockAppFolderStore::default();

        raise_writer_floor(&new_pc);
        rate(&new_pc, new_song, 4.5);
        sync_as(NEWER, &new_pc, &store, &new_dir).await;
        sync_as(sync::BUILD, &old_pc, &store, &old_dir).await;
        rate(&old_pc, old_song, 2.0);
        sync_as(sync::BUILD, &old_pc, &store, &old_dir).await;

        sync_as(NEWER, &old_pc, &store, &old_dir).await;
        sync_as(NEWER, &new_pc, &store, &new_dir).await;
        assert_eq!(rating_and_plays(&old_pc, old_song).0, 2.0);
        assert_eq!(rating_and_plays(&new_pc, new_song).0, 2.0);
    }

    #[tokio::test]
    async fn a_held_snapshot_and_the_plays_around_it_add_up_after_the_update() {
        let tmp = tempfile::tempdir().unwrap();
        let (new_pc, _) = seed_profile_with_song(tmp.path(), "new", "aud:same_song");
        let (old_pc, old_song) = seed_profile_with_song(tmp.path(), "old", "aud:same_song");
        let (new_dir, old_dir) = (tmp.path().join("n"), tmp.path().join("o"));
        let store = MockAppFolderStore::default();
        raise_writer_floor(&new_pc);

        // Held as an op, then folded into a snapshot, then more plays on top.
        add_plays(&new_pc, 3);
        sync_as(NEWER, &new_pc, &store, &new_dir).await;
        sync_as(sync::BUILD, &old_pc, &store, &old_dir).await;
        add_plays(&new_pc, 2);
        SyncCoordinator::with_compaction_thresholds(1, u64::MAX)
            .with_build(NEWER)
            .run_sync_with_store(None, &new_pc, &store, &new_dir)
            .await
            .unwrap();
        assert!(store
            .list_all_paths()
            .iter()
            .any(|p| p.contains("snapshot-")));
        add_plays(&new_pc, 1);
        sync_as(NEWER, &new_pc, &store, &new_dir).await;

        for _ in 0..2 {
            sync_as(sync::BUILD, &old_pc, &store, &old_dir).await;
            assert_eq!(rating_and_plays(&old_pc, old_song).1, 0);
        }
        for _ in 0..2 {
            sync_as(NEWER, &old_pc, &store, &old_dir).await;
            assert_eq!(rating_and_plays(&old_pc, old_song).1, 6);
        }
    }

    #[tokio::test]
    async fn a_failed_cover_listing_uploads_nothing_and_keeps_the_storage_figure() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, _) = seed_profile_with_song(tmp.path(), "pc", "aud:same_song");
        let dir = tmp.path().join("a");
        let image = tmp.path().join("artist.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([20, 180, 90]))
            .save(&image)
            .unwrap();
        let target = crate::custom_cover::CoverTarget::Artist {
            key: "Artist A".to_string(),
        };
        let name = {
            let conn = db.pool.get().unwrap();
            crate::custom_cover::set(&conn, &dir.join("covers"), &target, &image).unwrap()
        };
        let cover_path = format!("{SYNC_COVERS_DIR}/{name}");
        let store = MockAppFolderStore::default();
        let coordinator = SyncCoordinator::new();
        coordinator
            .run_sync_with_store(None, &db, &store, &dir)
            .await
            .unwrap();
        let used = |db: &Database| {
            let conn = db.pool.get().unwrap();
            sync::get_meta(&conn, KEY_REMOTE_BYTES).unwrap()
        };
        let before = used(&db);
        // A different size, so an upload over it would show.
        store.insert_raw(&cover_path, vec![0]);

        store.fail_next_listing(SYNC_COVERS_DIR);
        coordinator
            .run_sync_with_store(None, &db, &store, &dir)
            .await
            .unwrap();

        assert_eq!(store.files.lock()[&cover_path], [0]);
        assert_eq!(used(&db), before);
    }

    /// Syncs `db`, then folds its folder into one snapshot.
    async fn sync_and_compact(db: &Arc<Database>, store: &MockAppFolderStore, dir: &Path) {
        SyncCoordinator::with_compaction_thresholds(1, u64::MAX)
            .run_sync_with_store(None, db, store, dir)
            .await
            .unwrap();
    }

    fn preference_repair_done(db: &Database) -> bool {
        let conn = db.pool.get().unwrap();
        sync::get_meta(&conn, KEY_PREFERENCE_REPAIR)
            .unwrap()
            .is_some()
    }

    #[tokio::test]
    async fn plays_are_not_lost_when_a_snapshot_download_fails_once() {
        let tmp = tempfile::tempdir().unwrap();
        let (pc_m, _) = seed_profile_with_song(tmp.path(), "m", "aud:same_song");
        let (pc_j, song_j) = seed_profile_with_song(tmp.path(), "j", "aud:same_song");
        let (dir_m, dir_j) = (tmp.path().join("sm"), tmp.path().join("sj"));
        let store = MockAppFolderStore::default();

        add_plays(&pc_m, 5);
        sync_and_compact(&pc_m, &store, &dir_m).await;
        add_plays(&pc_m, 1);
        sync_profile(&pc_m, &store, &dir_m).await;

        store.fail_next_download(&store.path_of("snapshot-"));
        sync_profile(&pc_j, &store, &dir_j).await;
        assert_eq!(rating_and_plays(&pc_j, song_j).1, 0);
        assert!(!preference_repair_done(&pc_j));

        sync_profile(&pc_j, &store, &dir_j).await;
        assert_eq!(rating_and_plays(&pc_j, song_j).1, 6);
        assert!(preference_repair_done(&pc_j));
    }

    #[tokio::test]
    async fn a_damaged_snapshot_holds_its_devices_plays_until_it_is_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let (pc_m, _) = seed_profile_with_song(tmp.path(), "m", "aud:same_song");
        let (pc_j, song_j) = seed_profile_with_song(tmp.path(), "j", "aud:same_song");
        let (dir_m, dir_j) = (tmp.path().join("sm"), tmp.path().join("sj"));
        let store = MockAppFolderStore::default();

        add_plays(&pc_m, 5);
        sync_and_compact(&pc_m, &store, &dir_m).await;
        add_plays(&pc_m, 1);
        sync_profile(&pc_m, &store, &dir_m).await;
        store.insert_raw(&store.path_of("snapshot-"), b"damaged".to_vec());

        sync_profile(&pc_j, &store, &dir_j).await;
        assert_eq!(rating_and_plays(&pc_j, song_j).1, 0);
        // A file that may never read doesn't defer the one-time steps.
        assert!(preference_repair_done(&pc_j));

        add_plays(&pc_m, 1);
        sync_and_compact(&pc_m, &store, &dir_m).await;
        sync_profile(&pc_j, &store, &dir_j).await;
        assert_eq!(rating_and_plays(&pc_j, song_j).1, 7);
    }

    #[tokio::test]
    async fn an_ops_file_that_fails_once_does_not_hold_the_others() {
        let tmp = tempfile::tempdir().unwrap();
        let (pc_m, _) = seed_profile_with_song(tmp.path(), "m", "aud:same_song");
        let (pc_j, song_j) = seed_profile_with_song(tmp.path(), "j", "aud:same_song");
        let (dir_m, dir_j) = (tmp.path().join("sm"), tmp.path().join("sj"));
        let store = MockAppFolderStore::default();

        add_plays(&pc_m, 2);
        sync_profile(&pc_m, &store, &dir_m).await;
        let first = store.path_of("ops-");
        add_plays(&pc_m, 1);
        sync_profile(&pc_m, &store, &dir_m).await;

        store.fail_next_download(&first);
        sync_profile(&pc_j, &store, &dir_j).await;
        assert_eq!(rating_and_plays(&pc_j, song_j).1, 1);

        sync_profile(&pc_j, &store, &dir_j).await;
        assert_eq!(rating_and_plays(&pc_j, song_j).1, 3);
    }

    #[tokio::test]
    async fn a_joining_pc_does_not_overrule_preferences_it_is_holding() {
        let tmp = tempfile::tempdir().unwrap();
        let new_pc = seed_joining_profile(tmp.path(), "new", Some("fr-CA"));
        raise_writer_floor(&new_pc);
        let old_pc = seed_joining_profile(tmp.path(), "old", Some("en-CA"));
        let (new_dir, old_dir) = (tmp.path().join("n"), tmp.path().join("o"));
        let store = MockAppFolderStore::default();

        sync_as(NEWER, &new_pc, &store, &new_dir).await;
        sync_as(sync::BUILD, &old_pc, &store, &old_dir).await;
        assert_eq!(preferences(&old_pc).0, "en-CA");

        sync_as(NEWER, &old_pc, &store, &old_dir).await;
        sync_as(NEWER, &new_pc, &store, &new_dir).await;
        assert_eq!(preferences(&old_pc).0, "fr-CA");
        assert_eq!(preferences(&new_pc).0, "fr-CA");
    }

    #[tokio::test]
    async fn a_cycle_that_fails_after_pulling_pulls_the_same_changes_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, song_a) = seed_profile_with_song(tmp.path(), "a", "aud:same_song");
        let (db_b, song_b) = seed_profile_with_song(tmp.path(), "b", "aud:same_song");
        let store = MockAppFolderStore::default();
        rate(&db_a, song_a, 4.5);
        sync_profile(&db_a, &store, &tmp.path().join("sa")).await;

        // Where the state file goes there is a directory, so saving it fails.
        let dir_b = tmp.path().join("sb");
        let blocker = dir_b.join(LOCAL_STATE_FILE);
        std::fs::create_dir_all(blocker.join("x")).unwrap();
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_b, &store, &dir_b)
            .await
            .unwrap_err();
        std::fs::remove_dir_all(&blocker).unwrap();

        rate(&db_b, song_b, -1.0);
        db_b.pool
            .get()
            .unwrap()
            .execute("DELETE FROM sync_pending_ops", [])
            .unwrap();
        sync_profile(&db_b, &store, &dir_b).await;
        assert_eq!(rating_and_plays(&db_b, song_b).0, 4.5);
    }

    #[tokio::test]
    async fn a_read_only_library_neither_pushes_nor_applies() {
        let tmp = tempfile::tempdir().unwrap();
        let (other, other_song) = seed_profile_with_song(tmp.path(), "other", "aud:same_song");
        let store = MockAppFolderStore::default();
        rate(&other, other_song, 4.5);
        sync_profile(&other, &store, &tmp.path().join("o")).await;
        let before = store.list_all_paths();

        let (db, song_id) = seed_profile_with_song(tmp.path(), "ro", "aud:same_song");
        add_plays(&db, 1);
        raise_writer_floor(&db);
        drop(db);
        let db = Arc::new(Database::new(tmp.path().join("ro.db")).unwrap());
        assert_eq!(db.access, crate::db::DbAccess::ReadOnly);

        let dir = tmp.path().join("r");
        SyncCoordinator::new()
            .run_sync_with_store(None, &db, &store, &dir)
            .await
            .unwrap_err();
        assert_eq!(store.list_all_paths(), before);
        assert!(!dir.exists(), "no sync state was written");
        assert_eq!(rating_and_plays(&db, song_id), (-1.0, 0));

        let change = LocalChange::SetSongRating {
            sync_key: "aud:same_song".into(),
            rating: Some(9),
        };
        sync::apply::apply_changes_batched(&db, None, vec![change], Default::default())
            .await
            .unwrap_err();
    }

    #[test]
    fn turning_on_paid_sync_disables_onedrive_sync() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::new(tmp.path().join("test.db")).unwrap();
        let conn = db.pool.get().unwrap();
        sync::set_onedrive_sync_enabled(&conn, true).unwrap();
        assert!(sync::is_onedrive_sync_enabled(&conn));
        assert!(!sync::is_paid_sync_enabled(&conn));

        sync::set_paid_sync_enabled(&conn, true).unwrap();
        assert!(sync::is_paid_sync_enabled(&conn));
        assert!(!sync::is_onedrive_sync_enabled(&conn));
    }

    fn add_station(db: &Arc<Database>, playlist_id: i64, station_id: &str) {
        let conn = db.pool.get().unwrap();
        crate::radio_directory::ensure_synced_station(
            &conn,
            station_id,
            &luminous_sync::RadioStationSnapshot {
                name: format!("Station {station_id}"),
                stream_url: format!("https://example.com/{station_id}"),
                homepage: None,
                favicon: None,
                country: None,
                tags: vec![],
                ..Default::default()
            },
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid)
             SELECT ?1, id, (SELECT COUNT(*) FROM playlist_items WHERE playlist_id = ?1), ?3
             FROM songs WHERE path = ?2",
            params![
                playlist_id,
                format!("radio://{station_id}"),
                uuid::Uuid::new_v4().to_string()
            ],
        )
        .unwrap();
    }

    /// `(spec, entry paths)` of the playlist called `name`, and how many
    /// stations are saved.
    fn station_list(db: &Arc<Database>, name: &str) -> (Option<String>, Vec<String>, i64) {
        let conn = db.pool.get().unwrap();
        let (id, spec): (i64, Option<String>) = conn
            .query_row(
                "SELECT id, dynamic_spec FROM playlists WHERE name = ?1",
                params![name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT s.path FROM playlist_items pi JOIN songs s ON s.id = pi.song_id
                 WHERE pi.playlist_id = ?1 ORDER BY pi.position",
            )
            .unwrap();
        let paths = stmt
            .query_map(params![id], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let saved = conn
            .query_row("SELECT COUNT(*) FROM radio_saved", [], |r| r.get(0))
            .unwrap();
        (spec, paths, saved)
    }

    #[tokio::test]
    async fn station_lists_and_mixed_playlists_keep_their_stations_and_order() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, song_a) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let manager = crate::playlist::PlaylistManager::new(Arc::clone(&db_a)).unwrap();
        let stations = manager.create_station_list("Stations").unwrap();
        let mixed = manager.create_playlist("Mixed").unwrap();
        add_station(&db_a, stations.id, "uuid-1");
        add_station(&db_a, stations.id, "custom-2");
        add_station(&db_a, mixed.id, "uuid-1");
        {
            let conn = db_a.pool.get().unwrap();
            // An item whose `songs` row is gone, known only to the directory.
            conn.execute_batch(&format!(
                "INSERT INTO radio_directory (stationuuid, name, url_resolved)
                 VALUES ('uuid-3', 'Orphan', 'https://example.com/uuid-3');
                 INSERT INTO playlist_items (playlist_id, position, uuid, url)
                 VALUES ({}, 2, 'orphan-item', 'radio://uuid-3');",
                stations.id
            ))
            .unwrap();
            conn.execute(
                "INSERT INTO playlist_items (playlist_id, song_id, position, uuid)
                 VALUES (?1, ?2, 1, 'song-item')",
                params![mixed.id, song_a],
            )
            .unwrap();
            crate::sync::record_playlist_snapshot(&conn, stations.id);
            crate::sync::record_playlist_snapshot(&conn, mixed.id);
        }

        let store = MockAppFolderStore::default();
        for (db, dir) in [(&db_a, "a"), (&db_b, "b")] {
            SyncCoordinator::new()
                .run_sync_with_store(None, db, &store, &tmp.path().join(dir))
                .await
                .unwrap();
        }

        let (spec, paths, saved) = station_list(&db_b, "Stations");
        assert_eq!(spec.as_deref(), Some("radio:manual"));
        assert_eq!(
            paths,
            ["radio://uuid-1", "radio://custom-2", "radio://uuid-3"]
        );
        assert_eq!(saved, 0);
        let (spec, paths, _) = station_list(&db_b, "Mixed");
        assert_eq!(spec, None);
        assert_eq!(paths, ["radio://uuid-1", "/music/pc_b/track.flac"]);
    }

    #[tokio::test]
    async fn republish_repairs_a_downgraded_station_list_and_never_the_reverse() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let manager = crate::playlist::PlaylistManager::new(Arc::clone(&db_a)).unwrap();
        let list = manager.create_station_list("Stations").unwrap();
        add_station(&db_a, list.id, "uuid-1");

        // What a version without station sync left behind on the other PC.
        {
            let sync_id: String = db_a
                .pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT sync_id FROM playlists WHERE id = ?1",
                    params![list.id],
                    |r| r.get(0),
                )
                .unwrap();
            db_b.pool
                .get()
                .unwrap()
                .execute(
                    "INSERT INTO playlists (name, sync_id) VALUES ('Stations', ?1)",
                    params![sync_id],
                )
                .unwrap();
        }

        let store = MockAppFolderStore::default();
        // A publishes first, then B while its copy is still downgraded, so a
        // republish of that copy would be the newer write and win.
        for (db, dir) in [(&db_a, "a"), (&db_b, "b"), (&db_a, "a"), (&db_b, "b")] {
            SyncCoordinator::new()
                .run_sync_with_store(None, db, &store, &tmp.path().join(dir))
                .await
                .unwrap();
        }

        for db in [&db_a, &db_b] {
            let (spec, paths, _) = station_list(db, "Stations");
            assert_eq!(spec.as_deref(), Some("radio:manual"));
            assert_eq!(paths, ["radio://uuid-1"]);
        }
    }

    #[test]
    fn a_synced_saved_station_is_added_to_the_saved_stations() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let conn = db.pool.get().unwrap();
        let report = sync::apply::apply_changes_on_conn(
            &conn,
            &[LocalChange::SetRadioStation {
                station_uuid: "uuid-1".into(),
                station: Some(luminous_sync::RadioStationSnapshot {
                    name: "Station".into(),
                    stream_url: "https://example.com/uuid-1".into(),
                    homepage: None,
                    favicon: None,
                    country: None,
                    tags: vec!["jazz".into()],
                    ..Default::default()
                }),
            }],
            &Default::default(),
        )
        .unwrap();
        assert_eq!((report.applied, report.skipped), (1, 0));
        let saved = crate::radio_directory::list_saved_stations(&conn, false).unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "Station");
    }

    #[test]
    fn an_edit_of_a_downgraded_copy_does_not_strip_the_station_list() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let manager = crate::playlist::PlaylistManager::new(Arc::clone(&db)).unwrap();
        let list = manager.create_station_list("Stations").unwrap();
        add_station(&db, list.id, "uuid-1");

        let conn = db.pool.get().unwrap();
        let sync_id: String = conn
            .query_row(
                "SELECT sync_id FROM playlists WHERE id = ?1",
                params![list.id],
                |r| r.get(0),
            )
            .unwrap();
        sync::apply::apply_changes_on_conn(
            &conn,
            &[LocalChange::PutPlaylist {
                playlist_id: sync_id,
                snapshot: luminous_sync::PlaylistSnapshot {
                    name: "Renamed".into(),
                    description: None,
                    song_keys: vec![],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: Some(Default::default()),
                },
            }],
            &Default::default(),
        )
        .unwrap();
        drop(conn);

        let (spec, paths, _) = station_list(&db, "Renamed");
        assert_eq!(spec.as_deref(), Some("radio:manual"));
        assert_eq!(paths, ["radio://uuid-1"]);
    }

    #[test]
    fn a_snapshot_without_station_data_renames_but_keeps_stations() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let manager = crate::playlist::PlaylistManager::new(Arc::clone(&db)).unwrap();
        let list = manager.create_station_list("Stations").unwrap();
        add_station(&db, list.id, "uuid-1");

        let conn = db.pool.get().unwrap();
        let sync_id: String = conn
            .query_row(
                "SELECT sync_id FROM playlists WHERE id = ?1",
                params![list.id],
                |r| r.get(0),
            )
            .unwrap();
        sync::apply::apply_changes_on_conn(
            &conn,
            &[LocalChange::PutPlaylist {
                playlist_id: sync_id,
                snapshot: luminous_sync::PlaylistSnapshot {
                    name: "Renamed".into(),
                    description: None,
                    song_keys: vec!["aud:same_song".into()],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            }],
            &Default::default(),
        )
        .unwrap();
        drop(conn);

        let (spec, paths, _) = station_list(&db, "Renamed");
        assert_eq!(spec.as_deref(), Some("radio:manual"));
        assert_eq!(paths, ["/music/pc_a/track.flac", "radio://uuid-1"]);
    }

    #[tokio::test]
    async fn republishing_station_lists_does_not_bring_back_a_deleted_one() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let manager = crate::playlist::PlaylistManager::new(Arc::clone(&db_a)).unwrap();
        let list = manager.create_station_list("Stations").unwrap();
        add_station(&db_a, list.id, "uuid-1");
        crate::sync::record_playlist_snapshot(&db_a.pool.get().unwrap(), list.id);
        let store = MockAppFolderStore::default();
        let sync = |db: &Arc<Database>, dir: &str| {
            let (db, dir, store) = (Arc::clone(db), tmp.path().join(dir), &store);
            async move {
                SyncCoordinator::new()
                    .run_sync_with_store(None, &db, store, &dir)
                    .await
                    .unwrap();
            }
        };
        sync(&db_a, "a").await;
        sync(&db_b, "b").await;

        manager.delete_playlist(list.id).unwrap();
        sync(&db_a, "a").await;
        // B updates to the version that republishes, holding its old copy.
        db_b.pool
            .get()
            .unwrap()
            .execute(
                "DELETE FROM sync_meta WHERE key = 'station_lists_published'",
                [],
            )
            .unwrap();
        sync(&db_b, "b").await;
        sync(&db_a, "a").await;

        for db in [&db_a, &db_b] {
            let lists: i64 = db
                .pool
                .get()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM playlists WHERE name = 'Stations'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(lists, 0);
        }
    }

    #[tokio::test]
    async fn a_new_pc_does_not_republish_the_station_lists_it_receives() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let manager = crate::playlist::PlaylistManager::new(Arc::clone(&db_a)).unwrap();
        let list = manager.create_station_list("Stations").unwrap();
        add_station(&db_a, list.id, "uuid-1");
        crate::sync::record_playlist_snapshot(&db_a.pool.get().unwrap(), list.id);
        let store = MockAppFolderStore::default();
        for (db, dir) in [(&db_a, "a"), (&db_b, "b")] {
            SyncCoordinator::new()
                .run_sync_with_store(None, db, &store, &tmp.path().join(dir))
                .await
                .unwrap();
        }

        let device = crate::sync::device_id(&db_b.pool.get().unwrap()).unwrap();
        let own_folder = device_folder_path(&device).unwrap();
        let republished = store.files.lock().iter().any(|(path, bytes)| {
            path.starts_with(&own_folder)
                && matches!(
                    SyncEnvelope::decode(bytes, sync::BUILD).unwrap().payload,
                    SyncEnvelopePayload::Ops { ops }
                        if ops.iter().any(|op| matches!(
                            &op.payload,
                            luminous_sync::SyncPayload::PutPlaylist { snapshot, .. }
                                if snapshot.name == "Stations"
                        ))
                )
        });
        assert!(!republished);
    }

    #[tokio::test]
    async fn syncs_playlist_and_radio_station_custom_covers_and_clear() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let covers_a = tmp.path().join("a").join("covers");
        let covers_b = tmp.path().join("b").join("covers");
        let img = tmp.path().join("cover.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([12, 120, 220]))
            .save(&img)
            .unwrap();

        let manager_a = crate::playlist::PlaylistManager::new(Arc::clone(&db_a)).unwrap();
        let list_a = manager_a.create_playlist("Roadtrip").unwrap();
        let smart_radio_id: i64 = {
            let conn = db_a.pool.get().unwrap();
            conn.execute(
                "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, created, updated, sync_id)
                 VALUES ('Country Radio', 1, 'radio:tag=country;limit=20', 0, 0, 'smart-radio-sync-id')",
                [],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let station_uuid = "radio-cover-1";
        let pl_target = crate::custom_cover::CoverTarget::Playlist { id: list_a.id };
        let sr_target = crate::custom_cover::CoverTarget::Playlist { id: smart_radio_id };
        let st_target = crate::custom_cover::CoverTarget::RadioStation {
            uuid: station_uuid.to_string(),
        };

        let expected_name = {
            let conn = db_a.pool.get().unwrap();
            conn.execute(
                "INSERT INTO radio_directory (stationuuid, name, url_resolved, codec, hls)
                 VALUES (?1, 'Cover FM', 'https://example.com/stream', 'MP3', 0)",
                params![station_uuid],
            )
            .unwrap();
            crate::radio_directory::save_station(&conn, station_uuid).unwrap();
            let p_name = crate::custom_cover::set(&conn, &covers_a, &pl_target, &img).unwrap();
            let sr_name = crate::custom_cover::set(&conn, &covers_a, &sr_target, &img).unwrap();
            let s_name = crate::custom_cover::set(&conn, &covers_a, &st_target, &img).unwrap();
            assert_eq!(p_name, s_name);
            assert_eq!(p_name, sr_name);
            p_name
        };

        let store = MockAppFolderStore::default();
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_a, &store, &tmp.path().join("a"))
            .await
            .unwrap();
        assert!(store
            .files
            .lock()
            .contains_key(&format!("{SYNC_COVERS_DIR}/{expected_name}")));

        SyncCoordinator::new()
            .run_sync_with_store(None, &db_b, &store, &tmp.path().join("b"))
            .await
            .unwrap();

        assert!(covers_b.join(&expected_name).is_file());
        let list_b_id: i64 = db_b
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT id FROM playlists WHERE name = 'Roadtrip'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let smart_radio_b_id: i64 = db_b
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT id FROM playlists WHERE name = 'Country Radio'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        {
            let conn_b = db_b.pool.get().unwrap();
            assert_eq!(
                crate::custom_cover::current(
                    &conn_b,
                    &crate::custom_cover::CoverTarget::Playlist { id: list_b_id }
                )
                .unwrap(),
                Some(expected_name.clone())
            );
            assert_eq!(
                crate::custom_cover::current(
                    &conn_b,
                    &crate::custom_cover::CoverTarget::Playlist {
                        id: smart_radio_b_id
                    }
                )
                .unwrap(),
                Some(expected_name.clone())
            );
            assert_eq!(
                crate::custom_cover::current(&conn_b, &st_target).unwrap(),
                Some(expected_name.clone())
            );
        }

        // Clearing on A syncs to B and removes the unreferenced blob on B.
        {
            let conn_a = db_a.pool.get().unwrap();
            crate::custom_cover::clear(&conn_a, &covers_a, &pl_target).unwrap();
            crate::custom_cover::clear(&conn_a, &covers_a, &sr_target).unwrap();
            crate::custom_cover::clear(&conn_a, &covers_a, &st_target).unwrap();
        }
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_a, &store, &tmp.path().join("a"))
            .await
            .unwrap();
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_b, &store, &tmp.path().join("b"))
            .await
            .unwrap();

        {
            let conn_b = db_b.pool.get().unwrap();
            assert_eq!(
                crate::custom_cover::current(
                    &conn_b,
                    &crate::custom_cover::CoverTarget::Playlist { id: list_b_id }
                )
                .unwrap(),
                None
            );
            assert_eq!(
                crate::custom_cover::current(
                    &conn_b,
                    &crate::custom_cover::CoverTarget::Playlist {
                        id: smart_radio_b_id
                    }
                )
                .unwrap(),
                None
            );
            assert_eq!(
                crate::custom_cover::current(&conn_b, &st_target).unwrap(),
                None
            );
        }
        assert!(!covers_b.join(&expected_name).exists());
    }

    #[tokio::test]
    async fn syncs_artist_and_album_custom_covers_and_clear() {
        let tmp = tempfile::tempdir().unwrap();
        let (db_a, _) = seed_profile_with_song(tmp.path(), "pc_a", "aud:same_song");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "pc_b", "aud:same_song");
        let covers_a = tmp.path().join("a").join("covers");
        let covers_b = tmp.path().join("b").join("covers");
        let artist_img = tmp.path().join("artist.png");
        let album_img = tmp.path().join("album.png");
        image::RgbImage::from_pixel(8, 8, image::Rgb([20, 180, 90]))
            .save(&artist_img)
            .unwrap();
        image::RgbImage::from_pixel(8, 8, image::Rgb([210, 60, 40]))
            .save(&album_img)
            .unwrap();

        let album_key =
            crate::album_key::album_key_for("Album A", Some("Artist A"), Some("Artist A"), false);
        for db in [&db_a, &db_b] {
            let conn = db.pool.get().unwrap();
            conn.execute("UPDATE songs SET album_key = ?1", params![album_key])
                .unwrap();
        }

        let artist_target = crate::custom_cover::CoverTarget::Artist {
            key: "Artist A".to_string(),
        };
        let album_target = crate::custom_cover::CoverTarget::Album {
            album_key: album_key.clone(),
        };

        let (artist_name, album_name) = {
            let conn = db_a.pool.get().unwrap();
            let ar =
                crate::custom_cover::set(&conn, &covers_a, &artist_target, &artist_img).unwrap();
            let al = crate::custom_cover::set(&conn, &covers_a, &album_target, &album_img).unwrap();
            assert_ne!(ar, al);
            (ar, al)
        };

        let store = MockAppFolderStore::default();
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_a, &store, &tmp.path().join("a"))
            .await
            .unwrap();
        {
            let files = store.files.lock();
            assert!(files.contains_key(&format!("{SYNC_COVERS_DIR}/{artist_name}")));
            assert!(files.contains_key(&format!("{SYNC_COVERS_DIR}/{album_name}")));
        }

        SyncCoordinator::new()
            .run_sync_with_store(None, &db_b, &store, &tmp.path().join("b"))
            .await
            .unwrap();

        assert!(covers_b.join(&artist_name).is_file());
        assert!(covers_b.join(&album_name).is_file());
        {
            let conn_b = db_b.pool.get().unwrap();
            assert_eq!(
                crate::custom_cover::current(&conn_b, &artist_target).unwrap(),
                Some(artist_name.clone())
            );
            assert_eq!(
                crate::custom_cover::current(&conn_b, &album_target).unwrap(),
                Some(album_name.clone())
            );
        }

        // Clearing on A syncs to B and removes the unreferenced blobs on B.
        {
            let conn_a = db_a.pool.get().unwrap();
            crate::custom_cover::clear(&conn_a, &covers_a, &artist_target).unwrap();
            crate::custom_cover::clear(&conn_a, &covers_a, &album_target).unwrap();
        }
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_a, &store, &tmp.path().join("a"))
            .await
            .unwrap();
        SyncCoordinator::new()
            .run_sync_with_store(None, &db_b, &store, &tmp.path().join("b"))
            .await
            .unwrap();

        {
            let conn_b = db_b.pool.get().unwrap();
            assert_eq!(
                crate::custom_cover::current(&conn_b, &artist_target).unwrap(),
                None
            );
            assert_eq!(
                crate::custom_cover::current(&conn_b, &album_target).unwrap(),
                None
            );
        }
        assert!(!covers_b.join(&artist_name).exists());
        assert!(!covers_b.join(&album_name).exists());
    }

    #[tokio::test]
    async fn scheduled_sync_stays_quiet_for_empty_and_small_batches_and_promotes_for_large_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let store = MockAppFolderStore::default();
        let (db_a, _) = seed_profile_with_song(tmp.path(), "a", "aud:quiet-1");
        let (db_b, _) = seed_profile_with_song(tmp.path(), "b", "aud:quiet-1");
        let dir_a = tmp.path().join("a");
        let dir_b = tmp.path().join("b");
        let coordinator = SyncCoordinator::new();

        // Empty scheduled sync stays quiet.
        let status = coordinator
            .run_sync_with_store_and_trigger(None, &db_a, &store, &dir_a, SyncTrigger::Scheduled)
            .await
            .unwrap();
        assert!(!status.show_notification);

        // Empty manual sync still announces.
        let status = coordinator
            .run_sync_with_store_and_trigger(None, &db_a, &store, &dir_a, SyncTrigger::Manual)
            .await
            .unwrap();
        assert!(status.show_notification);

        // Small scheduled push (< LARGE_SYNC_OP_THRESHOLD) stays quiet.
        {
            let conn = db_a.pool.get().unwrap();
            for i in 0..5 {
                sync::record(
                    &conn,
                    LocalChange::SetSongRating {
                        sync_key: format!("aud:small-{i}"),
                        rating: Some(4),
                    },
                )
                .unwrap();
            }
            assert_eq!(sync::pending_count(&conn).unwrap(), 5);
        }
        let status = coordinator
            .run_sync_with_store_and_trigger(None, &db_a, &store, &dir_a, SyncTrigger::Scheduled)
            .await
            .unwrap();
        assert!(!status.show_notification);

        // Large scheduled push (>= LARGE_SYNC_OP_THRESHOLD) promotes.
        {
            let conn = db_a.pool.get().unwrap();
            for i in 0..LARGE_SYNC_OP_THRESHOLD {
                sync::record(
                    &conn,
                    LocalChange::SetSongRating {
                        sync_key: format!("aud:bulk-{i}"),
                        rating: Some(5),
                    },
                )
                .unwrap();
            }
            assert_eq!(sync::pending_count(&conn).unwrap(), LARGE_SYNC_OP_THRESHOLD);
        }
        let status = coordinator
            .run_sync_with_store_and_trigger(None, &db_a, &store, &dir_a, SyncTrigger::Scheduled)
            .await
            .unwrap();
        assert!(status.show_notification);

        // Large scheduled pull on profile B (>= LARGE_SYNC_OP_THRESHOLD) promotes.
        let status = coordinator
            .run_sync_with_store_and_trigger(None, &db_b, &store, &dir_b, SyncTrigger::Scheduled)
            .await
            .unwrap();
        assert!(status.show_notification);
    }

    #[tokio::test]
    async fn scheduled_sync_announces_initial_export_and_compaction() {
        let tmp = tempfile::tempdir().unwrap();
        let store = MockAppFolderStore::default();
        let db = seed_joining_profile(tmp.path(), "export", None);
        let dir = tmp.path().join("export");

        // Initial export not completed yet -> announces.
        let status = SyncCoordinator::new()
            .run_sync_with_store_and_trigger(None, &db, &store, &dir, SyncTrigger::Scheduled)
            .await
            .unwrap();
        assert!(status.show_notification);

        // Compaction threshold hit -> announces even with 0 pending ops.
        let status = SyncCoordinator::with_compaction_thresholds(1, u64::MAX)
            .run_sync_with_store_and_trigger(None, &db, &store, &dir, SyncTrigger::Scheduled)
            .await
            .unwrap();
        assert!(status.show_notification);
    }

    #[tokio::test]
    async fn a_cycle_that_has_nothing_to_do_does_not_report_itself_still_syncing() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());

        let status = SyncCoordinator::new()
            .run_sync_with_store(None, &db, &MockAppFolderStore::default(), dir.path())
            .await
            .unwrap();

        assert!(!status.syncing);
    }
}
