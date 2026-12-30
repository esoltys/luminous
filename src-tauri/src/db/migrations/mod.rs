//! The schema migrations and the runner that applies them on open.

use anyhow::Result;
use rusqlite::params;

mod v001_033;
mod v034_049;
mod v050_071;
mod v072_101;
mod v102_128;

pub use v001_033::TAG_HIERARCHY_TABLES_SQL;
pub use v034_049::ARTIST_TAG_HIERARCHY_TABLES_SQL;
#[cfg(test)]
pub(crate) use v102_128::CUSTOM_COVERS_SCHEMA;

/// Current schema version. Increment when adding migrations.
pub const CURRENT_SCHEMA_VERSION: i32 = 128;

struct Migration {
    version: i32,
    description: &'static str,
    apply: fn(&rusqlite::Connection) -> Result<()>,
    autocommit: bool,
}

impl Migration {
    /// A standard migration that [`run`] batches inside a `BEGIN IMMEDIATE`
    /// transaction with its neighbors.
    const fn new(
        version: i32,
        description: &'static str,
        apply: fn(&rusqlite::Connection) -> Result<()>,
    ) -> Self {
        Self {
            version,
            description,
            apply,
            autocommit: false,
        }
    }

    /// A migration whose `apply` must enter in SQLite autocommit mode rather
    /// than inside [`run`]'s batched `BEGIN IMMEDIATE` transaction. Use this
    /// for SQLite's 12-step table-rebuild procedure, which toggles
    /// `PRAGMA foreign_keys = OFF` (silently ignored inside an active
    /// transaction) and then opens its own transaction.
    const fn autocommit(
        version: i32,
        description: &'static str,
        apply: fn(&rusqlite::Connection) -> Result<()>,
    ) -> Self {
        Self {
            version,
            description,
            apply,
            autocommit: true,
        }
    }
}

/// Every migration this build knows how to run, in ascending version order,
/// split into files by version range. [`run`] applies each one that the database
/// has no `schema_version` row for, then records it, exactly as if each were its
/// own step. Add new migrations to the end of the last file
/// (start a new file when it grows large) and bump `CURRENT_SCHEMA_VERSION` to
/// match.
///
/// If a migration changes how or what existing data means (not merely adds to
/// it), also list its version in `BREAKING`: `Break::Write` when older builds
/// can still read the data but would corrupt it by writing, `Break::Read` when
/// they cannot read it correctly (a dropped or renamed table or column, or a
/// column that means something else). Additive migrations stay out of that list.
fn all() -> impl Iterator<Item = &'static Migration> {
    [
        v001_033::LIST,
        v034_049::LIST,
        v050_071::LIST,
        v072_101::LIST,
        v102_128::LIST,
    ]
    .into_iter()
    .flatten()
}

/// How an older build must treat a database once a migration has run. A
/// migration not listed in `BREAKING` is compatible: older builds carry on as
/// before. Modelled on ext2's compat / ro_compat / incompat feature flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Break {
    /// ro_compat: the data still reads correctly, but an older build writing
    /// back what it believes the data looks like would corrupt it (a change to
    /// how playlists or preferences are stored or interpreted). Raises
    /// `app_state.min_writer_version`.
    // No shipped migration is marked yet; the first one that needs it removes this.
    #[allow(dead_code)]
    Write,
    /// incompat: a table or column was dropped or renamed, or its meaning
    /// changed, so an older build cannot even read it correctly. Raises
    /// `app_state.min_reader_version` (and, since reading is a precondition of
    /// writing, `min_writer_version` too).
    Read,
}

/// Migrations an older build must not treat as additive, and how (`Break`).
/// Applying one raises the matching `app_state` floor to its version; a build
/// whose `CURRENT_SCHEMA_VERSION` is below a floor takes the matching `DbAccess`
/// (see `Database::access`). `Break::Read` also breaks external readers of
/// `luminous.db` (tools such as luminous-mcp that open it directly), which warn
/// exactly when `min_reader_version` exceeds the schema they were written
/// against. Additive migrations never belong here. Documented in
/// docs/ARCHITECTURE.md ("Compatibility tiers").
const BREAKING: &[(i32, Break)] = &[];

/// `min_reader_version` for a database that has none: the schema version
/// luminous-mcp targets. Migrations 86–110 were audited and none removed or
/// reinterpreted anything readers use (90 retired the unused `radio_channels`
/// scaffolding), so 85 is the floor.
const MIN_READER_BASELINE: i32 = 85;

/// `app_state` keys of the two floors (see `BREAKING`).
pub(super) const MIN_READER_KEY: &str = "min_reader_version";

pub(super) const MIN_WRITER_KEY: &str = "min_writer_version";

/// Raises `app_state.min_reader_version` to `version` unless it is already
/// higher; the value only ever increases. Migration 111 uses it to seed the
/// baseline, which also keeps a higher value a `Break::Read` migration
/// already set earlier in the same run.
fn raise_min_reader_version(conn: &rusqlite::Connection, version: i32) -> Result<()> {
    raise_app_state_floor(conn, MIN_READER_KEY, version)
}

