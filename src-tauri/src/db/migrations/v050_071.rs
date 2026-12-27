//! Migrations 50 to 71.

use super::Migration;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

pub(super) const LIST: &[Migration] = &[
    Migration {
        version: 50,
        description: "default auto_sync_enabled to 1 on webdav_servers and subsonic_servers (#1205)",
        apply: rebuild_remote_servers_auto_sync_default,
    },
    Migration {
        version: 51,
        description: "repair folder art paths stored as relative `UNC\\...`",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_51)?),
    },
    Migration {
        version: 52,
        description: "song_lyrics_offsets table for per-song timing offset (#1237)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_52)?),
    },
    Migration {
        version: 53,
        description: "typed, toggleable parametric EQ bands and the 'parametric' mode name (#1332)",
        apply: migrate_parametric_band_kinds,
    },
    Migration {
        version: 54,
        description: "user EQ presets and the persisted active preset (#1335)",
        apply: migrate_eq_presets,
    },
    Migration {
        version: 55,
        description: "independent track loved flag and favourites backfill (#1384)",
        apply: |conn| {
            let has_loved: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'loved'")?
                .exists([])?;
            if !has_loved {
                conn.execute_batch(MIGRATION_55)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 56,
        description: "separate preamp and preset per EQ mode (#1336)",
        apply: migrate_eq_mode_states,
    },
    Migration {
        version: 57,
        description: "artist_events_cache table for artist tour dates and concerts (#1431)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_57)?),
    },
    Migration {
        version: 58,
        description: "webdav_dir_cache table so WebDAV sync can skip unchanged folders (#1483)",
        apply: |conn| {
            conn.execute_batch(MIGRATION_58)?;
            let has_last_full_listing_at: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('webdav_servers') WHERE name = 'last_full_listing_at'",
                )?
                .exists([])?;
            if !has_last_full_listing_at {
                conn.execute_batch(
                    "ALTER TABLE webdav_servers ADD COLUMN last_full_listing_at INTEGER;",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 59,
        description: "strip embedded credentials from WebDAV song URLs (#1492)",
        apply: migrate_strip_webdav_song_credentials,
    },
    Migration {
        version: 60,
        description: "webdav_cache.missed_syncs so rows for files gone from the server can be pruned (#1494)",
        apply: |conn| {
            let has_missed_syncs: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('webdav_cache') WHERE name = 'missed_syncs'",
                )?
                .exists([])?;
            if !has_missed_syncs {
                conn.execute_batch(
                    "ALTER TABLE webdav_cache ADD COLUMN missed_syncs INTEGER NOT NULL DEFAULT 0;",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 61,
        description: "wikipedia_lang on artist_context_enrichment and critiquebrainz_lang on context_enrichment so cached context is re-fetched when the UI language changes (#1480)",
        apply: |conn| {
            for (table, column) in [
                ("artist_context_enrichment", "wikipedia_lang"),
                ("context_enrichment", "critiquebrainz_lang"),
            ] {
                let has_column: bool = conn
                    .prepare(&format!(
                        "SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"
                    ))?
                    .exists([])?;
                if !has_column {
                    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} TEXT;"))?;
                }
            }
            Ok(())
        },
    },
    Migration {
        version: 62,
        description: "songs.album_key and album-keyed tables rekeyed so albums group case-insensitively (#1752)",
        apply: migrate_album_keys,
    },
    Migration {
        version: 63,
        description: "songs.lyrics_source column for lyrics provenance tracking (#1743)",
        apply: |conn| {
            let has_column: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'lyrics_source'")?
                .exists([])?;
            if !has_column {
                conn.execute_batch("ALTER TABLE songs ADD COLUMN lyrics_source TEXT;")?;
            }
            Ok(())
        },
    },
    Migration {
        version: 64,
        description: "compound order-first index for library song sorting (#1806)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_64)?),
    },
    Migration {
        version: 65,
        description: "invalidate webdav_cache etags for coverless WebDAV tracks so embedded art self-heals on next sync (#1823)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_65)?),
    },
    Migration {
        version: 66,
        description: "device_profiles for portable players and removable drives (#835)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_66)?),
    },
    Migration {
        version: 67,
        description: "device_profiles.convert_settings for sync conversion (#838)",
        apply: |conn| {
            let has_column: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('device_profiles') WHERE name = 'convert_settings'",
                )?
                .exists([])?;
            if !has_column {
                conn.execute_batch(
                    "ALTER TABLE device_profiles ADD COLUMN convert_settings TEXT NOT NULL DEFAULT '{}';",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 68,
        description: "device_profiles.layout_settings for device folders and playlist files (#837)",
        apply: |conn| {
            let has_column: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('device_profiles') WHERE name = 'layout_settings'",
                )?
                .exists([])?;
            if !has_column {
                conn.execute_batch(
                    "ALTER TABLE device_profiles ADD COLUMN layout_settings TEXT NOT NULL DEFAULT '{}';",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 69,
        description: "playlists.size_limit_bytes, sort_field and sort_asc for size-capped, sorted playlists (#344)",
        apply: |conn| {
            for (column, ddl) in [
                ("size_limit_bytes", "INTEGER"),
                ("sort_field", "TEXT"),
                ("sort_asc", "INTEGER NOT NULL DEFAULT 1"),
            ] {
                let has_column: bool = conn
                    .prepare(&format!(
                        "SELECT 1 FROM pragma_table_info('playlists') WHERE name = '{column}'"
                    ))?
                    .exists([])?;
                if !has_column {
                    conn.execute_batch(&format!(
                        "ALTER TABLE playlists ADD COLUMN {column} {ddl};"
                    ))?;
                }
            }
            Ok(())
        },
    },
    Migration {
        version: 70,
        description: "playlists.size_limit_device and device_profiles.default_name: size limits measured in a device's converted sizes (#344)",
        apply: |conn| {
            for (table, column) in [
                ("playlists", "size_limit_device"),
                ("device_profiles", "default_name"),
            ] {
                let has_column: bool = conn
                    .prepare(&format!(
                        "SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"
                    ))?
                    .exists([])?;
                if !has_column {
                    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} TEXT;"))?;
                }
            }
            Ok(())
        },
    },
    Migration {
        version: 71,
        description: "device_sync_settings: each device's sync selection and last sync summary (#836)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_71)?),
    },
];

/// Migration 62: albums whose titles differ only in case or surrounding
/// whitespace become one album (#1752, see `album_key`). Adds and backfills
/// the indexed `songs.album_key`, then rekeys every album-keyed table to the
/// folded key. Where several spellings of one album each had a row, the row
/// of the spelling with the most songs in the library wins (ties: the higher
/// rating for `album_ratings`, the most filled-in fields for
/// `album_profiles`). Chart history is cleared and rebuilt from play history
/// on the next chart read. Also adds the trigger that keeps external writers
/// from leaving stale keys (see `album_key::repair_album_keys`). One
/// transaction, so an interrupted run leaves the old keys intact and re-runs
/// from scratch.
fn migrate_album_keys(conn: &rusqlite::Connection) -> Result<()> {
    use crate::album_key::album_key;
    use std::collections::HashMap;

    let has_column: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'album_key'")?
        .exists([])?;
    if !has_column {
        conn.execute_batch("ALTER TABLE songs ADD COLUMN album_key TEXT;")?;
    }

    crate::album_key::backfill_song_keys(conn)?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_songs_album_key ON songs(album_key);

         -- Writers that don't know about album_key (luminous-mcp edits
         -- songs.album directly) would leave a stale key behind; null it so
         -- album_key::repair_album_keys recomputes it. Pure SQL so it fires
         -- on every connection. The lower/trim guard keeps case-only and
         -- whitespace-only edits (whose key can't change) from being nulled.
         -- A songs-table rebuild (see migration 34) must recreate this.
         CREATE TRIGGER IF NOT EXISTS songs_album_key_stale AFTER UPDATE OF album ON songs
         WHEN new.album IS NOT old.album AND new.album_key IS old.album_key
              AND lower(trim(new.album)) IS NOT lower(trim(old.album))
         BEGIN
             UPDATE songs SET album_key = NULL WHERE id = new.id;
         END;",
    )?;

    // album_ratings: (album_key, rating).
    let ratings: Vec<(String, f64)> = {
        let mut stmt = conn.prepare("SELECT album_key, rating FROM album_ratings")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut best_rating: HashMap<String, (i64, f64)> = HashMap::new();
    for (raw, rating) in ratings {
        let rank = (crate::album_key::songs_spelled(conn, &raw)?, rating);
        best_rating
            .entry(album_key(&raw))
            .and_modify(|best| {
                if rank.0 > best.0 || (rank.0 == best.0 && rank.1 > best.1) {
                    *best = rank;
                }
            })
            .or_insert(rank);
    }
    conn.execute("DELETE FROM album_ratings", [])?;
    for (key, (_, rating)) in &best_rating {
        conn.execute(
            "INSERT INTO album_ratings (album_key, rating) VALUES (?1, ?2)",
            params![key, rating],
        )?;
    }

    crate::album_key::rekey_album_profiles(conn)?;

    // stats_exclusions (album rows): PRIMARY KEY (entity_type, entity_key).
    let excluded_albums: Vec<String> = conn
        .prepare("SELECT entity_key FROM stats_exclusions WHERE entity_type = 'album'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    conn.execute(
        "DELETE FROM stats_exclusions WHERE entity_type = 'album'",
        [],
    )?;
    for raw in excluded_albums {
        conn.execute(
            "INSERT OR IGNORE INTO stats_exclusions (entity_type, entity_key) VALUES ('album', ?1)",
            params![album_key(&raw)],
        )?;
    }

    // subsonic_album_cache.album_key is not unique, so rekey in place.
    let cached: Vec<(i64, String)> = conn
        .prepare("SELECT id, album_key FROM subsonic_album_cache")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, raw) in cached {
        conn.execute(
            "UPDATE subsonic_album_cache SET album_key = ?1 WHERE id = ?2",
            params![album_key(&raw), id],
        )?;
    }

    // Chart history: cleared, and its build key with it, so the next chart
    // read rebuilds every week from play_history under the folded grouping.
    conn.execute_batch(
        "DELETE FROM album_chart_history;
         DELETE FROM app_state WHERE key = 'album_chart_history_week_start';",
    )?;
    Ok(())
}

/// Migration 59: WebDAV songs used to store `user:pass@host/...` as their
/// path/url/stream_url. Playback now looks credentials up from the saved
/// server, so drop the userinfo from existing rows. A row whose credential-free
/// path is already taken is left for the next sync to reconcile.
fn migrate_strip_webdav_song_credentials(conn: &rusqlite::Connection) -> Result<()> {
    let rows: Vec<(i64, String)> = conn
        .prepare(
            "SELECT id, path FROM songs
             WHERE source = ?1 AND (path LIKE 'http://%@%' OR path LIKE 'https://%@%')",
        )?
        .query_map([crate::models::SongSource::WEBDAV_ID], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (id, path) in rows {
        let clean = crate::webdav::strip_url_credentials(&path);
        if clean != path {
            conn.execute(
                "UPDATE OR IGNORE songs SET path = ?1, url = ?1, stream_url = ?1 WHERE id = ?2",
                rusqlite::params![clean, id],
            )?;
        }
    }
    Ok(())
}

/// Migration 53: the legacy parametric layout was a positional list of
/// `{freq, gain_db, q}` whose first band was implicitly a low shelf and last a
/// high shelf (slope 1, Q ignored). Make those kinds explicit — Q = 1/√2 is
/// the exact RBJ equivalent of slope 1, so the curve is unchanged — mark every
/// band enabled, and rename the `parametric20` mode. An empty or unparseable
/// value is left alone (it already means "defaults").
///
/// The Q is frozen here rather than read from the equalizer: a migration must
/// keep writing what it wrote when it shipped, whatever the EQ defaults become.
const MIGRATION_53_SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn migrate_parametric_band_kinds(conn: &rusqlite::Connection) -> Result<()> {
    let rows: Vec<(i64, String)> = conn
        .prepare("SELECT id, parametric FROM equalizer_settings")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, json) in rows {
        let Ok(serde_json::Value::Array(mut bands)) = serde_json::from_str(&json) else {
            continue;
        };
        let last = bands.len().saturating_sub(1);
        for (i, band) in bands.iter_mut().enumerate() {
            let Some(obj) = band.as_object_mut() else {
                continue;
            };
            let kind = if i == 0 {
                "low_shelf"
            } else if i == last {
                "high_shelf"
            } else {
                "peak"
            };
            if kind != "peak" {
                obj.insert("q".into(), MIGRATION_53_SHELF_Q.into());
            }
            obj.insert("kind".into(), kind.into());
            obj.insert("enabled".into(), true.into());
        }
        let migrated = serde_json::Value::Array(bands).to_string();
        conn.execute(
            "UPDATE equalizer_settings SET parametric = ?1 WHERE id = ?2",
            rusqlite::params![migrated, id],
        )?;
    }
    conn.execute(
        "UPDATE equalizer_settings SET mode = 'parametric' WHERE mode = 'parametric20'",
        [],
    )?;
    Ok(())
}

/// Migration 54: user parametric presets, plus the active preset name so the
/// picker is restored rather than re-derived from gains. An existing graphic
/// config whose gains match a built-in keeps that name; anything else starts
/// as '' (Custom). A fresh database gets 'Flat', matching `Equalizer::new`.
fn migrate_eq_presets(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS eq_user_presets (
             id INTEGER PRIMARY KEY,
             name TEXT NOT NULL UNIQUE COLLATE NOCASE,
             bands TEXT NOT NULL,
             preamp REAL NOT NULL
         );",
    )?;
    let has_active_preset: bool = conn
        .prepare(
            "SELECT 1 FROM pragma_table_info('equalizer_settings') WHERE name = 'active_preset'",
        )?
        .exists([])?;
    if has_active_preset {
        return Ok(());
    }
    conn.execute_batch(
        "ALTER TABLE equalizer_settings ADD COLUMN active_preset TEXT NOT NULL DEFAULT '';",
    )?;
    let rows: Vec<(i64, String, String)> = conn
        .prepare("SELECT id, mode, gains FROM equalizer_settings")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, mode, gains_str) in rows {
        if mode != "graphic10" {
            continue;
        }
        if let Some(name) = builtin_matching_gains(&gains_str) {
            conn.execute(
                "UPDATE equalizer_settings SET active_preset = ?1 WHERE id = ?2",
                rusqlite::params![name, id],
            )?;
        }
    }
    Ok(())
}

/// The built-in whose 10-band gains match a stored `gains` string, if any.
/// Matches against the current built-in set, so gains that only an
/// since-retired preset (or the old Rock/Pop) produced stay unnamed (custom).
fn builtin_matching_gains(gains_str: &str) -> Option<&'static str> {
    let gains: Vec<f32> = gains_str
        .split(',')
        .filter_map(|g| g.trim().parse().ok())
        .collect();
    if gains.len() != 10 {
        return None;
    }
    luminous_equalizer::BUILTIN_PRESETS
        .into_iter()
        .find(|name| {
            luminous_equalizer::preset_gains(name)
                .iter()
                .zip(&gains)
                .all(|(a, b)| (a - b).abs() < 0.1)
        })
}

/// Migration 56: each EQ mode keeps its own preamp and preset. The existing
/// `preamp` / `active_preset` columns stay the active mode's; the new
/// `inactive_*` columns hold the other mode's. The preamp used to be shared,
/// so the other mode starts with the same value. Its preset is the built-in
/// its stored bands still match — graphic gains a built-in wrote, or the
/// default parametric layout ('' in `parametric`), which is Flat — else ''.
fn migrate_eq_mode_states(conn: &rusqlite::Connection) -> Result<()> {
    let has_inactive: bool = conn
        .prepare(
            "SELECT 1 FROM pragma_table_info('equalizer_settings') WHERE name = 'inactive_preamp'",
        )?
        .exists([])?;
    if has_inactive {
        return Ok(());
    }
    conn.execute_batch(
        "ALTER TABLE equalizer_settings ADD COLUMN inactive_preamp REAL NOT NULL DEFAULT 0;
         ALTER TABLE equalizer_settings ADD COLUMN inactive_preset TEXT NOT NULL DEFAULT '';
         UPDATE equalizer_settings SET inactive_preamp = preamp;",
    )?;
    let rows: Vec<(i64, String, String, String)> = conn
        .prepare("SELECT id, mode, gains, parametric FROM equalizer_settings")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, mode, gains_str, parametric) in rows {
        let preset = if mode == "graphic10" {
            parametric.is_empty().then_some("Flat")
        } else {
            builtin_matching_gains(&gains_str)
        };
        if let Some(name) = preset {
            conn.execute(
                "UPDATE equalizer_settings SET inactive_preset = ?1 WHERE id = ?2",
                rusqlite::params![name, id],
            )?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Migration 50: turn on auto_sync_enabled by default for newly added WebDAV
// and OpenSubsonic servers (#1205). Existing servers keep their saved setting.
// ---------------------------------------------------------------------------
const MIGRATION_50_WEBDAV: &str = "
CREATE TABLE webdav_servers_new (
    id                    INTEGER PRIMARY KEY AUTOINCREMENT,
    name                  TEXT NOT NULL,
    url                   TEXT NOT NULL,
    username              TEXT,
    password              TEXT,
    remote_path           TEXT NOT NULL DEFAULT '/',
    enabled               BOOLEAN NOT NULL DEFAULT 1,
    sync_status           TEXT NOT NULL DEFAULT 'idle',
    last_synced_at        INTEGER,
    created_at            INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    nickname              TEXT,
    icon                  TEXT,
    color                 TEXT,
    auto_sync_enabled     INTEGER NOT NULL DEFAULT 1,
    sync_interval_minutes INTEGER NOT NULL DEFAULT 60
);

INSERT INTO webdav_servers_new (
    id, name, url, username, password, remote_path, enabled, sync_status,
    last_synced_at, created_at, nickname, icon, color, auto_sync_enabled, sync_interval_minutes
)
SELECT
    id, name, url, username, password, remote_path, enabled, sync_status,
    last_synced_at, created_at, nickname, icon, color, auto_sync_enabled, sync_interval_minutes
FROM webdav_servers;

DROP TABLE webdav_servers;
ALTER TABLE webdav_servers_new RENAME TO webdav_servers;
";

const MIGRATION_50_SUBSONIC: &str = "
CREATE TABLE subsonic_servers_new (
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
    auto_sync_enabled     INTEGER NOT NULL DEFAULT 1,
    sync_interval_minutes INTEGER NOT NULL DEFAULT 60,
    report_plays          INTEGER NOT NULL DEFAULT 1,
    server_type           TEXT,
    server_version        TEXT,
    extensions_json       TEXT NOT NULL DEFAULT '[]',
    auth_mode             TEXT NOT NULL DEFAULT 'token'
);

INSERT INTO subsonic_servers_new (
    id, name, url, username, password, enabled, sync_status, last_synced_at,
    created_at, nickname, icon, color, auto_sync_enabled, sync_interval_minutes,
    report_plays, server_type, server_version, extensions_json, auth_mode
)
SELECT
    id, name, url, username, password, enabled, sync_status, last_synced_at,
    created_at, nickname, icon, color, auto_sync_enabled, sync_interval_minutes,
    report_plays, server_type, server_version, extensions_json, auth_mode
FROM subsonic_servers;

DROP TABLE subsonic_servers;
ALTER TABLE subsonic_servers_new RENAME TO subsonic_servers;
";

/// Folder art on a mapped network drive used to be stored canonicalized with
/// only `\\?\` stripped, leaving `\\?\UNC\server\share\...` as the relative,
/// unservable `UNC\server\share\...`. Restore the UNC `\\` prefix so it
/// serves again without a rescan.
const MIGRATION_51: &str = r"
UPDATE songs
SET art_automatic = '\\' || substr(art_automatic, 5)
WHERE substr(art_automatic, 1, 4) = 'UNC\';
";

fn rebuild_remote_servers_auto_sync_default(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute_batch("PRAGMA foreign_keys=OFF;")?;
    let rebuild = (|| -> Result<()> {
        conn.execute_batch("BEGIN TRANSACTION;")?;

        let webdav_default: Option<String> = conn
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('webdav_servers') WHERE name = 'auto_sync_enabled'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(dflt) = webdav_default {
            if dflt != "1" && dflt != "(1)" {
                conn.execute_batch("DROP TABLE IF EXISTS webdav_servers_new;")?;
                conn.execute_batch(MIGRATION_50_WEBDAV)?;
            }
        }

        let subsonic_default: Option<String> = conn
            .query_row(
                "SELECT dflt_value FROM pragma_table_info('subsonic_servers') WHERE name = 'auto_sync_enabled'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(dflt) = subsonic_default {
            if dflt != "1" && dflt != "(1)" {
                conn.execute_batch("DROP TABLE IF EXISTS subsonic_servers_new;")?;
                conn.execute_batch(MIGRATION_50_SUBSONIC)?;
            }
        }

        conn.execute_batch("COMMIT;")?;
        Ok(())
    })();
    if rebuild.is_err() {
        let _ = conn.execute_batch("ROLLBACK;");
    }
    conn.execute_batch("PRAGMA foreign_keys=ON;")?;
    rebuild
}

// Migration 52: per-song lyrics timing offset in milliseconds (#1237)
const MIGRATION_52: &str = "
CREATE TABLE IF NOT EXISTS song_lyrics_offsets (
    song_id INTEGER PRIMARY KEY,
    offset_ms INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY(song_id) REFERENCES songs(id) ON DELETE CASCADE
);
";

// Migration 55: independent songs.loved column and favourites backfill (#1384)
const MIGRATION_55: &str = "
ALTER TABLE songs ADD COLUMN loved INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_songs_loved ON songs(loved);
UPDATE songs SET loved = 1 WHERE rating >= 4.0;
";

// Migration 57: artist_events_cache table for artist tour dates and concerts (#1431)
const MIGRATION_57: &str = "
CREATE TABLE IF NOT EXISTS artist_events_cache (
    artist_mbid TEXT PRIMARY KEY,
    events_json TEXT NOT NULL DEFAULT '[]',
    fetched_at INTEGER NOT NULL
);
";

// Migration 58: folder etags from the last complete WebDAV sync (#1483).
const MIGRATION_58: &str = "
CREATE TABLE IF NOT EXISTS webdav_dir_cache (
    server_id   INTEGER NOT NULL REFERENCES webdav_servers(id) ON DELETE CASCADE,
    remote_path TEXT NOT NULL,
    etag        TEXT NOT NULL,
    PRIMARY KEY (server_id, remote_path)
);
";

// Migration 64: compound order-first expression index for library song ordering (#1806).
const MIGRATION_64: &str = "
CREATE INDEX IF NOT EXISTS idx_songs_library_sort ON songs (
    COALESCE(album_artist_sort, album_artist),
    COALESCE(albumsort, album),
    disc,
    track,
    source
) WHERE unavailable = 0;
";

// Migration 65: invalidate cached WebDAV etags only for coverless WebDAV tracks
// (source = 11, SongSource::WEBDAV_ID) so the next sync re-probes their 256 KB header
// for embedded pictures and resets art_unset (#1823).
const MIGRATION_65: &str = "
DELETE FROM webdav_dir_cache;
UPDATE webdav_cache
   SET etag = NULL, last_modified = NULL
 WHERE song_id IN (
     SELECT id FROM songs
      WHERE source = 11 AND art_automatic IS NULL AND art_embedded = 0
 );
UPDATE songs
   SET art_unset = 0
 WHERE source = 11 AND art_automatic IS NULL AND art_embedded = 0 AND art_unset = 1;
";

// Migration 66: one row per portable player or removable drive the user has
// saved a profile for (#835). `id` is the id in the device's
// `.luminous-device.json` marker (`vol-<serial>` until then); paths are
// relative to the volume root; `supported_formats` is a JSON array.
const MIGRATION_66: &str = "
CREATE TABLE IF NOT EXISTS device_profiles (
    id                TEXT PRIMARY KEY,
    nickname          TEXT,
    icon              TEXT,
    color             TEXT,
    music_path        TEXT NOT NULL DEFAULT '',
    playlists_path    TEXT NOT NULL DEFAULT '',
    reserve_bytes     INTEGER NOT NULL,
    supported_formats TEXT NOT NULL,
    max_sample_rate   INTEGER NOT NULL,
    max_bit_depth     INTEGER NOT NULL,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL,
    last_synced_at    INTEGER
);
";

// Migration 71: what the user chose to sync to each device on this computer
// (#836). `settings` is the JSON `devices::sync::selection::SyncSettings`;
// `last_summary` the JSON summary of the last sync, so it is still shown
// after a restart. Not in the device's marker: playlist ids are local.
const MIGRATION_71: &str = "
CREATE TABLE IF NOT EXISTS device_sync_settings (
    device_id    TEXT PRIMARY KEY,
    settings     TEXT NOT NULL DEFAULT '{}',
    last_summary TEXT,
    updated_at   INTEGER NOT NULL
);
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::all;
    use crate::db::migrations::v001_033::{MIGRATION_2, MIGRATION_4};
    use crate::db::*;

    #[test]
    fn test_migration_50_auto_sync_defaults() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration50_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();

        // 1. Newly inserted WebDAV server defaults auto_sync_enabled to true (1)
        conn.execute(
            "INSERT INTO webdav_servers (name, url, remote_path) VALUES (?1, ?2, ?3)",
            params!["Nextcloud", "https://cloud.example.com", "/Music"],
        )
        .unwrap();
        let webdav_id = conn.last_insert_rowid();
        let webdav_auto_sync: bool = conn
            .query_row(
                "SELECT auto_sync_enabled FROM webdav_servers WHERE id = ?1",
                params![webdav_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            webdav_auto_sync,
            "new WebDAV server defaults auto_sync_enabled to true"
        );

        // 2. Newly inserted Subsonic server defaults auto_sync_enabled to true (1)
        conn.execute(
            "INSERT INTO subsonic_servers (name, url, username, password) VALUES (?1, ?2, ?3, ?4)",
            params!["Navidrome", "https://music.example.com", "user", "pass"],
        )
        .unwrap();
        let subsonic_id = conn.last_insert_rowid();
        let subsonic_auto_sync: bool = conn
            .query_row(
                "SELECT auto_sync_enabled FROM subsonic_servers WHERE id = ?1",
                params![subsonic_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            subsonic_auto_sync,
            "new Subsonic server defaults auto_sync_enabled to true"
        );

        // 3. Updating or inserting with explicit auto_sync_enabled = false is respected
        conn.execute(
            "INSERT INTO webdav_servers (name, url, remote_path, auto_sync_enabled) VALUES (?1, ?2, ?3, 0)",
            params!["Manual WebDAV", "https://cloud2.example.com", "/Music"],
        )
        .unwrap();
        let manual_id = conn.last_insert_rowid();
        let manual_auto_sync: bool = conn
            .query_row(
                "SELECT auto_sync_enabled FROM webdav_servers WHERE id = ?1",
                params![manual_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !manual_auto_sync,
            "explicit auto_sync_enabled=0 on WebDAV is preserved"
        );

        // 4. Updating or inserting with explicit auto_sync_enabled = false on Subsonic is respected
        conn.execute(
            "INSERT INTO subsonic_servers (name, url, username, password, auto_sync_enabled) VALUES (?1, ?2, ?3, ?4, 0)",
            params!["Manual Subsonic", "https://music2.example.com", "user2", "pass2"],
        )
        .unwrap();
        let manual_sub_id = conn.last_insert_rowid();
        let manual_sub_auto_sync: bool = conn
            .query_row(
                "SELECT auto_sync_enabled FROM subsonic_servers WHERE id = ?1",
                params![manual_sub_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !manual_sub_auto_sync,
            "explicit auto_sync_enabled=0 on Subsonic is preserved"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_50_does_not_flip_existing_servers() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration50_flip_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db_path = temp_dir.join("luminous.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TABLE schema_version (version INTEGER PRIMARY KEY);")
            .unwrap();
        for m in all().filter(|m| m.version < 50) {
            (m.apply)(&conn).unwrap();
            conn.execute(
                "INSERT INTO schema_version (version) VALUES (?1)",
                params![m.version],
            )
            .unwrap();
        }

        // Insert servers while default was 0 (v49)
        conn.execute(
            "INSERT INTO webdav_servers (name, url, remote_path) VALUES ('Old WebDAV', 'http://old.local', '/Music')",
            [],
        ).unwrap();
        let old_webdav_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO subsonic_servers (name, url, username, password) VALUES ('Old Subsonic', 'http://old.subsonic', 'u', 'p')",
            [],
        ).unwrap();
        let old_subsonic_id = conn.last_insert_rowid();

        // Verify that under v49 they defaulted to 0
        let (w_sync, s_sync): (bool, bool) = (
            conn.query_row(
                "SELECT auto_sync_enabled FROM webdav_servers WHERE id = ?1",
                params![old_webdav_id],
                |r| r.get(0),
            )
            .unwrap(),
            conn.query_row(
                "SELECT auto_sync_enabled FROM subsonic_servers WHERE id = ?1",
                params![old_subsonic_id],
                |r| r.get(0),
            )
            .unwrap(),
        );
        assert!(!w_sync);
        assert!(!s_sync);

        // Now run migration 50
        rebuild_remote_servers_auto_sync_default(&conn).unwrap();
        conn.execute("INSERT INTO schema_version (version) VALUES (50)", [])
            .unwrap();

        // Existing servers must still be 0 (false)
        let (w_sync_after, s_sync_after): (bool, bool) = (
            conn.query_row(
                "SELECT auto_sync_enabled FROM webdav_servers WHERE id = ?1",
                params![old_webdav_id],
                |r| r.get(0),
            )
            .unwrap(),
            conn.query_row(
                "SELECT auto_sync_enabled FROM subsonic_servers WHERE id = ?1",
                params![old_subsonic_id],
                |r| r.get(0),
            )
            .unwrap(),
        );
        assert!(
            !w_sync_after,
            "existing WebDAV server must not flip to enabled"
        );
        assert!(
            !s_sync_after,
            "existing Subsonic server must not flip to enabled"
        );

        // But new servers added after migration 50 default to 1 (true)
        conn.execute(
            "INSERT INTO webdav_servers (name, url, remote_path) VALUES ('New WebDAV', 'http://new.local', '/Music')",
            [],
        ).unwrap();
        let new_w_sync: bool = conn
            .query_row(
                "SELECT auto_sync_enabled FROM webdav_servers WHERE name = 'New WebDAV'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(new_w_sync, "new WebDAV server defaults to enabled");

        conn.execute(
            "INSERT INTO subsonic_servers (name, url, username, password) VALUES ('New Subsonic', 'http://new.subsonic', 'u', 'p')",
            [],
        ).unwrap();
        let new_s_sync: bool = conn
            .query_row(
                "SELECT auto_sync_enabled FROM subsonic_servers WHERE name = 'New Subsonic'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(new_s_sync, "new Subsonic server defaults to enabled");

        drop(conn);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_51_restores_unc_prefix_on_folder_art() {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_migration51_test_")
            .tempdir()
            .unwrap();
        let conn = rusqlite::Connection::open(temp_dir.path().join("luminous.db")).unwrap();
        for m in all().filter(|m| m.version < 51) {
            (m.apply)(&conn).unwrap();
        }
        let rows = [
            (r"Z:\Music\a.flac", Some(r"UNC\nas\music\Album\folder.jpg")),
            (r"Z:\Music\b.flac", Some(r"Z:\Music\Album\folder.jpg")),
            (r"Z:\Music\c.flac", Some("album-abc.jpg")),
            (r"Z:\Music\d.flac", None),
        ];
        for (path, art) in rows {
            conn.execute(
                "INSERT INTO songs (path, art_automatic) VALUES (?1, ?2)",
                params![path, art],
            )
            .unwrap();
        }

        conn.execute_batch(MIGRATION_51).unwrap();

        let art: Vec<Option<String>> = conn
            .prepare("SELECT art_automatic FROM songs ORDER BY path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(
            art,
            vec![
                Some(r"\\nas\music\Album\folder.jpg".to_string()),
                Some(r"Z:\Music\Album\folder.jpg".to_string()),
                Some("album-abc.jpg".to_string()),
                None,
            ]
        );
    }

    #[test]
    fn migration_53_converts_legacy_parametric_losslessly() {
        use luminous_equalizer::{EqMode, Equalizer, ParametricBand};
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_2).unwrap();
        conn.execute_batch(MIGRATION_4).unwrap();

        // A deliberately non-default legacy layout: boosted/cut shelves whose
        // stored q (ignored by the old slope shelves) is far from 1/√2.
        let legacy: Vec<(f32, f32, f32)> = (0..20)
            .map(|i| {
                let freq = 25.0 * 1.4_f32.powi(i);
                let gain = ((i as f32) * 1.7).sin() * 9.0;
                (freq, gain, 0.5 + i as f32 * 0.3)
            })
            .collect();
        let json = serde_json::to_string(
            &legacy
                .iter()
                .map(|&(freq, gain_db, q)| serde_json::json!({"freq": freq, "gain_db": gain_db, "q": q}))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        conn.execute(
            "UPDATE equalizer_settings SET mode = 'parametric20', parametric = ?1",
            params![json],
        )
        .unwrap();

        migrate_parametric_band_kinds(&conn).unwrap();

        let (mode, migrated): (String, String) = conn
            .query_row("SELECT mode, parametric FROM equalizer_settings", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(mode, "parametric");
        let bands: Vec<ParametricBand> = serde_json::from_str(&migrated).unwrap();
        assert_eq!(bands.len(), 20);
        assert!(bands.iter().all(|b| b.enabled));

        let mut eq = Equalizer::new();
        let mut config = eq.config();
        config.mode = EqMode::Parametric;
        config.parametric = bands;
        eq.apply(&config);
        let freqs: Vec<f32> = (0..200)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / 199.0))
            .collect();
        let before = legacy_parametric_response_db(&legacy, 44_100.0, &freqs);
        let after = eq.parametric_response_db(&freqs);
        for ((f, b), a) in freqs.iter().zip(&before).zip(&after) {
            assert!(
                (b - a).abs() < 0.01,
                "{f} Hz: legacy {b} dB, migrated {a} dB"
            );
        }
    }

    /// Response (dB) of a pre-#1332 parametric layout — `{freq, gain_db, q}`
    /// bands whose first and last entries were slope (`S = 1`) shelves
    /// ignoring `q` — computed from the RBJ cookbook formulas as they stood
    /// then. A frozen reference, deliberately independent of the equalizer
    /// crate, so migration 53 is checked against what users actually heard —
    /// hence f32 coefficients, as the shipped filter computed them (an f64
    /// low shelf differs by ~0.01 dB near 20 Hz).
    fn legacy_parametric_response_db(
        bands: &[(f32, f32, f32)],
        fs: f32,
        freqs: &[f32],
    ) -> Vec<f32> {
        // Normalized biquad coefficients [b0, b1, b2, a1, a2].
        let coefficients = |i: usize, freq: f32, gain_db: f32, q: f32| -> [f64; 5] {
            if gain_db.abs() < 0.05 {
                return [1.0, 0.0, 0.0, 0.0, 0.0];
            }
            let a = 10f32.powf(gain_db / 40.0);
            let w0 = 2.0 * std::f32::consts::PI * freq / fs;
            let (cos, sin) = (w0.cos(), w0.sin());
            let [b0, b1, b2, a0, a1, a2] = if i == 0 || i == bands.len() - 1 {
                // Slope shelf, S = 1.
                let alpha = sin / 2.0 * 2f32.sqrt();
                let t = 2.0 * a.sqrt() * alpha;
                if i == 0 {
                    [
                        a * ((a + 1.0) - (a - 1.0) * cos + t),
                        2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                        a * ((a + 1.0) - (a - 1.0) * cos - t),
                        (a + 1.0) + (a - 1.0) * cos + t,
                        -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                        (a + 1.0) + (a - 1.0) * cos - t,
                    ]
                } else {
                    [
                        a * ((a + 1.0) + (a - 1.0) * cos + t),
                        -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                        a * ((a + 1.0) + (a - 1.0) * cos - t),
                        (a + 1.0) - (a - 1.0) * cos + t,
                        2.0 * ((a - 1.0) - (a + 1.0) * cos),
                        (a + 1.0) - (a - 1.0) * cos - t,
                    ]
                }
            } else {
                let alpha = sin / (2.0 * q);
                [
                    1.0 + alpha * a,
                    -2.0 * cos,
                    1.0 - alpha * a,
                    1.0 + alpha / a,
                    -2.0 * cos,
                    1.0 - alpha / a,
                ]
            };
            [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0].map(f64::from)
        };
        let filters: Vec<[f64; 5]> = bands
            .iter()
            .enumerate()
            .map(|(i, &(freq, gain_db, q))| coefficients(i, freq, gain_db, q))
            .collect();
        freqs
            .iter()
            .map(|&f| {
                let w = 2.0 * std::f64::consts::PI * f as f64 / fs as f64;
                let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
                filters
                    .iter()
                    .map(|[b0, b1, b2, a1, a2]| {
                        let num = (b0 + b1 * c1 + b2 * c2).powi(2) + (b1 * s1 + b2 * s2).powi(2);
                        let den = (1.0 + a1 * c1 + a2 * c2).powi(2) + (a1 * s1 + a2 * s2).powi(2);
                        (10.0 * (num / den).log10()) as f32
                    })
                    .sum()
            })
            .collect()
    }

    #[test]
    fn migration_53_leaves_empty_parametric_as_defaults() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_2).unwrap();
        conn.execute_batch(MIGRATION_4).unwrap();
        migrate_parametric_band_kinds(&conn).unwrap();
        let (mode, parametric): (String, String) = conn
            .query_row("SELECT mode, parametric FROM equalizer_settings", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(mode, "graphic10");
        assert_eq!(parametric, "");
    }

    fn eq_mode_states_after_56(mode: &str, gains: &str, preamp: f64) -> (f64, String) {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_2).unwrap();
        conn.execute_batch(MIGRATION_4).unwrap();
        migrate_eq_presets(&conn).unwrap();
        conn.execute(
            "UPDATE equalizer_settings SET mode = ?1, gains = ?2, preamp = ?3",
            params![mode, gains, preamp],
        )
        .unwrap();
        migrate_eq_mode_states(&conn).unwrap();
        // Idempotent: a second run finds the columns and changes nothing.
        migrate_eq_mode_states(&conn).unwrap();
        conn.query_row(
            "SELECT inactive_preamp, inactive_preset FROM equalizer_settings",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn migration_56_gives_the_inactive_mode_the_shared_preamp_and_its_matching_preset() {
        let rock = luminous_equalizer::preset_gains("Rock")
            .iter()
            .map(|g| g.to_string())
            .collect::<Vec<_>>()
            .join(",");
        // Parametric active: the graphic gains still match Rock.
        assert_eq!(
            eq_mode_states_after_56("parametric", &rock, -3.0),
            (-3.0, "Rock".to_string())
        );
        // Graphic gains a user edited are Custom.
        assert_eq!(
            eq_mode_states_after_56("parametric", "1,0,0,0,0,0,0,0,0,0", -3.0),
            (-3.0, String::new())
        );
        // Graphic active, parametric never edited: the default layout is Flat.
        assert_eq!(
            eq_mode_states_after_56("graphic10", &rock, -1.5),
            (-1.5, "Flat".to_string())
        );
    }

    #[test]
    fn migration_54_names_a_matching_graphic_preset_and_leaves_others_custom() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_2).unwrap();
        conn.execute_batch(MIGRATION_4).unwrap();
        let rock = luminous_equalizer::preset_gains("Rock")
            .iter()
            .map(|g| g.to_string())
            .collect::<Vec<_>>()
            .join(",");
        conn.execute("UPDATE equalizer_settings SET gains = ?1", params![rock])
            .unwrap();
        migrate_eq_presets(&conn).unwrap();
        let active: String = conn
            .query_row("SELECT active_preset FROM equalizer_settings", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(active, "Rock");

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATION_2).unwrap();
        conn.execute_batch(MIGRATION_4).unwrap();
        conn.execute(
            "UPDATE equalizer_settings SET gains = '1,0,0,0,0,0,0,0,0,0'",
            [],
        )
        .unwrap();
        migrate_eq_presets(&conn).unwrap();
        let active: String = conn
            .query_row("SELECT active_preset FROM equalizer_settings", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(active, "");
        conn.execute(
            "INSERT INTO eq_user_presets (name, bands, preamp) VALUES ('Mine', '[]', 0)",
            [],
        )
        .unwrap();
        assert!(conn
            .execute(
                "INSERT INTO eq_user_presets (name, bands, preamp) VALUES ('MINE', '[]', 0)",
                [],
            )
            .is_err());
    }

    #[test]
    fn fresh_database_starts_on_the_flat_preset() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration54_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let active: String = conn
            .query_row("SELECT active_preset FROM equalizer_settings", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(active, "Flat");
    }

    #[test]
    fn test_migration_52_adds_song_lyrics_offsets() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration52_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (id, title, artist, path) VALUES (1, 'Test Song', 'Test Artist', '/tmp/test.mp3')",
            [],
        )
        .unwrap();

        conn.execute(
            "INSERT INTO song_lyrics_offsets (song_id, offset_ms) VALUES (1, 500)",
            [],
        )
        .unwrap();

        let offset: i32 = conn
            .query_row(
                "SELECT offset_ms FROM song_lyrics_offsets WHERE song_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(offset, 500);

        // Verify foreign key ON DELETE CASCADE
        conn.execute("DELETE FROM songs WHERE id = 1", []).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_lyrics_offsets WHERE song_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_55_adds_songs_loved_and_backfills() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration55_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        let index_exists: bool = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_songs_loved'",
            )
            .unwrap()
            .exists([])
            .unwrap();
        assert!(index_exists);

        conn.execute(
            "INSERT INTO songs (title, artist, path, rating) VALUES ('Unrated', 'Artist', '/tmp/a.mp3', -1.0)",
            [],
        )
        .unwrap();
        let loved: i32 = conn
            .query_row("SELECT loved FROM songs WHERE title = 'Unrated'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(loved, 0);

        conn.execute(
            "INSERT INTO songs (title, artist, path, rating) VALUES ('Five Star', 'Artist', '/tmp/b.mp3', 5.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (title, artist, path, rating) VALUES ('Four Star', 'Artist', '/tmp/c.mp3', 4.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (title, artist, path, rating) VALUES ('Three Star', 'Artist', '/tmp/d.mp3', 3.0)",
            [],
        )
        .unwrap();

        conn.execute("UPDATE songs SET loved = 1 WHERE rating >= 4.0", [])
            .unwrap();

        let loved_5: i32 = conn
            .query_row(
                "SELECT loved FROM songs WHERE title = 'Five Star'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let loved_4: i32 = conn
            .query_row(
                "SELECT loved FROM songs WHERE title = 'Four Star'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let loved_3: i32 = conn
            .query_row(
                "SELECT loved FROM songs WHERE title = 'Three Star'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(loved_5, 1);
        assert_eq!(loved_4, 1);
        assert_eq!(loved_3, 0);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_57_artist_events_cache_round_trip() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration57_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_events_cache (artist_mbid, events_json, fetched_at) VALUES (?1, ?2, ?3)",
            params!["mbid-123", r#"[{"id":"evt-1","name":"Summer Fest","cancelled":false,"ticket_urls":[],"event_urls":[]}]"#, 1_700_000_000_i64],
        )
        .unwrap();

        let (events_json, fetched_at): (String, i64) = conn
            .query_row(
                "SELECT events_json, fetched_at FROM artist_events_cache WHERE artist_mbid = 'mbid-123'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(events_json.contains("Summer Fest"));
        assert_eq!(fetched_at, 1_700_000_000);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn migration_59_strips_credentials_from_webdav_song_urls_only() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration59_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let webdav = crate::models::SongSource::WEBDAV_ID;
        let embedded = "http://u:p@nas/dav/a.mp3";
        for (path, source) in [(embedded, webdav), ("http://u:p@radio/stream", 0)] {
            conn.execute(
                "INSERT INTO songs (path, url, stream_url, source) VALUES (?1, ?1, ?1, ?2)",
                params![path, source],
            )
            .unwrap();
        }

        migrate_strip_webdav_song_credentials(&conn).unwrap();

        let row = |path: &str| -> Option<(String, String)> {
            conn.query_row(
                "SELECT url, stream_url FROM songs WHERE path = ?1",
                params![path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        };
        let plain = "http://nas/dav/a.mp3".to_string();
        assert_eq!(row(&plain), Some((plain.clone(), plain)));
        assert!(row(embedded).is_none());
        assert!(row("http://u:p@radio/stream").is_some());
    }

    /// Migration 62 (#1752): a database from before album keys gets every
    /// song's `album_key` backfilled, and album-keyed rows saved under
    /// several spellings of one album collapse to one row under its key —
    /// the spelling with the most songs winning.
    #[test]
    fn test_migration_62_backfills_album_keys_and_merges_spellings() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration62_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        {
            let db = Database::new(temp_dir.clone()).unwrap();
            let conn = db.pool.get().unwrap();
            // Recreate the pre-62 state: songs without album_key, and rows
            // keyed by raw spellings.
            conn.execute_batch(
                "INSERT INTO songs (path, album) VALUES
                    ('a.mp3', 'Songs of the Sea'), ('b.mp3', 'Songs of the Sea'),
                    ('c.mp3', 'Songs Of The Sea ');
                 UPDATE songs SET album_key = NULL;
                 INSERT INTO album_ratings (album_key, rating) VALUES
                    ('Songs of the Sea', 3.0), ('Songs Of The Sea ', 5.0), ('Gone Album', 2.0);
                 INSERT INTO album_profiles (album_key, description) VALUES
                    ('Songs Of The Sea ', 'minority notes'), ('Songs of the Sea', 'majority notes');
                 INSERT INTO stats_exclusions (entity_type, entity_key) VALUES
                    ('album', 'Songs of the Sea'), ('album', 'SONGS OF THE SEA'), ('artist', 'Mariner');
                 INSERT INTO album_chart_history (period_start, album_key, rank, play_count)
                    VALUES (1, 'Songs of the Sea', 1, 2);
                 DELETE FROM schema_version WHERE version = 62;",
            )
            .unwrap();
        }

        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = db.pool.get().unwrap();
        let keys: Vec<Option<String>> = conn
            .prepare("SELECT album_key FROM songs ORDER BY path")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(keys, vec![Some("songs of the sea".to_string()); 3]);

        let ratings: Vec<(String, f64)> = conn
            .prepare("SELECT album_key, rating FROM album_ratings ORDER BY album_key")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            ratings,
            vec![
                ("gone album".to_string(), 2.0),
                // The two-song spelling's rating beats the higher one-song one.
                ("songs of the sea".to_string(), 3.0),
            ]
        );

        let profiles: Vec<(String, String)> = conn
            .prepare("SELECT album_key, description FROM album_profiles")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            profiles,
            vec![("songs of the sea".to_string(), "majority notes".to_string())]
        );

        let exclusions: Vec<(String, String)> = conn
            .prepare("SELECT entity_type, entity_key FROM stats_exclusions ORDER BY entity_type")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            exclusions,
            vec![
                ("album".to_string(), "songs of the sea".to_string()),
                ("artist".to_string(), "Mariner".to_string()),
            ]
        );

        let chart_rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM album_chart_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(chart_rows, 0, "chart history is rebuilt from play history");
    }

    #[test]
    fn test_migration_63_adds_songs_lyrics_source() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration63_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let has_col: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'lyrics_source'")
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_col, "songs table should have lyrics_source column");
    }

    #[test]
    fn test_migration_64_adds_idx_songs_library_sort_and_eliminates_temp_btree() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration64_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        let has_index: bool = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_songs_library_sort'",
            )
            .unwrap()
            .exists([])
            .unwrap();
        assert!(
            has_index,
            "songs table should have idx_songs_library_sort index"
        );

        // Verify EXPLAIN QUERY PLAN for library songs query eliminates temporary sorting B-tree
        let sql = format!(
            "EXPLAIN QUERY PLAN
             SELECT id FROM songs
             WHERE {lib_where}
             ORDER BY COALESCE(album_artist_sort, album_artist), COALESCE(albumsort, album), disc, track
             LIMIT 100 OFFSET 0",
            lib_where = crate::models::library_song_where_for_sort("")
        );
        let mut stmt = conn.prepare(&sql).unwrap();
        let plan_lines: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();

        let full_plan = plan_lines.join("\n");
        assert!(
            full_plan.contains("idx_songs_library_sort"),
            "Query plan should use idx_songs_library_sort, got: {full_plan}"
        );
        assert!(
            !full_plan.contains("USE TEMP B-TREE"),
            "Query plan should not use temporary B-tree for ORDER BY, got: {full_plan}"
        );
    }

    #[test]
    fn test_migration_65_invalidates_only_coverless_webdav_etags_and_resets_art_unset() {
        assert_eq!(crate::models::SongSource::WEBDAV_ID, 11);
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration65_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        {
            let conn = db.pool.get().unwrap();
            conn.execute("DELETE FROM schema_version WHERE version >= 65", [])
                .unwrap();
            conn.execute(
                "INSERT INTO webdav_servers (id, name, url) VALUES (1, 'wd', 'https://example.com')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO webdav_dir_cache (server_id, remote_path, etag) VALUES (1, '/Music', 'dir-etag')",
                [],
            )
            .unwrap();
            // Song 1: WebDAV (source = 11), coverless, art_unset = 1 -> should be invalidated & art_unset reset to 0
            // Song 2: WebDAV (source = 11), already has art_automatic -> should keep its etag
            conn.execute(
                "INSERT INTO songs (id, path, title, source, art_automatic, art_embedded, art_unset)
                 VALUES
                    (1, 'webdav://1/Music/a.flac', 'A', 11, NULL, 0, 1),
                    (2, 'webdav://1/Music/b.flac', 'B', 11, 'cached.jpg', 0, 0)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO webdav_cache (server_id, remote_path, etag, last_modified, song_id)
                 VALUES
                    (1, '/Music/a.flac', 'etag-a', 'mod-a', 1),
                    (1, '/Music/b.flac', 'etag-b', 'mod-b', 2)",
                [],
            )
            .unwrap();
        }
        drop(db);

        let reopened = Database::new(temp_dir).unwrap();
        assert_eq!(reopened.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = reopened.pool.get().unwrap();

        let dir_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM webdav_dir_cache", [], |r| r.get(0))
            .unwrap();
        assert_eq!(dir_count, 0);

        let (etag_a, mod_a): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT etag, last_modified FROM webdav_cache WHERE song_id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(etag_a, None);
        assert_eq!(mod_a, None);

        let art_unset_a: bool = conn
            .query_row("SELECT art_unset FROM songs WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert!(!art_unset_a);

        let (etag_b, mod_b): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT etag, last_modified FROM webdav_cache WHERE song_id = 2",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(etag_b.as_deref(), Some("etag-b"));
        assert_eq!(mod_b.as_deref(), Some("mod-b"));
    }
}
