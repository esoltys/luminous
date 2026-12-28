//! Database module — SQLite connection pool, restore and compatibility tiers. The
//! schema itself is built by [`migrations`].

use anyhow::{Context, Result};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, OptionalExtension};
use std::path::PathBuf;
use std::sync::Arc;

mod migrations;

#[cfg(test)]
pub(crate) use migrations::CUSTOM_COVERS_SCHEMA;
pub use migrations::{
    ARTIST_TAG_HIERARCHY_TABLES_SQL, CURRENT_SCHEMA_VERSION, TAG_HIERARCHY_TABLES_SQL,
};
use migrations::{MIN_READER_KEY, MIN_WRITER_KEY};

pub type DbPool = Pool<SqliteConnectionManager>;

/// SQL predicate (over `songs s` joined to a sidecar table `alias` with `mtime`
/// and nullable `filesize`) that holds when the sidecar row still matches
/// `s`'s file stamp. Legacy rows with `filesize IS NULL` match on `mtime` alone.
pub(crate) fn sql_stamp_fresh(alias: &str) -> String {
    format!(
        "({alias}.mtime IS s.mtime AND ({alias}.filesize IS NULL OR s.filesize IS NULL OR {alias}.filesize = s.filesize))"
    )
}

/// SQL predicate (over `songs s` left-joined to a sidecar table `alias`) that
/// holds when the sidecar row is missing or its `(mtime, filesize)` no longer
/// matches `s`. Legacy rows with `filesize IS NULL` are only stale when `mtime` differs.
pub(crate) fn sql_stamp_stale(alias: &str) -> String {
    format!(
        "({alias}.song_id IS NULL OR {alias}.mtime IS NOT s.mtime OR ({alias}.filesize IS NOT NULL AND s.filesize IS NOT NULL AND {alias}.filesize != s.filesize))"
    )
}

/// Sidecar tables whose rows hold analysis of a file's audio, checked against
/// the song's file stamp by [`sql_stamp_fresh`] / [`sql_stamp_stale`]. A new
/// table of that kind belongs here, so [`record_tag_write`] keeps it fresh
/// too.
const AUDIO_ANALYSIS_TABLES: [&str; 5] = [
    "song_provenance",
    "song_integrity",
    "song_musical_analysis",
    "song_audio_hashes",
    "song_track_edges",
];

/// Records the file stamp `path` has after Luminous wrote tags or embedded
/// art to it, on every song row of that file, keeping their audio analysis
/// fresh. Every Luminous write to a library file's tags ends with this; the
/// callers' own `UPDATE songs` leave `mtime` / `filesize` to it.
///
/// Such a write changes the file's stamp but never its audio, so each analysis
/// row that matched the song's recorded stamp moves to the new one instead of
/// going stale and making a background reader decode the whole file again
/// (#2426). Rows that were already stale stay stale. The recorded stamp is
/// trusted to describe the file as it was just before the write, so an
/// external edit that no scan has recorded yet is carried over with it.
/// Best-effort: an unreadable file keeps its old stamp, and a failed update is
/// logged; either way the cost is a re-read later, never a wrong tag.
pub(crate) fn record_tag_write(conn: &rusqlite::Connection, path: &std::path::Path) {
    let (Some(mtime), filesize) = crate::tag_history::file_mtime_and_size(path) else {
        return;
    };
    let path = path.to_string_lossy();
    let statements = AUDIO_ANALYSIS_TABLES
        .iter()
        .map(|table| {
            format!(
                "UPDATE {table} SET mtime = ?2, filesize = COALESCE(?3, filesize)
                 WHERE song_id IN (SELECT s.id FROM songs s WHERE s.path = ?1 AND {fresh})",
                fresh = sql_stamp_fresh(table)
            )
        })
        // Last, since the carry-forward above compares against the old stamp.
        .chain(std::iter::once(
            "UPDATE songs SET mtime = ?2, filesize = COALESCE(?3, filesize) WHERE path = ?1"
                .to_string(),
        ));
    for sql in statements {
        if let Err(e) = conn.execute(&sql, params![path, mtime, filesize]) {
            log::warn!("Couldn't record the new file stamp of {path}: {e}");
        }
    }
}