/// Raises `app_state.min_writer_version` the same way. No row means no
/// restriction, so databases from before this key existed need no seeding.
fn raise_min_writer_version(conn: &rusqlite::Connection, version: i32) -> Result<()> {
    raise_app_state_floor(conn, MIN_WRITER_KEY, version)
}

/// Records that migration `version` is a `kind` break. `Break::Read` raises the
/// writer floor too, so `min_writer_version >= min_reader_version` always holds
/// and a database an older build cannot read is never one it may write.
fn raise_floors_for(conn: &rusqlite::Connection, version: i32, kind: Break) -> Result<()> {
    if kind == Break::Read {
        raise_min_reader_version(conn, version)?;
    }
    raise_min_writer_version(conn, version)
}

pub(super) fn raise_app_state_floor(
    conn: &rusqlite::Connection,
    key: &str,
    version: i32,
) -> Result<()> {
    conn.execute(
        "INSERT INTO app_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value =
             MAX(CAST(value AS INTEGER), CAST(excluded.value AS INTEGER))",
        params![key, version],
    )?;
    Ok(())
}

/// Runs any migrations this build knows about and returns the resulting schema
/// version. If the database is already ahead of `CURRENT_SCHEMA_VERSION` (opened
/// by a newer build previously), it already has a row for every migration here,
/// so none runs and the on-disk version is returned unchanged — see
/// `Database::access`.
pub(super) fn run(conn: &rusqlite::Connection) -> Result<i32> {
    run_list(conn, all())
}

