//! Migrations 102 to 128.

use super::raise_min_reader_version;
use super::Migration;
use super::MIN_READER_BASELINE;
use anyhow::Result;
use rusqlite::params;

pub(super) const LIST: &[Migration] = &[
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::all;
    use crate::db::*;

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

        let migration = all().find(|m| m.version == 127).unwrap();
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

        let migration = all().find(|m| m.version == 128).unwrap();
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