/// What a build may do with the database it opened, decided once on open from
/// the floors the migrations recorded. Callers branch on this and never
/// compare schema versions themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DbAccess {
    /// Compatible: read and write as normal.
    Full,
    /// A newer build changed how existing data is stored (`Break::Write`).
    /// Reading is safe; every write is refused by SQLite (`query_only`) and
    /// nothing in the background writes.
    ReadOnly,
    /// A newer build changed what existing data means (`Break::Read`). The UI
    /// asks the user to update instead of showing a library it would misread;
    /// the database is never written either.
    Blocked,
}

impl DbAccess {
    /// Pure rule behind `Database::access`: `build` is this build's schema
    /// version, the floors are the `app_state` values (0 when absent).
    fn for_build(build: i32, min_reader: i32, min_writer: i32) -> Self {
        if build < min_reader {
            DbAccess::Blocked
        } else if build < min_writer {
            DbAccess::ReadOnly
        } else {
            DbAccess::Full
        }
    }

    pub fn is_full(self) -> bool {
        self == DbAccess::Full
    }
}

/// A floor's value, 0 when it has no row. A failed read is an error, not 0:
/// treating "could not check" as "no restriction" would let an older build
/// write to a database it may corrupt.
fn read_app_state_floor(conn: &rusqlite::Connection, key: &str) -> Result<i32> {
    Ok(conn
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM app_state WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .with_context(|| format!("failed to read app_state.{key}"))?
        .unwrap_or(0))
}

/// The oldest schema version that may write this database, 0 when any may.
/// Changes sent to other PCs carry it, so theirs is held to the same rule.
pub(crate) fn min_writer_version(conn: &rusqlite::Connection) -> Result<i32> {
    read_app_state_floor(conn, MIN_WRITER_KEY)
}

#[derive(Debug)]
pub struct Database {
    pub pool: DbPool,
    /// Schema version found in `schema_version` on open, after any migrations this
    /// build knows how to run. Normally equal to `CURRENT_SCHEMA_VERSION`, but can be
    /// higher if this database was last opened by a newer build of the app (older
    /// builds only ever migrate upward, never down) — see `access`.
    pub schema_version: i32,
    /// What this build may do with the database: `Full` unless a newer build
    /// applied a migration marked in `BREAKING` that this build predates. A
    /// database merely ahead of this build, with only additive migrations in
    /// between, is `Full` — older builds never touch the new columns. See
    /// `DbAccess`.
    pub access: DbAccess,
    /// Serializes library scans — see `collection::ScanGate` (#1873).
    pub scan_gate: crate::collection::ScanGate,
}

const POOL_SIZE: u32 = 8;

/// Builds the connection pool for `db_path`, applying the app's pragmas to every
/// connection. `builder` lets tests attach their own error handler.
///
/// The database is switched to WAL on a single connection before the pool exists:
/// r2d2 opens all `POOL_SIZE` connections at once, and on a brand-new database the
/// first WAL switch needs an exclusive lock. Connections racing for it can deadlock
/// on the SHARED-to-EXCLUSIVE upgrade, where SQLite returns "database is locked"
/// without consulting `busy_timeout` (#1317). Once the file is in WAL mode the
/// per-connection `journal_mode=WAL` is a no-op that takes no lock.
///
/// `query_only` makes SQLite refuse every write on every connection
/// (`DbAccess::ReadOnly` / `Blocked`).
fn build_pool(
    builder: r2d2::Builder<SqliteConnectionManager>,
    db_path: &std::path::Path,
    query_only: bool,
) -> Result<Pool<SqliteConnectionManager>> {
    rusqlite::Connection::open(db_path)
        .and_then(|conn| {
            conn.busy_timeout(std::time::Duration::from_millis(5000))?;
            conn.execute_batch("PRAGMA journal_mode=WAL;")
        })
        .context("failed to switch database to WAL mode")?;

    builder
        .max_size(POOL_SIZE)
        .build(connection_manager(db_path, query_only))
        .context("failed to create connection pool")
}

