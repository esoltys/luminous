//! Database module — SQLite connection pool, schema creation, and migrations.

use anyhow::{Context, Result};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, OptionalExtension};
use std::path::PathBuf;
use std::sync::Arc;

pub type DbPool = Pool<SqliteConnectionManager>;

/// Current schema version. Increment when adding migrations.
pub const CURRENT_SCHEMA_VERSION: i32 = 128;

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

struct Migration {
    version: i32,
    description: &'static str,
    apply: fn(&rusqlite::Connection) -> Result<()>,
}

impl Migration {
    /// True when `apply` must enter in SQLite autocommit mode rather than inside
    /// `run_migrations`'s batched `BEGIN IMMEDIATE` transaction. SQLite's 12-step
    /// table-rebuild procedure (used by migrations 34 and 50) toggles
    /// `PRAGMA foreign_keys = OFF`, which SQLite silently ignores inside an
    /// active transaction, and then opens its own `BEGIN IMMEDIATE`.
    fn requires_autocommit(&self) -> bool {
        matches!(self.version, 34 | 50)
    }
}

/// Every migration this build knows how to run, in ascending version order.
/// `run_migrations` applies each entry whose `version` is newer than what's
/// on disk, in this array's order, then records it in `schema_version` —
/// exactly as if each were still its own `if version < N` block. Add new
/// migrations at the end and bump `CURRENT_SCHEMA_VERSION` to match.
///
/// If a migration changes how or what existing data means (not merely adds to
/// it), also list its version in `BREAKING`: `Break::Write` when older builds
/// can still read the data but would corrupt it by writing, `Break::Read` when
/// they cannot read it correctly (a dropped or renamed table or column, or a
/// column that means something else). Additive migrations stay out of that list.
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "initial schema",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_1)?),
    },
    Migration {
        version: 2,
        description: "equalizer settings",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_2)?),
    },
    Migration {
        version: 3,
        description: "unavailable flag for soft-deleted songs",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_3)?),
    },
    Migration {
        version: 4,
        description: "parametric equalizer mode",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_4)?),
    },
    Migration {
        version: 5,
        description: "loudness normalization (#77)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_5)?),
    },
    Migration {
        version: 6,
        description: "playlist last-updated tracking",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_6)?),
    },
    Migration {
        version: 7,
        description: "VBR/CBR bitrate flag",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_7)?),
    },
    Migration {
        version: 8,
        description: "instrumental track flag (#12)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_8)?),
    },
    Migration {
        version: 9,
        description: "auto_play flag for dynamic playlists (#26)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_9)?),
    },
    Migration {
        version: 10,
        description: "play_history for context-aware Recently Played",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_10)?),
    },
    Migration {
        version: 11,
        description: "drop unused excluded_formats setting",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_11)?),
    },
    Migration {
        version: 12,
        description: "queue population mode for auto/dynamic playlists (#120)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_12)?),
    },
    Migration {
        version: 13,
        description: "drop unused songs.mood column",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_13)?),
    },
    Migration {
        version: 14,
        description: "album_ratings table for independent album ratings (#242)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_14)?),
    },
    Migration {
        version: 15,
        description: "waveforms style column for cache invalidation",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_15)?),
    },
    Migration {
        version: 16,
        description: "rename moodbars table to band_waveforms (#217, pre-1.0 rename)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_16)?),
    },
    Migration {
        version: 17,
        description: "artist_profiles table for customizable artist website, tags, social links, bio (#473)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_17)?),
    },
    Migration {
        version: 18,
        description: "tag_groups/tag_assignments for persisted Genres curation hierarchy (#545)",
        apply: |conn| {
            conn.execute_batch(TAG_HIERARCHY_TABLES_SQL)?;
            seed_tag_hierarchy(conn)
        },
    },
    Migration {
        version: 19,
        description: "discard old bare-genre-name auto-playlist rows, superseded by the curated tag: convention (#548)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_19)?),
    },
    Migration {
        version: 20,
        description: "add genresort column to songs table (#151)",
        apply: |conn| {
            let has_genresort: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'genresort'")?
                .exists([])?;
            if !has_genresort {
                conn.execute_batch(MIGRATION_20)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 21,
        description: "pinned_items table for user-curated Home shelf (#222)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_21)?),
    },
    Migration {
        version: 22,
        description: "album_chart_history table for the weekly Top Albums chart (#662)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_22)?),
    },
    Migration {
        version: 23,
        description: "not_included flag to exclude songs from auto/smart-playlist generation (#104)",
        apply: |conn| {
            let has_not_included: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'not_included'")?
                .exists([])?;
            if !has_not_included {
                conn.execute_batch(MIGRATION_23)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 24,
        description: "release type/country/barcode/catalog number columns on songs table (#752)",
        apply: |conn| {
            let has_release_type: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'musicbrainz_release_type'")?
                .exists([])?;
            if !has_release_type {
                conn.execute_batch(MIGRATION_24)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 25,
        description: "nickname, icon, and color metadata columns on directories table (#124)",
        apply: |conn| {
            let has_nickname: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('directories') WHERE name = 'nickname'")?
                .exists([])?;
            if !has_nickname {
                conn.execute_batch(MIGRATION_25)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 26,
        description: "scrobble_cache table for offline scrobbles (#83)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_26)?),
    },
    Migration {
        version: 27,
        description: "play_history song_id index and stats_exclusions table for Personal Stats (#130)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_27)?),
    },
    Migration {
        version: 28,
        description: "context_enrichment/artist_context_enrichment cache tables for the Details pane (#23)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_28)?),
    },
    Migration {
        version: 29,
        description: "webdav_servers and webdav_cache tables for remote WebDAV library support (#682)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_29)?),
    },
    Migration {
        version: 30,
        description: "drop acoustid_id/acoustid_fingerprint/fingerprint columns — AcoustID support removed (#847)",
        apply: |conn| {
            let has_acoustid_id: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'acoustid_id'")?
                .exists([])?;
            if has_acoustid_id {
                conn.execute_batch(MIGRATION_30)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 31,
        description: "nickname, icon, and color metadata columns on webdav_servers table",
        apply: |conn| {
            let has_nickname: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('webdav_servers') WHERE name = 'nickname'")?
                .exists([])?;
            if !has_nickname {
                conn.execute_batch(MIGRATION_31)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 32,
        description: "duration_secs column on play_history for the daily listening heatmap (#890)",
        apply: |conn| {
            let has_duration_secs: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('play_history') WHERE name = 'duration_secs'")?
                .exists([])?;
            if !has_duration_secs {
                conn.execute_batch(MIGRATION_32)?;
            }
            Ok(())
        },
    },
    Migration {
        version: 33,
        description: "dynamic range columns from foo_dr.txt DR Meter logs (#57)",
        apply: |conn| {
            let has_dynamic_range: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'dynamic_range'")?
                .exists([])?;
            if !has_dynamic_range {
                conn.execute_batch(MIGRATION_33)?;
            }
            Ok(())
        },
    },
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
    },    Migration {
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
    Migration {
        version: 72,
        description: "songs: reclassify files opened from outside every watched folder as OpenedFile (#1842)",
        apply: migrate_reclassify_opened_files,
    },
    Migration {
        version: 73,
        description: "album_key: composite (artist, album) key to prevent cross-artist album collision (#1932)",
        apply: migrate_composite_album_keys,
    },
    Migration {
        version: 74,
        description: "songs.disc_subtitle column for multi-disc release subtitles (#1940)",
        apply: |conn| {
            let has_column: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'disc_subtitle'")?
                .exists([])?;
            if !has_column {
                conn.execute_batch("ALTER TABLE songs ADD COLUMN disc_subtitle TEXT;")?;
            }
            Ok(())
        },
    },
    Migration {
        version: 75,
        description: "song_provenance: lossless audio authenticity and fake FLAC detection results (#1373)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS song_provenance (
                    song_id               INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
                    mtime                 INTEGER NOT NULL,
                    verdict               TEXT NOT NULL,
                    cutoff_hz             INTEGER,
                    effective_bit_depth   INTEGER,
                    effective_sample_rate INTEGER,
                    details               TEXT,
                    analyzed_at           INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
                );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 76,
        description: "song_history: per-track tag change history (#1442)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS song_history (
                    id INTEGER PRIMARY KEY,
                    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
                    at INTEGER NOT NULL,
                    actor TEXT NOT NULL,
                    field TEXT NOT NULL,
                    old_value TEXT,
                    new_value TEXT,
                    batch_id TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_song_history_song_at ON song_history(song_id, at);",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 77,
        description: "song_integrity: structural and container audio verification results (#1938)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS song_integrity (
                    song_id      INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
                    mtime        INTEGER NOT NULL,
                    status       TEXT NOT NULL,
                    error_detail TEXT,
                    verified_at  INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
                );
                CREATE INDEX IF NOT EXISTS idx_song_integrity_status ON song_integrity(status);",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 78,
        description: "add language column and index to songs table (#1084)",
        apply: |conn| {
            let has_language: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'language'")?
                .exists([])?;
            if !has_language {
                conn.execute_batch(
                    "ALTER TABLE songs ADD COLUMN language TEXT;
                    CREATE INDEX IF NOT EXISTS idx_songs_language ON songs(language COLLATE NOCASE);",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 79,
        description: "add genre_aliases for non-destructive genre normalization (#1942)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS genre_aliases (
                    alias_name     TEXT PRIMARY KEY NOT NULL COLLATE NOCASE,
                    canonical_name TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_genre_aliases_canonical
                    ON genre_aliases(canonical_name COLLATE NOCASE);",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 80,
        description: "song_musical_analysis: which tempo/key values were detected rather than tagged (#1943)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS song_musical_analysis (
                    song_id      INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
                    mtime        INTEGER,
                    version      INTEGER NOT NULL,
                    bpm_detected INTEGER NOT NULL DEFAULT 0,
                    key_detected INTEGER NOT NULL DEFAULT 0,
                    curated      INTEGER NOT NULL DEFAULT 0
                );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 81,
        description: "metadata_rejections: blocklist to reject incorrect online metadata matches (#1581)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS metadata_rejections (
                    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
                    entity_type         TEXT NOT NULL,
                    entity_id           TEXT NOT NULL,
                    category            TEXT NOT NULL,
                    provider            TEXT NOT NULL,
                    rejected_identifier TEXT NOT NULL,
                    created_at          TEXT NOT NULL DEFAULT (datetime('now')),
                    UNIQUE(entity_type, entity_id, category, provider, rejected_identifier)
                );
                CREATE INDEX IF NOT EXISTS idx_metadata_rejections_lookup
                    ON metadata_rejections (entity_type, entity_id, category);",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 82,
        description: "playlist items outlive their library song: snapshot on delete, relink on insert (#1870)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_82)?),
    },
    Migration {
        version: 83,
        description: "artist_profiles.artist_key is case-insensitive; merge case-duplicate rows (#2097)",
        apply: migrate_artist_profile_keys_nocase,
    },
    Migration {
        version: 84,
        description: "artist_profiles.country: ISO 3166-1 alpha-2 country code (#2095)",
        apply: |conn| {
            let has_country: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_profiles') WHERE name = 'country'",
                )?
                .exists([])?;
            if !has_country {
                conn.execute_batch("ALTER TABLE artist_profiles ADD COLUMN country TEXT;")?;
            }
            Ok(())
        },
    },
    Migration {
        version: 85,
        description: "artist_context_enrichment.country: cached MusicBrainz artist country (#2095)",
        apply: |conn| {
            let has_country: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('artist_context_enrichment') WHERE name = 'country'",
                )?
                .exists([])?;
            if !has_country {
                // NULL = cached before this column existed (stale once, so the
                // country is fetched); '' = MusicBrainz has none for the artist.
                conn.execute_batch(
                    "ALTER TABLE artist_context_enrichment ADD COLUMN country TEXT;",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 86,
        description: "eq_device_settings: per-playback-device equalizer state",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS eq_device_settings (
                    device_name TEXT PRIMARY KEY,
                    enabled INTEGER NOT NULL DEFAULT 0,
                    preamp REAL NOT NULL DEFAULT 0.0,
                    gains TEXT NOT NULL DEFAULT '0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0',
                    mode TEXT NOT NULL DEFAULT 'graphic10',
                    parametric TEXT NOT NULL DEFAULT '',
                    active_preset TEXT NOT NULL DEFAULT '',
                    inactive_preamp REAL NOT NULL DEFAULT 0.0,
                    inactive_preset TEXT NOT NULL DEFAULT ''
                );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 87,
        description: "playlists.is_system: distinguish system auto-playlists from user smart playlists (#2136)",
        apply: |conn| {
            let has_is_system: bool = conn
                .prepare(
                    "SELECT 1 FROM pragma_table_info('playlists') WHERE name = 'is_system'",
                )?
                .exists([])?;
            if !has_is_system {
                conn.execute_batch(
                    "ALTER TABLE playlists ADD COLUMN is_system INTEGER NOT NULL DEFAULT 0;
                     UPDATE playlists SET is_system = 1
                     WHERE dynamic_enabled = 1
                       AND (
                         dynamic_spec IN ('missingmeta', 'missingmbid')
                         OR dynamic_spec LIKE 'daypart:%'
                         OR dynamic_spec LIKE 'bpmrange:%'
                         OR dynamic_spec LIKE 'artisttag:%'
                         OR dynamic_spec LIKE 'artistcountry:%'
                         OR (
                           (dynamic_spec LIKE 'decade:%' OR dynamic_spec LIKE 'language:%' OR dynamic_spec LIKE 'tag:%')
                           AND dynamic_spec NOT LIKE '%;%'
                           AND dynamic_spec NOT LIKE '%:%:%'
                           AND dynamic_spec NOT LIKE '%\"%'
                         )
                       );",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 88,
        description: "discard leftover pre-#548 bare-genre auto-playlists left with is_system = 0",
        apply: |conn| {
            // Long-lived DBs that had pre-#548 bare-genre auto-playlists (`name == dynamic_spec`,
            // no `field:` prefix) after `schema_version` had already passed 19 were left with
            // `is_system = 0` by migration 87, causing them to surface as Smart Playlists under
            // Custom. Require `name = dynamic_spec` and `NOT LIKE '%:%'` so user Smart Playlists
            // (including free-text ones whose name differs from their query) are untouched.
            conn.execute_batch(
                "DELETE FROM pinned_items
                 WHERE item_type = 'playlist'
                   AND ref_key IN (
                     SELECT CAST(id AS TEXT) FROM playlists
                     WHERE dynamic_enabled = 1
                       AND is_system = 0
                       AND name = dynamic_spec
                       AND TRIM(COALESCE(dynamic_spec, '')) != ''
                       AND dynamic_spec NOT LIKE '%:%'
                   );
                 DELETE FROM playlist_items
                 WHERE playlist_id IN (
                     SELECT id FROM playlists
                     WHERE dynamic_enabled = 1
                       AND is_system = 0
                       AND name = dynamic_spec
                       AND TRIM(COALESCE(dynamic_spec, '')) != ''
                       AND dynamic_spec NOT LIKE '%:%'
                 );
                 DELETE FROM playlists
                 WHERE dynamic_enabled = 1
                   AND is_system = 0
                   AND name = dynamic_spec
                   AND TRIM(COALESCE(dynamic_spec, '')) != ''
                   AND dynamic_spec NOT LIKE '%:%';",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 89,
        description: "radio_directory local station mirror, FTS5 index and sync metadata (#2003)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_89)?),
    },
    Migration {
        version: 90,
        description: "Retire unused radio_channels scaffolding (#2004)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_90)?),
    },
    Migration {
        version: 91,
        description: "clear folder art assigned to every album of a mixed-album folder",
        apply: migrate_clear_mixed_folder_art,
    },
    Migration {
        version: 92,
        description: "radio_saved table for user-saved internet radio stations (#2005)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_92)?),
    },
    Migration {
        version: 93,
        description: "reclassify cached FLAC MD5 mismatches as warnings and clear truncated rows for re-check (#2197)",
        apply: |conn| {
            conn.execute(
                "UPDATE song_integrity
                 SET status = 'warning'
                 WHERE status = 'corrupt'
                   AND error_detail = 'FLAC MD5 checksum mismatch'",
                [],
            )?;
            conn.execute("DELETE FROM song_integrity WHERE status = 'corrupt'", [])?;
            Ok(())
        },
    },
    Migration {
        version: 94,
        description: "force a full radio directory resync to repair truncated mirrors (#2199)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_94)?),
    },
    Migration {
        version: 95,
        description: "clear unavailable flag on live radio station rows (#2009)",
        apply: |conn| {
            let sql = format!(
                "UPDATE songs SET unavailable = 0
                 WHERE unavailable = 1
                   AND (source IN ({}) OR path LIKE 'radio://%')",
                *crate::models::LIVE_STREAM_SOURCES_SQL
            );
            conn.execute(&sql, [])?;
            Ok(())
        },
    },
    Migration {
        version: 96,
        description: "add position column to radio_saved for custom ordering (#2209)",
        apply: |conn| {
            let has_column: bool = conn.query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('radio_saved') WHERE name = 'position'",
                [],
                |r| r.get(0),
            )?;
            if !has_column {
                conn.execute_batch(
                    "ALTER TABLE radio_saved ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
                     WITH ordered AS (
                         SELECT stationuuid, ROW_NUMBER() OVER (ORDER BY saved_at DESC, stationuuid ASC) - 1 AS pos
                         FROM radio_saved
                     )
                     UPDATE radio_saved
                     SET position = (SELECT pos FROM ordered WHERE ordered.stationuuid = radio_saved.stationuuid);",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 97,
        description: "drop the removed TunePing \"On the radio now\" preferences (#2278)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_97)?),
    },
    Migration {
        version: 98,
        description: "playlist files kept in sync with a library playlist (#2280)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_98)?),
    },
    Migration {
        version: 99,
        description: "normalize comma-delimited radio station genres to '; '-delimited multi-values",
        apply: migrate_radio_station_genres,
    },
    Migration {
        version: 100,
        description: "cache Wikidata/Wikipedia enrichment and social links for radio stations",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_100)?),
    },
    Migration {
        version: 101,
        description: "add filesize to song_provenance, song_integrity, and song_musical_analysis (#2352)",
        apply: |conn| {
            for table in ["song_provenance", "song_integrity", "song_musical_analysis"] {
                let has_column: bool = conn
                    .prepare(&format!(
                        "SELECT 1 FROM pragma_table_info('{table}') WHERE name = 'filesize'"
                    ))?
                    .exists([])?;
                if !has_column {
                    conn.execute_batch(&format!(
                        "ALTER TABLE {table} ADD COLUMN filesize INTEGER;"
                    ))?;
                }
            }
            Ok(())
        },
    },
    Migration {
        version: 102,
        description: "covering index on play_history(song_id, played_at) for Familiar/Discover recency (#2292)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_play_history_song_played_at \
                 ON play_history(song_id, played_at);",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 103,
        description: "cached artist discovery recommendations, feedback, and Labs similar-artist cache (#2297)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_103)?),
    },
    Migration {
        version: 104,
        description: "add official_url column to discover_recommendations (#2297)",
        apply: |conn| {
            let has_column: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('discover_recommendations') WHERE name = 'official_url'")?
                .exists([])?;
            if !has_column {
                conn.execute_batch(
                    "ALTER TABLE discover_recommendations ADD COLUMN official_url TEXT;",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 105,
        description: "unpin Moment Mix (daypart) since it is always shown in Mixes on Home (#2460)",
        apply: |conn| {
            conn.execute(
                "DELETE FROM pinned_items WHERE item_type = 'auto_playlist' AND ref_key = 'daypart'",
                [],
            )?;
            Ok(())
        },
    },
    Migration {
        version: 106,
        description: "cached ListenBrainz fresh releases and dismissals (#2298)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_106)?),
    },
    Migration {
        version: 107,
        description: "radio listening time for Top stations; station pins become saved stations (#2470)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_107)?),
    },
    Migration {
        version: 108,
        description: "clear cached FLAC MD5 warnings so tracks with dropped frames are re-checked",
        apply: |conn| {
            conn.execute(
                "DELETE FROM song_integrity
                 WHERE status = 'warning'
                   AND error_detail = 'FLAC MD5 checksum mismatch'",
                [],
            )?;
            Ok(())
        },
    },
    Migration {
        version: 109,
        description: "dismissed_audio_issues: per-issue dismissal persistence keyed on file stamp (#2560)",
        apply: |conn| Ok(conn.execute_batch(MIGRATION_109)?),
    },
    Migration {
        version: 110,
        description: "custom_covers: user-supplied artist, playlist and radio station cover art (#2748)",
        apply: |conn| Ok(conn.execute_batch(CUSTOM_COVERS_SCHEMA)?),
    },
    Migration {
        version: 111,
        description: "app_state.min_reader_version: schema floor for external readers (#2854)",
        apply: |conn| raise_min_reader_version(conn, MIN_READER_BASELINE),
    },
    Migration {
        version: 112,
        description: "sync_key column on songs and song_audio_hashes table (#2798)",
        apply: |conn| {
            let has_sync_key: bool = conn
                .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'sync_key'")?
                .exists([])?;
            if !has_sync_key {
                conn.execute_batch("ALTER TABLE songs ADD COLUMN sync_key TEXT;")?;
            }
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_songs_sync_key ON songs(sync_key);
                 CREATE TABLE IF NOT EXISTS song_audio_hashes (
                     song_id  INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
                     mtime    INTEGER NOT NULL,
                     filesize INTEGER,
                     hash     TEXT NOT NULL
                 );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 113,
        description: "sync_pending_ops, sync_meta, and sync_id on playlists/eq_user_presets (#2800)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sync_pending_ops (
                     seq            INTEGER PRIMARY KEY AUTOINCREMENT,
                     op_id          TEXT NOT NULL UNIQUE,
                     device_id      TEXT NOT NULL,
                     hlc_wall_ms    INTEGER NOT NULL,
                     hlc_logical    INTEGER NOT NULL,
                     schema_version INTEGER NOT NULL,
                     payload_json   TEXT NOT NULL,
                     created_at     INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_sync_pending_ops_hlc
                     ON sync_pending_ops(hlc_wall_ms, hlc_logical);
                 CREATE TABLE IF NOT EXISTS sync_meta (
                     key   TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 );",
            )?;

            for table in ["playlists", "eq_user_presets"] {
                let has_sync_id: bool = conn
                    .prepare(&format!(
                        "SELECT 1 FROM pragma_table_info('{table}') WHERE name = 'sync_id'"
                    ))?
                    .exists([])?;
                if !has_sync_id {
                    conn.execute_batch(&format!(
                        "ALTER TABLE {table} ADD COLUMN sync_id TEXT;"
                    ))?;
                }
                let missing_ids: Vec<i64> = {
                    let mut stmt = conn.prepare(&format!(
                        "SELECT id FROM {table} WHERE sync_id IS NULL OR sync_id = ''"
                    ))?;
                    let rows = stmt.query_map([], |r| r.get(0))?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()?
                };
                if !missing_ids.is_empty() {
                    let mut upd = conn.prepare(&format!(
                        "UPDATE {table} SET sync_id = ?1 WHERE id = ?2"
                    ))?;
                    for id in missing_ids {
                        let new_uuid = uuid::Uuid::new_v4().to_string();
                        upd.execute(rusqlite::params![new_uuid, id])?;
                    }
                }
                conn.execute_batch(&format!(
                    "CREATE UNIQUE INDEX IF NOT EXISTS idx_{table}_sync_id ON {table}(sync_id);"
                ))?;
            }
            Ok(())
        },
    },
    Migration {
        version: 114,
        description: "sync_unapplied_changes and sync_unapplied_playlist_songs for deferred remote ops (#2801)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sync_unapplied_changes (
                     id           INTEGER PRIMARY KEY AUTOINCREMENT,
                     sync_key     TEXT NOT NULL,
                     change_kind  TEXT NOT NULL,
                     payload_json TEXT NOT NULL,
                     updated_at   INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_sync_unapplied_changes_key
                     ON sync_unapplied_changes(sync_key);
                 CREATE TABLE IF NOT EXISTS sync_unapplied_playlist_songs (
                     playlist_sync_id TEXT PRIMARY KEY,
                     song_keys_json   TEXT NOT NULL,
                     updated_at       INTEGER NOT NULL
                 );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 115,
        description: "onedrive_sources, onedrive_drive_state and onedrive_items for the OneDrive music source (#2824)",
        apply: |conn| Ok(conn.execute_batch(ONEDRIVE_MUSIC_SOURCE_SCHEMA)?),
    },
    Migration {
        version: 116,
        description: "onedrive_sources nickname, icon and color, like a watched folder's badge (#2824)",
        apply: |conn| {
            for column in ["nickname", "icon", "color"] {
                let present: bool = conn
                    .prepare("SELECT 1 FROM pragma_table_info('onedrive_sources') WHERE name = ?1")?
                    .exists([column])?;
                if !present {
                    conn.execute_batch(&format!(
                        "ALTER TABLE onedrive_sources ADD COLUMN {column} TEXT;"
                    ))?;
                }
            }
            Ok(())
        },
    },
    Migration {
        version: 117,
        description: "sync_onedrive_seen_files for OneDrive AppFolder sync (#2825)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sync_onedrive_seen_files (
                     device_id TEXT NOT NULL,
                     file_name TEXT NOT NULL,
                     etag      TEXT NOT NULL,
                     seen_at   INTEGER NOT NULL,
                     PRIMARY KEY (device_id, file_name)
                 );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 118,
        description: "remove polluted is_system = 0 rows created by syncing system auto-playlists (#2950)",
        apply: |conn| {
            // Prior to #2950, OneDrive sync exported `is_system = 1` auto-playlists as
            // `PutSmartPlaylist` ops, and `apply_put_smart_playlist` inserted them with
            // `is_system = 0`, surfacing 70+ empty auto-playlists under Custom. Keep this
            // predicate in sync with `Playlist::is_system_auto_spec` in `models.rs`.
            const POLLUTED_PREDICATE: &str = "dynamic_enabled = 1
                AND COALESCE(is_system, 0) = 0
                AND (
                  dynamic_spec IN ('missingmeta', 'missingmbid')
                  OR dynamic_spec LIKE 'daypart:%'
                  OR dynamic_spec LIKE 'bpmrange:%'
                  OR dynamic_spec LIKE 'artisttag:%'
                  OR dynamic_spec LIKE 'artistcountry:%'
                  OR (
                    (dynamic_spec LIKE 'decade:%' OR dynamic_spec LIKE 'language:%' OR dynamic_spec LIKE 'tag:%')
                    AND dynamic_spec NOT LIKE '%;%'
                    AND dynamic_spec NOT LIKE '%:%:%'
                    AND dynamic_spec NOT LIKE '%\"%'
                  )
                )";
            conn.execute_batch(&format!(
                "DELETE FROM pinned_items
                 WHERE item_type = 'playlist'
                   AND ref_key IN (SELECT CAST(id AS TEXT) FROM playlists WHERE {POLLUTED_PREDICATE});
                 DELETE FROM playlist_items
                 WHERE playlist_id IN (SELECT id FROM playlists WHERE {POLLUTED_PREDICATE});
                 DELETE FROM playlists WHERE {POLLUTED_PREDICATE};",
            ))?;
            Ok(())
        },
    },
    Migration {
        version: 119,
        description: "lowercase OneDrive drive ids so portable smart-playlist tokens match across PCs (#2964)",
        apply: |conn| {
            // `UPDATE OR IGNORE` skips a row whose lowercase twin already exists;
            // the DELETEs then drop those leftovers and the next scan rebuilds them.
            // Item ids are left alone: their case is significant. SQLite `lower()`
            // matches `luminous_remote::onedrive::normalize_drive_id` for hex ids.
            conn.execute_batch(
                "UPDATE OR IGNORE onedrive_sources SET drive_id = lower(drive_id)
                     WHERE drive_id != lower(drive_id);
                 DELETE FROM onedrive_sources WHERE drive_id != lower(drive_id);
                 UPDATE OR IGNORE onedrive_drive_state SET drive_id = lower(drive_id)
                     WHERE drive_id != lower(drive_id);
                 DELETE FROM onedrive_drive_state WHERE drive_id != lower(drive_id);
                 UPDATE OR IGNORE onedrive_items SET drive_id = lower(drive_id)
                     WHERE drive_id != lower(drive_id);
                 DELETE FROM onedrive_items WHERE drive_id != lower(drive_id);
                 UPDATE OR IGNORE songs
                     SET path = 'onedrive://'
                         || lower(substr(path, 12, instr(substr(path, 12), '/') - 1))
                         || substr(path, 11 + instr(substr(path, 12), '/'))
                     WHERE path LIKE 'onedrive://%' AND instr(substr(path, 12), '/') > 0;",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 120,
        description: "sync_key_hints table for path-free tag-to-audio hash prioritization (#2967)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sync_key_hints (
                     tag_key TEXT PRIMARY KEY,
                     aud_key TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_sync_key_hints_aud
                     ON sync_key_hints(aud_key);",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 121,
        description: "sync_suggested_folders table for synced local folder suggestions (#2968)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sync_suggested_folders (
                     source_key         TEXT PRIMARY KEY,
                     path               TEXT NOT NULL,
                     origin_device_name TEXT,
                     nickname           TEXT,
                     icon               TEXT,
                     color              TEXT,
                     dismissed          INTEGER NOT NULL DEFAULT 0,
                     updated_at         INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
                 );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 122,
        description: "deduplicate identical dynamic playlists and remove orphan playlist pins (#2969)",
        apply: |conn| {
            // Find syncable dynamic/station lists sharing exact (name, dynamic_spec).
            // Keep the row with the smallest non-empty sync_id (then smallest id),
            // matching `find_smart_playlist_for_sync` in `sync::apply`.
            let duplicates: Vec<(i64, i64)> = {
                let mut stmt = conn.prepare(
                    "WITH ranked AS (
                         SELECT
                             id,
                             name,
                             dynamic_spec,
                             FIRST_VALUE(id) OVER (
                                 PARTITION BY name, dynamic_spec
                                 ORDER BY
                                     CASE WHEN sync_id IS NULL OR sync_id = '' THEN 1 ELSE 0 END ASC,
                                     sync_id ASC,
                                     id ASC
                             ) AS keep_id
                         FROM playlists
                         WHERE dynamic_enabled = 1
                           AND dynamic_spec IS NOT NULL
                           AND COALESCE(is_system, 0) = 0
                     )
                     SELECT id, keep_id FROM ranked WHERE id != keep_id",
                )?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };

            for (dup_id, keep_id) in duplicates {
                conn.execute(
                    "UPDATE OR IGNORE pinned_items
                     SET ref_key = ?1
                     WHERE item_type = 'playlist' AND ref_key = ?2",
                    params![keep_id.to_string(), dup_id.to_string()],
                )?;
                conn.execute("DELETE FROM playlists WHERE id = ?1", params![dup_id])?;
            }

            crate::pins::prune_orphan_playlist_pins(conn)?;
            Ok(())
        },
    },
    Migration {
        version: 123,
        description: "add position column to playlists for drag-and-drop reordering (#2938)",
        apply: |conn| {
            let has_position: bool = conn.query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('playlists') WHERE name = 'position'",
                [],
                |r| r.get(0),
            )?;
            if !has_position {
                conn.execute_batch(
                    "ALTER TABLE playlists ADD COLUMN position INTEGER NOT NULL DEFAULT 0;",
                )?;
                let ids: Vec<i64> = {
                    let mut stmt =
                        conn.prepare("SELECT id FROM playlists ORDER BY created ASC, id ASC")?;
                    let rows = stmt.query_map([], |r| r.get(0))?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()?
                };
                for (pos, id) in ids.into_iter().enumerate() {
                    conn.execute(
                        "UPDATE playlists SET position = ?1 WHERE id = ?2",
                        params![pos as i64, id],
                    )?;
                }
            }
            Ok(())
        },
    },
    Migration {
        version: 124,
        description: "sync_pending_ops.min_writer_version, the oldest database version that may apply a queued op (#3011)",
        apply: |conn| {
            let has_column: bool = conn.query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('sync_pending_ops')
                 WHERE name = 'min_writer_version'",
                [],
                |r| r.get(0),
            )?;
            if !has_column {
                conn.execute_batch(
                    "ALTER TABLE sync_pending_ops
                     ADD COLUMN min_writer_version INTEGER NOT NULL DEFAULT 0;",
                )?;
            }
            Ok(())
        },
    },
    Migration {
        version: 125,
        description: "clear folder art assigned to every album of a mixed-album WebDAV or OneDrive folder, and read those files again (#3114)",
        apply: migrate_reread_mixed_remote_folder_art,
    },
    Migration {
        version: 126,
        description: "song_track_edges: intro/outro beat grids and silence for Automix transitions (#2762)",
        apply: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS song_track_edges (
                    song_id  INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
                    mtime    INTEGER,
                    filesize INTEGER,
                    version  INTEGER NOT NULL,
                    edges    TEXT NOT NULL
                );",
            )?;
            Ok(())
        },
    },
    Migration {
        version: 127,
        description: "delete the stored MusicBrainz sign-in tokens and credentials; the sign-in is gone (#3339)",
        apply: |conn| {
            Ok(conn.execute_batch(
                "DELETE FROM app_state WHERE key IN ('mb_access_token', 'mb_refresh_token', 'mb_token_expires_at', 'mb_username', 'mb_email', 'mb_cached_stats', 'mb_client_id', 'mb_client_secret');",
            )?)
        },
    },
    Migration {
        version: 128,
        description: "look up albums saved with no MusicBrainz rating or genres again; a busy response could save them blank (#3363)",
        apply: |conn| {
            Ok(conn.execute_batch(
                "UPDATE context_enrichment SET fetched_at = 0
                 WHERE mb_rating IS NULL AND IFNULL(mb_tags, '[]') = '[]';",
            )?)
        },
    },
];

/// Migration 125: the one-album folder rule now covers WebDAV and OneDrive
/// (#3114). A remote sync keeps a song's automatic art and skips unchanged
/// files, so clear that art (never a manual pick) for songs in mixed folders
/// and mark their files to be read again, which restores embedded art. The
/// cached copy doesn't say whether it came from the folder or the song, so
/// both are cleared. A cleared copy no song uses any more is deleted, or the
/// online cover lookup would find it and give the song the same image again.
fn migrate_reread_mixed_remote_folder_art(conn: &rusqlite::Connection) -> Result<()> {
    use std::collections::{HashMap, HashSet};

    struct RemoteSong {
        id: i64,
        folder: (String, String),
        album: String,
        has_automatic_art: bool,
    }

    // Each row's first two columns locate the folder; a WebDAV file's second
    // column is its own path, so its folder is that path's parent.
    let songs_of = |sql: &str, folder_of: fn(String) -> String| -> Result<Vec<RemoteSong>> {
        let songs = conn
            .prepare(sql)?
            .query_map([], |r| {
                Ok(RemoteSong {
                    id: r.get(2)?,
                    folder: (r.get(0)?, folder_of(r.get(1)?)),
                    album: r.get(3)?,
                    has_automatic_art: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(songs)
    };
    let in_mixed_folders = |songs: &[RemoteSong]| -> Vec<i64> {
        let mut folders: HashMap<&(String, String), Vec<&RemoteSong>> = HashMap::new();
        for song in songs {
            folders.entry(&song.folder).or_default().push(song);
        }
        folders
            .values()
            .filter(|f| !crate::covermanager::holds_one_album(f.iter().map(|s| &s.album)))
            .flatten()
            .filter(|s| s.has_automatic_art)
            .map(|s| s.id)
            .collect()
    };

    let columns = "s.id, COALESCE(s.album, ''),
                   s.art_automatic IS NOT NULL AND s.art_manual IS NULL";
    let webdav = in_mixed_folders(&songs_of(
        &format!(
            "SELECT CAST(c.server_id AS TEXT), c.remote_path, {columns}
             FROM webdav_cache c JOIN songs s ON s.id = c.song_id"
        ),
        |path| {
            path.rsplit_once('/')
                .map_or_else(String::new, |p| p.0.to_string())
        },
    )?);
    let onedrive = in_mixed_folders(&songs_of(
        &format!(
            "SELECT i.drive_id, COALESCE(i.parent_id, ''), {columns}
             FROM onedrive_items i JOIN songs s ON s.id = i.song_id"
        ),
        |parent| parent,
    )?);

    let mut cleared: HashSet<String> = HashSet::new();
    for id in webdav.iter().chain(&onedrive) {
        cleared.insert(conn.query_row(
            "SELECT art_automatic FROM songs WHERE id = ?1",
            [id],
            |r| r.get(0),
        )?);
        conn.execute(
            "UPDATE songs SET art_automatic = NULL, art_unset = 0 WHERE id = ?1",
            [id],
        )?;
    }
    delete_unused_cached_covers(conn, cleared)?;
    // A size no file has, and no etag, make the next sync probe the file.
    for id in &webdav {
        conn.execute(
            "UPDATE webdav_cache SET etag = NULL, size = ?2 WHERE song_id = ?1",
            params![id, crate::commands::webdav::REREAD_SIZE],
        )?;
    }
    if !webdav.is_empty() {
        conn.execute_batch(
            "DELETE FROM webdav_dir_cache;
             UPDATE webdav_servers SET last_full_listing_at = NULL;",
        )?;
    }
    for id in &onedrive {
        conn.execute(
            "UPDATE onedrive_items SET probed_version = ?2 WHERE song_id = ?1",
            params![id, crate::onedrive::music_source::REREAD_VERSION],
        )?;
    }
    Ok(())
}

/// Deletes those of `files` (cover cache file names) that no song refers to.
/// The cache is the `covers` folder beside the database. A file that can't be
/// removed is only logged: it must not stop the database from opening.
fn delete_unused_cached_covers(
    conn: &rusqlite::Connection,
    files: impl IntoIterator<Item = String>,
) -> Result<()> {
    let Some(data_dir) = conn.path().and_then(|p| std::path::Path::new(p).parent()) else {
        return Ok(());
    };
    let covers_dir = data_dir.join("covers");
    let mut in_use = conn.prepare(
        "SELECT EXISTS (SELECT 1 FROM songs WHERE art_automatic = ?1 OR art_manual = ?1)",
    )?;
    for file in files {
        let is_cache_name =
            file.starts_with(crate::covermanager::CACHED_ART_PREFIX) && !file.contains(['/', '\\']);
        if !is_cache_name || in_use.query_row([&file], |r| r.get(0))? {
            continue;
        }
        if let Err(e) = std::fs::remove_file(covers_dir.join(&file)) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("Failed to delete cached cover {file}: {e}");
            }
        }
    }
    Ok(())
}

/// Migration 115: the OneDrive music source (#2824). `onedrive_sources` are the
/// folders the user picked; `onedrive_drive_state` holds each drive's saved
/// delta link; `onedrive_items` mirrors the drive's folders and audio files by
/// item id (delta responses carry no paths), with the library song each audio
/// file became and the content version its tags were last read at.
const ONEDRIVE_MUSIC_SOURCE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS onedrive_sources (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    drive_id   TEXT NOT NULL,
    item_id    TEXT NOT NULL,
    name       TEXT NOT NULL,
    path       TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    UNIQUE (drive_id, item_id)
);
CREATE TABLE IF NOT EXISTS onedrive_drive_state (
    drive_id       TEXT PRIMARY KEY,
    delta_link     TEXT,
    last_synced_at INTEGER
);
CREATE TABLE IF NOT EXISTS onedrive_items (
    drive_id     TEXT NOT NULL,
    item_id      TEXT NOT NULL,
    parent_id    TEXT,
    name         TEXT NOT NULL,
    is_folder    INTEGER NOT NULL DEFAULT 0,
    version      TEXT,
    size         INTEGER NOT NULL DEFAULT 0,
    probed_version TEXT,
    song_id      INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    PRIMARY KEY (drive_id, item_id)
);
CREATE INDEX IF NOT EXISTS idx_onedrive_items_song ON onedrive_items(song_id);
CREATE INDEX IF NOT EXISTS idx_onedrive_items_parent ON onedrive_items(drive_id, parent_id);
";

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
const MIN_READER_KEY: &str = "min_reader_version";
const MIN_WRITER_KEY: &str = "min_writer_version";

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

fn raise_app_state_floor(conn: &rusqlite::Connection, key: &str, version: i32) -> Result<()> {
    conn.execute(
        "INSERT INTO app_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value =
             MAX(CAST(value AS INTEGER), CAST(excluded.value AS INTEGER))",
        params![key, version],
    )?;
    Ok(())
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

/// Migration 99: previously materialized Radio Browser and custom stream
/// stations stored raw comma-delimited `tags` in `songs.genre`, whereas
/// `parse_multi_value` / `GenreChips` expect `; `-delimited values.
fn migrate_radio_station_genres(conn: &rusqlite::Connection) -> Result<()> {
    let rows: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, genre FROM songs
             WHERE source IN (?1, ?2) AND genre LIKE '%,%'",
        )?;
        let mapped = stmt.query_map(
            rusqlite::params![
                crate::models::SongSource::STREAM_ID,
                crate::models::SongSource::RADIO_BROWSER_ID,
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        mapped.collect::<std::result::Result<Vec<_>, _>>()?
    };

    if rows.is_empty() {
        return Ok(());
    }

    let mut update = conn.prepare("UPDATE songs SET genre = ?1 WHERE id = ?2")?;
    for (id, raw_genre) in rows {
        let normalized = crate::radio_directory::station_tags_to_genre(&raw_genre);
        update.execute(rusqlite::params![normalized, id])?;
    }
    Ok(())
}

/// Migration 83 (#2097): `artist_profiles.artist_key` becomes
/// `COLLATE NOCASE`, so a profile is one row per artist whatever casing a
/// writer used. Before, the key was case-sensitive while every read was
/// case-insensitive: an upsert under a different casing (an external tool, or
/// the library's own spelling) inserted a second row, and the case-sensitive
/// `ON CONFLICT(artist_key)` clauses never noticed.
///
/// Existing case-duplicates are merged first. The surviving key prefers the
/// library's own spelling (an exact `songs` artist match), then the row with
/// the most filled-in fields. Its empty fields are filled from the others;
/// tags and social links are unioned, flags OR-ed.
fn migrate_artist_profile_keys_nocase(conn: &rusqlite::Connection) -> Result<()> {
    let rows: Vec<ProfileRow83> = {
        let mut stmt = conn.prepare(
            "SELECT artist_key, website, tags, social_links, bio, musicbrainz_artist_id,
                    fetched_image_filename, fetched_image_source,
                    fetched_logo_filename, fetched_background_filename,
                    details_fetched, image_fetched, logo_fetched, background_fetched
             FROM artist_profiles ORDER BY artist_key",
        )?;
        let mapped = stmt.query_map([], |r| {
            Ok(ProfileRow83 {
                artist_key: r.get(0)?,
                tags: r.get(2)?,
                social_links: r.get(3)?,
                text: [
                    r.get(1)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                ],
                flags: [r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?],
            })
        })?;
        mapped.collect::<rusqlite::Result<_>>()?
    };

    let in_library: std::collections::HashSet<String> = {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT COALESCE(NULLIF(album_artist, ''), artist) FROM songs
             WHERE COALESCE(NULLIF(album_artist, ''), artist) IS NOT NULL",
        )?;
        let names = stmt.query_map([], |r| r.get::<_, String>(0))?;
        names.collect::<rusqlite::Result<_>>()?
    };

    // Group by case-folded key; each group is merged into a single row.
    let mut groups: std::collections::BTreeMap<String, Vec<ProfileRow83>> = Default::default();
    for row in rows {
        groups
            .entry(row.artist_key.to_lowercase())
            .or_default()
            .push(row);
    }

    conn.execute_batch(
        "CREATE TABLE artist_profiles_new (
            artist_key TEXT PRIMARY KEY COLLATE NOCASE,
            website TEXT,
            tags TEXT NOT NULL DEFAULT '[]',
            social_links TEXT NOT NULL DEFAULT '[]',
            bio TEXT,
            musicbrainz_artist_id TEXT,
            fetched_image_filename TEXT,
            fetched_image_source TEXT,
            details_fetched INTEGER NOT NULL DEFAULT 0,
            image_fetched INTEGER NOT NULL DEFAULT 0,
            fetched_logo_filename TEXT,
            fetched_background_filename TEXT,
            logo_fetched INTEGER NOT NULL DEFAULT 0,
            background_fetched INTEGER NOT NULL DEFAULT 0
        );",
    )?;

    for (_, mut group) in groups {
        // Best row first: library spelling, then most data, then key order.
        group.sort_by(|a, b| {
            in_library
                .contains(&b.artist_key)
                .cmp(&in_library.contains(&a.artist_key))
                .then(b.completeness().cmp(&a.completeness()))
        });
        let mut merged = group.remove(0);
        for other in group {
            merged.absorb(other);
        }
        let [website, bio, mbid, image, image_source, logo, background] = &merged.text;
        let [details, image_fetched, logo_fetched, background_fetched] = merged.flags;
        conn.execute(
            "INSERT INTO artist_profiles_new (artist_key, website, tags, social_links, bio,
                musicbrainz_artist_id, fetched_image_filename, fetched_image_source,
                fetched_logo_filename, fetched_background_filename,
                details_fetched, image_fetched, logo_fetched, background_fetched)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                merged.artist_key,
                website,
                merged.tags,
                merged.social_links,
                bio,
                mbid,
                image,
                image_source,
                logo,
                background,
                details,
                image_fetched,
                logo_fetched,
                background_fetched
            ],
        )?;
    }

    conn.execute_batch(
        "DROP TABLE artist_profiles;
         ALTER TABLE artist_profiles_new RENAME TO artist_profiles;",
    )?;
    Ok(())
}

/// One pre-83 `artist_profiles` row, as migration 83 merges them. `text` holds
/// the nullable text columns in the order: website, bio, musicbrainz id,
/// fetched image filename, fetched image source, fetched logo filename,
/// fetched background filename. `flags` holds `details_fetched`,
/// `image_fetched`, `logo_fetched`, `background_fetched`.
struct ProfileRow83 {
    artist_key: String,
    tags: String,
    social_links: String,
    text: [Option<String>; 7],
    flags: [i64; 4],
}

impl ProfileRow83 {
    fn completeness(&self) -> usize {
        let filled = |s: &Option<String>| s.as_deref().is_some_and(|v| !v.trim().is_empty());
        self.text.iter().filter(|s| filled(s)).count()
            + usize::from(self.tags != "[]")
            + usize::from(self.social_links != "[]")
    }

    /// Fills this row's empty fields from `other`, unions the tag and link
    /// lists (tags compared case-insensitively) and OR-s the flags.
    fn absorb(&mut self, other: ProfileRow83) {
        for (mine, theirs) in self.text.iter_mut().zip(other.text) {
            if mine.as_deref().is_none_or(|v| v.trim().is_empty()) {
                *mine = theirs;
            }
        }
        for (mine, theirs) in self.flags.iter_mut().zip(other.flags) {
            *mine |= theirs;
        }
        self.tags = union_json_array(&self.tags, &other.tags, |v| {
            v.as_str().map(|s| s.to_lowercase())
        });
        self.social_links = union_json_array(&self.social_links, &other.social_links, |v| {
            Some(v.to_string())
        });
    }
}

/// Union of two JSON arrays, keeping `a`'s order first and dropping any `b`
/// element whose identity (per `identity`) is already present.
fn union_json_array(
    a: &str,
    b: &str,
    identity: impl Fn(&serde_json::Value) -> Option<String>,
) -> String {
    let parse = |s: &str| serde_json::from_str::<Vec<serde_json::Value>>(s).unwrap_or_default();
    let mut out = parse(a);
    let mut seen: std::collections::HashSet<String> = out.iter().filter_map(&identity).collect();
    for v in parse(b) {
        let is_new = identity(&v).is_none_or(|id| seen.insert(id));
        if is_new {
            out.push(v);
        }
    }
    serde_json::to_string(&out).unwrap_or_else(|_| a.to_string())
}

/// Migration 82 (#1870): a playlist item outlives the library row it points
/// at. Every hard delete of a song — whichever code path issues it — goes
/// through `songs_bd_playlist_items`:
///
/// - items in dynamic playlists are deleted, since a dynamic playlist holds
///   exactly its matching songs and its reconcile only looks at linked rows;
/// - every other item keeps its row (the FK then sets `song_id` NULL) and
///   gets a snapshot merged into `additional_metadata`. Its keys are the
///   ones `playlist::snapshot::TrackSnapshot` owns, so change both together;
///   the playlist view renders it as an unavailable song. `url`
///   takes the song's path so the relink below can find it by index.
///   `beginning_nanosec` tells CUE tracks sharing one audio file apart; it
///   is omitted when 0 (a NULL member of a merge patch removes the key).
///
/// `songs_ai_playlist_relink` is the inverse: a newly inserted song re-attaches
/// orphaned items with the same path and start offset, and drops the snapshot
/// keys so the row reads like any other. Upserts that hit `ON CONFLICT DO
/// UPDATE` don't fire it, which is fine: an existing row was never deleted.
///
/// Which orphans the Queue keeps is decided in Rust instead
/// (`playlist::prune_orphaned_queue_items`), because only `Playlist::is_queue_row`
/// may identify the Queue.
const MIGRATION_82: &str = "
CREATE INDEX IF NOT EXISTS idx_playlist_items_song ON playlist_items(song_id);
CREATE INDEX IF NOT EXISTS idx_playlist_items_orphan_url
    ON playlist_items(url) WHERE song_id IS NULL;

CREATE TRIGGER IF NOT EXISTS songs_bd_playlist_items BEFORE DELETE ON songs BEGIN
    DELETE FROM playlist_items
     WHERE song_id = OLD.id
       AND playlist_id IN (SELECT id FROM playlists WHERE dynamic_enabled = 1);
    UPDATE playlist_items SET
        url = OLD.path,
        additional_metadata = json_patch(
            CASE WHEN json_valid(additional_metadata) THEN additional_metadata ELSE '{}' END,
            json_object(
                'title', OLD.title,
                'artist', OLD.artist,
                'album', OLD.album,
                'path', OLD.path,
                'duration_sec', OLD.length_nanosec / 1000000000,
                'beginning_nanosec', NULLIF(OLD.beginning_nanosec, 0)
            )
        )
     WHERE song_id = OLD.id AND type = 0;
END;

CREATE TRIGGER IF NOT EXISTS songs_ai_playlist_relink AFTER INSERT ON songs
WHEN NEW.path IS NOT NULL BEGIN
    UPDATE playlist_items SET
        song_id = NEW.id,
        additional_metadata = NULLIF(
            json_remove(
                CASE WHEN json_valid(additional_metadata) THEN additional_metadata ELSE '{}' END,
                '$.title', '$.artist', '$.album', '$.path', '$.duration_sec', '$.beginning_nanosec'
            ),
            '{}'
        )
     WHERE song_id IS NULL
       AND type = 0
       AND url = NEW.path
       AND COALESCE(
               json_extract(CASE WHEN json_valid(additional_metadata) THEN additional_metadata END,
                            '$.beginning_nanosec'),
               0
           ) = NEW.beginning_nanosec;
END;
";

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

/// Migration 72: opening a file from outside the library used to insert it as
/// an ordinary `LocalFile` row, so it showed up in every library view (#1842).
/// Reclassify every `LocalFile` row whose path isn't inside a watched folder as
/// `OpenedFile`. The missing-file check already treats exactly these rows as
/// orphans, so nothing that was really in the library changes.
fn migrate_reclassify_opened_files(conn: &rusqlite::Connection) -> Result<()> {
    use crate::models::SongSource;
    let watched = crate::collection::WatchedFolders::load(conn)?;
    let rows: Vec<(i64, String)> = conn
        .prepare("SELECT id, path FROM songs WHERE source = ?1 AND path IS NOT NULL")?
        .query_map([SongSource::LOCAL_FILE_ID], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, path) in rows {
        if watched.source_for(std::path::Path::new(&path)) == SongSource::OpenedFile {
            conn.execute(
                "UPDATE songs SET source = ?1 WHERE id = ?2",
                params![SongSource::OPENED_FILE_ID, id],
            )?;
        }
    }
    Ok(())
}

struct AlbumMigrationSong {
    id: i64,
    album: String,
    album_artist: Option<String>,
    artist: Option<String>,
    compilation: i64,
}

/// Migration 73: albums sharing identical names across different artists are
/// separated into distinct entities via composite `album_key` (#1932).
/// Recomputes `songs.album_key` across the library, updates the stale key
/// trigger to observe artist and compilation tags, and rekeys album-keyed tables.
fn migrate_composite_album_keys(conn: &rusqlite::Connection) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT id, album, album_artist, artist, compilation
         FROM songs
         WHERE album IS NOT NULL AND TRIM(album) != ''",
    )?;
    let rows: Vec<AlbumMigrationSong> = stmt
        .query_map([], |r| {
            Ok(AlbumMigrationSong {
                id: r.get(0)?,
                album: r.get(1)?,
                album_artist: r.get(2)?,
                artist: r.get(3)?,
                compilation: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut update_song = conn.prepare("UPDATE songs SET album_key = ?1 WHERE id = ?2")?;
    for song in &rows {
        let key = crate::album_key::album_key_for(
            &song.album,
            song.album_artist.as_deref(),
            song.artist.as_deref(),
            song.compilation != 0,
        );
        update_song.execute(params![key, song.id])?;
    }

    conn.execute_batch(
        "DROP TRIGGER IF EXISTS songs_album_key_stale;
         CREATE TRIGGER IF NOT EXISTS songs_album_key_stale AFTER UPDATE OF album ON songs
         WHEN new.album IS NOT old.album AND new.album_key IS old.album_key
              AND lower(trim(new.album)) IS NOT lower(trim(old.album))
         BEGIN
             UPDATE songs SET album_key = NULL WHERE id = new.id;
         END;",
    )?;

    // Rekey album_ratings
    let old_ratings: Vec<(String, f64)> = {
        let mut stmt = conn.prepare("SELECT album_key, rating FROM album_ratings")?;
        let r_rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        r_rows.collect::<rusqlite::Result<_>>()?
    };
    for (old_key, rating) in old_ratings {
        if !old_key.contains(crate::album_key::COMPOSITE_KEY_SEPARATOR) {
            let matching_keys: Vec<String> = conn
                .prepare(
                    "SELECT DISTINCT album_key FROM songs
                     WHERE album_key LIKE '%\u{1f}' || ?1 OR album_key = ?1",
                )?
                .query_map(params![old_key], |r| r.get(0))?
                .filter_map(|r| r.ok())
                .collect();
            for new_key in matching_keys {
                conn.execute(
                    "INSERT INTO album_ratings (album_key, rating) VALUES (?1, ?2)
                     ON CONFLICT(album_key) DO UPDATE SET rating = excluded.rating",
                    params![new_key, rating],
                )?;
            }
        }
    }

    crate::album_key::rekey_album_profiles(conn)?;

    let _ = conn.execute("DELETE FROM album_chart_history", []);

    Ok(())
}

/// Migration 91: before folder art was limited to single-album folders, a
/// flat folder shared by several albums gave its one `cover.jpg` to all of
/// them. Clear that automatic art (never a manual pick, never a cached
/// `album-*` copy) for every song in such a folder; the next scan's artwork
/// pass finds songs with no art and re-resolves them (embedded art, then
/// online), and the folder-art lookup now declines these folders.
fn migrate_clear_mixed_folder_art(conn: &rusqlite::Connection) -> Result<()> {
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};

    let rows: Vec<(i64, String, String, bool)> = conn
        .prepare(&format!(
            "SELECT id, path, COALESCE(album_key, ''),
                    art_automatic IS NOT NULL AND art_automatic NOT LIKE 'album-%'
                      AND art_manual IS NULL
             FROM songs WHERE source IN ({})",
            *crate::models::FILE_SOURCES_SQL
        ))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let mut albums_by_dir: HashMap<PathBuf, HashSet<&str>> = HashMap::new();
    for (_, path, album_key, _) in &rows {
        if let (Some(dir), false) = (Path::new(path).parent(), album_key.is_empty()) {
            albums_by_dir
                .entry(dir.to_path_buf())
                .or_default()
                .insert(album_key);
        }
    }

    for (id, path, _, has_folder_art) in &rows {
        let mixed = Path::new(path)
            .parent()
            .and_then(|dir| albums_by_dir.get(dir))
            .is_some_and(|albums| albums.len() > 1);
        if *has_folder_art && mixed {
            conn.execute(
                "UPDATE songs SET art_automatic = NULL, art_unset = 0 WHERE id = ?1",
                [id],
            )?;
        }
    }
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
        let schema_version = db.run_migrations()?;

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

    /// Runs any migrations this build knows about and returns the resulting schema
    /// version. If the database is already ahead of `CURRENT_SCHEMA_VERSION` (opened
    /// by a newer build previously), every `version < N` check below is false, so no
    /// migration runs and the on-disk version is returned unchanged — see
    /// `access`.
    fn run_migrations(&self) -> Result<i32> {
        let conn = self.pool.get().context("failed to get db connection")?;

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER PRIMARY KEY);",
        )?;

        let version: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_version",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);

        log::info!("Database schema version: {version} (current: {CURRENT_SCHEMA_VERSION})");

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

        // Batch contiguous migrations into a single transaction so initializing
        // a database does not pay 120+ separate auto-commit WAL flushes.
        // Table-rebuild migrations (see `Migration::requires_autocommit`) toggle
        // `PRAGMA foreign_keys = OFF`, which SQLite ignores inside an active
        // transaction, so commit any open batch before them.
        let mut in_batch_tx = false;
        let run_result = (|| -> Result<()> {
            for migration in MIGRATIONS {
                if !applied_versions.contains(&migration.version) {
                    let requires_autocommit = migration.requires_autocommit();
                    if requires_autocommit && in_batch_tx {
                        conn.execute_batch("COMMIT;")?;
                        in_batch_tx = false;
                    } else if !requires_autocommit && !in_batch_tx {
                        conn.execute_batch("BEGIN IMMEDIATE;")?;
                        in_batch_tx = true;
                    }

                    log::info!(
                        "Running migration {}: {}",
                        migration.version,
                        migration.description
                    );
                    (migration.apply)(&conn)?;
                    conn.execute(
                        "INSERT OR REPLACE INTO schema_version (version) VALUES (?1)",
                        params![migration.version],
                    )?;
                    if let Some((v, kind)) = BREAKING.iter().find(|(v, _)| *v == migration.version)
                    {
                        raise_floors_for(&conn, *v, *kind)?;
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
            // No migration above ran (every `version < N` check was false), so the
            // on-disk version is unchanged.
            return Ok(version);
        }

        // Every migration up to CURRENT_SCHEMA_VERSION ran above.
        Ok(CURRENT_SCHEMA_VERSION)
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

// ---------------------------------------------------------------------------
// Migration 1: Full initial schema
// ---------------------------------------------------------------------------

const MIGRATION_1: &str = "
CREATE TABLE IF NOT EXISTS songs (
    id                                INTEGER PRIMARY KEY AUTOINCREMENT,
    source                            INTEGER NOT NULL DEFAULT 0,
    filetype                          INTEGER NOT NULL DEFAULT 0,
    path                              TEXT UNIQUE,
    url                               TEXT,
    stream_url                        TEXT,
    title                             TEXT,
    titlesort                         TEXT,
    artist                            TEXT,
    artistsort                        TEXT,
    album                             TEXT,
    albumsort                         TEXT,
    album_artist                      TEXT,
    album_artist_sort                 TEXT,
    composer                          TEXT,
    composersort                      TEXT,
    performer                         TEXT,
    performersort                     TEXT,
    grouping                          TEXT,
    comment                           TEXT,
    lyrics                            TEXT,
    track                             INTEGER,
    disc                              INTEGER,
    year                              INTEGER,
    originalyear                      INTEGER,
    genre                             TEXT,
    compilation                       BOOLEAN NOT NULL DEFAULT 0,
    bpm                               REAL,
    mood                              TEXT,
    initial_key                       TEXT,
    length_nanosec                    INTEGER,
    beginning_nanosec                 INTEGER NOT NULL DEFAULT 0,
    end_nanosec                       INTEGER NOT NULL DEFAULT 0,
    bitrate                           INTEGER,
    samplerate                        INTEGER,
    bitdepth                          INTEGER,
    channels                          INTEGER,
    filesize                          INTEGER,
    mtime                             INTEGER,
    rating                            REAL NOT NULL DEFAULT -1,
    playcount                         INTEGER NOT NULL DEFAULT 0,
    skipcount                         INTEGER NOT NULL DEFAULT 0,
    lastplayed                        INTEGER,
    lastseen                          INTEGER,
    art_embedded                      BOOLEAN NOT NULL DEFAULT 0,
    art_automatic                     TEXT,
    art_manual                        TEXT,
    art_unset                         BOOLEAN NOT NULL DEFAULT 0,
    cue_path                          TEXT,
    acoustid_id                       TEXT,
    acoustid_fingerprint              TEXT,
    fingerprint                       TEXT,
    musicbrainz_album_artist_id       TEXT,
    musicbrainz_artist_id             TEXT,
    musicbrainz_original_artist_id    TEXT,
    musicbrainz_album_id              TEXT,
    musicbrainz_original_album_id     TEXT,
    musicbrainz_recording_id          TEXT,
    musicbrainz_track_id              TEXT,
    musicbrainz_disc_id               TEXT,
    musicbrainz_release_group_id      TEXT,
    musicbrainz_work_id               TEXT,
    ebur128_integrated_loudness_lufs  REAL,
    ebur128_loudness_range_lu         REAL,
    artist_id                         TEXT,
    album_id                          TEXT,
    song_id                           TEXT,
    added                             INTEGER DEFAULT (strftime('%s', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_songs_artist   ON songs(artist);
CREATE INDEX IF NOT EXISTS idx_songs_album    ON songs(album);
CREATE INDEX IF NOT EXISTS idx_songs_genre    ON songs(genre);
CREATE INDEX IF NOT EXISTS idx_songs_mtime    ON songs(mtime);
CREATE INDEX IF NOT EXISTS idx_songs_source   ON songs(source);

CREATE VIRTUAL TABLE IF NOT EXISTS songs_fts USING fts5(
    title, artist, album, album_artist, composer, performer, genre,
    content='songs',
    content_rowid='id'
);

-- FTS triggers to keep songs_fts in sync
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
END;

CREATE TABLE IF NOT EXISTS directories (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    path    TEXT UNIQUE NOT NULL,
    -- Vestigial (#1874): never read or written; every folder is scanned
    -- recursively. Kept (with its default) so older builds stay compatible.
    subdirs BOOLEAN NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS subdirectories (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    directory_id INTEGER NOT NULL REFERENCES directories(id) ON DELETE CASCADE,
    path         TEXT NOT NULL,
    mtime        INTEGER,
    UNIQUE(directory_id, path)
);

CREATE TABLE IF NOT EXISTS playlists (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    name            TEXT NOT NULL,
    dynamic_enabled BOOLEAN NOT NULL DEFAULT 0,
    dynamic_spec    TEXT,
    last_played_row INTEGER,
    created         INTEGER DEFAULT (strftime('%s', 'now'))
);

CREATE TABLE IF NOT EXISTS playlist_items (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id         INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    song_id             INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    position            INTEGER NOT NULL,
    uuid                TEXT NOT NULL,
    type                INTEGER NOT NULL DEFAULT 0,
    url                 TEXT,
    stream_url          TEXT,
    additional_metadata TEXT
);

CREATE INDEX IF NOT EXISTS idx_playlist_items_playlist ON playlist_items(playlist_id, position);

CREATE TABLE IF NOT EXISTS waveforms (
    song_id  INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
    data     BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS moodbars (
    song_id  INTEGER PRIMARY KEY REFERENCES songs(id) ON DELETE CASCADE,
    data     BLOB NOT NULL,
    style    INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS radio_channels (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    source        INTEGER NOT NULL,
    name          TEXT,
    url           TEXT,
    thumbnail_url TEXT,
    country       TEXT,
    tags          TEXT,
    codec         TEXT
);
";

const MIGRATION_2: &str = "
CREATE TABLE IF NOT EXISTS equalizer_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    enabled INTEGER NOT NULL DEFAULT 0,
    preamp REAL NOT NULL DEFAULT 0.0,
    gains TEXT NOT NULL DEFAULT '0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0'
);
INSERT OR IGNORE INTO equalizer_settings (id, enabled, preamp, gains) VALUES (1, 0, 0.0, '0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0');

CREATE TABLE IF NOT EXISTS app_state (
    key TEXT PRIMARY KEY,
    value TEXT
);
";

// ---------------------------------------------------------------------------
// Migration 3: soft-delete support for missing songs
// ---------------------------------------------------------------------------

const MIGRATION_3: &str = "
ALTER TABLE songs ADD COLUMN unavailable BOOLEAN NOT NULL DEFAULT 0;
";

// ---------------------------------------------------------------------------
// Migration 4: parametric equalizer mode
//   mode:       'graphic10' | 'parametric20' (renamed 'parametric' by migration 53)
//   parametric: JSON array of 20 {freq, gain_db, q} bands ('' = defaults);
//               migration 53 adds explicit {kind, enabled} per band
// ---------------------------------------------------------------------------

const MIGRATION_4: &str = "
ALTER TABLE equalizer_settings ADD COLUMN mode TEXT NOT NULL DEFAULT 'graphic10';
ALTER TABLE equalizer_settings ADD COLUMN parametric TEXT NOT NULL DEFAULT '';
";

// ---------------------------------------------------------------------------
// Migration 5: loudness normalization (#77) — EBU R128 analysis with
// ReplayGain 2.0 tag fallback. `replaygain_*_gain` are stored normalized to
// the classic -18 LUFS ReplayGain reference level (R128_* Opus tags are
// converted from their -23 LUFS reference at ingestion time).
// ---------------------------------------------------------------------------

const MIGRATION_5: &str = "
ALTER TABLE songs ADD COLUMN replaygain_track_gain REAL;
ALTER TABLE songs ADD COLUMN replaygain_album_gain REAL;

CREATE TABLE IF NOT EXISTS loudness_settings (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    enabled          INTEGER NOT NULL DEFAULT 0,
    target_lufs      REAL NOT NULL DEFAULT -18.0,
    mode             TEXT NOT NULL DEFAULT 'track',
    fallback_gain_db REAL NOT NULL DEFAULT -6.0
);
INSERT OR IGNORE INTO loudness_settings (id, enabled, target_lufs, mode, fallback_gain_db)
    VALUES (1, 0, -18.0, 'track', -6.0);
";

// ---------------------------------------------------------------------------
// Migration 6: playlist last-updated tracking. `updated` is bumped whenever a
// playlist's contents or name change (or, for genre auto-playlists, whenever
// they're regenerated) — `created` remains the original creation timestamp.
// ---------------------------------------------------------------------------

const MIGRATION_6: &str = "
ALTER TABLE playlists ADD COLUMN updated INTEGER;
UPDATE playlists SET updated = created WHERE updated IS NULL;
";

// ---------------------------------------------------------------------------
// Migration 7: VBR/CBR bitrate flag
// ---------------------------------------------------------------------------

const MIGRATION_7: &str = "
ALTER TABLE songs ADD COLUMN is_vbr BOOLEAN;
";

// ---------------------------------------------------------------------------
// Migration 8: instrumental track flag (#12)
// ---------------------------------------------------------------------------

const MIGRATION_8: &str = "
ALTER TABLE songs ADD COLUMN is_instrumental BOOLEAN NOT NULL DEFAULT 0;
";

// ---------------------------------------------------------------------------
// Migration 9: auto_play flag for dynamic/auto playlists (#26)
// ---------------------------------------------------------------------------

const MIGRATION_9: &str = "
ALTER TABLE playlists ADD COLUMN auto_play BOOLEAN NOT NULL DEFAULT 1;
UPDATE playlists SET auto_play = 1 WHERE dynamic_enabled = 1;
";

// ---------------------------------------------------------------------------
// Migration 10: play_history for context-aware Recently Played
// ---------------------------------------------------------------------------

const MIGRATION_10: &str = "
CREATE TABLE IF NOT EXISTS play_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    context_type TEXT NOT NULL,
    song_id INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    playlist_id INTEGER REFERENCES playlists(id) ON DELETE CASCADE,
    played_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_play_history_played_at ON play_history(played_at DESC);
";

// ---------------------------------------------------------------------------
// Migration 11: drop the excluded_formats app_state row — the File Formats
// settings tab that wrote it was removed; all supported formats are always
// included now (#109).
// ---------------------------------------------------------------------------

const MIGRATION_11: &str = "
DELETE FROM app_state WHERE key = 'excluded_formats';
";

// ---------------------------------------------------------------------------
// Migration 12: queue population mode (All/Favourites/Familiar/Discover/Deep
// Cuts) for auto- and smart-playlists (#120)
// ---------------------------------------------------------------------------

const MIGRATION_12: &str = "
ALTER TABLE playlists ADD COLUMN population_mode TEXT NOT NULL DEFAULT 'all';
";

// ---------------------------------------------------------------------------
// Migration 13: drop songs.mood — never populated from file tags (no read or
// write path existed) and unreachable from search/Smart Playlists; orphaned
// column.
// ---------------------------------------------------------------------------

const MIGRATION_13: &str = "
ALTER TABLE songs DROP COLUMN mood;
";

// ---------------------------------------------------------------------------
// Migration 14: album_ratings — independent album-level ratings, separate
// from song ratings. Keyed by album title, matching how CollectionScanner::
// get_albums already groups albums (by title alone, not artist) (#242).
// ---------------------------------------------------------------------------

const MIGRATION_14: &str = "
CREATE TABLE IF NOT EXISTS album_ratings (
    album_key TEXT PRIMARY KEY,
    rating REAL NOT NULL DEFAULT -1
);
";

const MIGRATION_15: &str = "
ALTER TABLE waveforms ADD COLUMN style INTEGER NOT NULL DEFAULT 0;
";

// Pre-1.0 rename: the table originally stored a single blended mood color per
// point (#217 replaced that with independent low/mid/high band layers), so
// "moodbars" no longer describes what it holds.
const MIGRATION_16: &str = "
ALTER TABLE moodbars RENAME TO band_waveforms;
";

// ---------------------------------------------------------------------------
// Migration 17: artist_profiles — customizable artist website, tags,
// social links, and bio (#473). Keyed by artist name matching effective_artist.
// ---------------------------------------------------------------------------
const MIGRATION_17: &str = "
CREATE TABLE IF NOT EXISTS artist_profiles (
    artist_key TEXT PRIMARY KEY,
    website TEXT,
    tags TEXT NOT NULL DEFAULT '[]',
    social_links TEXT NOT NULL DEFAULT '[]',
    bio TEXT
);
";

// ---------------------------------------------------------------------------
// Migration 19: discard old-convention genre auto-playlist rows (#548).
// Genre auto-playlists used to key `dynamic_spec` on the bare, full raw
// `songs.genre` string (e.g. "Rock", "Metal; Symphonic Metal") — one row per
// distinct string. #548 replaces that with one row per curated tag
// (`tag_groups`/`tag_assignments`, #545), keyed as `tag:<name>`. There's no
// way to map an old bare-string row onto the new convention (it may combine
// several curated tags, or not correspond to any curated tag at all), so
// these rows are simply discarded rather than migrated in place —
// `sync_all_auto_playlists`, run once at startup right after migrations
// (see lib.rs's `setup()`), immediately rebuilds fresh `tag:` rows from the
// curated hierarchy, so this is a convention change on regenerable system
// rows, not a loss of user data. `decade:`/`bpmrange:` auto-playlists and
// user-authored Smart Playlist rule specs (which always contain a
// `field:value` rule, e.g. "artist:Miles Davis") are untouched.
// ---------------------------------------------------------------------------
const MIGRATION_19: &str = "
DELETE FROM playlist_items WHERE playlist_id IN (
    SELECT id FROM playlists
    WHERE dynamic_enabled = 1
      AND dynamic_spec NOT LIKE 'decade:%'
      AND dynamic_spec NOT LIKE 'bpmrange:%'
      AND dynamic_spec NOT LIKE '%:%'
);
DELETE FROM playlists
WHERE dynamic_enabled = 1
  AND dynamic_spec NOT LIKE 'decade:%'
  AND dynamic_spec NOT LIKE 'bpmrange:%'
  AND dynamic_spec NOT LIKE '%:%';
";

// ---------------------------------------------------------------------------
// Migration 20: genresort column on songs table (#151)
// ---------------------------------------------------------------------------
const MIGRATION_20: &str = "
ALTER TABLE songs ADD COLUMN genresort TEXT;
";

const MIGRATION_21: &str = "
CREATE TABLE IF NOT EXISTS pinned_items (
    item_type TEXT NOT NULL,
    ref_key   TEXT NOT NULL,
    position  INTEGER NOT NULL DEFAULT 0,
    pinned_at INTEGER NOT NULL,
    PRIMARY KEY (item_type, ref_key)
);
";

// ---------------------------------------------------------------------------
// Migration 22: album_chart_history — weekly snapshot of the Home "Top
// Albums" chart ranking (#662). Written lazily (no scheduler): each call to
// `CollectionScanner::get_top_albums` upserts the current UTC calendar
// week's rows, then reads prior weeks from this table to derive movement,
// peak rank, and weeks-on-chart. `album_key` matches the raw album title
// convention already used by `album_ratings` (see `stats::set_album_rating`).
// ---------------------------------------------------------------------------
const MIGRATION_22: &str = "
CREATE TABLE IF NOT EXISTS album_chart_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    period_start INTEGER NOT NULL,
    album_key TEXT NOT NULL,
    rank INTEGER NOT NULL,
    play_count INTEGER NOT NULL,
    UNIQUE(period_start, album_key)
);
CREATE INDEX IF NOT EXISTS idx_album_chart_history_album_key ON album_chart_history(album_key);
CREATE INDEX IF NOT EXISTS idx_album_chart_history_period ON album_chart_history(period_start DESC);
";

// ---------------------------------------------------------------------------
// Migration 23: not_included flag (#104)
// ---------------------------------------------------------------------------

const MIGRATION_23: &str = "
ALTER TABLE songs ADD COLUMN not_included BOOLEAN NOT NULL DEFAULT 0;
";

// ---------------------------------------------------------------------------
// Migration 24: release type/country/barcode/catalog number columns (#752).
// Adjacent to the MusicBrainz IDs but not IDs themselves — descriptive
// release metadata Picard writes alongside them.
// ---------------------------------------------------------------------------
const MIGRATION_24: &str = "
ALTER TABLE songs ADD COLUMN musicbrainz_release_type TEXT;
ALTER TABLE songs ADD COLUMN musicbrainz_release_country TEXT;
ALTER TABLE songs ADD COLUMN barcode TEXT;
ALTER TABLE songs ADD COLUMN catalog_number TEXT;
";

// ---------------------------------------------------------------------------
// Migration 25: nickname, icon, and color columns on directories table (#124).
// ---------------------------------------------------------------------------
const MIGRATION_25: &str = "
ALTER TABLE directories ADD COLUMN nickname TEXT;
ALTER TABLE directories ADD COLUMN icon TEXT;
ALTER TABLE directories ADD COLUMN color TEXT;
";

// ---------------------------------------------------------------------------
// Migration 26: scrobble_cache table for offline scrobbles (#83).
// ---------------------------------------------------------------------------
const MIGRATION_26: &str = "
CREATE TABLE IF NOT EXISTS scrobble_cache (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    service            TEXT NOT NULL DEFAULT 'listenbrainz',
    artist             TEXT NOT NULL,
    track              TEXT NOT NULL,
    album              TEXT,
    duration_ms        INTEGER,
    track_number       INTEGER,
    recording_mbid     TEXT,
    release_mbid       TEXT,
    artist_mbids       TEXT,
    release_group_mbid TEXT,
    track_mbid         TEXT,
    listened_at        INTEGER NOT NULL,
    attempts           INTEGER NOT NULL DEFAULT 0,
    last_attempt       INTEGER,
    last_error         TEXT,
    created_at         INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);
CREATE INDEX IF NOT EXISTS idx_scrobble_cache_created ON scrobble_cache(created_at);
";

// ---------------------------------------------------------------------------
// Migration 27: play_history.song_id index (aggregation joins for Personal
// Stats previously had no index to use) and stats_exclusions — a generic
// per-entity-kind exclusion table for the "Don't include in stats" flag
// (#130). One table instead of per-entity boolean columns because most of
// these entities (album/artist/genre) are denormalized text on `songs`, not
// rows with their own primary key — `entity_key` follows the same raw-string
// keying convention as `album_ratings.album_key`/`artist_profiles.artist_key`.
// ---------------------------------------------------------------------------
const MIGRATION_27: &str = "
CREATE INDEX IF NOT EXISTS idx_play_history_song_id ON play_history(song_id);
CREATE TABLE IF NOT EXISTS stats_exclusions (
    entity_type TEXT NOT NULL,
    entity_key TEXT NOT NULL,
    PRIMARY KEY (entity_type, entity_key)
);
";

// ---------------------------------------------------------------------------
// Migration 28: context_enrichment/artist_context_enrichment — cached results
// from the Details pane's external lookups (MusicBrainz ratings/genres/tags,
// CritiqueBrainz reviews, Wikipedia bio), keyed on the MusicBrainz release
// group / artist IDs already stored on `songs` (see MIGRATION_1/24). `fetched_at`
// (unix seconds) is the first TTL column in this schema — read-time code treats
// a row older than 30 days as stale and refetches, rather than an explicit
// expiry mechanism here.
// ---------------------------------------------------------------------------
const MIGRATION_28: &str = "
CREATE TABLE IF NOT EXISTS context_enrichment (
    release_group_id TEXT PRIMARY KEY,
    mb_rating REAL,
    mb_rating_votes INTEGER,
    mb_tags TEXT NOT NULL DEFAULT '[]',
    mb_release_country TEXT,
    critiquebrainz_rating REAL,
    critiquebrainz_review_count INTEGER,
    critiquebrainz_review_links TEXT NOT NULL DEFAULT '[]',
    fetched_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS artist_context_enrichment (
    artist_id TEXT PRIMARY KEY,
    wikidata_id TEXT,
    wikipedia_extract TEXT,
    wikipedia_page_url TEXT,
    wikipedia_thumbnail_url TEXT,
    fetched_at INTEGER NOT NULL
);
";

// ---------------------------------------------------------------------------
// Migration 29: webdav_servers and webdav_cache — remote WebDAV library
// storage, sync states, and file metadata cache (#682).
// ---------------------------------------------------------------------------
const MIGRATION_29: &str = "
CREATE TABLE IF NOT EXISTS webdav_servers (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    name           TEXT NOT NULL,
    url            TEXT NOT NULL,
    username       TEXT,
    password       TEXT,
    remote_path    TEXT NOT NULL DEFAULT '/',
    enabled        BOOLEAN NOT NULL DEFAULT 1,
    sync_status    TEXT NOT NULL DEFAULT 'idle',
    last_synced_at INTEGER,
    created_at     INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

CREATE TABLE IF NOT EXISTS webdav_cache (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    server_id      INTEGER NOT NULL REFERENCES webdav_servers(id) ON DELETE CASCADE,
    remote_path    TEXT NOT NULL,
    etag           TEXT,
    size           INTEGER NOT NULL DEFAULT 0,
    last_modified  TEXT,
    song_id        INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    cached_at      INTEGER NOT NULL DEFAULT (strftime('%s', 'now')),
    UNIQUE(server_id, remote_path)
);
CREATE INDEX IF NOT EXISTS idx_webdav_cache_server ON webdav_cache(server_id);
";

// ---------------------------------------------------------------------------
// Migration 30: AcoustID support removed (#847) — drop the fingerprint-
// lookup columns. `fingerprint` (distinct from `acoustid_fingerprint`) was
// dead weight even before this: declared in the schema and the `Song`
// model but never populated or read anywhere.
// ---------------------------------------------------------------------------

const MIGRATION_30: &str = "
ALTER TABLE songs DROP COLUMN acoustid_id;
ALTER TABLE songs DROP COLUMN acoustid_fingerprint;
ALTER TABLE songs DROP COLUMN fingerprint;
";

// ---------------------------------------------------------------------------
// Migration 31: nickname, icon, and color metadata columns on webdav_servers
// — aligns WebDAV server badges with the watched-folder badges added in
// MIGRATION_25.
// ---------------------------------------------------------------------------
const MIGRATION_31: &str = "
ALTER TABLE webdav_servers ADD COLUMN nickname TEXT;
ALTER TABLE webdav_servers ADD COLUMN icon TEXT;
ALTER TABLE webdav_servers ADD COLUMN color TEXT;
";

// ---------------------------------------------------------------------------
// Migration 32: duration_secs column on play_history — the daily listening
// heatmap (#890) needs each play's length to sum minutes-listened per day,
// which play_history didn't previously record (only that a play happened).
// Existing rows default to 0 and are simply undercounted; there's no way to
// recover their original duration retroactively.
// ---------------------------------------------------------------------------
const MIGRATION_32: &str = "
ALTER TABLE play_history ADD COLUMN duration_secs INTEGER NOT NULL DEFAULT 0;
";

// ---------------------------------------------------------------------------
// Migration 33: dynamic range columns from foo_dr.txt DR Meter logs (#57).
// `dynamic_range`/`_peak`/`_rms` are per-track figures matched from the log's
// table; `dynamic_range_album` is the log's album-wide "Official DR value"
// (or "Weighted" variant), duplicated onto every song in the folder since
// there's no dedicated albums table (album-level fields like `album_artist`
// already follow this convention). `dr_log_mtime` is scanner bookkeeping
// only (not exposed to the frontend) — the modification time of the
// `foo_dr.txt` this song's row was last parsed from, so `collection.rs` can
// skip re-parsing a folder whose log hasn't changed since the last scan.
// ---------------------------------------------------------------------------
const MIGRATION_33: &str = "
ALTER TABLE songs ADD COLUMN dynamic_range INTEGER;
ALTER TABLE songs ADD COLUMN dynamic_range_peak REAL;
ALTER TABLE songs ADD COLUMN dynamic_range_rms REAL;
ALTER TABLE songs ADD COLUMN dynamic_range_album INTEGER;
ALTER TABLE songs ADD COLUMN dr_log_mtime INTEGER;
";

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
// Migration 18: tag_groups/tag_assignments — a persisted, curatable Genres
// hierarchy (#545) layered on top of the existing `songs.genre` string
// column. `songs.genre` remains the source of truth for which songs carry
// which tag; these tables only remember, per tag name, which primary genre
// "card" it's been curated under, its display color, and manual ordering —
// independent of any single song's own genre-list order (see tags.rs's
// `get_genre_graph` doc comment on why that per-song order can't serve as a
// stable hierarchy on its own).
// ---------------------------------------------------------------------------
/// Also used directly by `TagManager` (see `tags::ensure_hierarchy_tables`) to
/// self-heal regardless of what the on-disk `schema_version` claims — cheap
/// and idempotent (`CREATE TABLE IF NOT EXISTS`), so it's safe to re-run on
/// every `TagManager::new()` rather than trusting the migration bookkeeping
/// alone to have actually created these tables.
pub const TAG_HIERARCHY_TABLES_SQL: &str = "
CREATE TABLE IF NOT EXISTS tag_groups (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color_index INTEGER NOT NULL DEFAULT 0,
    sort_order  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS tag_assignments (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    tag_name    TEXT NOT NULL UNIQUE COLLATE NOCASE,
    group_id    INTEGER NOT NULL REFERENCES tag_groups(id) ON DELETE CASCADE,
    sort_order  INTEGER NOT NULL DEFAULT 0
);
";

/// One-time seed for migration 18, run once right after the tables above are
/// created: derives an initial hierarchy from the same root/child convention
/// `TagManager::compute_graph` already uses (each song's first genre value is
/// its main category, the rest are subgenres), so upgrading users land on a
/// sensible starting point instead of an empty Genres page. Every root
/// becomes a `tag_groups` row (ordered by song count, colored round-robin
/// from the 10-hue palette the Genres UI uses); every child is assigned to
/// whichever root it appeared under most often. Purely a starting point —
/// from here on, `tag_groups`/`tag_assignments` are the persisted source of
/// truth and are only reconciled (not recomputed) against library changes,
/// see `tags::reconcile_hierarchy`. `INSERT OR IGNORE` throughout makes this
/// safe to re-run if migration 18 is ever interrupted before its version
/// marker is recorded.
fn seed_tag_hierarchy(conn: &rusqlite::Connection) -> Result<()> {
    use std::collections::HashMap;

    let sql = format!(
        "SELECT genre FROM songs
         WHERE {lib_where} AND genre IS NOT NULL AND genre != ''",
        lib_where = crate::models::library_song_where("")
    );
    let mut stmt = conn.prepare(&sql)?;
    let lists: Vec<Vec<String>> = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(|r| r.ok())
        .map(|raw| {
            raw.split("; ")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|values| !values.is_empty())
        .collect();

    // root_key (lowercase) -> (display name, song count)
    let mut root_counts: HashMap<String, (String, i64)> = HashMap::new();
    // child_key (lowercase) -> (display name, root_key -> count)
    let mut child_roots: HashMap<String, (String, HashMap<String, i64>)> = HashMap::new();

    for values in &lists {
        let root = &values[0];
        let root_key = root.to_lowercase();
        root_counts
            .entry(root_key.clone())
            .or_insert_with(|| (root.clone(), 0))
            .1 += 1;
        for child in &values[1..] {
            let child_key = child.to_lowercase();
            let entry = child_roots
                .entry(child_key)
                .or_insert_with(|| (child.clone(), HashMap::new()));
            *entry.1.entry(root_key.clone()).or_insert(0) += 1;
        }
    }

    let mut roots: Vec<(String, String, i64)> = root_counts
        .into_iter()
        .map(|(key, (name, count))| (key, name, count))
        .collect();
    roots.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });

    let mut group_ids: HashMap<String, i64> = HashMap::new();
    for (i, (root_key, name, _count)) in roots.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO tag_groups (name, color_index, sort_order) VALUES (?1, ?2, ?3)",
            params![name, (i % 10) as i32, i as i32],
        )?;
        let id: i64 = conn.query_row(
            "SELECT id FROM tag_groups WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |row| row.get(0),
        )?;
        group_ids.insert(root_key.clone(), id);
    }

    let mut sort_order = 0i32;
    let mut entries: Vec<(String, HashMap<String, i64>)> = child_roots.into_values().collect();
    entries.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    for (name, per_root) in entries {
        let mut sorted_roots: Vec<(String, i64)> = per_root.into_iter().collect();
        sorted_roots.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let best_root_key = sorted_roots.first().map(|(root_key, _)| root_key);
        let Some(group_id) = best_root_key.and_then(|k| group_ids.get(k)) else {
            continue;
        };
        conn.execute(
            "INSERT OR IGNORE INTO tag_assignments (tag_name, group_id, sort_order) VALUES (?1, ?2, ?3)",
            params![name, group_id, sort_order],
        )?;
        sort_order += 1;
    }

    Ok(())
}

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

// Migration 89: local mirror of the Radio Browser station directory (#2003).
// Lives in its own table (never in `songs`), with an FTS5 index over name,
// tags, country and language kept in sync by triggers, plus a single-row
// metadata table for opt-in state, last sync timestamp and last change UUID.
const MIGRATION_89: &str = "
CREATE TABLE IF NOT EXISTS radio_directory (
    stationuuid  TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    url_resolved TEXT NOT NULL,
    homepage     TEXT NOT NULL DEFAULT '',
    favicon      TEXT NOT NULL DEFAULT '',
    tags         TEXT NOT NULL DEFAULT '',
    country      TEXT NOT NULL DEFAULT '',
    countrycode  TEXT NOT NULL DEFAULT '',
    language     TEXT NOT NULL DEFAULT '',
    codec        TEXT NOT NULL DEFAULT '',
    bitrate      INTEGER NOT NULL DEFAULT 0,
    hls          INTEGER NOT NULL DEFAULT 0,
    votes        INTEGER NOT NULL DEFAULT 0,
    clickcount   INTEGER NOT NULL DEFAULT 0,
    lastcheckok  INTEGER NOT NULL DEFAULT 1,
    changeuuid   TEXT NOT NULL DEFAULT '',
    updated_at   INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_radio_directory_countrycode ON radio_directory(countrycode);
CREATE INDEX IF NOT EXISTS idx_radio_directory_language    ON radio_directory(language);
CREATE INDEX IF NOT EXISTS idx_radio_directory_codec       ON radio_directory(codec);
CREATE INDEX IF NOT EXISTS idx_radio_directory_bitrate     ON radio_directory(bitrate);
CREATE INDEX IF NOT EXISTS idx_radio_directory_clickcount  ON radio_directory(clickcount DESC);
CREATE INDEX IF NOT EXISTS idx_radio_directory_votes       ON radio_directory(votes DESC);

CREATE VIRTUAL TABLE IF NOT EXISTS radio_directory_fts USING fts5(
    name, tags, country, language,
    content='radio_directory',
    content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS radio_directory_ai AFTER INSERT ON radio_directory BEGIN
    INSERT INTO radio_directory_fts(rowid, name, tags, country, language)
    VALUES (new.rowid, new.name, new.tags, new.country, new.language);
END;

CREATE TRIGGER IF NOT EXISTS radio_directory_ad AFTER DELETE ON radio_directory BEGIN
    INSERT INTO radio_directory_fts(radio_directory_fts, rowid, name, tags, country, language)
    VALUES ('delete', old.rowid, old.name, old.tags, old.country, old.language);
END;

CREATE TRIGGER IF NOT EXISTS radio_directory_au AFTER UPDATE ON radio_directory BEGIN
    INSERT INTO radio_directory_fts(radio_directory_fts, rowid, name, tags, country, language)
    VALUES ('delete', old.rowid, old.name, old.tags, old.country, old.language);
    INSERT INTO radio_directory_fts(rowid, name, tags, country, language)
    VALUES (new.rowid, new.name, new.tags, new.country, new.language);
END;

CREATE TABLE IF NOT EXISTS radio_directory_meta (
    id                INTEGER PRIMARY KEY CHECK (id = 1),
    opted_in          INTEGER NOT NULL DEFAULT 0,
    last_synced_at    INTEGER,
    last_full_sync_at INTEGER,
    last_change_uuid  TEXT,
    last_error        TEXT
);

INSERT OR IGNORE INTO radio_directory_meta (id, opted_in) VALUES (1, 0);
";

const MIGRATION_90: &str = "
DROP TABLE IF EXISTS radio_channels;
";

const MIGRATION_92: &str = "
CREATE TABLE IF NOT EXISTS radio_saved (
    stationuuid TEXT PRIMARY KEY,
    saved_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_radio_saved_saved_at ON radio_saved(saved_at DESC);
";

/// Before #2199 the full sync stopped after the first page, and the incremental syncs that
/// followed never filled the gap. Dropping the change cursor makes `choose_sync_plan` pick a
/// full resync next time; only a completed full sync writes the cursor back, so an interrupted
/// repair is retried.
const MIGRATION_94: &str = "
UPDATE radio_directory_meta SET last_change_uuid = NULL;
";

/// The TunePing "On the radio now" feature was removed (#2278). Its opt-in rows go too, so a
/// stale consent can never carry over to anything that reuses these keys.
const MIGRATION_97: &str = "
DELETE FROM app_state WHERE key IN ('airplay_enabled', 'airplay_prompt_dismissed');
";

/// The playlist file in a library folder that a playlist is kept in sync
/// with (#2280); see `playlist::file_sync`. `path_key` is `path` as
/// `library_paths::key` spells it, so two spellings of one file share a row.
/// When the two last agreed, `file_hash` was the hash of the file's bytes
/// and `render_hash` the hash of what Luminous would write for the
/// playlist; either side has changed since exactly when its hash no longer
/// matches. `style` is the file's `FileStyle` as JSON. `conflict` is set
/// while both sides changed and the user hasn't yet chosen which to keep.
///
/// Deliberately no triggers and no edit counters: whether the playlist
/// changed is found by rendering it again, so every way of changing it
/// counts and nothing has to remember to say so.
const MIGRATION_98: &str = "
CREATE TABLE IF NOT EXISTS playlist_files (
    playlist_id INTEGER PRIMARY KEY REFERENCES playlists(id) ON DELETE CASCADE,
    path        TEXT NOT NULL,
    path_key    TEXT NOT NULL UNIQUE,
    file_hash   TEXT NOT NULL,
    render_hash TEXT NOT NULL,
    style       TEXT NOT NULL,
    conflict    INTEGER NOT NULL DEFAULT 0
);
";

const MIGRATION_100: &str = "
CREATE TABLE IF NOT EXISTS radio_station_context (
    stationuuid        TEXT PRIMARY KEY,
    wikidata_id        TEXT,
    wikipedia_extract  TEXT,
    wikipedia_page_url TEXT,
    wikipedia_lang     TEXT,
    social_links_json  TEXT,
    fetched_at         INTEGER NOT NULL
);
";

const MIGRATION_103: &str = "
CREATE TABLE IF NOT EXISTS discover_similar_cache (
    seed_mbid    TEXT PRIMARY KEY,
    payload_json TEXT NOT NULL,
    fetched_at   INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS discover_feedback (
    artist_key            TEXT PRIMARY KEY COLLATE NOCASE,
    artist_name           TEXT NOT NULL,
    musicbrainz_artist_id TEXT,
    kind                  TEXT NOT NULL,
    created_at            INTEGER NOT NULL,
    expires_at            INTEGER
);

CREATE TABLE IF NOT EXISTS discover_recommendations (
    artist_key            TEXT PRIMARY KEY COLLATE NOCASE,
    artist_name           TEXT NOT NULL,
    musicbrainz_artist_id TEXT,
    official_url          TEXT,
    score                 REAL NOT NULL,
    reasons_json          TEXT NOT NULL,
    matched_tags_json     TEXT NOT NULL,
    first_seen_at         INTEGER NOT NULL,
    updated_at            INTEGER NOT NULL,
    rank                  INTEGER NOT NULL
);
";

/// Migration 110 (#2748). `key` is the artist name (case-insensitive, like
/// `artist_profiles`), the playlist id or the radio station uuid. Albums are not
/// here: their custom art is `songs.art_manual` (see `custom_cover`). The
/// triggers drop a row with its playlist or saved station; the file is removed
/// by `custom_cover::sweep_orphans`.
pub(crate) const CUSTOM_COVERS_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS custom_covers (
    kind       TEXT NOT NULL,
    key        TEXT NOT NULL COLLATE NOCASE,
    filename   TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (kind, key)
);
CREATE TRIGGER IF NOT EXISTS custom_covers_playlist_deleted AFTER DELETE ON playlists
BEGIN
    DELETE FROM custom_covers WHERE kind = 'playlist' AND key = CAST(OLD.id AS TEXT);
END;
CREATE TRIGGER IF NOT EXISTS custom_covers_station_unsaved AFTER DELETE ON radio_saved
BEGIN
    DELETE FROM custom_covers WHERE kind = 'radio_station' AND key = OLD.stationuuid;
END;
";

const MIGRATION_109: &str = "
CREATE TABLE IF NOT EXISTS dismissed_audio_issues (
    song_id      INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    issue_code   TEXT NOT NULL,
    mtime        INTEGER,
    filesize     INTEGER,
    dismissed_at INTEGER NOT NULL,
    PRIMARY KEY (song_id, issue_code)
);
";

const MIGRATION_107: &str = "
CREATE TABLE IF NOT EXISTS radio_listening (
    stationuuid TEXT NOT NULL,
    hour_start  INTEGER NOT NULL,
    seconds     INTEGER NOT NULL,
    PRIMARY KEY (stationuuid, hour_start)
);
CREATE INDEX IF NOT EXISTS idx_radio_listening_hour ON radio_listening(hour_start);

-- Pinning a station is now the same as saving it, so station pins join the end
-- of the saved list and leave Home.
INSERT OR IGNORE INTO radio_saved (stationuuid, saved_at, position)
SELECT ref_key, pinned_at,
       (SELECT COALESCE(MAX(position), -1) FROM radio_saved)
           + ROW_NUMBER() OVER (ORDER BY position, ref_key)
FROM pinned_items WHERE item_type = 'station';
DELETE FROM pinned_items WHERE item_type = 'station';
";

const MIGRATION_106: &str = "
CREATE TABLE IF NOT EXISTS fresh_releases_cache (
    release_group_mbid TEXT PRIMARY KEY,
    artist_key         TEXT NOT NULL COLLATE NOCASE,
    artist_name        TEXT NOT NULL,
    artist_mbid        TEXT NOT NULL,
    release_mbid       TEXT,
    release_name       TEXT NOT NULL,
    release_date       TEXT NOT NULL,
    primary_type       TEXT,
    artist_plays_90d   INTEGER NOT NULL DEFAULT 0,
    updated_at         INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_fresh_releases_artist_key
    ON fresh_releases_cache(artist_key);

CREATE TABLE IF NOT EXISTS fresh_releases_meta (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS fresh_releases_dismissed (
    release_group_mbid TEXT PRIMARY KEY,
    dismissed_at       INTEGER NOT NULL
);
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

    #[derive(Debug, Default, Clone)]
    struct RecordingErrorHandler(Arc<std::sync::Mutex<Vec<String>>>);

    impl r2d2::HandleError<rusqlite::Error> for RecordingErrorHandler {
        fn handle_error(&self, error: rusqlite::Error) {
            self.0.lock().unwrap().push(error.to_string());
        }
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

    #[test]
    fn test_migration_107_turns_station_pins_into_saved_stations() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE radio_saved (stationuuid TEXT PRIMARY KEY, saved_at INTEGER NOT NULL,
                                       position INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE pinned_items (item_type TEXT NOT NULL, ref_key TEXT NOT NULL,
                                        position INTEGER NOT NULL DEFAULT 0,
                                        pinned_at INTEGER NOT NULL,
                                        PRIMARY KEY (item_type, ref_key));
             INSERT INTO radio_saved VALUES ('saved', 1, 0), ('both', 1, 1);
             INSERT INTO pinned_items VALUES
                 ('station', 'second', 3, 9), ('station', 'both', 1, 9),
                 ('station', 'first', 2, 9), ('album', 'Kept', 0, 9);",
        )
        .unwrap();

        conn.execute_batch(MIGRATION_107).unwrap();

        let saved: Vec<String> = conn
            .prepare("SELECT stationuuid FROM radio_saved ORDER BY position")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(saved, vec!["saved", "both", "first", "second"]);
        let pins: Vec<String> = conn
            .prepare("SELECT item_type FROM pinned_items")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(pins, vec!["album"]);
    }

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
        // migration directly, exactly as `run_migrations` would have left a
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
            for migration in MIGRATIONS.iter().filter(|m| m.version < 34) {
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
    fn test_migration_19_discards_old_bare_genre_rows_but_keeps_others() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration19_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        // Simulate a pre-migration database: stamp an earlier version and
        // seed rows in every convention migration 19 must tell apart.
        // `schema_version` accumulates one row per version ever applied
        // (`MAX(version)` is what's read back), so downgrading requires
        // clearing every row at/above 19, not just upserting a row for 18 —
        // that alone would leave the already-inserted 19 row as the max and
        // migration 19 would look already-applied on reopen.
        {
            let conn = db.pool.get().unwrap();
            conn.execute("DELETE FROM schema_version WHERE version >= 19", [])
                .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO schema_version (version) VALUES (18)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec) VALUES ('Rock', 1, 'Rock')",
                [],
            )
            .unwrap();
            let old_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO playlist_items (playlist_id, position, uuid, type) VALUES (?1, 0, 'u1', 0)",
                params![old_id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, is_system) VALUES ('1980s', 1, 'decade:1980s', 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, is_system) VALUES ('Down-Tempo BPM', 1, 'bpmrange:60-90', 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec) VALUES ('Miles Mix', 1, 'artist:Miles Davis')",
                [],
            )
            .unwrap();
        }
        drop(db);

        // Reopening runs migrations forward, including the new migration 19.
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        let remaining_specs: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT dynamic_spec FROM playlists WHERE dynamic_enabled = 1 ORDER BY dynamic_spec")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };
        assert!(
            !remaining_specs.contains(&"Rock".to_string()),
            "old bare-genre-name row must be discarded"
        );
        assert!(remaining_specs.contains(&"decade:1980s".to_string()));
        assert!(remaining_specs.contains(&"bpmrange:60-90".to_string()));
        assert!(remaining_specs.contains(&"artist:Miles Davis".to_string()));

        let orphaned_items: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_items WHERE uuid = 'u1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            orphaned_items, 0,
            "the discarded playlist's items must go with it"
        );

        drop(conn);
        drop(db);
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_25_adds_directory_metadata_columns() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration25_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path, nickname, icon, color) VALUES (?1, ?2, ?3, ?4)",
            params!["/test/music", "My Library", "hard-drive", "#3b82f6"],
        )
        .unwrap();

        let (nickname, icon, color): (Option<String>, Option<String>, Option<String>) = conn
            .query_row(
                "SELECT nickname, icon, color FROM directories WHERE path = '/test/music'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();

        assert_eq!(nickname.as_deref(), Some("My Library"));
        assert_eq!(icon.as_deref(), Some("hard-drive"));
        assert_eq!(color.as_deref(), Some("#3b82f6"));

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_28_context_enrichment_tables_round_trip() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration28_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO context_enrichment (release_group_id, mb_rating, mb_rating_votes, mb_tags, critiquebrainz_rating, critiquebrainz_review_count, critiquebrainz_review_links, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params!["rg-123", 4.5_f64, 10_i64, r#"["black metal","norwegian"]"#, 3.8_f64, 2_i64, r#"[{"url":"https://critiquebrainz.org/review/x"}]"#, 1_700_000_000_i64],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artist_context_enrichment (artist_id, wikidata_id, wikipedia_extract, wikipedia_page_url, fetched_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params!["artist-456", "Q12345", "An example artist bio.", "https://en.wikipedia.org/wiki/Example", 1_700_000_000_i64],
        )
        .unwrap();

        let (mb_rating, mb_tags): (Option<f64>, String) = conn
            .query_row(
                "SELECT mb_rating, mb_tags FROM context_enrichment WHERE release_group_id = 'rg-123'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(mb_rating, Some(4.5));
        assert_eq!(mb_tags, r#"["black metal","norwegian"]"#);

        let wikidata_id: Option<String> = conn
            .query_row(
                "SELECT wikidata_id FROM artist_context_enrichment WHERE artist_id = 'artist-456'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wikidata_id.as_deref(), Some("Q12345"));

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_migration_29_webdav_tables_round_trip() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration29_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO webdav_servers (name, url, username, remote_path) VALUES (?1, ?2, ?3, ?4)",
            params![
                "My NAS",
                "http://nas.local:8080/remote.php/webdav",
                "musicuser",
                "/Music"
            ],
        )
        .unwrap();

        let server_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO webdav_cache (server_id, remote_path, etag, size, last_modified) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![server_id, "/Music/track.flac", "etag-12345", 10_485_760_i64, "Wed, 21 Oct 2025 07:28:00 GMT"],
        )
        .unwrap();

        let (server_name, remote_path, size): (String, String, i64) = conn
            .query_row(
                "SELECT s.name, c.remote_path, c.size FROM webdav_servers s JOIN webdav_cache c ON s.id = c.server_id WHERE s.id = ?1",
                params![server_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();

        assert_eq!(server_name, "My NAS");
        assert_eq!(remote_path, "/Music/track.flac");
        assert_eq!(size, 10_485_760);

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
    fn test_migration_97_drops_tuneping_prefs_only() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration97_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES
             ('airplay_enabled', 'true'), ('airplay_prompt_dismissed', 'true'),
             ('detect_tempo_and_key', 'true')",
            [],
        )
        .unwrap();

        conn.execute_batch(MIGRATION_97).unwrap();

        let keys: Vec<String> = conn
            .prepare(
                "SELECT key FROM app_state
                 WHERE key IN ('airplay_enabled', 'airplay_prompt_dismissed', 'detect_tempo_and_key')",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(keys, vec!["detect_tempo_and_key".to_string()]);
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
    fn test_migration_84_adds_artist_profiles_country_column() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, country) VALUES ('Rush', 'CA')",
            [],
        )
        .unwrap();
        let country: Option<String> = conn
            .query_row(
                "SELECT country FROM artist_profiles WHERE artist_key = 'rush'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(country.as_deref(), Some("CA"));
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
        for m in MIGRATIONS.iter().filter(|m| m.version < 50) {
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
        for m in MIGRATIONS.iter().filter(|m| m.version < 51) {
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
    fn test_migration_83_merges_case_duplicate_artist_profiles() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration83_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Database::new(temp_dir.clone()).unwrap();

        // Rebuild the pre-83 shape (case-sensitive key) with a case-duplicate
        // pair, an unrelated artist, and the library's spelling on one side.
        {
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "DROP TABLE artist_profiles;
                 CREATE TABLE artist_profiles (
                    artist_key TEXT PRIMARY KEY,
                    website TEXT,
                    tags TEXT NOT NULL DEFAULT '[]',
                    social_links TEXT NOT NULL DEFAULT '[]',
                    bio TEXT,
                    musicbrainz_artist_id TEXT,
                    fetched_image_filename TEXT,
                    fetched_image_source TEXT,
                    details_fetched INTEGER NOT NULL DEFAULT 0,
                    image_fetched INTEGER NOT NULL DEFAULT 0,
                    fetched_logo_filename TEXT,
                    fetched_background_filename TEXT,
                    logo_fetched INTEGER NOT NULL DEFAULT 0,
                    background_fetched INTEGER NOT NULL DEFAULT 0
                 );
                 INSERT INTO songs (path, title, artist, source)
                    VALUES ('p/wod.mp3', 'T', 'The War on Drugs', 0);
                 INSERT INTO artist_profiles (artist_key, tags, bio, details_fetched)
                    VALUES ('The War On Drugs', '[\"Indie\",\"rock\"]', 'Philadelphia band', 1);
                 INSERT INTO artist_profiles (artist_key, tags, website)
                    VALUES ('The War on Drugs', '[\"indie\",\"folk\"]', 'https://wod.example');
                 INSERT INTO artist_profiles (artist_key, bio) VALUES ('Rush', 'Toronto trio');
                 DELETE FROM schema_version WHERE version >= 83;",
            )
            .unwrap();
        }
        drop(db);

        let db = Database::new(temp_dir.clone()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = db.pool.get().unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM artist_profiles", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2, "case-duplicates collapse to one row");

        // Library spelling survives; empty fields are filled from the other
        // row, tags are unioned case-insensitively, flags OR-ed.
        let row: (String, Option<String>, Option<String>, String, bool) = conn
            .query_row(
                "SELECT artist_key, website, bio, tags, details_fetched
                 FROM artist_profiles WHERE artist_key = 'the war on drugs'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(row.0, "The War on Drugs");
        assert_eq!(row.1.as_deref(), Some("https://wod.example"));
        assert_eq!(row.2.as_deref(), Some("Philadelphia band"));
        assert_eq!(row.3, r#"["indie","folk","rock"]"#);
        assert!(row.4);

        // The key is now case-insensitive: a different-casing upsert conflicts.
        conn.execute(
            "INSERT INTO artist_profiles (artist_key, bio) VALUES ('RUSH', 'x')
             ON CONFLICT(artist_key) DO UPDATE SET bio = excluded.bio",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM artist_profiles", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2);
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
                MIGRATIONS.iter().any(|m| m.version == *v),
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
    fn access_rule_follows_the_floors() {
        let build = 100;
        assert_eq!(DbAccess::for_build(build, 85, 0), DbAccess::Full);
        assert_eq!(DbAccess::for_build(build, 85, 100), DbAccess::Full);
        assert_eq!(DbAccess::for_build(build, 85, 101), DbAccess::ReadOnly);
        assert_eq!(DbAccess::for_build(build, 101, 101), DbAccess::Blocked);
        assert_eq!(DbAccess::for_build(build, 101, 0), DbAccess::Blocked);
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

    #[test]
    fn migration_125_rereads_remote_songs_in_mixed_album_folders() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration125_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO webdav_servers (id, name, url, remote_path, last_full_listing_at)
                 VALUES (1, 'NAS', 'http://nas/dav', '/', 100);
             INSERT INTO webdav_dir_cache (server_id, remote_path, etag) VALUES (1, '/mixed', 'e');
             INSERT INTO songs (id, path, source, album, art_automatic, art_manual) VALUES
                 (1, 'w1', 10, 'A', 'album-1', NULL),
                 (2, 'w2', 10, 'B', 'album-2', 'mine.jpg'),
                 (3, 'w3', 10, 'C', 'album-3', NULL),
                 (4, 'w4', 10, ' c ', 'album-3', NULL),
                 (8, 'w8', 10, NULL, NULL, NULL),
                 (5, 'o1', 11, 'A', 'album-1', NULL),
                 (6, 'o2', 11, 'B', 'album-2', NULL),
                 (7, 'o3', 11, 'C', 'album-3', NULL);
             INSERT INTO webdav_cache (server_id, remote_path, etag, size, song_id) VALUES
                 (1, '/mixed/1.mp3', 'e1', 10, 1),
                 (1, '/mixed/2.mp3', 'e2', 10, 2),
                 (1, '/one/3.mp3', 'e3', 10, 3),
                 (1, '/one/4.mp3', 'e4', 10, 4),
                 (1, '/one/8.mp3', 'e8', 10, 8);
             INSERT INTO onedrive_items (drive_id, item_id, parent_id, name, is_folder, probed_version, song_id) VALUES
                 ('d', 'i5', 'mixed', '5.mp3', 0, 'c1', 5),
                 ('d', 'i6', 'mixed', '6.mp3', 0, 'c1', 6),
                 ('d', 'i7', 'one', '7.mp3', 0, 'c1', 7);",
        )
        .unwrap();

        let covers = temp_dir_guard.path().join("covers");
        std::fs::create_dir_all(&covers).unwrap();
        for file in ["album-1", "album-2", "album-3"] {
            std::fs::write(covers.join(file), b"art").unwrap();
        }

        migrate_reread_mixed_remote_folder_art(&conn).unwrap();

        // Song 2, left alone for its manual pick, still refers to `album-2`,
        // and the single-album folder still uses `album-3`.
        assert!(!covers.join("album-1").exists());
        assert!(covers.join("album-2").exists());
        assert!(covers.join("album-3").exists());

        let ids = |sql: &str| -> Vec<i64> {
            conn.prepare(sql)
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(
            ids("SELECT id FROM songs WHERE art_automatic IS NULL ORDER BY id"),
            [1, 5, 6, 8]
        );
        assert_eq!(
            ids("SELECT song_id FROM webdav_cache WHERE etag IS NULL AND size = -1"),
            [1]
        );
        assert_eq!(
            ids("SELECT song_id FROM onedrive_items WHERE probed_version = '' ORDER BY song_id"),
            [5, 6]
        );
        assert_eq!(
            crate::commands::webdav::servers_awaiting_reread(&conn).unwrap(),
            [1]
        );
        assert_eq!(ids("SELECT COUNT(*) FROM webdav_dir_cache"), [0]);
        assert_eq!(
            ids("SELECT COUNT(*) FROM webdav_servers WHERE last_full_listing_at IS NULL"),
            [1]
        );
    }

    #[test]
    fn migration_91_clears_folder_art_only_in_mixed_album_folders() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration91_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        // (path, album_key, art_automatic, art_manual)
        let rows = [
            ("/m/mixed/a.mp3", "a", Some("/m/mixed/cover.jpg"), None),
            ("/m/mixed/b.mp3", "b", Some("/m/mixed/cover.jpg"), None),
            ("/m/mixed/c.mp3", "c", Some("album-0123"), None),
            (
                "/m/mixed/d.mp3",
                "d",
                Some("/m/mixed/cover.jpg"),
                Some("x.jpg"),
            ),
            ("/m/one/1.mp3", "z", Some("/m/one/cover.jpg"), None),
            ("/m/one/2.mp3", "z", Some("/m/one/cover.jpg"), None),
        ];
        for (path, key, auto, manual) in rows {
            conn.execute(
                "INSERT INTO songs (path, source, album_key, art_automatic, art_manual)
                 VALUES (?1, 1, ?2, ?3, ?4)",
                params![path, key, auto, manual],
            )
            .unwrap();
        }

        migrate_clear_mixed_folder_art(&conn).unwrap();

        let art = |path: &str| -> Option<String> {
            conn.query_row(
                "SELECT art_automatic FROM songs WHERE path = ?1",
                params![path],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(art("/m/mixed/a.mp3"), None);
        assert_eq!(art("/m/mixed/b.mp3"), None);
        assert_eq!(art("/m/mixed/c.mp3").as_deref(), Some("album-0123"));
        assert!(art("/m/mixed/d.mp3").is_some(), "manual art is untouched");
        assert!(art("/m/one/1.mp3").is_some());
        assert!(art("/m/one/2.mp3").is_some());
    }

    #[test]
    fn migration_127_deletes_the_stored_musicbrainz_sign_in() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration127_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO app_state (key, value) VALUES
                 ('mb_refresh_token', 'secret'), ('mb_username', 'me'), ('kept', 'yes');",
        )
        .unwrap();

        let migration = MIGRATIONS.iter().find(|m| m.version == 127).unwrap();
        (migration.apply)(&conn).unwrap();

        let keys: String = conn
            .query_row(
                "SELECT group_concat(key) FROM app_state WHERE key LIKE 'mb\\_%' ESCAPE '\\' OR key = 'kept'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(keys, "kept");
    }

    #[test]
    fn migration_128_marks_only_blank_album_lookups_stale() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration128_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO context_enrichment (release_group_id, mb_rating, mb_tags, fetched_at)
             VALUES ('blank', NULL, '[]', 100), ('rated', 4.0, '[]', 100), ('tagged', NULL, '[\"rock\"]', 100);",
        )
        .unwrap();

        let migration = MIGRATIONS.iter().find(|m| m.version == 128).unwrap();
        (migration.apply)(&conn).unwrap();

        let stale: String = conn
            .query_row(
                "SELECT group_concat(release_group_id) FROM context_enrichment WHERE fetched_at = 0",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stale, "blank");
    }

    #[test]
    fn migration_94_drops_radio_change_cursor_but_keeps_mirror_state() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration94_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "UPDATE radio_directory_meta
             SET opted_in = 1, last_synced_at = 100, last_full_sync_at = 100,
                 last_change_uuid = 'chg-1'
             WHERE id = 1",
            [],
        )
        .unwrap();

        conn.execute_batch(MIGRATION_94).unwrap();

        let (opted_in, last_synced, cursor): (i64, Option<i64>, Option<String>) = conn
            .query_row(
                "SELECT opted_in, last_synced_at, last_change_uuid FROM radio_directory_meta",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(opted_in, 1);
        assert_eq!(last_synced, Some(100));
        assert_eq!(cursor, None);
    }

    /// Migration 72 (#1842): local rows outside every watched folder were
    /// opened, not scanned — they become `OpenedFile`; rows inside a watched
    /// folder (matched case- and separator-insensitively on Windows) and
    /// non-local rows keep their source.
    #[test]
    fn migration_72_reclassifies_local_rows_outside_watched_folders() {
        use crate::models::SongSource;
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration72_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let music = temp_dir_guard.path().join("Music");
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![music.to_string_lossy()],
        )
        .unwrap();

        let in_library = music.join("Album").join("a.flac");
        let opened = temp_dir_guard.path().join("Device").join("a.flac");
        let rows = [
            (
                in_library.to_string_lossy().to_string(),
                SongSource::LOCAL_FILE_ID,
            ),
            (
                opened.to_string_lossy().to_string(),
                SongSource::LOCAL_FILE_ID,
            ),
            ("http://nas/dav/a.flac".to_string(), SongSource::WEBDAV_ID),
        ];
        for (path, source) in &rows {
            conn.execute(
                "INSERT INTO songs (path, source) VALUES (?1, ?2)",
                params![path, source],
            )
            .unwrap();
        }
        #[cfg(windows)]
        let differently_cased = {
            let p = in_library
                .to_string_lossy()
                .to_uppercase()
                .replace('\\', "/");
            conn.execute(
                "INSERT INTO songs (path, source) VALUES (?1, ?2)",
                params![p, SongSource::LOCAL_FILE_ID],
            )
            .unwrap();
            p
        };

        migrate_reclassify_opened_files(&conn).unwrap();

        let source_of = |path: &str| -> i32 {
            conn.query_row(
                "SELECT source FROM songs WHERE path = ?1",
                params![path],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(source_of(&rows[0].0), SongSource::LOCAL_FILE_ID);
        assert_eq!(source_of(&rows[1].0), SongSource::OPENED_FILE_ID);
        assert_eq!(source_of(&rows[2].0), SongSource::WEBDAV_ID);
        #[cfg(windows)]
        assert_eq!(source_of(&differently_cased), SongSource::LOCAL_FILE_ID);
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
    fn test_migration_74_adds_nullable_songs_disc_subtitle() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration74_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (path, title, source) VALUES ('/a.flac', 'A', 2)",
            [],
        )
        .unwrap();
        let subtitle: Option<String> = conn
            .query_row(
                "SELECT disc_subtitle FROM songs WHERE path = '/a.flac'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(subtitle, None);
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

    #[test]
    fn test_migration_75_creates_song_provenance_table() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration75_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let has_table: bool = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'song_provenance'",
            )
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_table, "song_provenance table should exist");

        // Verify foreign key cascade delete
        conn.execute(
            "INSERT INTO songs (path, title, source, mtime) VALUES ('/prov.flac', 'Prov', 2, 1000)",
            [],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO song_provenance (song_id, mtime, verdict, cutoff_hz, effective_bit_depth, effective_sample_rate, details)
             VALUES (?1, 1000, 'authentic', 21800, 16, 44100, 'Authentic CD')",
            params![song_id],
        )
        .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_provenance WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        conn.execute("DELETE FROM songs WHERE id = ?1", params![song_id])
            .unwrap();
        let count_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_provenance WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count_after, 0,
            "cascade delete should remove provenance record"
        );
    }

    #[test]
    fn test_migration_76_creates_song_history_table() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration76_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let has_table: bool = conn
            .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'song_history'")
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_table, "song_history table should exist");

        let has_index: bool = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_song_history_song_at'",
            )
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_index, "idx_song_history_song_at index should exist");

        // Verify foreign key cascade delete
        conn.execute(
            "INSERT INTO songs (path, title, source, mtime) VALUES ('/history.flac', 'History Test', 2, 1000)",
            [],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO song_history (song_id, at, actor, field, old_value, new_value, batch_id)
             VALUES (?1, 1000, 'luminous', 'title', 'Old', 'New', NULL)",
            params![song_id],
        )
        .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_history WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        conn.execute("DELETE FROM songs WHERE id = ?1", params![song_id])
            .unwrap();
        let count_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_history WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count_after, 0,
            "cascade delete should remove song_history records"
        );
    }

    #[test]
    fn test_migration_77_creates_song_integrity_table() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_migration77_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let has_table: bool = conn
            .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'song_integrity'")
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_table, "song_integrity table should exist");

        let has_index: bool = conn
            .prepare(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_song_integrity_status'",
            )
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_index, "idx_song_integrity_status index should exist");

        // Verify foreign key cascade delete
        conn.execute(
            "INSERT INTO songs (path, title, source, mtime) VALUES ('/integrity.flac', 'Integrity Test', 2, 1000)",
            [],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, status, error_detail)
             VALUES (?1, 1000, 'corrupt', 'Truncated stream')",
            params![song_id],
        )
        .unwrap();

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_integrity WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        conn.execute("DELETE FROM songs WHERE id = ?1", params![song_id])
            .unwrap();
        let count_after: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM song_integrity WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count_after, 0,
            "cascade delete should remove song_integrity records"
        );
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

    #[test]
    fn test_migration_81_creates_metadata_rejections() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_m81_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir_guard.path().to_path_buf()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO metadata_rejections (entity_type, entity_id, category, provider, rejected_identifier)
             VALUES ('song', '123', 'lyrics', 'lrclib', 'remote-id')",
            [],
        )
        .unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM metadata_rejections", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    /// Fresh database with one static and one dynamic playlist, for the
    /// migration 82 trigger tests.
    fn m82_db() -> (tempfile::TempDir, Database) {
        let dir = tempfile::Builder::new()
            .prefix("luminous_m82_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO playlists (id, name, dynamic_enabled) VALUES (1, 'Mine', 0);
             INSERT INTO playlists (id, name, dynamic_enabled, dynamic_spec) VALUES (2, 'Rock', 1, 'genre:Rock');",
        )
        .unwrap();
        (dir, db)
    }

    fn m82_item(
        conn: &rusqlite::Connection,
        uuid: &str,
    ) -> (Option<i64>, Option<String>, Option<String>) {
        conn.query_row(
            "SELECT song_id, url, additional_metadata FROM playlist_items WHERE uuid = ?1",
            params![uuid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
    }

    #[test]
    fn test_migration_82_snapshots_static_items_and_drops_dynamic_ones_on_song_delete() {
        let (_dir, db) = m82_db();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO songs (id, path, title, artist, album, length_nanosec, source)
                 VALUES (10, '/m/a.flac', 'A', 'Art', 'Alb', 185000000000, 2);
             INSERT INTO playlist_items (playlist_id, song_id, position, uuid, additional_metadata)
                 VALUES (1, 10, 0, 'plain', NULL),
                        (1, 10, 1, 'marked', '{\"autoContinue\":true}'),
                        (1, 10, 2, 'garbage', 'not json'),
                        (2, 10, 0, 'dyn', NULL);
             DELETE FROM songs WHERE id = 10;",
        )
        .unwrap();

        for label in ["plain", "marked", "garbage"] {
            let (song_id, url, meta) = m82_item(&conn, label);
            assert_eq!(song_id, None, "{label}: FK should null the link");
            assert_eq!(url.as_deref(), Some("/m/a.flac"));
            let meta: serde_json::Value = serde_json::from_str(&meta.unwrap()).unwrap();
            assert_eq!(meta["title"], "A");
            assert_eq!(meta["artist"], "Art");
            assert_eq!(meta["album"], "Alb");
            assert_eq!(meta["path"], "/m/a.flac");
            assert_eq!(meta["duration_sec"], 185);
            assert!(
                meta.get("beginning_nanosec").is_none(),
                "0 offset is omitted"
            );
        }
        let (_, _, marked) = m82_item(&conn, "marked");
        assert!(
            marked.unwrap().contains("\"autoContinue\":true"),
            "existing keys survive"
        );

        let dyn_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_items WHERE playlist_id = 2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dyn_rows, 0, "dynamic playlists drop items of deleted songs");
    }

    #[test]
    fn test_migration_82_relinks_orphan_when_its_song_is_reinserted() {
        let (_dir, db) = m82_db();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO songs (id, path, title, source) VALUES (10, '/m/a.flac', 'A', 2);
             INSERT INTO playlist_items (playlist_id, song_id, position, uuid, additional_metadata)
                 VALUES (1, 10, 4, 'item', '{\"autoContinue\":true}');
             DELETE FROM songs WHERE id = 10;
             INSERT INTO songs (id, path, title, source) VALUES (11, '/m/other.flac', 'B', 2);",
        )
        .unwrap();
        assert_eq!(
            m82_item(&conn, "item").0,
            None,
            "a different path doesn't relink"
        );

        conn.execute(
            "INSERT INTO songs (id, path, title, source) VALUES (12, '/m/a.flac', 'A', 2)",
            [],
        )
        .unwrap();
        let (song_id, _, meta) = m82_item(&conn, "item");
        assert_eq!(song_id, Some(12));
        assert_eq!(
            meta.as_deref(),
            Some("{\"autoContinue\":true}"),
            "snapshot keys removed, others kept"
        );
        let pos: i32 = conn
            .query_row(
                "SELECT position FROM playlist_items WHERE uuid = 'item'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pos, 4);
    }

    #[test]
    fn test_migration_82_relink_clears_plain_snapshot_to_null() {
        let (_dir, db) = m82_db();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO songs (id, path, title, source) VALUES (10, '/m/a.flac', 'A', 2);
             INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES (1, 10, 0, 'item');
             DELETE FROM songs WHERE id = 10;
             INSERT INTO songs (id, path, title, source) VALUES (12, '/m/a.flac', 'A', 2);",
        )
        .unwrap();
        let (song_id, _, meta) = m82_item(&conn, "item");
        assert_eq!(song_id, Some(12));
        assert_eq!(meta, None);
    }

    #[test]
    fn test_migration_82_relinks_cue_tracks_by_start_offset() {
        let (_dir, db) = m82_db();
        let conn = db.pool.get().unwrap();
        conn.execute_batch(
            "INSERT INTO songs (id, path, title, beginning_nanosec, source) VALUES
                 (10, '/m/disc.flac', 'One', 0, 2),
                 (11, '/m/disc.flac', 'Two', 300000000000, 2);
             INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES
                 (1, 11, 0, 'two'), (1, 10, 1, 'one');
             DELETE FROM songs WHERE path = '/m/disc.flac';
             INSERT INTO songs (id, path, title, beginning_nanosec, source) VALUES
                 (20, '/m/disc.flac', 'One', 0, 2),
                 (21, '/m/disc.flac', 'Two', 300000000000, 2);",
        )
        .unwrap();
        assert_eq!(m82_item(&conn, "one").0, Some(20));
        assert_eq!(m82_item(&conn, "two").0, Some(21));
    }

    #[test]
    fn test_migration_82_relinks_unmatched_import_placeholder() {
        let (_dir, db) = m82_db();
        let conn = db.pool.get().unwrap();
        // The shape `import_playlist` writes for a track it couldn't match.
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid, type, url, additional_metadata)
             VALUES (1, NULL, 0, 'imp', 0, '/m/later.flac',
                     '{\"title\":\"L\",\"artist\":null,\"album\":null,\"path\":\"/m/later.flac\",\"duration_sec\":null}')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (id, path, title, source) VALUES (30, '/m/later.flac', 'L', 2)",
            [],
        )
        .unwrap();
        let (song_id, _, meta) = m82_item(&conn, "imp");
        assert_eq!(song_id, Some(30));
        assert_eq!(meta, None);
    }

    #[test]
    fn test_migration_88_discards_leftover_bare_genre_playlists_only() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration88_test_")
            .tempdir()
            .unwrap();
        {
            let db = Database::new(dir.path().to_path_buf()).unwrap();
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "INSERT INTO songs (id, path, title, source) VALUES (1, '/m/a.flac', 'A', 2);
                 -- Leftover pre-#548 bare-genre rows left with is_system = 0
                 INSERT INTO playlists (id, name, dynamic_enabled, dynamic_spec, is_system) VALUES
                     (77, 'Country', 1, 'Country', 0),
                     (82, 'Metal; Death Metal', 1, 'Metal; Death Metal', 0),
                     -- Current system auto-playlist
                     (144, 'Rock', 1, 'tag:Rock', 1),
                     -- User Smart Playlists (field:value spec, and free-text spec with distinct name)
                     (200, 'My Rock', 1, 'genre:rock', 0),
                     (201, 'Live Mix', 1, 'live', 0),
                     -- Regular custom playlist
                     (202, 'Roadtrip', 0, NULL, 0);
                 INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES
                     (77, 1, 0, 'u77'),
                     (82, 1, 0, 'u82'),
                     (144, 1, 0, 'u144'),
                     (200, 1, 0, 'u200'),
                     (201, 1, 0, 'u201'),
                     (202, 1, 0, 'u202');
                 INSERT INTO pinned_items (item_type, ref_key, position, pinned_at) VALUES
                     ('playlist', '77', 0, 1),
                     ('playlist', '200', 1, 1);
                 DELETE FROM schema_version WHERE version >= 88;",
            )
            .unwrap();
        }

        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        let remaining_ids: Vec<i64> = conn
            .prepare("SELECT id FROM playlists ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(remaining_ids, vec![144, 200, 201, 202]);

        let item_pids: Vec<i64> = conn
            .prepare("SELECT playlist_id FROM playlist_items ORDER BY playlist_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(item_pids, vec![144, 200, 201, 202]);

        let pinned_keys: Vec<String> = conn
            .prepare(
                "SELECT ref_key FROM pinned_items WHERE item_type = 'playlist' ORDER BY ref_key",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(pinned_keys, vec!["200".to_string()]);
    }

    #[test]
    fn test_migration_118_removes_synced_system_auto_playlists_only() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration118_test_")
            .tempdir()
            .unwrap();
        {
            let db = Database::new(dir.path().to_path_buf()).unwrap();
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "INSERT INTO songs (id, path, title, source) VALUES (1, '/m/a.flac', 'A', 2);
                 INSERT INTO playlists (id, name, dynamic_enabled, dynamic_spec, is_system) VALUES
                     -- Polluted is_system = 0 rows created by OneDrive sync (#2950)
                     (300, 'Rock', 1, 'tag:Rock', 0),
                     (301, '1990s', 1, 'decade:1990s', 0),
                     (302, 'Mid-Tempo BPM', 1, 'bpmrange:90-120', 0),
                     (303, 'Missing Metadata', 1, 'missingmeta', 0),
                     (304, 'Morning Mix', 1, 'daypart:morning:2026-12-15:Morning Mix', 0),
                     -- Legitimate system auto-playlist
                     (310, 'Rock', 1, 'tag:Rock', 1),
                     -- Legitimate user Smart Playlists (multi-clause / quoted / non-auto prefix)
                     (320, 'My Rock', 1, 'genre:rock', 0),
                     (321, 'Heavy Rock', 1, 'tag:\"Progressive Rock\"', 0),
                     (322, 'Top Rock', 1, 'tag:Rock; rating:>=4', 0),
                     -- Regular custom playlist
                     (323, 'Roadtrip', 0, NULL, 0);
                 INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES
                     (300, 1, 0, 'u300'),
                     (310, 1, 0, 'u310'),
                     (320, 1, 0, 'u320');
                 INSERT INTO pinned_items (item_type, ref_key, position, pinned_at) VALUES
                     ('playlist', '300', 0, 1),
                     ('playlist', '320', 1, 1);
                 DELETE FROM schema_version WHERE version >= 118;",
            )
            .unwrap();
        }

        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        let remaining_ids: Vec<i64> = conn
            .prepare("SELECT id FROM playlists WHERE LOWER(TRIM(name)) != 'queue' ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(remaining_ids, vec![310, 320, 321, 322, 323]);

        let item_pids: Vec<i64> = conn
            .prepare("SELECT playlist_id FROM playlist_items ORDER BY playlist_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(item_pids, vec![310, 320]);

        let pinned_keys: Vec<String> = conn
            .prepare(
                "SELECT ref_key FROM pinned_items WHERE item_type = 'playlist' ORDER BY ref_key",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(pinned_keys, vec!["320".to_string()]);
    }

    #[test]
    fn test_migration_119_lowercases_onedrive_drive_ids() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration119_test_")
            .tempdir()
            .unwrap();
        {
            let db = Database::new(dir.path().to_path_buf()).unwrap();
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "INSERT INTO songs (id, path, title, source) VALUES
                     (1, 'onedrive://751D3EDCABF3CC34/751D3EDCABF3CC34!sABC', 'A', 13),
                     (2, '/m/b.flac', 'B', 2);
                 INSERT INTO onedrive_sources (id, drive_id, item_id, name)
                     VALUES (1, '751D3EDCABF3CC34', '751D3EDCABF3CC34!sFold', 'Music');
                 INSERT INTO onedrive_drive_state (drive_id, delta_link) VALUES ('751D3EDCABF3CC34', 'x');
                 INSERT INTO onedrive_items (drive_id, item_id, name, song_id)
                     VALUES ('751D3EDCABF3CC34', '751D3EDCABF3CC34!sABC', 'a.mp3', 1);
                 DELETE FROM schema_version WHERE version >= 119;",
            )
            .unwrap();
        }

        for _ in 0..2 {
            // The second open proves the migration is idempotent.
            let db = Database::new(dir.path().to_path_buf()).unwrap();
            let conn = db.pool.get().unwrap();
            let one = |sql: &str| -> String { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
            assert_eq!(
                one("SELECT drive_id FROM onedrive_sources"),
                "751d3edcabf3cc34"
            );
            assert_eq!(
                one("SELECT drive_id FROM onedrive_drive_state"),
                "751d3edcabf3cc34"
            );
            assert_eq!(
                one("SELECT drive_id FROM onedrive_items"),
                "751d3edcabf3cc34"
            );
            // Item ids keep their case.
            assert_eq!(
                one("SELECT item_id FROM onedrive_items"),
                "751D3EDCABF3CC34!sABC"
            );
            assert_eq!(
                one("SELECT path FROM songs WHERE id = 1"),
                "onedrive://751d3edcabf3cc34/751D3EDCABF3CC34!sABC"
            );
            assert_eq!(one("SELECT path FROM songs WHERE id = 2"), "/m/b.flac");
        }
    }

    #[test]
    fn test_migration_89_creates_radio_directory_fts_and_meta() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration89_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = db.pool.get().unwrap();

        let opted_in: i32 = conn
            .query_row(
                "SELECT opted_in FROM radio_directory_meta WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(opted_in, 0);

        conn.execute(
            "INSERT INTO radio_directory (
                stationuuid, name, url_resolved, tags, country, countrycode, language, codec, bitrate, hls, votes, clickcount, lastcheckok, changeuuid, updated_at
             ) VALUES (
                'uuid-1', 'CBC Radio One Toronto', 'https://cbc.example/stream.mp3', 'news,talk,public radio', 'Canada', 'CA', 'english', 'MP3', 128, 0, 120, 450, 1, 'chg-1', 1000
             )",
            [],
        )
        .unwrap();

        let matched_uuid: String = conn
            .query_row(
                "SELECT stationuuid FROM radio_directory
                 WHERE rowid IN (SELECT rowid FROM radio_directory_fts WHERE radio_directory_fts MATCH 'toronto*')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(matched_uuid, "uuid-1");

        conn.execute(
            "UPDATE radio_directory SET name = 'CBC Radio One Ottawa', tags = 'news,ottawa' WHERE stationuuid = 'uuid-1'",
            [],
        )
        .unwrap();

        let old_match: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM radio_directory_fts WHERE radio_directory_fts MATCH 'toronto*'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old_match, 0);

        let new_match: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM radio_directory_fts WHERE radio_directory_fts MATCH 'ottawa*'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(new_match, 1);

        conn.execute(
            "DELETE FROM radio_directory WHERE stationuuid = 'uuid-1'",
            [],
        )
        .unwrap();
        let after_delete: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM radio_directory_fts WHERE radio_directory_fts MATCH 'ottawa*'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(after_delete, 0);
    }

    #[test]
    fn test_migration_99_normalizes_radio_station_genres() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration99_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        conn.execute(
            "INSERT INTO songs (title, path, source, genre, unavailable)
             VALUES ('CFOX', 'radio://cfox', ?1, 'alternative rock,commercial,vancouver', 0)",
            rusqlite::params![crate::models::SongSource::RADIO_BROWSER_ID],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (title, path, source, genre, unavailable)
             VALUES ('Custom FM', 'radio://custom-1', ?1, 'jazz, ambient', 0)",
            rusqlite::params![crate::models::SongSource::STREAM_ID],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (title, path, source, genre, unavailable)
             VALUES ('Local Track', '/music/track.mp3', ?1, 'Rock, Indie', 0)",
            rusqlite::params![crate::models::SongSource::COLLECTION_ID],
        )
        .unwrap();

        migrate_radio_station_genres(&conn).unwrap();

        let cfox_genre: Option<String> = conn
            .query_row(
                "SELECT genre FROM songs WHERE path = 'radio://cfox'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            cfox_genre.as_deref(),
            Some("alternative rock; commercial; vancouver")
        );

        let custom_genre: Option<String> = conn
            .query_row(
                "SELECT genre FROM songs WHERE path = 'radio://custom-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(custom_genre.as_deref(), Some("jazz; ambient"));

        // Non-radio tracks are left untouched.
        let local_genre: Option<String> = conn
            .query_row(
                "SELECT genre FROM songs WHERE path = '/music/track.mp3'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(local_genre.as_deref(), Some("Rock, Indie"));
    }

    #[test]
    fn test_migration_100_creates_radio_station_context() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration100_station_ctx_")
            .tempdir()
            .unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        assert_eq!(db.schema_version, CURRENT_SCHEMA_VERSION);
        let conn = db.pool.get().unwrap();

        conn.execute(
            "INSERT INTO radio_station_context (
                stationuuid, wikidata_id, wikipedia_extract, wikipedia_page_url,
                wikipedia_lang, social_links_json, fetched_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                "uuid-cfox",
                "Q5010836",
                "CFOX-FM is a Canadian radio station...",
                "https://en.wikipedia.org/wiki/CFOX-FM",
                "en",
                "[]",
                1700000000
            ],
        )
        .unwrap();

        let qid: Option<String> = conn
            .query_row(
                "SELECT wikidata_id FROM radio_station_context WHERE stationuuid = 'uuid-cfox'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(qid.as_deref(), Some("Q5010836"));
    }

    #[test]
    fn test_migration_122_deduplicates_station_lists_and_prunes_orphan_pins() {
        let dir = tempfile::Builder::new()
            .prefix("luminous_migration122_test_")
            .tempdir()
            .unwrap();
        {
            let db = Database::new(dir.path().to_path_buf()).unwrap();
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "INSERT INTO playlists (id, name, dynamic_enabled, dynamic_spec, is_system, sync_id) VALUES
                     (401, 'Jazz Radio', 1, 'radio:tag=jazz', 0, 'sync-z'),
                     (402, 'Jazz Radio', 1, 'radio:tag=jazz', 0, 'sync-a'),
                     (403, 'Jazz Radio', 1, 'radio:tag=jazz', 0, NULL),
                     -- Different rules with same name should not be merged
                     (404, 'Jazz Radio', 1, 'radio:tag=bebop', 0, 'sync-b'),
                     -- System playlists are untouched
                     (405, 'Rock', 1, 'tag:Rock', 1, NULL),
                     (406, 'Rock', 1, 'tag:Rock', 1, NULL);
                 INSERT INTO pinned_items (item_type, ref_key, position, pinned_at) VALUES
                     ('playlist', '401', 0, 1),
                     ('playlist', '999', 1, 1),
                     ('song', '555', 2, 1);
                 DELETE FROM schema_version WHERE version >= 122;",
            )
            .unwrap();
        }

        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();

        let remaining_ids: Vec<i64> = conn
            .prepare("SELECT id FROM playlists WHERE id >= 400 ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(remaining_ids, vec![402, 404, 405, 406]);

        let pinned: Vec<(String, String)> = conn
            .prepare("SELECT item_type, ref_key FROM pinned_items ORDER BY position")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(
            pinned,
            vec![
                ("playlist".to_string(), "402".to_string()),
                ("song".to_string(), "555".to_string()),
            ]
        );
    }
}
