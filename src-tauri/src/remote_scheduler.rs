//! Periodic auto-sync scheduling for remote library servers — WebDAV (#1082)
//! and OpenSubsonic (#916, #1162).
//!
//! Local watched folders get live change notifications from a filesystem
//! watcher (`collection::library_folders_changed`); a remote server can't push change
//! notifications, so a server that opts into auto-sync instead gets its own
//! tokio interval task that re-runs its sync on a schedule. Tasks are keyed
//! by `(RemoteKind, server id)` so a single server's schedule can be replaced
//! or cancelled (on save/delete) without touching any other server's timer or
//! restarting the app.

use crate::covermanager::CoverManager;
use crate::db::Database;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::async_runtime::JoinHandle;
use tauri::AppHandle;

/// Which kind of remote server a schedule belongs to. Server ids are only
/// unique within their own table, so the kind is part of every key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteKind {
    WebDav,
    Subsonic,
    RadioBrowser,
}

impl RemoteKind {
    const SERVER_TABLES: [RemoteKind; 2] = [RemoteKind::WebDav, RemoteKind::Subsonic];

    fn table(self) -> &'static str {
        match self {
            RemoteKind::WebDav => "webdav_servers",
            RemoteKind::Subsonic => "subsonic_servers",
            RemoteKind::RadioBrowser => "radio_directory_meta",
        }
    }

    /// What the next run counts from: the last successful sync, or for a server
    /// that has never synced, when it was added.
    fn anchor(self, conn: &rusqlite::Connection, server_id: i64) -> Option<i64> {
        let row = match self {
            RemoteKind::WebDav | RemoteKind::Subsonic => conn.query_row(
                &format!(
                    "SELECT COALESCE(last_synced_at, created_at) FROM {} WHERE id = ?1",
                    self.table()
                ),
                [server_id],
                |r| r.get(0),
            ),
            RemoteKind::RadioBrowser => conn.query_row(
                &format!("SELECT last_synced_at FROM {} WHERE id = 1", self.table()),
                [],
                |r| r.get(0),
            ),
        };
        row.ok().flatten()
    }

    fn label(self) -> &'static str {
        match self {
            RemoteKind::WebDav => "WebDAV",
            RemoteKind::Subsonic => "OpenSubsonic",
            RemoteKind::RadioBrowser => "Radio Browser",
        }
    }

    async fn sync(
        self,
        server_id: i64,
        app: AppHandle,
        db: Arc<Database>,
        cover_manager: Arc<CoverManager>,
    ) -> Result<(), String> {
        match self {
            RemoteKind::WebDav => crate::commands::webdav::sync_webdav_server_inner(
                server_id,
                app,
                db,
                cover_manager,
                false,
            )
            .await
            .map(|_| ()),
            RemoteKind::Subsonic => crate::commands::subsonic::sync_subsonic_server_inner(
                server_id,
                app,
                db,
                cover_manager,
            )
            .await
            .map(|_| ()),
            RemoteKind::RadioBrowser => crate::radio_directory::sync_radio_directory_inner(app, db)
                .await
                .map(|_| ()),
        }
    }
}

type ScheduleKey = (RemoteKind, i64);

/// A running timer, with the interval it was started with.
type Schedule = (JoinHandle<()>, i64);

/// How long after launch a server with files to read again is synced.
const REREAD_SYNC_DELAY: std::time::Duration = std::time::Duration::from_secs(15);

/// An overdue source waits this long before syncing, so startup isn't slowed.
/// At launch it is also the gap between sources, so they don't start together.
const OVERDUE_DELAY_SECS: i64 = 30;

/// Seconds until the first run: one interval after the last sync, but never
/// sooner than `earliest_secs`. A source with nothing to count from waits a
/// whole interval.
fn first_delay_secs(anchor: Option<i64>, now: i64, interval_secs: i64, earliest_secs: i64) -> i64 {
    match anchor {
        // Capped, so a last sync dated in the future (a clock set back) can't
        // put the next one further off than an interval.
        Some(at) => (at.saturating_add(interval_secs) - now)
            .min(interval_secs)
            .max(earliest_secs),
        None => interval_secs,
    }
}

/// Servers with a sync running right now (#1491). In memory rather than the
/// `sync_status` column: a crash can't leave it stuck, and a manual "Sync Now"
/// and an auto-sync can't both pass a check-then-set race. A `Vec` because a
/// handful of entries at most, and `Mutex::new` is `const` for it.
static ACTIVE_SYNCS: parking_lot::Mutex<Vec<ScheduleKey>> = parking_lot::Mutex::new(Vec::new());

/// Error a refused sync returns. A fixed code rather than prose so the UI can
/// show its own localized message for it.
pub const SYNC_IN_PROGRESS: &str = "sync-in-progress";

/// Held for the duration of one server's sync; releases the server on drop,
/// including when the sync fails or its task is aborted.
#[derive(Debug)]
pub struct SyncGuard(ScheduleKey);