/// How every app connection is opened: its pragmas plus the app's SQL
/// functions (`models::register_sql_functions`). A pool built by hand (a
/// test's one-connection pool) must use this too, or queries calling those
/// functions fail. `query_only` adds `PRAGMA query_only` so SQLite itself
/// refuses every write on the connection (`DbAccess::ReadOnly` / `Blocked`).
///
/// Every transaction on a writable connection is `IMMEDIATE`: it takes the
/// write lock as it begins, waiting up to `busy_timeout` for it. A deferred
/// transaction that reads and then writes fails at once with "database is
/// locked" if another connection committed in between (#3409). A `SAVEPOINT`
/// opened outside a transaction is still deferred, so write first inside one.
pub(crate) fn connection_manager(
    db_path: &std::path::Path,
    query_only: bool,
) -> SqliteConnectionManager {
    SqliteConnectionManager::file(db_path).with_init(move |conn| {
        conn.execute_batch(
            "PRAGMA busy_timeout=5000;
                 PRAGMA journal_mode=WAL;
                 PRAGMA synchronous=NORMAL;
                 PRAGMA foreign_keys=ON;
                 PRAGMA cache_size=-32000;  -- 32 MB page cache
                 PRAGMA temp_store=MEMORY;",
        )?;
        if query_only {
            conn.execute_batch("PRAGMA query_only=ON;")?;
        } else {
            conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
        }
        crate::models::register_sql_functions(conn)
    })
}