fn run_list<'a>(
    conn: &rusqlite::Connection,
    migrations: impl IntoIterator<Item = &'a Migration>,
) -> Result<i32> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_version (version INTEGER PRIMARY KEY);")?;

    let version: i32 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    // Check each migration's own recorded row rather than relying on MAX(version)
    // being contiguous — an interrupted run in the past can leave a gap (e.g. a
    // later migration's row present but an earlier one's missing), and MAX alone
    // would then skip that earlier migration forever since it never re-evaluates
    // versions below the max.
    let mut applied_versions: std::collections::HashSet<i32> = {
        let mut stmt = conn.prepare("SELECT version FROM schema_version")?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    // A brand-new database runs every migration, so naming each says nothing;
    // an upgrade names the ones it runs, to show where a failed one stopped.
    let is_new = applied_versions.is_empty();
    if is_new {
        log::info!("Creating a new database at schema version {CURRENT_SCHEMA_VERSION}");
    } else {
        log::info!("Database schema version: {version} (current: {CURRENT_SCHEMA_VERSION})");
    }

    // Batch contiguous migrations into a single transaction so initializing
    // a database does not pay 120+ separate auto-commit WAL flushes.
    // Table-rebuild migrations (see `Migration::autocommit`) toggle
    // `PRAGMA foreign_keys = OFF`, which SQLite ignores inside an active
    // transaction, so commit any open batch before them.
    let mut in_batch_tx = false;
    let run_result = (|| -> Result<()> {
        for migration in migrations {
            if !applied_versions.contains(&migration.version) {
                if migration.autocommit && in_batch_tx {
                    conn.execute_batch("COMMIT;")?;
                    in_batch_tx = false;
                } else if !migration.autocommit && !in_batch_tx {
                    conn.execute_batch("BEGIN IMMEDIATE;")?;
                    in_batch_tx = true;
                }

                if !is_new {
                    log::info!(
                        "Running migration {}: {}",
                        migration.version,
                        migration.description
                    );
                }
                (migration.apply)(conn)?;
                conn.execute(
                    "INSERT OR REPLACE INTO schema_version (version) VALUES (?1)",
                    params![migration.version],
                )?;
                if let Some((v, kind)) = BREAKING.iter().find(|(v, _)| *v == migration.version) {
                    raise_floors_for(conn, *v, *kind)?;
                }
                applied_versions.insert(migration.version);
            }
        }
        if in_batch_tx {
            conn.execute_batch("COMMIT;")?;
            in_batch_tx = false;
        }
        Ok(())
    })();
    if run_result.is_err() && in_batch_tx {
        let _ = conn.execute_batch("ROLLBACK;");
    }
    run_result?;

    if version > CURRENT_SCHEMA_VERSION {
        log::warn!(
            "Database schema version {version} is newer than this app supports (max {CURRENT_SCHEMA_VERSION}) — was this database last opened by a newer version of Luminous? Skipping migrations; some data may not load until you update the app."
        );
        // No migration above ran, so the on-disk version is unchanged.
        return Ok(version);
    }

    // Every migration up to CURRENT_SCHEMA_VERSION ran above.
    Ok(CURRENT_SCHEMA_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::*;

    #[test]
    fn test_reopen_heals_a_gap_left_by_an_interrupted_migration() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration_gap_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        // Simulate an interrupted migration 23: its schema_version row never
        // got written even though every migration around it did, and its
        // column was never added — as would happen if the app crashed
        // between `apply()` completing for a later migration and 23's own
        // `INSERT INTO schema_version`. A MAX(version)-based runner would
        // see 26 as the max and conclude 23 (< 26) already ran.
        {
            let conn = db.pool.get().unwrap();
            conn.execute("DELETE FROM schema_version WHERE version = 23", [])
                .unwrap();
            conn.execute("ALTER TABLE songs DROP COLUMN not_included", [])
                .unwrap();
        }
        drop(db);

        let reopened = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(reopened.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = reopened.pool.get().unwrap();
        let has_not_included: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'not_included'")
            .unwrap()
            .exists([])
            .unwrap();
        assert!(
            has_not_included,
            "reopening should have re-run migration 23 and healed the gap"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    fn min_reader_version(conn: &rusqlite::Connection) -> i32 {
        conn.query_row(
            "SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'min_reader_version'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn min_reader_version_is_seeded_at_the_baseline_and_never_exceeds_the_schema() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        let floor = min_reader_version(&conn);
        assert_eq!(
            floor,
            BREAKING
                .iter()
                .filter(|(_, kind)| *kind == Break::Read)
                .map(|(v, _)| *v)
                .fold(MIN_READER_BASELINE, i32::max)
        );
        assert!(floor <= CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn min_reader_version_survives_an_upgrade_from_before_it_existed() {
        let temp_dir = tempfile::tempdir().unwrap();
        let path = temp_dir.path().to_path_buf();
        {
            let db = Database::new(path.clone()).unwrap();
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "DELETE FROM app_state WHERE key = 'min_reader_version';
                 DELETE FROM schema_version WHERE version >= 111;",
            )
            .unwrap();
        }
        let db = Database::new(path).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = db.pool.get().unwrap();
        assert_eq!(min_reader_version(&conn), MIN_READER_BASELINE);
    }

    #[test]
    fn raising_min_reader_version_only_ever_increases_it() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        raise_min_reader_version(&conn, 120).unwrap();
        assert_eq!(min_reader_version(&conn), 120);
        raise_min_reader_version(&conn, 100).unwrap();
        assert_eq!(
            min_reader_version(&conn),
            120,
            "a lower version must not lower it"
        );
        raise_min_reader_version(&conn, MIN_READER_BASELINE).unwrap();
        assert_eq!(
            min_reader_version(&conn),
            120,
            "re-seeding keeps a higher value"
        );
    }

    #[test]
    fn breaking_lists_only_real_migrations_once() {
        for (v, _) in BREAKING {
            assert!(
                all().any(|m| m.version == *v),
                "BREAKING names migration {v}, which does not exist"
            );
            assert_eq!(
                BREAKING.iter().filter(|(w, _)| w == v).count(),
                1,
                "BREAKING names migration {v} twice"
            );
        }
    }

    fn stored_min_writer_version(conn: &rusqlite::Connection) -> Option<i32> {
        conn.query_row(
            "SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'min_writer_version'",
            [],
            |r| r.get(0),
        )
        .ok()
    }

    #[test]
    fn a_write_break_raises_only_the_writer_floor_and_a_read_break_raises_both() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let reader_before = min_reader_version(&conn);
        assert_eq!(
            stored_min_writer_version(&conn),
            None,
            "no row means no restriction"
        );

        raise_floors_for(&conn, 200, Break::Write).unwrap();
        assert_eq!(stored_min_writer_version(&conn), Some(200));
        assert_eq!(min_reader_version(&conn), reader_before);

        raise_floors_for(&conn, 210, Break::Read).unwrap();
        assert_eq!(stored_min_writer_version(&conn), Some(210));
        assert_eq!(min_reader_version(&conn), 210);

        raise_floors_for(&conn, 150, Break::Write).unwrap();
        assert_eq!(stored_min_writer_version(&conn), Some(210), "never lowered");
    }

    #[test]
    fn versions_run_from_one_to_the_current_schema_version_without_gaps() {
        let versions: Vec<i32> = all().map(|m| m.version).collect();
        assert_eq!(versions, (1..=CURRENT_SCHEMA_VERSION).collect::<Vec<_>>());
    }

    #[test]
    fn autocommit_migration_commits_open_batch_before_and_resumes_after() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let migrations = [
            Migration::new(1, "before autocommit", |c| {
                assert!(
                    !c.is_autocommit(),
                    "regular migration should run in a batch tx"
                );
                Ok(())
            }),
            Migration::autocommit(2, "requires autocommit", |c| {
                assert!(
                    c.is_autocommit(),
                    "autocommit migration must enter outside a tx"
                );
                Ok(())
            }),
            Migration::new(3, "after autocommit", |c| {
                assert!(
                    !c.is_autocommit(),
                    "batch tx should resume after autocommit migration"
                );
                Ok(())
            }),
        ];

        run_list(&conn, migrations.iter()).unwrap();
        assert!(
            conn.is_autocommit(),
            "runner must commit the trailing batch tx"
        );
    }
}