impl SyncGuard {
    /// Claims `server_id`, or says the server is already syncing.
    pub fn acquire(kind: RemoteKind, server_id: i64) -> Result<Self, String> {
        let mut active = ACTIVE_SYNCS.lock();
        let key = (kind, server_id);
        if active.contains(&key) {
            return Err(SYNC_IN_PROGRESS.to_string());
        }
        active.push(key);
        Ok(Self(key))
    }

    pub fn is_active(kind: RemoteKind, server_id: i64) -> bool {
        ACTIVE_SYNCS.lock().contains(&(kind, server_id))
    }
}

impl Drop for SyncGuard {
    fn drop(&mut self) {
        ACTIVE_SYNCS.lock().retain(|k| *k != self.0);
    }
}

#[derive(Default)]
pub struct AutoSyncScheduler {
    tasks: parking_lot::Mutex<HashMap<ScheduleKey, Schedule>>,
    /// Unix timestamp (seconds) each scheduled server's next tick is due —
    /// purely in-memory, recomputed on every (re)schedule and after every
    /// tick, so the frontend can show "next sync in N minutes" (#1082).
    next_run: parking_lot::Mutex<HashMap<ScheduleKey, i64>>,
}

impl AutoSyncScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    /// (Re)schedules periodic auto-sync for `server_id` at `interval_minutes`,
    /// replacing any timer already running for that server. The first sync is
    /// due one interval after the last one, so an overdue server syncs shortly
    /// and one that was just synced isn't synced again right away.
    ///
    /// Takes `self: &Arc<Self>` (rather than `&self`) so the spawned task can
    /// hold its own `Arc` clone of the scheduler to update `next_run` on each
    /// tick — every caller already reaches this through `AppState`'s
    /// `Arc<AutoSyncScheduler>`, so this is transparent at call sites.
    pub fn reschedule(
        self: &Arc<Self>,
        app: AppHandle,
        db: Arc<Database>,
        cover_manager: Arc<CoverManager>,
        kind: RemoteKind,
        server_id: i64,
        interval_minutes: i64,
    ) {
        self.schedule(
            app,
            db,
            cover_manager,
            (kind, server_id),
            interval_minutes,
            OVERDUE_DELAY_SECS,
        );
    }

    /// Recounts a running timer from the sync that just finished. Does nothing
    /// for a server without one.
    pub fn restart(
        self: &Arc<Self>,
        app: AppHandle,
        db: Arc<Database>,
        cover_manager: Arc<CoverManager>,
        kind: RemoteKind,
        server_id: i64,
    ) {
        let interval = self.tasks.lock().get(&(kind, server_id)).map(|s| s.1);
        if let Some(interval_minutes) = interval {
            self.reschedule(app, db, cover_manager, kind, server_id, interval_minutes);
        }
    }

    fn schedule(
        self: &Arc<Self>,
        app: AppHandle,
        db: Arc<Database>,
        cover_manager: Arc<CoverManager>,
        key: ScheduleKey,
        interval_minutes: i64,
        earliest_secs: i64,
    ) {
        let (kind, server_id) = key;
        self.cancel(kind, server_id);

        let interval_secs = interval_minutes.max(1) as u64 * 60;
        let period = std::time::Duration::from_secs(interval_secs);
        let now = crate::clock::unix_now();
        let anchor = db
            .pool
            .get()
            .ok()
            .and_then(|conn| kind.anchor(&conn, server_id));
        let delay_secs = first_delay_secs(anchor, now, interval_secs as i64, earliest_secs);
        let delay = std::time::Duration::from_secs(delay_secs.max(0) as u64);
        self.next_run.lock().insert(key, now + delay_secs);

        let scheduler = Arc::clone(self);
        let handle = tauri::async_runtime::spawn(async move {
            let mut interval =
                tokio::time::interval_at(tokio::time::Instant::now() + delay, period);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

            loop {
                interval.tick().await;
                scheduler
                    .next_run
                    .lock()
                    .insert(key, crate::clock::unix_now() + interval_secs as i64);

                if SyncGuard::is_active(kind, server_id) {
                    log::debug!(
                        "Skipping scheduled {} auto-sync for server {server_id}: a sync is already in flight",
                        kind.label()
                    );
                    continue;
                }

                if let Err(e) = kind
                    .sync(
                        server_id,
                        app.clone(),
                        Arc::clone(&db),
                        Arc::clone(&cover_manager),
                    )
                    .await
                {
                    log::warn!(
                        "Scheduled {} auto-sync failed for server {server_id}: {e}",
                        kind.label()
                    );
                }
            }
        });

        self.tasks.lock().insert(key, (handle, interval_minutes));
    }

    /// Cancels the running auto-sync timer for `server_id`, if any.
    pub fn cancel(&self, kind: RemoteKind, server_id: i64) {
        if let Some((handle, _)) = self.tasks.lock().remove(&(kind, server_id)) {
            handle.abort();
        }
        self.next_run.lock().remove(&(kind, server_id));
    }

    /// Unix timestamp (seconds) of `server_id`'s next scheduled auto-sync, or
    /// `None` if it has no timer running.
    pub fn next_run_at(&self, kind: RemoteKind, server_id: i64) -> Option<i64> {
        self.next_run.lock().get(&(kind, server_id)).copied()
    }

    /// Starts a schedule for every server (of every kind) that currently has
    /// auto-sync enabled. Called once at app startup, mirroring how the folder
    /// watcher is started from the servers/directories on disk rather than
    /// assuming no reschedule ever happened.
    pub fn start_all_from_db(
        self: &Arc<Self>,
        app: AppHandle,
        db: Arc<Database>,
        cover_manager: Arc<CoverManager>,
    ) {
        let conn = match db.pool.get() {
            Ok(c) => c,
            Err(e) => {
                log::warn!("Failed to load remote servers for auto-sync scheduling: {e}");
                return;
            }
        };

        let mut servers: Vec<(RemoteKind, i64, i64)> = Vec::new();
        for kind in RemoteKind::SERVER_TABLES {
            let sql = format!(
                "SELECT id, sync_interval_minutes FROM {} WHERE enabled = 1 AND auto_sync_enabled = 1",
                kind.table()
            );
            match conn.prepare(&sql) {
                Ok(mut stmt) => match stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?))) {
                    Ok(rows) => servers.extend(rows.flatten().map(|(id, mins)| (kind, id, mins))),
                    Err(e) => log::warn!("Failed to read {} auto-sync servers: {e}", kind.label()),
                },
                Err(e) => log::warn!("Failed to query {} auto-sync servers: {e}", kind.label()),
            }
        }
        if crate::radio_directory::is_opted_in(&conn) {
            servers.push((
                RemoteKind::RadioBrowser,
                crate::radio_directory::RADIO_BROWSER_SCHEDULER_ID,
                crate::radio_directory::RADIO_BROWSER_SYNC_INTERVAL_MINUTES,
            ));
        }
        // A migration can leave files waiting to be read again. Their songs
        // have no cover until then, so don't wait for the first timer tick,
        // and sync even with auto-sync off (#3139).
        match crate::commands::webdav::servers_awaiting_reread(&conn) {
            Ok(waiting) => {
                for server_id in waiting {
                    let (app, db, cover_manager) =
                        (app.clone(), Arc::clone(&db), Arc::clone(&cover_manager));
                    tauri::async_runtime::spawn(async move {
                        // Time for the window to start listening, so it can
                        // say why this sync is running.
                        tokio::time::sleep(REREAD_SYNC_DELAY).await;
                        if let Err(e) = RemoteKind::WebDav
                            .sync(server_id, app, db, cover_manager)
                            .await
                        {
                            log::warn!("Sync to reread WebDAV server {server_id} failed: {e}");
                        }
                    });
                }
            }
            Err(e) => log::warn!("Failed to look for WebDAV files to read again: {e}"),
        }
        drop(conn);

        for (slot, (kind, server_id, interval_minutes)) in (1..).zip(servers) {
            self.schedule(
                app.clone(),
                Arc::clone(&db),
                Arc::clone(&cover_manager),
                (kind, server_id),
                interval_minutes,
                slot * OVERDUE_DELAY_SECS,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_counts_from_the_last_sync() {
        const HOUR: i64 = 3600;
        let delay = |anchor| first_delay_secs(anchor, 100 * HOUR, 24 * HOUR, 30);
        assert_eq!(delay(Some(90 * HOUR)), 14 * HOUR, "not yet due");
        assert_eq!(delay(Some(10 * HOUR)), 30, "overdue");
        assert_eq!(delay(Some(200 * HOUR)), 24 * HOUR, "clock set back");
        assert_eq!(delay(None), 24 * HOUR, "nothing to count from");
    }

    #[test]
    fn counts_from_when_a_never_synced_server_was_added() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO webdav_servers (id, name, url, created_at, last_synced_at)
                 VALUES (1, 'a', 'https://a', 100, 500), (2, 'b', 'https://b', 200, NULL);",
        )
        .unwrap();
        assert_eq!(RemoteKind::WebDav.anchor(&conn, 1), Some(500));
        assert_eq!(RemoteKind::WebDav.anchor(&conn, 2), Some(200));
        assert_eq!(RemoteKind::WebDav.anchor(&conn, 3), None);
        assert_eq!(RemoteKind::RadioBrowser.anchor(&conn, 0), None);
    }

    #[test]
    fn second_sync_of_same_server_is_refused_until_the_first_ends() {
        // Ids unlikely to collide with other tests sharing the static.
        let first = SyncGuard::acquire(RemoteKind::WebDav, 9_001).unwrap();
        assert!(SyncGuard::acquire(RemoteKind::WebDav, 9_001).is_err());
        assert!(SyncGuard::is_active(RemoteKind::WebDav, 9_001));
        drop(first);
        assert!(!SyncGuard::is_active(RemoteKind::WebDav, 9_001));
        assert!(SyncGuard::acquire(RemoteKind::WebDav, 9_001).is_ok());
    }

    #[test]
    fn guard_is_per_kind_and_per_server() {
        let _a = SyncGuard::acquire(RemoteKind::WebDav, 9_002).unwrap();
        assert!(SyncGuard::acquire(RemoteKind::Subsonic, 9_002).is_ok());
        assert!(SyncGuard::acquire(RemoteKind::WebDav, 9_003).is_ok());
    }
}