/// Moves any staged custom cover files (`covers.pending-restore/`) into
/// `covers/` when a OneDrive restore is activated at startup.
fn activate_pending_covers(app_data_dir: &std::path::Path) {
    let pending_covers = app_data_dir.join(crate::onedrive::backup::PENDING_COVERS_DIR);
    if !pending_covers.is_dir() {
        return;
    }
    let covers_dir = app_data_dir.join("covers");
    if let Err(e) = std::fs::create_dir_all(&covers_dir) {
        log::warn!("Failed to create covers dir during restore: {e}");
        return;
    }
    if let Ok(entries) = std::fs::read_dir(&pending_covers) {
        for entry in entries.flatten() {
            let src = entry.path();
            if !src.is_file() {
                continue;
            }
            let Some(name) = src.file_name() else {
                continue;
            };
            let dst = covers_dir.join(name);
            // Content-addressed `custom-*` filenames can skip overwriting identical files.
            if !dst.exists() && std::fs::rename(&src, &dst).is_err() {
                let _ = std::fs::copy(&src, &dst);
                let _ = std::fs::remove_file(&src);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&pending_covers);
}

/// Swaps a staged OneDrive restore (`luminous.db.pending-restore`) into place
/// before the connection pool opens `luminous.db`.
///
/// When `luminous.db` already exists, uses SQLite's online backup API to
/// overwrite its pages through SQLite's pager rather than deleting `-wal` /
/// renaming at the OS level, which avoids Windows sharing violations
/// (`os error 32`) when external tools (such as `luminous-mcp`) or an exiting
/// relaunch process still hold `-wal` open. Preserves this machine's existing
/// `directories` and audio output settings so restoring a backup from another
/// PC never wipes the local sources.
fn apply_pending_restore(app_data_dir: &std::path::Path, db_path: &std::path::Path) -> Result<()> {
    let pending = app_data_dir.join("luminous.db.pending-restore");
    if !pending.exists() {
        return Ok(());
    }
    if !db_path.exists() {
        std::fs::rename(&pending, db_path).with_context(|| {
            format!(
                "failed to activate restored database {} -> {}",
                pending.display(),
                db_path.display()
            )
        })?;
        activate_pending_covers(app_data_dir);
        log::info!("Activated pending OneDrive database restore (fresh profile)");
        return Ok(());
    }

    {
        let src = rusqlite::Connection::open_with_flags(
            &pending,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .with_context(|| format!("failed to open staged restore {}", pending.display()))?;
        let mut dst = rusqlite::Connection::open(db_path)
            .with_context(|| format!("failed to open target database {}", db_path.display()))?;
        dst.busy_timeout(std::time::Duration::from_secs(5))?;

        // Snapshot this machine's local watched folders and audio output bindings
        // before overwriting `dst` with the restored backup.
        struct PreservedDir {
            path: String,
            nickname: Option<String>,
            icon: Option<String>,
            color: Option<String>,
        }
        let preserved_dirs: Vec<PreservedDir> = dst
            .prepare("SELECT path, nickname, icon, color FROM directories")
            .and_then(|mut stmt| {
                stmt.query_map([], |r| {
                    Ok(PreservedDir {
                        path: r.get(0)?,
                        nickname: r.get(1)?,
                        icon: r.get(2)?,
                        color: r.get(3)?,
                    })
                })?
                .collect()
            })
            .unwrap_or_default();
        let preserved_audio: Vec<(String, String)> = dst
            .prepare(
                "SELECT key, value FROM app_state
                 WHERE key IN ('audio_output_backend', 'audio_output_device_id', 'default_library_path')",
            )
            .and_then(|mut stmt| {
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect()
            })
            .unwrap_or_default();

        // A backup carries no sign-ins; keep any this database itself holds.
        let held_secrets = crate::secrets::hold_database_secrets(&dst);

        let backup = rusqlite::backup::Backup::new(&src, &mut dst)
            .context("failed to initialize SQLite restore backup")?;
        backup
            .run_to_completion(256, std::time::Duration::from_millis(5), None)
            .context("failed to apply staged OneDrive database restore")?;
        drop(backup);

        for dir in preserved_dirs {
            let _ = dst.execute(
                "INSERT OR IGNORE INTO directories (path, nickname, icon, color) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![dir.path, dir.nickname, dir.icon, dir.color],
            );
        }
        crate::secrets::restore_database_secrets(&dst, held_secrets);
        for (key, value) in preserved_audio {
            let _ = dst.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            );
        }
    }
    let _ = std::fs::remove_file(&pending);
    activate_pending_covers(app_data_dir);
    log::info!("Activated pending OneDrive database restore");
    Ok(())
}

impl Database {
    /// Create (or open) the Luminous database in `app_data_dir/luminous.db`.
    pub fn new(app_data_dir: PathBuf) -> Result<Self> {
        crate::test_guard::assert_safe_profile_path(&app_data_dir);

        std::fs::create_dir_all(&app_data_dir).context("failed to create app data directory")?;

        let db_path = app_data_dir.join("luminous.db");
        apply_pending_restore(&app_data_dir, &db_path)?;
        log::info!("Opening database: {}", db_path.display());

        let pool = build_pool(r2d2::Pool::builder(), &db_path, false)?;

        let db = Self {
            pool,
            schema_version: 0,
            access: DbAccess::Full,
            scan_gate: Default::default(),
        };
        let schema_version =
            migrations::run(&*db.pool.get().context("failed to get db connection")?)?;

        // Decide what this build may do before anything below (or any caller)
        // writes. A non-`Full` database is normally ahead of this build (the
        // migration that raised a floor is one this build lacks), so none ran
        // above; whatever did run, every connection from here on refuses writes.
        let access = {
            let conn = db.pool.get().context("failed to get db connection")?;
            DbAccess::for_build(
                CURRENT_SCHEMA_VERSION,
                read_app_state_floor(&conn, MIN_READER_KEY)?,
                min_writer_version(&conn)?,
            )
        };
        let db = if access.is_full() {
            db
        } else {
            log::warn!(
                "Database requires a newer Luminous than schema {CURRENT_SCHEMA_VERSION} to write to it; opening it as {access:?}"
            );
            Self {
                pool: build_pool(r2d2::Pool::builder(), &db_path, true)?,
                ..db
            }
        };

        // Both write, so only a database this build may write to gets them.
        if access.is_full() {
            db.reset_stale_sync_status();
        }
        // songs.album_key exists from migration 62 on.
        if access.is_full() && schema_version >= 62 {
            if let Err(e) = db
                .pool
                .get()
                .map_err(anyhow::Error::from)
                .and_then(|conn| crate::album_key::repair_album_keys(&conn))
            {
                log::warn!("Failed to repair album keys: {e:#}");
            }
        }

        Ok(Self {
            schema_version,
            access,
            ..db
        })
    }

    /// Nothing can be syncing when the app has only just started, so a
    /// `syncing` flag left by a crash or forced close is stale (#1491).
    fn reset_stale_sync_status(&self) {
        let Ok(conn) = self.pool.get() else { return };
        for table in ["webdav_servers", "subsonic_servers"] {
            if let Err(e) = conn.execute(
                &format!("UPDATE {table} SET sync_status = 'idle' WHERE sync_status = 'syncing'"),
                [],
            ) {
                log::warn!("Failed to reset stale sync status in {table}: {e}");
            }
        }
    }
}

/// Runs a synchronous rusqlite operation on a blocking thread rather than the
/// calling `async fn`'s tokio worker — command handlers that don't hold an
/// `AppState` mutex still ran DB work inline on the worker, which contributes
/// to the same scheduler-stall pattern #1097 fixed for the locked cases
/// (#1102). Mirrors `Player::load_loudness_settings`, the existing instance
/// of this shape; callers not already inside a `PlaylistManager`/`Player`/
/// `AudioEngine` method should use this instead of hand-rolling
/// `tokio::task::spawn_blocking` + `pool.get()`.
pub async fn run_blocking<F, R>(db: &Arc<Database>, f: F) -> Result<R>
where
    F: FnOnce(&rusqlite::Connection) -> Result<R> + Send + 'static,
    R: Send + 'static,
{
    let db = db.clone();
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().context("failed to get db connection")?;
        f(&conn)
    })
    .await
    .context("db task panicked")?
}

