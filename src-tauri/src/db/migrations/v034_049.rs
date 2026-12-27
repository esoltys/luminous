//! Migrations 34 to 49.

use super::Migration;
use anyhow::Result;
use rusqlite::params;

pub(super) const LIST: &[Migration] = &[
    Migration {
        version: 34,
        description: "relax songs.path from UNIQUE to UNIQUE(path, beginning_nanosec) for CUE sheet tracks (#78)",
        apply: rebuild_songs_table_without_path_unique,
    },
    Migration {
        version: 35,
        description: "update default target_lufs to -16.0 and drop unused crossfade keys (#946)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_35)?),
    },
    Migration {
        version: 36,
        description: "album_profiles table for album curation, notes, and external links (#950)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_36)?),
    },
    Migration {
        version: 37,
        description: "drop album_profiles.tags -- consolidated into the single embedded songs.genre tag list (#962)",
        apply: |conn| {
            let has_tags: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('album_profiles') WHERE name = 'tags'")?
                .exists([])?;
            if has_tags {
                conn.execute_batch(MIGRATION_37)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 38,
        description: "artist_tag_groups/artist_tag_assignments for single-layer artist tag hierarchy (#1105)",
        apply: |conn| {
            conn.execute_batch(ARTIST_TAG_HIERARCHY_TABLES_SQL)?;
            seed_artist_tag_hierarchy(conn)
        },
    },
    Migration {
        version: 39,
        description: "musicbrainz_artist_id column on artist_profiles for Retrieve Artist Details (#1123)",
        apply: |conn| {
            let has_musicbrainz_artist_id: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_profiles') WHERE name = 'musicbrainz_artist_id'",
                )?
                .exists([])?;
            if !has_musicbrainz_artist_id {
                conn.execute_batch(MIGRATION_39)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 40,
        description: "auto_sync_enabled and sync_interval_minutes columns on webdav_servers for periodic auto-sync (#1082)",
        apply: |conn| {
            let has_auto_sync_enabled: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('webdav_servers') WHERE name = 'auto_sync_enabled'",
                )?
                .exists([])?;
            if !has_auto_sync_enabled {
                conn.execute_batch(MIGRATION_40)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 41,
        description: "fetched_image_filename/fetched_image_source columns on artist_profiles for Retrieve Artist Image (#1127)",
        apply: |conn| {
            let has_fetched_image_filename: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_profiles') WHERE name = 'fetched_image_filename'",
                )?
                .exists([])?;
            if !has_fetched_image_filename {
                conn.execute_batch(MIGRATION_41)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 42,
        description: "sort_name, artist_type, gender, begin_date, end_date, ended, begin_area_name/mbid, area_name/mbid columns on artist_context_enrichment (#1128)",
        apply: |conn| {
            let has_sort_name: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_context_enrichment') WHERE name = 'sort_name'",
                )?
                .exists([])?;
            if !has_sort_name {
                conn.execute_batch(MIGRATION_42)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 43,
        description: "details_fetched and image_fetched on artist_profiles, details_fetched on album_profiles (#1143)",
        apply: |conn| {
            let has_details_fetched: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_profiles') WHERE name = 'details_fetched'",
                )?
                .exists([])?;
            if !has_details_fetched {
                conn.execute_batch(MIGRATION_43)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 44,
        description: "subsonic_servers, subsonic_cache, and subsonic_album_cache tables for OpenSubsonic servers (#916, #1161)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_44)?),
    },
    Migration {
        version: 45,
        description: "fingerprint column on subsonic_cache so a sync can skip unchanged tracks (#1162)",
        apply: |conn| {
            let has_fingerprint: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('subsonic_cache') WHERE name = 'fingerprint'")?
                .exists([])?;
            if !has_fingerprint {
                conn.execute_batch(MIGRATION_45)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 46,
        description: "subsonic_scrobble_queue retry queue for plays reported to OpenSubsonic servers (#1165)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_46)?),
    },
    Migration {
        version: 47,
        description: "auth_mode column on subsonic_servers for legacy password and API key sign-in (#1167)",
        apply: |conn| {
            let has_auth_mode: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('subsonic_servers') WHERE name = 'auth_mode'")?
                .exists([])?;
            if !has_auth_mode {
                conn.execute_batch(MIGRATION_47)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 48,
        description: "fetched logo/background filenames and attempted flags on artist_profiles for fanart.tv artwork (#1276)",
        apply: |conn| {
            let has_logo: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_profiles') WHERE name = 'fetched_logo_filename'",
                )?
                .exists([])?;
            if !has_logo {
                conn.execute_batch(MIGRATION_48)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 49,
        description: "fetched cover/disc filenames and attempted flags on album_profiles for fanart.tv artwork (#1277)",
        apply: |conn| {
            let has_cover: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('album_profiles') WHERE name = 'fetched_cover_filename'",
                )?
                .exists([])?;
            if !has_cover {
                conn.execute_batch(MIGRATION_49)?;
            }
            Ok(())
        },
    },
];

// ---------------------------------------------------------------------------
// Migration 34: relax `songs.path` from a plain UNIQUE column to a composite
// UNIQUE(path, beginning_nanosec) index, so multiple CUE sheet tracks (#78)
// can share one physical media file's path — differentiated by their INDEX 01
// start offset. Plain (non-CUE) songs keep beginning_nanosec = 0, so their
// uniqueness is unaffected.
//
// SQLite has no `ALTER TABLE ... DROP CONSTRAINT`, so this does the standard
// SQLite table rebuild: create `songs_new` without the column-level UNIQUE,
// copy every row across (`SELECT *`), drop the old table, and rename. Unlike
// every other migration in this file, the new table's column list isn't a
// fixed SQL string — it's built at runtime from `PRAGMA table_info(songs)`
// (see `rebuild_songs_table_without_path_unique` below), so this migration
// stays correct regardless of which other, unrelated `songs`-column
// migrations happen to have already run on this database (a real scenario in
// this codebase: parallel feature branches occasionally pick the same next
// migration version number against a shared dev app-data folder, and
// whichever runs first "claims" that version — a fixed column list here
// would silently drop any column added by a same-numbered sibling migration
// instead of preserving it). `PRAGMA table_info` never reports a column-level
// UNIQUE (that's a separate index), so simply not re-declaring one is exactly
// how this drops it.
//
// The whole rebuild is one transaction, so a crash mid-migration leaves the
// original `songs` table untouched rather than half-renamed. `PRAGMA
// foreign_keys` is toggled off/on around (not inside) that transaction, per
// SQLite's rule that it can't change mid-transaction — other tables'
// `REFERENCES songs(id)` stay valid across the rebuild since every row keeps
// its original `id`, and SQLite re-syncs the AUTOINCREMENT sequence and the
// `sqlite_sequence` name entry automatically on RENAME TO.
// ---------------------------------------------------------------------------
fn rebuild_songs_table_without_path_unique(conn: &rusqlite::Connection) -> Result<()> {
    // Idempotency / interrupted-run safety: if a previous attempt already got
    // as far as creating the new unique index, the rebuild already happened.
    let already_done: bool = conn
        .prepare(
            "SELECT 1 FROM sqlite_master WHERE type='index' AND tbl_name='songs' AND name='idx_songs_path_begin'",
        )?
        .exists([])?;
    if already_done {
        return Ok(());
    }

    struct ColumnDef {
        name: String,
        ty: String,
        notnull: bool,
        dflt_value: Option<String>,
        pk: bool,
    }

    let mut stmt = conn.prepare("SELECT cid, name, type, \"notnull\", dflt_value, pk FROM pragma_table_info('songs') ORDER BY cid")?;
    let columns: Vec<ColumnDef> = stmt
        .query_map([], |row| {
            Ok(ColumnDef {
                name: row.get(1)?,
                ty: row.get(2)?,
                notnull: row.get::<_, i64>(3)? != 0,
                dflt_value: row.get(4)?,
                pk: row.get::<_, i64>(5)? != 0,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    drop(stmt);

    let mut col_defs = Vec::with_capacity(columns.len());
    for col in &columns {
        let mut def = format!("{} {}", col.name, col.ty);
        if col.pk {
            // `id` is this table's only primary key column, and always has
            // been AUTOINCREMENT — `pragma_table_info` reports `pk` but not
            // AUTOINCREMENT, so that part is a known invariant, not derived.
            def.push_str(" PRIMARY KEY AUTOINCREMENT");
        } else if col.notnull {
            def.push_str(" NOT NULL");
        }
        if let Some(d) = &col.dflt_value {
            // `dflt_value` comes back with any wrapping parens already
            // stripped for expression defaults (e.g. `strftime(...)` for
            // `added`) but bare for literal defaults (e.g. `0`) — wrapping
            // every default in parens is valid SQLite for both cases, so
            // there's no need to tell them apart.
            def.push_str(&format!(" DEFAULT ({d})"));
        }
        col_defs.push(def);
    }
    let create_songs_new = format!("CREATE TABLE songs_new ({})", col_defs.join(", "));

    conn.execute_batch("PRAGMA foreign_keys=OFF;")?;
    let rebuild = (|| -> Result<()> {
        conn.execute_batch("BEGIN TRANSACTION;")?;
        conn.execute_batch("DROP TABLE IF EXISTS songs_new;")?;
        conn.execute_batch(&create_songs_new)?;
        conn.execute_batch(
            "INSERT INTO songs_new SELECT * FROM songs;
             DROP TABLE songs;
             ALTER TABLE songs_new RENAME TO songs;

             CREATE UNIQUE INDEX IF NOT EXISTS idx_songs_path_begin ON songs(path, beginning_nanosec);
             CREATE INDEX IF NOT EXISTS idx_songs_artist   ON songs(artist);
             CREATE INDEX IF NOT EXISTS idx_songs_album    ON songs(album);
             CREATE INDEX IF NOT EXISTS idx_songs_genre    ON songs(genre);
             CREATE INDEX IF NOT EXISTS idx_songs_mtime    ON songs(mtime);
             CREATE INDEX IF NOT EXISTS idx_songs_source   ON songs(source);

             CREATE TRIGGER IF NOT EXISTS songs_ai AFTER INSERT ON songs BEGIN
                 INSERT INTO songs_fts(rowid, title, artist, album, album_artist, composer, performer, genre)
                 VALUES (new.id, new.title, new.artist, new.album, new.album_artist,
                         new.composer, new.performer, new.genre);
             END;

             CREATE TRIGGER IF NOT EXISTS songs_ad AFTER DELETE ON songs BEGIN
                 INSERT INTO songs_fts(songs_fts, rowid, title, artist, album, album_artist, composer, performer, genre)
                 VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist,
                         old.composer, old.performer, old.genre);
             END;

             CREATE TRIGGER IF NOT EXISTS songs_au AFTER UPDATE ON songs BEGIN
                 INSERT INTO songs_fts(songs_fts, rowid, title, artist, album, album_artist, composer, performer, genre)
                 VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist,
                         old.composer, old.performer, old.genre);
                 INSERT INTO songs_fts(rowid, title, artist, album, album_artist, composer, performer, genre)
                 VALUES (new.id, new.title, new.artist, new.album, new.album_artist,
                         new.composer, new.performer, new.genre);
             END;",
        )?;
        conn.execute_batch("COMMIT;")?;
        Ok(())
    })();
    if rebuild.is_err() {
        let _ = conn.execute_batch("ROLLBACK;");
    }
    // Always try to restore enforcement, even if the rebuild failed.
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    rebuild
}

// ---------------------------------------------------------------------------
// Migration 35: update default target_lufs from -18.0 to -16.0 (#946) and clean
// up dead crossfade keys from app_state.
// ---------------------------------------------------------------------------
const MIGRATION_35: &str = "
UPDATE loudness_settings SET target_lufs = -16.0 WHERE id = 1 AND target_lufs = -18.0;
DELETE FROM app_state WHERE key IN ('crossfade_manual_enabled', 'crossfade_manual_duration_ms');
";

// ---------------------------------------------------------------------------
// Migration 36: album_profiles — customizable album description/liner notes,
// website, curated tags, and release-specific external links (#950).
// Keyed by album name matching songs.album.
// ---------------------------------------------------------------------------
const MIGRATION_36: &str = "
CREATE TABLE IF NOT EXISTS album_profiles (
    album_key TEXT PRIMARY KEY,
    artist_key TEXT,
    description TEXT,
    website TEXT,
    tags TEXT NOT NULL DEFAULT '[]',
    links TEXT NOT NULL DEFAULT '[]'
);
";

// ---------------------------------------------------------------------------
// Migration 37: drop album_profiles.tags (#962) — album detail view had two
// independent, disagreeing tag lists: this curated DB-only column (editable
// via the album profile editor) and the embedded `songs.genre` ID3 tag
// (editable via the album tag editor), silently merged for display in the
// header's genre chip row so neither editor's own field matched what was
// shown. The two editors are consolidated into one, backed solely by the
// embedded genre tag — the only list that's ever actually written to disk —
// so there's exactly one source of truth. Any tags a user had already saved
// here are not migrated forward into `songs.genre`: this table shipped only
// on the still-unreleased 2.0 line, so no released version ever wrote real
// user data into it.
// ---------------------------------------------------------------------------
const MIGRATION_37: &str = "
ALTER TABLE album_profiles DROP COLUMN tags;
";

// ---------------------------------------------------------------------------
// Migration 38: artist_tag_groups/artist_tag_assignments — a persisted,
// curatable Artist Tags hierarchy (#1105).
// ---------------------------------------------------------------------------
pub const ARTIST_TAG_HIERARCHY_TABLES_SQL: &str = "
CREATE TABLE IF NOT EXISTS artist_tag_groups (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color_index INTEGER NOT NULL DEFAULT 0,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_custom   INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS artist_tag_assignments (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    tag_name    TEXT NOT NULL UNIQUE COLLATE NOCASE,
    group_id    INTEGER NOT NULL REFERENCES artist_tag_groups(id) ON DELETE CASCADE,
    sort_order  INTEGER NOT NULL DEFAULT 0
);
";

// ---------------------------------------------------------------------------
// Migration 39: artist_profiles.musicbrainz_artist_id — the artist's
// MusicBrainz ID, distinct from any per-song tagged MBID, captured from a
// release-group's `artist-credit` during "Retrieve Album Details" or from a
// song's tagged MBID as a fallback. Drives "Retrieve Artist Details" (#1123).
// ---------------------------------------------------------------------------
const MIGRATION_39: &str = "
ALTER TABLE artist_profiles ADD COLUMN musicbrainz_artist_id TEXT;
";

// ---------------------------------------------------------------------------
// Migration 40: auto_sync_enabled and sync_interval_minutes on webdav_servers
// (#1082). WebDAV has no filesystem-watch equivalent to notice remote
// changes, so each server that opts in gets its own periodic-poll schedule
// instead — see `remote_scheduler::AutoSyncScheduler`.
// ---------------------------------------------------------------------------
const MIGRATION_40: &str = "
ALTER TABLE webdav_servers ADD COLUMN auto_sync_enabled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE webdav_servers ADD COLUMN sync_interval_minutes INTEGER NOT NULL DEFAULT 60;
";

// ---------------------------------------------------------------------------
// Migration 41: artist_profiles.fetched_image_filename/fetched_image_source —
// an artist portrait fetched via "Retrieve Artist Image" (#1127) from fanart.tv
// or, lacking an API key/match, Wikidata's P18 property. Cached under
// `CoverManager`'s covers_dir, same convention as `songs.art_automatic`.
// ---------------------------------------------------------------------------
const MIGRATION_41: &str = "
ALTER TABLE artist_profiles ADD COLUMN fetched_image_filename TEXT;
ALTER TABLE artist_profiles ADD COLUMN fetched_image_source TEXT;
";

// ---------------------------------------------------------------------------
// Migration 42: artist_context_enrichment structured artist fields —
// sort name, gender, life span (begin, end, ended), birth/formation place
// (begin_area), and containing country/area from MusicBrainz (#1128).
// ---------------------------------------------------------------------------
const MIGRATION_42: &str = "
ALTER TABLE artist_context_enrichment ADD COLUMN sort_name TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN artist_type TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN gender TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN begin_date TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN end_date TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN ended INTEGER;
ALTER TABLE artist_context_enrichment ADD COLUMN begin_area_name TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN begin_area_mbid TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN area_name TEXT;
ALTER TABLE artist_context_enrichment ADD COLUMN area_mbid TEXT;
";

// ---------------------------------------------------------------------------
// Migration 43: details_fetched and image_fetched on artist_profiles,
// details_fetched on album_profiles (#1143).
// ---------------------------------------------------------------------------
const MIGRATION_43: &str = "
ALTER TABLE artist_profiles ADD COLUMN details_fetched INTEGER NOT NULL DEFAULT 0;
ALTER TABLE artist_profiles ADD COLUMN image_fetched INTEGER NOT NULL DEFAULT 0;
ALTER TABLE album_profiles ADD COLUMN details_fetched INTEGER NOT NULL DEFAULT 0;
";

// ---------------------------------------------------------------------------
// Migration 44: OpenSubsonic servers (#916, #1161). Songs synced from a
// server live in `songs` with `source = 5` and a credential-free
// `subsonic://{server_id}/{track_id}` path; `subsonic_cache` maps each remote
// track to its song row and remembers the last rating/star seen on the
// server, so a sync only adopts server-side changes made since then (and
// never clobbers a local edit). `subsonic_album_cache` does the same for
// album stars/ratings, keyed to `album_ratings.album_key`.
// ---------------------------------------------------------------------------
const MIGRATION_44: &str = "
CREATE TABLE IF NOT EXISTS subsonic_servers (
    id                    INTEGER PRIMARY KEY AUTOINCREMENT,
    name                  TEXT NOT NULL,
    url                   TEXT NOT NULL,
    username              TEXT NOT NULL,
    password              TEXT,
    enabled               BOOLEAN NOT NULL DEFAULT 1,
    sync_status           TEXT NOT NULL DEFAULT 'idle',
    last_synced_at        INTEGER,
    created_at            INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    nickname              TEXT,
    icon                  TEXT,
    color                 TEXT,
    auto_sync_enabled     INTEGER NOT NULL DEFAULT 0,
    sync_interval_minutes INTEGER NOT NULL DEFAULT 60,
    report_plays          INTEGER NOT NULL DEFAULT 1,
    server_type           TEXT,
    server_version        TEXT,
    extensions_json       TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE IF NOT EXISTS subsonic_cache (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id      INTEGER NOT NULL REFERENCES subsonic_servers(id) ON DELETE CASCADE,
    remote_id      TEXT NOT NULL,
    song_id        INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    album_id       TEXT,
    cover_art_id   TEXT,
    server_rating  INTEGER,
    server_starred INTEGER NOT NULL DEFAULT 0,
    cached_at      INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    UNIQUE(server_id, remote_id)
);
CREATE INDEX IF NOT EXISTS idx_subsonic_cache_song ON subsonic_cache(song_id);

CREATE TABLE IF NOT EXISTS subsonic_album_cache (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id       INTEGER NOT NULL REFERENCES subsonic_servers(id) ON DELETE CASCADE,
    remote_album_id TEXT NOT NULL,
    album_key       TEXT NOT NULL,
    server_rating   INTEGER,
    server_starred  INTEGER NOT NULL DEFAULT 0,
    cached_at       INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    UNIQUE(server_id, remote_album_id)
);
CREATE INDEX IF NOT EXISTS idx_subsonic_album_cache_key ON subsonic_album_cache(album_key);
";

// ---------------------------------------------------------------------------
// Migration 45: a hash of each synced track's mapped metadata, so a re-sync
// only rewrites the `songs` rows whose server-side metadata changed (#1162).
// ---------------------------------------------------------------------------
const MIGRATION_45: &str = "
ALTER TABLE subsonic_cache ADD COLUMN fingerprint TEXT;
";

// ---------------------------------------------------------------------------
// Migration 46: plays that couldn't be reported to an OpenSubsonic server
// (offline, timeout) wait here and are retried on the next report (#1165).
// Kept apart from `scrobble_cache`, which drains to ListenBrainz only.
// ---------------------------------------------------------------------------
const MIGRATION_46: &str = "
CREATE TABLE IF NOT EXISTS subsonic_scrobble_queue (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id   INTEGER NOT NULL REFERENCES subsonic_servers(id) ON DELETE CASCADE,
    remote_id   TEXT NOT NULL,
    listened_at INTEGER NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_subsonic_scrobble_queue_server ON subsonic_scrobble_queue(server_id);
";

// ---------------------------------------------------------------------------
// Migration 47: per-server sign-in method (#1167) — 'token' (salted token,
// the default), 'password' (legacy p=enc:), or 'apiKey' (OpenSubsonic API
// key, held in the password column).
// ---------------------------------------------------------------------------
const MIGRATION_47: &str = "
ALTER TABLE subsonic_servers ADD COLUMN auth_mode TEXT NOT NULL DEFAULT 'token';
";

// ---------------------------------------------------------------------------
// Migration 48: fanart.tv band logo and background on artist_profiles (#1276).
// `image_fetched` (migration 43) keeps tracking the photo; the logo and
// background get their own attempted flags so artists whose photo was
// already fetched still pick them up on their next visit.
// ---------------------------------------------------------------------------
const MIGRATION_48: &str = "
ALTER TABLE artist_profiles ADD COLUMN fetched_logo_filename TEXT;
ALTER TABLE artist_profiles ADD COLUMN fetched_background_filename TEXT;
ALTER TABLE artist_profiles ADD COLUMN logo_fetched INTEGER NOT NULL DEFAULT 0;
ALTER TABLE artist_profiles ADD COLUMN background_fetched INTEGER NOT NULL DEFAULT 0;
";

// Migration 49: fanart.tv album cover and disc art (#1277) — cached filenames
// plus per-type attempted flags, mirroring migration 48's artist columns.
const MIGRATION_49: &str = "
ALTER TABLE album_profiles ADD COLUMN fetched_cover_filename TEXT;
ALTER TABLE album_profiles ADD COLUMN fetched_disc_filename TEXT;
ALTER TABLE album_profiles ADD COLUMN cover_fetched INTEGER NOT NULL DEFAULT 0;
ALTER TABLE album_profiles ADD COLUMN disc_fetched INTEGER NOT NULL DEFAULT 0;
";

fn seed_artist_tag_hierarchy(conn: &rusqlite::Connection) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT json_each.value
         FROM artist_profiles, json_each(artist_profiles.tags)
         ORDER BY json_each.value COLLATE NOCASE",
    )?;
    let tags: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .filter_map(|r| r.ok())
        .collect();

    for (i, tag) in tags.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO artist_tag_groups (name, color_index, sort_order) VALUES (?1, ?2, ?3)",
            params![tag, (i % 10) as i32, i as i32],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::all;
    use crate::db::*;

    #[test]
    fn test_migration_34_relaxes_path_uniqueness_for_cue_tracks() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration34_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("luminous.db");

        // Build the pre-migration-34 schema by replaying every earlier
        // migration directly, exactly as the runner would have left a
        // real database that was last opened before this migration existed.
        {
            let manager = SqliteConnectionManager::file(&db_path);
            let pool = r2d2::Pool::builder().max_size(1).build(manager).unwrap();
            let conn = pool.get().unwrap();
            conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER PRIMARY KEY);",
            )
            .unwrap();
            for migration in all().filter(|m| m.version < 34) {
                (migration.apply)(&conn).unwrap();
                conn.execute(
                    "INSERT OR REPLACE INTO schema_version (version) VALUES (?1)",
                    params![migration.version],
                )
                .unwrap();
            }

            // Simulate schema drift from an unrelated sibling migration that
            // happened to run against this same database first (a real
            // scenario: two feature branches independently bumped
            // CURRENT_SCHEMA_VERSION to the same number against a shared dev
            // app-data folder). The rebuild must preserve this column even
            // though it's never mentioned in this migration's own code.
            conn.execute_batch("ALTER TABLE songs ADD COLUMN unrelated_sibling_column TEXT;")
                .unwrap();

            conn.execute(
                "INSERT INTO songs (path, title, unrelated_sibling_column) VALUES ('shared.flac', 'Whole File', 'kept')",
                [],
            )
            .unwrap();
            let webdav_song_id: i64 = conn
                .query_row("SELECT id FROM songs WHERE path = 'shared.flac'", [], |r| {
                    r.get(0)
                })
                .unwrap();

            // The pre-migration-33 schema must still enforce UNIQUE(path).
            let dup = conn.execute(
                "INSERT INTO songs (path, title, beginning_nanosec) VALUES ('shared.flac', 'Track 2', 5)",
                [],
            );
            assert!(
                dup.is_err(),
                "old schema should still reject a bare duplicate path"
            );

            // A row with a foreign key into songs(id), to confirm the rebuild
            // doesn't orphan or corrupt it.
            conn.execute(
                "INSERT INTO webdav_servers (id, name, url) VALUES (1, 'test', 'https://example.com')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO webdav_cache (server_id, remote_path, song_id) VALUES (1, '/shared.flac', ?1)",
                params![webdav_song_id],
            )
            .unwrap();
        }

        // Reopening through the normal path runs (only) migration 33.
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = db.pool.get().unwrap();

        let (title, id, sibling_col): (String, i64, String) = conn
            .query_row(
                "SELECT title, id, unrelated_sibling_column FROM songs WHERE path = 'shared.flac' AND beginning_nanosec = 0",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(title, "Whole File");
        assert_eq!(
            sibling_col, "kept",
            "a column added by an unrelated sibling migration must survive the rebuild"
        );

        let cached_song_id: i64 = conn
            .query_row(
                "SELECT song_id FROM webdav_cache WHERE remote_path = '/shared.flac'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            cached_song_id, id,
            "foreign key into songs(id) must survive the table rebuild"
        );

        // The new schema must allow a CUE sibling: same path, different
        // beginning_nanosec.
        conn.execute(
            "INSERT INTO songs (path, title, beginning_nanosec) VALUES ('shared.flac', 'Track 2', 5)",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE path = 'shared.flac'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);

        // But an exact duplicate (same path AND beginning_nanosec) is still rejected.
        let dup2 = conn.execute(
            "INSERT INTO songs (path, title, beginning_nanosec) VALUES ('shared.flac', 'Track 2 Again', 5)",
            [],
        );
        assert!(
            dup2.is_err(),
            "new schema should still reject an exact (path, beginning_nanosec) duplicate"
        );

        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_40_webdav_auto_sync_columns() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration40_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();

        // New rows default to auto-sync enabled with a 60-minute interval (#1205).
        conn.execute(
            "INSERT INTO webdav_servers (name, url, remote_path) VALUES (?1, ?2, ?3)",
            params![
                "My NAS",
                "http://nas.local:8080/remote.php/webdav",
                "/Music"
            ],
        )
        .unwrap();
        let server_id = conn.last_insert_rowid();

        let (auto_sync_enabled, sync_interval_minutes): (bool, i64) = conn
            .query_row(
                "SELECT auto_sync_enabled, sync_interval_minutes FROM webdav_servers WHERE id = ?1",
                params![server_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(auto_sync_enabled);
        assert_eq!(sync_interval_minutes, 60);

        conn.execute(
            "UPDATE webdav_servers SET auto_sync_enabled = 0, sync_interval_minutes = 15 WHERE id = ?1",
            params![server_id],
        )
        .unwrap();
        let (auto_sync_enabled, sync_interval_minutes): (bool, i64) = conn
            .query_row(
                "SELECT auto_sync_enabled, sync_interval_minutes FROM webdav_servers WHERE id = ?1",
                params![server_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(!auto_sync_enabled);
        assert_eq!(sync_interval_minutes, 15);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_44_subsonic_tables() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration44_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();

        conn.execute(
            "INSERT INTO subsonic_servers (name, url, username, password) VALUES (?1, ?2, ?3, ?4)",
            params!["Home", "https://music.example.com", "alice", "pw"],
        )
        .unwrap();
        let server_id = conn.last_insert_rowid();

        let (enabled, auto_sync, interval, report_plays, sync_status, extensions): (
            bool,
            bool,
            i64,
            bool,
            String,
            String,
        ) = conn
            .query_row(
                "SELECT enabled, auto_sync_enabled, sync_interval_minutes, report_plays, sync_status, extensions_json
                 FROM subsonic_servers WHERE id = ?1",
                params![server_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert!(enabled);
        assert!(auto_sync);
        assert_eq!(interval, 60);
        assert!(report_plays);
        assert_eq!(sync_status, "idle");
        assert_eq!(extensions, "[]");

        conn.execute(
            "INSERT INTO songs (title, path, source) VALUES ('Knowing', 'subsonic://1/abc', 5)",
            [],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO subsonic_cache (server_id, remote_id, song_id, server_rating, server_starred)
             VALUES (?1, 'abc', ?2, 5, 1)",
            params![server_id, song_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO subsonic_album_cache (server_id, remote_album_id, album_key, server_starred)
             VALUES (?1, 'alb1', 'Bloom', 1)",
            params![server_id],
        )
        .unwrap();

        // One cache row per (server, remote id).
        assert!(conn
            .execute(
                "INSERT INTO subsonic_cache (server_id, remote_id) VALUES (?1, 'abc')",
                params![server_id],
            )
            .is_err());

        // Deleting the song keeps the cache row but detaches it.
        conn.execute("DELETE FROM songs WHERE id = ?1", params![song_id])
            .unwrap();
        let cached_song: Option<i64> = conn
            .query_row(
                "SELECT song_id FROM subsonic_cache WHERE remote_id = 'abc'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cached_song, None);

        // Deleting the server cascades to both caches.
        conn.execute(
            "DELETE FROM subsonic_servers WHERE id = ?1",
            params![server_id],
        )
        .unwrap();
        let remaining: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM subsonic_cache) + (SELECT COUNT(*) FROM subsonic_album_cache)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 0);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_35_target_lufs_and_crossfade_cleanup() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration35_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        let target_lufs: f64 = conn
            .query_row(
                "SELECT target_lufs FROM loudness_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(target_lufs, -16.0);

        // Simulate an upgrade scenario: insert an app_state row with old crossfade keys,
        // re-run migration 35, and ensure they are removed.
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('crossfade_manual_enabled', 'true'), ('crossfade_manual_duration_ms', '1000')",
            [],
        )
        .unwrap();

        conn.execute_batch(MIGRATION_35).unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_state WHERE key IN ('crossfade_manual_enabled', 'crossfade_manual_duration_ms')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_38_artist_tag_hierarchy() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration38_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        // Verify tables exist
        let tables_exist: bool = conn
            .query_row(
                "SELECT COUNT(*) = 2 FROM sqlite_master WHERE type = 'table' AND name IN ('artist_tag_groups', 'artist_tag_assignments')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(tables_exist);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_39_adds_artist_profiles_musicbrainz_artist_id_column() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration39_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, musicbrainz_artist_id) VALUES (?1, ?2)",
            params!["Shania Twain", "042c0697-3948-4720-bf43-690240aeac43"],
        )
        .unwrap();

        let mbid: Option<String> = conn
            .query_row(
                "SELECT musicbrainz_artist_id FROM artist_profiles WHERE artist_key = 'Shania Twain'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            mbid.as_deref(),
            Some("042c0697-3948-4720-bf43-690240aeac43")
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_41_adds_artist_profiles_fetched_image_columns() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration40_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, fetched_image_filename, fetched_image_source) VALUES (?1, ?2, ?3)",
            params!["Shania Twain", "artist-abc123.jpg", "fanart"],
        )
        .unwrap();

        let (filename, source): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT fetched_image_filename, fetched_image_source FROM artist_profiles WHERE artist_key = 'Shania Twain'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(filename.as_deref(), Some("artist-abc123.jpg"));
        assert_eq!(source.as_deref(), Some("fanart"));

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_49_adds_album_cover_and_disc_columns() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration49_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO album_profiles (album_key, fetched_cover_filename, fetched_disc_filename) VALUES (?1, ?2, ?3)",
            params!["Once", "abc_cover.jpg", "abc_disc.png"],
        )
        .unwrap();

        let row: (Option<String>, Option<String>, bool, bool) = conn
            .query_row(
                "SELECT fetched_cover_filename, fetched_disc_filename, cover_fetched, disc_fetched FROM album_profiles WHERE album_key = 'Once'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(row.0.as_deref(), Some("abc_cover.jpg"));
        assert_eq!(row.1.as_deref(), Some("abc_disc.png"));
        assert!(!row.2 && !row.3, "attempted flags default to not attempted");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_48_adds_artist_logo_and_background_columns() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration48_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, fetched_logo_filename, fetched_background_filename) VALUES (?1, ?2, ?3)",
            params!["Nightwish", "abc_logo.png", "abc_background.jpg"],
        )
        .unwrap();

        let row: (Option<String>, Option<String>, bool, bool) = conn
            .query_row(
                "SELECT fetched_logo_filename, fetched_background_filename, logo_fetched, background_fetched FROM artist_profiles WHERE artist_key = 'Nightwish'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(row.0.as_deref(), Some("abc_logo.png"));
        assert_eq!(row.1.as_deref(), Some("abc_background.jpg"));
        assert!(!row.2 && !row.3, "attempted flags default to not attempted");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_42_adds_artist_context_enrichment_columns() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration42_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_context_enrichment (
                artist_id,
                sort_name,
                artist_type,
                gender,
                begin_date,
                end_date,
                ended,
                begin_area_name,
                begin_area_mbid,
                area_name,
                area_mbid,
                fetched_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                "artist-bowie",
                "Bowie, David",
                "Person",
                "male",
                "1947-01-08",
                "2016-01-10",
                1,
                "Brixton",
                "d9e80e14-d07f-4ca6-b8db-60cb1c07cb81",
                "United Kingdom",
                "8a754a16-0027-4a29-b6d7-2b40ea0481ed",
                1000
            ],
        )
        .unwrap();

        struct Row {
            sort_name: Option<String>,
            artist_type: Option<String>,
            gender: Option<String>,
            begin_date: Option<String>,
            end_date: Option<String>,
            ended: Option<i64>,
            begin_area: Option<String>,
            area: Option<String>,
        }

        let row: Row = conn
            .query_row(
                "SELECT sort_name, artist_type, gender, begin_date, end_date, ended, begin_area_name, area_name
                 FROM artist_context_enrichment WHERE artist_id = 'artist-bowie'",
                [],
                |r| {
                    Ok(Row {
                        sort_name: r.get(0)?,
                        artist_type: r.get(1)?,
                        gender: r.get(2)?,
                        begin_date: r.get(3)?,
                        end_date: r.get(4)?,
                        ended: r.get(5)?,
                        begin_area: r.get(6)?,
                        area: r.get(7)?,
                    })
                },
            )
            .unwrap();

        assert_eq!(row.sort_name.as_deref(), Some("Bowie, David"));
        assert_eq!(row.artist_type.as_deref(), Some("Person"));
        assert_eq!(row.gender.as_deref(), Some("male"));
        assert_eq!(row.begin_date.as_deref(), Some("1947-01-08"));
        assert_eq!(row.end_date.as_deref(), Some("2016-01-10"));
        assert_eq!(row.ended, Some(1));
        assert_eq!(row.begin_area.as_deref(), Some("Brixton"));
        assert_eq!(row.area.as_deref(), Some("United Kingdom"));

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_43_adds_auto_fetch_flags() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration43_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, details_fetched, image_fetched) VALUES (?1, 1, 1)",
            params!["Radiohead"],
        )
        .unwrap();

        let (details_fetched, image_fetched): (bool, bool) = conn
            .query_row(
                "SELECT details_fetched, image_fetched FROM artist_profiles WHERE artist_key = 'Radiohead'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(details_fetched);
        assert!(image_fetched);

        conn.execute(
            "INSERT INTO album_profiles (album_key, details_fetched) VALUES (?1, 1)",
            params!["OK Computer"],
        )
        .unwrap();

        let album_details_fetched: bool = conn
            .query_row(
                "SELECT details_fetched FROM album_profiles WHERE album_key = 'OK Computer'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(album_details_fetched);

        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
