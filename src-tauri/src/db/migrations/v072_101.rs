//! Migrations 72 to 101.

use super::Migration;
use anyhow::Result;
use rusqlite::params;

pub(super) const LIST: &[Migration] = &[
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
];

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::*;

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
}