#[cfg(test)]
mod tests {
    use super::migrations::raise_app_state_floor;
    use super::*;

    #[derive(Debug, Default, Clone)]
    struct RecordingErrorHandler(Arc<std::sync::Mutex<Vec<String>>>);

    impl r2d2::HandleError<rusqlite::Error> for RecordingErrorHandler {
        fn handle_error(&self, error: rusqlite::Error) {
            self.0.lock().unwrap().push(error.to_string());
        }
    }

    /// A transaction that read before another connection committed could not
    /// go on to write: "database is locked", without waiting (#3409).
    #[test]
    fn a_transaction_can_write_after_reading_while_another_writer_waits() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let write = |conn: &rusqlite::Connection, key: &str| {
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, '1')",
                [key],
            )
        };

        let conn = db.pool.get().unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        tx.query_row("SELECT COUNT(*) FROM app_state", [], |r| r.get::<_, i64>(0))
            .unwrap();

        std::thread::scope(|s| {
            let other = s.spawn(|| write(&db.pool.get().unwrap(), "other"));
            // Long enough for the other writer to commit, if nothing holds it.
            std::thread::sleep(std::time::Duration::from_millis(200));
            write(&tx, "mine").unwrap();
            tx.commit().unwrap();
            other.join().unwrap().unwrap();
        });
    }

    #[test]
    fn test_pool_on_new_database_opens_every_connection_without_lock_errors() {
        // The race only shows on a database that isn't in WAL mode yet, so each
        // round uses a fresh file.
        for _ in 0..10 {
            let temp_dir = tempfile::tempdir().unwrap();
            let errors = RecordingErrorHandler::default();
            let pool = build_pool(
                r2d2::Pool::builder().error_handler(Box::new(errors.clone())),
                &temp_dir.path().join("luminous.db"),
                false,
            )
            .unwrap();
            assert_eq!(pool.state().connections, POOL_SIZE);
            assert_eq!(*errors.0.lock().unwrap(), Vec::<String>::new());
        }
    }

    #[test]
    fn test_database_initialization() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();

        let conn = db.pool.get().unwrap();
        let tables_count: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('songs', 'directories', 'playlists')",
            [],
            |r| r.get(0)
        ).unwrap();
        assert_eq!(tables_count, 3);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_schema_newer_than_app_is_not_migrated_backward() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(db.access, DbAccess::Full);
        drop(db);

        // Simulate a newer build having stamped a future schema version onto
        // this database, as if it were opened by that build previously.
        {
            let manager = SqliteConnectionManager::file(temp_dir.join("luminous.db"));
            let pool = r2d2::Pool::builder().max_size(1).build(manager).unwrap();
            let conn = pool.get().unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO schema_version (version) VALUES (?1)",
                params![CURRENT_SCHEMA_VERSION + 1],
            )
            .unwrap();
        }

        // Reopening with this (older) build must not error and must not try
        // to run migrations backward. Nothing in between was marked in
        // `BREAKING`, so the newer schema is compatible and stays writable.
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION + 1);
        assert_eq!(db.access, DbAccess::Full);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn startup_resets_stale_syncing_status() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_stale_sync_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        {
            let db = Database::new(temp_dir.clone()).unwrap();
            let conn = db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO subsonic_servers (name, url, username, password, sync_status) VALUES ('s', 'https://x', 'u', 'p', 'syncing')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO webdav_servers (name, url, sync_status) VALUES ('w', 'https://x', 'syncing')",
                [],
            )
            .unwrap();
        }
        let db = Database::new(temp_dir).unwrap();
        let conn = db.pool.get().unwrap();
        for table in ["subsonic_servers", "webdav_servers"] {
            let status: String = conn
                .query_row(&format!("SELECT sync_status FROM {table}"), [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(status, "idle", "{table}");
        }
    }

    #[test]
    fn access_rule_follows_the_floors() {
        let build = 100;
        assert_eq!(DbAccess::for_build(build, 85, 0), DbAccess::Full);
        assert_eq!(DbAccess::for_build(build, 85, 100), DbAccess::Full);
        assert_eq!(DbAccess::for_build(build, 85, 101), DbAccess::ReadOnly);
        assert_eq!(DbAccess::for_build(build, 101, 101), DbAccess::Blocked);
        assert_eq!(DbAccess::for_build(build, 101, 0), DbAccess::Blocked);
    }

    /// Stamps `key` onto the database at `dir`, as a newer build's migration would.
    fn stamp_floor(dir: &std::path::Path, key: &str, version: i32) {
        let conn = rusqlite::Connection::open(dir.join("luminous.db")).unwrap();
        raise_app_state_floor(&conn, key, version).unwrap();
    }

    #[test]
    fn a_database_that_is_only_newer_stays_fully_writable() {
        let dir = tempfile::tempdir().unwrap();
        drop(Database::new(dir.path().to_path_buf()).unwrap());
        {
            let conn = rusqlite::Connection::open(dir.path().join("luminous.db")).unwrap();
            conn.execute(
                "INSERT INTO schema_version (version) VALUES (?1)",
                params![CURRENT_SCHEMA_VERSION + 5],
            )
            .unwrap();
        }
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(db.access, DbAccess::Full);
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('t', '1')",
                [],
            )
            .expect("an additive-only newer database accepts writes");
    }

    #[test]
    fn a_writer_floor_above_this_build_opens_read_only_and_sqlite_refuses_writes() {
        let dir = tempfile::tempdir().unwrap();
        drop(Database::new(dir.path().to_path_buf()).unwrap());
        stamp_floor(dir.path(), "min_writer_version", CURRENT_SCHEMA_VERSION + 1);

        let db = Database::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(db.access, DbAccess::ReadOnly);
        // Every pooled connection is query_only, not just the first one.
        let conns: Vec<_> = (0..3).map(|_| db.pool.get().unwrap()).collect();
        for conn in &conns {
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM songs", [], |r| r.get(0))
                .expect("reads still work");
            assert_eq!(n, 0);
            let err = conn
                .execute(
                    "INSERT OR REPLACE INTO app_state (key, value) VALUES ('t', '1')",
                    [],
                )
                .expect_err("writes are refused");
            assert!(err.to_string().contains("readonly"), "{err}");
        }
    }

    #[test]
    fn a_reader_floor_above_this_build_blocks_and_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        drop(Database::new(dir.path().to_path_buf()).unwrap());
        stamp_floor(dir.path(), "min_reader_version", CURRENT_SCHEMA_VERSION + 1);

        let db = Database::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(db.access, DbAccess::Blocked);
        assert!(db
            .pool
            .get()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('t', '1')",
                []
            )
            .is_err());
    }

    #[test]
    fn record_tag_write_stores_the_new_stamp_and_keeps_fresh_analysis_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let edited_path = dir.path().join("edited.flac");
        std::fs::write(&edited_path, [0u8; 20]).unwrap();
        let other_path = dir.path().join("other.flac");
        std::fs::write(&other_path, [0u8; 20]).unwrap();
        let add_song = |path: &std::path::Path| -> i64 {
            conn.execute(
                "INSERT INTO songs (path, title, source, mtime, filesize) VALUES (?1, 'T', 0, 100, 10)",
                params![path.to_string_lossy()],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let edited = add_song(&edited_path);
        let other = add_song(&other_path);

        // Fresh, legacy (no filesize), and stale analysis of the edited file.
        conn.execute(
            "INSERT INTO song_provenance (song_id, mtime, filesize, verdict) VALUES (?1, 100, 10, 'authentic')",
            params![edited],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO song_musical_analysis (song_id, mtime, version) VALUES (?1, 100, 1)",
            params![edited],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, filesize, status) VALUES (?1, 50, 10, 'ok')",
            params![edited],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, filesize, status) VALUES (?1, 100, 10, 'ok')",
            params![other],
        )
        .unwrap();

        record_tag_write(&conn, &edited_path);

        let (disk_mtime, disk_size) = crate::tag_history::file_mtime_and_size(&edited_path);
        let recorded: (Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT mtime, filesize FROM songs WHERE id = ?1",
                params![edited],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(recorded, (disk_mtime, disk_size));
        assert_eq!(disk_size, Some(20));

        let fresh = |table: &str, alias: &str, song_id: i64| -> bool {
            conn.query_row(
                &format!(
                    "SELECT {f} FROM songs s JOIN {table} {alias} ON {alias}.song_id = s.id WHERE s.id = ?1",
                    f = sql_stamp_fresh(alias)
                ),
                params![song_id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert!(fresh("song_provenance", "p", edited));
        assert!(fresh("song_musical_analysis", "a", edited));
        assert!(
            !fresh("song_integrity", "i", edited),
            "already stale stays stale"
        );
        let other_stamp: (i64, i64) = conn
            .query_row(
                "SELECT mtime, filesize FROM song_integrity WHERE song_id = ?1",
                params![other],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(other_stamp, (100, 10), "other files are untouched");

        // A file that can no longer be read keeps the stamp it had.
        std::fs::remove_file(&edited_path).unwrap();
        record_tag_write(&conn, &edited_path);
        assert!(fresh("song_provenance", "p", edited));
    }
}
