//! Play statistics & ratings — write paths for playcount, skipcount,
//! lastplayed, and the user rating stored on `songs`.

use crate::models::PlayContext;
use anyhow::Result;
use rusqlite::{params, Connection};

/// Sentinel stored in `songs.rating` for "no rating".
pub const RATING_UNRATED: f32 = -1.0;

/// Record a completed listen: bump playcount and stamp lastplayed.
pub fn record_play(conn: &Connection, song_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE songs
         SET playcount = playcount + 1,
             lastplayed = strftime('%s', 'now')
         WHERE id = ?1",
        params![song_id],
    )?;
    if let Some(sync_key) = crate::sync::resolve_song_sync_key(conn, song_id) {
        let lastplayed_ms = conn
            .query_row(
                "SELECT lastplayed FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get::<_, Option<i64>>(0),
            )
            .ok()
            .flatten()
            .filter(|v| *v > 0)
            .map(|s| (s as u64).saturating_mul(1000))
            .unwrap_or_else(|| (crate::clock::unix_now().max(0) as u64).saturating_mul(1000));
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::AddPlays {
                sync_key: sync_key.clone(),
                delta: 1,
            },
        );
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::SetLastPlayed {
                sync_key,
                played_at_ms: lastplayed_ms,
            },
        );
    }
    Ok(())
}

/// Record what the user was inside (album/playlist/standalone song) when a
/// listen completed, so "Recently Played" can reflect that context instead
/// of a post-hoc heuristic. `duration_secs` is the song's length at play
/// time, summed per calendar day by the daily listening heatmap (#890).
pub fn record_play_context(
    conn: &Connection,
    context: &PlayContext,
    song_id: i64,
    duration_secs: i64,
) -> Result<()> {
    let (context_type, playlist_id) = match context {
        PlayContext::Song => ("song", None),
        PlayContext::Album { .. } => ("album", None),
        PlayContext::Playlist { playlist_id } => ("playlist", Some(*playlist_id)),
    };
    conn.execute(
        "INSERT INTO play_history (context_type, song_id, playlist_id, played_at, duration_secs)
         VALUES (?1, ?2, ?3, strftime('%s','now'), ?4)",
        params![context_type, song_id, playlist_id, duration_secs],
    )?;
    if let Some(sync_key) = crate::sync::resolve_song_sync_key(conn, song_id) {
        let played_at_ms = (crate::clock::unix_now().max(0) as u64).saturating_mul(1000);
        let duration_played_ms =
            (duration_secs > 0).then(|| (duration_secs as u64).saturating_mul(1000));
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::AddPlayHistory {
                sync_key,
                played_at_ms,
                duration_played_ms,
            },
        );
    }
    Ok(())
}

/// Record a manual skip that happened before the scrobble point.
pub fn record_skip(conn: &Connection, song_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE songs SET skipcount = skipcount + 1 WHERE id = ?1",
        params![song_id],
    )?;
    if let Some(sync_key) = crate::sync::resolve_song_sync_key(conn, song_id) {
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::AddSkips { sync_key, delta: 1 },
        );
    }
    Ok(())
}

/// Apply a merged total play count from remote sync (#2801) without recording
/// a new local op or triggering any scrobble.
pub fn apply_synced_play_count(conn: &Connection, song_id: i64, total_plays: u64) -> Result<bool> {
    let target = i64::try_from(total_plays).unwrap_or(i64::MAX);
    let changed = conn.execute(
        "UPDATE songs SET playcount = MAX(playcount, ?1) WHERE id = ?2 AND playcount < ?1",
        params![target, song_id],
    )?;
    Ok(changed > 0)
}

/// Apply a merged total skip count from remote sync (#2801) without recording
/// a new local op.
pub fn apply_synced_skip_count(conn: &Connection, song_id: i64, total_skips: u64) -> Result<bool> {
    let target = i64::try_from(total_skips).unwrap_or(i64::MAX);
    let changed = conn.execute(
        "UPDATE songs SET skipcount = MAX(skipcount, ?1) WHERE id = ?2 AND skipcount < ?1",
        params![target, song_id],
    )?;
    Ok(changed > 0)
}

/// Apply a merged `last_played` timestamp (epoch ms) from remote sync (#2801).
pub fn apply_synced_last_played(
    conn: &Connection,
    song_id: i64,
    played_at_ms: u64,
) -> Result<bool> {
    let played_at_secs = i64::try_from(played_at_ms / 1000).unwrap_or(i64::MAX);
    let changed = conn.execute(
        "UPDATE songs
         SET lastplayed = MAX(COALESCE(lastplayed, 0), ?1)
         WHERE id = ?2 AND COALESCE(lastplayed, 0) < ?1",
        params![played_at_secs, song_id],
    )?;
    Ok(changed > 0)
}

/// Insert an idempotent play-history entry from remote sync (#2801).
/// Never triggers Last.fm, ListenBrainz, or Subsonic scrobbling.
pub fn apply_synced_play_history(
    conn: &Connection,
    song_id: i64,
    played_at_ms: u64,
    duration_played_ms: Option<u64>,
) -> Result<bool> {
    let played_at_secs = i64::try_from(played_at_ms / 1000).unwrap_or(i64::MAX);
    let duration_secs = duration_played_ms
        .map(|ms| i64::try_from(ms / 1000).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM play_history WHERE song_id = ?1 AND played_at = ?2)",
        params![song_id, played_at_secs],
        |r| r.get(0),
    )?;
    if exists {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO play_history (context_type, song_id, playlist_id, played_at, duration_secs)
         VALUES ('song', ?1, NULL, ?2, ?3)",
        params![song_id, played_at_secs, duration_secs],
    )?;
    Ok(true)
}

/// Persist a rating for a song, returning the normalized value actually stored.
pub fn set_rating(conn: &Connection, song_id: i64, rating: f32) -> Result<f32> {
    let normalized = normalize_rating(rating);
    conn.execute(
        "UPDATE songs SET rating = ?1 WHERE id = ?2",
        params![normalized, song_id],
    )?;
    if let Some(sync_key) = crate::sync::resolve_song_sync_key(conn, song_id) {
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::SetSongRating {
                sync_key,
                rating: crate::sync::rating_to_u8(normalized),
            },
        );
    }
    Ok(normalized)
}

/// Persist a love/hate tri-state feedback value for a song:
/// `1` (Love), `0` (Neutral), `-1` (Hate).
pub fn set_loved(conn: &Connection, song_id: i64, loved: i32) -> Result<i32> {
    let normalized = normalize_loved(loved);
    conn.execute(
        "UPDATE songs SET loved = ?1 WHERE id = ?2",
        params![normalized, song_id],
    )?;
    Ok(normalized)
}

/// Clamp loved to tri-state values -1, 0, or 1.
pub fn normalize_loved(loved: i32) -> i32 {
    loved.clamp(-1, 1)
}

/// Build the `song-stats-changed` event payload carrying the song's current
/// stats so every open view can sync without refetching.
pub fn stats_payload(conn: &Connection, song_id: i64) -> serde_json::Value {
    let row = conn.query_row(
        "SELECT playcount, skipcount, lastplayed, rating, loved FROM songs WHERE id = ?1",
        params![song_id],
        |r| {
            Ok((
                r.get::<_, i32>(0)?,
                r.get::<_, i32>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, f32>(3)?,
                r.get::<_, i32>(4)?,
            ))
        },
    );
    match row {
        Ok((playcount, skipcount, lastplayed, rating, loved)) => serde_json::json!({
            "song_id": song_id,
            "playcount": playcount,
            "skipcount": skipcount,
            "lastplayed": lastplayed,
            "rating": rating,
            "loved": loved,
        }),
        Err(_) => serde_json::json!({ "song_id": song_id }),
    }
}

/// Negative values clear the rating; anything else snaps to half-star steps
/// within 0.5–5.0.
pub fn normalize_rating(rating: f32) -> f32 {
    if rating < 0.0 {
        return RATING_UNRATED;
    }
    let snapped = (rating * 2.0).round() / 2.0;
    snapped.clamp(0.5, 5.0)
}

/// Persist a rating for an album, keyed by its `album_key` (matching how
/// `CollectionScanner::get_albums` groups albums), returning the normalized
/// value actually stored. Independent of any song rating on that album.
pub fn set_album_rating(conn: &Connection, album: &str, rating: f32) -> Result<f32> {
    let normalized = normalize_rating(rating);
    let resolved_key: String = if album.contains(crate::album_key::COMPOSITE_KEY_SEPARATOR) {
        crate::album_key::fold_key(album)
    } else {
        let folded = crate::album_key::fold_key(album);
        let sep = crate::album_key::COMPOSITE_KEY_SEPARATOR.to_string();
        conn.query_row(
            "SELECT album_key FROM songs WHERE album_key = ?1 OR album_key LIKE '%' || ?2 || ?1 LIMIT 1",
            rusqlite::params![folded, sep],
            |r| r.get(0),
        )
        .unwrap_or(folded)
    };
    conn.execute(
        "INSERT INTO album_ratings (album_key, rating) VALUES (?1, ?2)
         ON CONFLICT(album_key) DO UPDATE SET rating = excluded.rating",
        params![resolved_key, normalized],
    )?;
    crate::sync::record_best_effort(
        conn,
        luminous_sync::LocalChange::SetAlbumRating {
            album_key: resolved_key,
            rating: crate::sync::rating_to_u8(normalized),
        },
    );
    Ok(normalized)
}

/// Look up an album's rating, defaulting to unrated when no row exists yet.
pub fn get_album_rating(conn: &Connection, album: &str) -> Result<f32> {
    let folded = crate::album_key::fold_key(album);
    let sep = crate::album_key::COMPOSITE_KEY_SEPARATOR.to_string();
    let rating = conn
        .query_row(
            "SELECT rating FROM album_ratings
             WHERE album_key = ?1 OR album_key LIKE '%' || ?2 || ?1
             ORDER BY CASE WHEN album_key = ?1 THEN 0 ELSE 1 END LIMIT 1",
            params![folded, sep],
            |r| r.get::<_, f32>(0),
        )
        .unwrap_or(RATING_UNRATED);
    Ok(rating)
}

/// Every current Personal Stats exclusion (#130), as `(entity_type,
/// entity_key)` pairs — loaded once by the frontend's exclusion store,
/// mirroring how `PinnedStore` preloads `get_pinned_items` rather than
/// checking pin state one item at a time.
pub fn get_stats_exclusions(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare("SELECT entity_type, entity_key FROM stats_exclusions")?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

/// Set or clear a Personal Stats exclusion (#130) for a song/album/artist/
/// genre, keyed the same way `stats_exclusions.entity_key` is queried in
/// `crate::stats_summary` (song id as text, an album's `album_key`, or the
/// raw artist/genre string).
pub fn set_stats_excluded(
    conn: &Connection,
    entity_type: &str,
    entity_key: &str,
    excluded: bool,
) -> Result<()> {
    let entity_key: std::borrow::Cow<str> = if entity_type == "album" {
        if entity_key.contains(crate::album_key::COMPOSITE_KEY_SEPARATOR) {
            crate::album_key::fold_key(entity_key).into()
        } else {
            let folded = crate::album_key::fold_key(entity_key);
            let sep = crate::album_key::COMPOSITE_KEY_SEPARATOR.to_string();
            conn.query_row(
                "SELECT album_key FROM songs WHERE album_key = ?1 OR album_key LIKE '%' || ?2 || ?1 LIMIT 1",
                rusqlite::params![folded, sep],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or(folded)
            .into()
        }
    } else {
        entity_key.into()
    };
    if excluded {
        conn.execute(
            "INSERT OR IGNORE INTO stats_exclusions (entity_type, entity_key) VALUES (?1, ?2)",
            params![entity_type, entity_key],
        )?;
    } else if entity_type == "artist" {
        // Clear every stored spelling that names this artist, including keys
        // saved before the effective-artist rule ("A; B" for artist "A").
        let target = artist_exclusion_key(&entity_key);
        let mut stmt =
            conn.prepare("SELECT entity_key FROM stats_exclusions WHERE entity_type = 'artist'")?;
        let stored: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for key in stored
            .into_iter()
            .filter(|k| artist_exclusion_key(k) == target)
        {
            conn.execute(
                "DELETE FROM stats_exclusions WHERE entity_type = 'artist' AND entity_key = ?1",
                params![key],
            )?;
        }
    } else {
        conn.execute(
            "DELETE FROM stats_exclusions WHERE entity_type = ?1 AND entity_key = ?2",
            params![entity_type, entity_key],
        )?;
    }
    if entity_type == "song" {
        if let Ok(song_id) = entity_key.parse::<i64>() {
            if let Some(sync_key) = crate::sync::resolve_song_sync_key(conn, song_id) {
                crate::sync::record_best_effort(
                    conn,
                    luminous_sync::LocalChange::SetStatsExclusion { sync_key, excluded },
                );
            }
        }
    }
    Ok(())
}

/// The effective-artist key a stored artist exclusion names, read the way
/// SQL reads it (`effective_artist_key(NULL, entity_key)`).
fn artist_exclusion_key(key: &str) -> Option<String> {
    crate::models::effective_artist_key(None, Some(key))
}

/// The Personal Stats exclusions (#130), normalised once so every reader that
/// drops excluded music (the mixes, Radio, Auto Continue, Discover, Stats' Top
/// Genres) agrees on what a key matches. Build it with [`Self::load`]; the
/// `excludes_*` checks take the song's own values and do the normalising.
#[derive(Debug, Default)]
pub struct StatsExclusions {
    songs: std::collections::HashSet<i64>,
    /// Composite `album_key`s, plus title-only keys for albums excluded before
    /// any library song carried them (see `set_stats_excluded`).
    albums: std::collections::HashSet<String>,
    /// Effective-artist keys (`models::effective_artist_key`).
    artists: std::collections::HashSet<String>,
    /// Lowercased genres with every alias spelling of each, so an excluded
    /// genre matches however a song spells it.
    genres: std::collections::HashSet<String>,
}

impl StatsExclusions {
    pub fn load(conn: &Connection, aliases: &crate::genre_aliases::GenreAliases) -> Result<Self> {
        Ok(Self::from_rows(get_stats_exclusions(conn)?, aliases))
    }

    /// Normalises `(entity_type, entity_key)` rows as stored in `stats_exclusions`.
    pub(crate) fn from_rows(
        rows: impl IntoIterator<Item = (String, String)>,
        aliases: &crate::genre_aliases::GenreAliases,
    ) -> Self {
        let mut ex = Self::default();
        let mut genres = std::collections::HashSet::new();
        for (kind, key) in rows {
            match kind.as_str() {
                "song" => ex.songs.extend(key.trim().parse::<i64>().ok()),
                "album" => {
                    ex.albums.insert(crate::album_key::fold_key(&key));
                }
                "artist" => ex.artists.extend(artist_exclusion_key(&key)),
                // A stored genre key may itself hold several values.
                "genre" => genres.extend(
                    crate::models::parse_multi_value(&key)
                        .into_iter()
                        .map(|g| g.to_lowercase()),
                ),
                _ => {}
            }
        }
        ex.genres = aliases.expand(&genres);
        ex
    }

    /// Adds song ids to exclude on top of the stored ones (e.g. the Queue's).
    pub fn add_songs(&mut self, ids: impl IntoIterator<Item = i64>) {
        self.songs.extend(ids);
    }

    pub fn excludes_song(&self, id: i64) -> bool {
        self.songs.contains(&id)
    }

    /// `album_key` is `songs.album_key` (composite `artist\u{1f}title`).
    pub fn excludes_album(&self, album_key: &str) -> bool {
        if album_key.is_empty() {
            return false;
        }
        let title = album_key
            .rsplit_once(crate::album_key::COMPOSITE_KEY_SEPARATOR)
            .map_or(album_key, |(_, title)| title);
        self.albums.contains(album_key) || self.albums.contains(title)
    }

    /// `artist` is the song's effective artist (`models::effective_artist_key`),
    /// in any case.
    pub fn excludes_artist(&self, artist: &str) -> bool {
        self.artists.contains(&artist.trim().to_lowercase())
    }

    /// True if any value of the raw, possibly multi-value `genre` field is
    /// excluded, under any alias spelling.
    pub fn excludes_genre_field(&self, genre: &str) -> bool {
        !self.genres.is_empty()
            && crate::models::parse_multi_value(genre)
                .iter()
                .any(|g| self.excludes_genre(g))
    }

    /// True if the single genre `genre`, in any case, is excluded.
    pub fn excludes_genre(&self, genre: &str) -> bool {
        self.genres.contains(&genre.trim().to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn test_db() -> (tempfile::TempDir, Database) {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_stats_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        (temp_dir, db)
    }

    fn insert_song(conn: &Connection, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO songs (path, title) VALUES (?1, ?2)",
            params![path, "Test Song"],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn stats_exclusions_match_aliases_multi_values_and_album_keys() {
        let (_dir, db) = test_db();
        let mut conn = db.pool.get().unwrap();
        crate::genre_aliases::set_alias(&mut conn, "Rock Music", "Rock").unwrap();
        for (kind, key) in [
            ("song", "7"),
            ("artist", "The Band"),
            ("genre", "Rock"),
            ("genre", "Emo; Screamo"),
            ("album", "the band\u{1f}first album"),
            ("album", "Loose Title"),
        ] {
            conn.execute(
                "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES (?1, ?2)",
                params![kind, key],
            )
            .unwrap();
        }
        let aliases = crate::genre_aliases::GenreAliases::load(&conn).unwrap();
        let ex = StatsExclusions::load(&conn, &aliases).unwrap();

        assert!(ex.excludes_song(7) && !ex.excludes_song(8));
        assert!(ex.excludes_artist("the band ") && !ex.excludes_artist("Band"));
        // An alias of an excluded genre, and each value of a multi-value key.
        assert!(ex.excludes_genre("ROCK MUSIC"));
        assert!(ex.excludes_genre_field("Pop; Screamo"));
        assert!(!ex.excludes_genre_field("Pop; Jazz"));
        // Composite keys match exactly; a title-only key matches any artist's.
        assert!(ex.excludes_album("the band\u{1f}first album"));
        assert!(!ex.excludes_album("other\u{1f}first album"));
        assert!(ex.excludes_album("anyone\u{1f}loose title"));
        assert!(!ex.excludes_album(""));
    }

    #[test]
    fn removing_an_artist_exclusion_clears_older_spellings_of_it() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        for key in ["The Band; Guest", "THE BAND", "Other"] {
            set_stats_excluded(&conn, "artist", key, true).unwrap();
        }
        set_stats_excluded(&conn, "artist", "the band", false).unwrap();
        let left: Vec<String> = get_stats_exclusions(&conn)
            .unwrap()
            .into_iter()
            .map(|(_, key)| key)
            .collect();
        assert_eq!(left, vec!["Other".to_string()]);
    }

    fn stats_row(conn: &Connection, id: i64) -> (i32, i32, Option<i64>, f32) {
        conn.query_row(
            "SELECT playcount, skipcount, lastplayed, rating FROM songs WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
    }

    #[test]
    fn test_record_play_increments_and_stamps() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/a.flac");

        record_play(&conn, id).unwrap();
        record_play(&conn, id).unwrap();

        let (playcount, skipcount, lastplayed, _) = stats_row(&conn, id);
        assert_eq!(playcount, 2);
        assert_eq!(skipcount, 0);
        assert!(lastplayed.is_some());
    }

    #[test]
    fn test_record_play_context_persists_by_type() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/context.flac");
        conn.execute(
            "INSERT INTO playlists (name) VALUES ('Test Playlist')",
            params![],
        )
        .unwrap();
        let playlist_id = conn.last_insert_rowid();

        record_play_context(&conn, &PlayContext::Song, id, 180).unwrap();
        record_play_context(
            &conn,
            &PlayContext::Album {
                album: "Test Album".into(),
                album_artist: Some("Test Artist".into()),
            },
            id,
            180,
        )
        .unwrap();
        record_play_context(&conn, &PlayContext::Playlist { playlist_id }, id, 180).unwrap();

        let rows: Vec<(String, Option<i64>)> = conn
            .prepare(
                "SELECT context_type, playlist_id FROM play_history WHERE song_id = ?1 ORDER BY id",
            )
            .unwrap()
            .query_map(params![id], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();

        assert_eq!(
            rows,
            vec![
                ("song".to_string(), None),
                ("album".to_string(), None),
                ("playlist".to_string(), Some(playlist_id)),
            ]
        );
    }

    #[test]
    fn test_record_play_context_persists_duration_secs() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/duration.flac");

        record_play_context(&conn, &PlayContext::Song, id, 245).unwrap();

        let duration: i64 = conn
            .query_row(
                "SELECT duration_secs FROM play_history WHERE song_id = ?1",
                params![id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(duration, 245);
    }

    #[test]
    fn test_record_skip_increments_only_skipcount() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/b.flac");

        record_skip(&conn, id).unwrap();

        let (playcount, skipcount, lastplayed, _) = stats_row(&conn, id);
        assert_eq!(playcount, 0);
        assert_eq!(skipcount, 1);
        assert!(lastplayed.is_none());
    }

    #[test]
    fn test_set_rating_persists_normalized_value() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/c.flac");

        let stored = set_rating(&conn, id, 3.3).unwrap();
        assert_eq!(stored, 3.5);
        let (_, _, _, rating) = stats_row(&conn, id);
        assert_eq!(rating, 3.5);

        let cleared = set_rating(&conn, id, -1.0).unwrap();
        assert_eq!(cleared, RATING_UNRATED);
        let (_, _, _, rating) = stats_row(&conn, id);
        assert_eq!(rating, RATING_UNRATED);
    }

    #[test]
    fn test_set_album_rating_persists_normalized_value_independent_of_songs() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/album_song.flac");
        set_rating(&conn, id, 2.0).unwrap();

        let stored = set_album_rating(&conn, "Test Album", 4.3).unwrap();
        assert_eq!(stored, 4.5);
        assert_eq!(get_album_rating(&conn, "Test Album").unwrap(), 4.5);

        // Song rating on an unrelated song is untouched by the album rating.
        let (_, _, _, song_rating) = stats_row(&conn, id);
        assert_eq!(song_rating, 2.0);

        let updated = set_album_rating(&conn, "Test Album", 1.0).unwrap();
        assert_eq!(updated, 1.0);
        assert_eq!(get_album_rating(&conn, "Test Album").unwrap(), 1.0);
    }

    #[test]
    fn test_get_album_rating_defaults_to_unrated() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        assert_eq!(
            get_album_rating(&conn, "Never Rated").unwrap(),
            RATING_UNRATED
        );
    }

    #[test]
    fn test_normalize_rating_snaps_and_clamps() {
        assert_eq!(normalize_rating(-0.5), RATING_UNRATED);
        assert_eq!(normalize_rating(0.0), 0.5);
        assert_eq!(normalize_rating(0.2), 0.5);
        assert_eq!(normalize_rating(2.75), 3.0);
        assert_eq!(normalize_rating(4.4), 4.5);
        assert_eq!(normalize_rating(5.0), 5.0);
        assert_eq!(normalize_rating(9.9), 5.0);
    }

    #[test]
    fn test_set_loved_persists_normalized_value_and_updates_payload() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/loved.flac");

        // Initially loved defaults to 0
        let payload = stats_payload(&conn, id);
        assert_eq!(payload["loved"], 0);

        // Set to 1 (Love)
        let stored = set_loved(&conn, id, 1).unwrap();
        assert_eq!(stored, 1);
        let payload = stats_payload(&conn, id);
        assert_eq!(payload["loved"], 1);

        // Set to -1 (Hate)
        let stored = set_loved(&conn, id, -1).unwrap();
        assert_eq!(stored, -1);
        let payload = stats_payload(&conn, id);
        assert_eq!(payload["loved"], -1);

        // Clear to 0 (Neutral)
        let stored = set_loved(&conn, id, 0).unwrap();
        assert_eq!(stored, 0);
        let payload = stats_payload(&conn, id);
        assert_eq!(payload["loved"], 0);

        // Out-of-bounds values are clamped
        assert_eq!(set_loved(&conn, id, 5).unwrap(), 1);
        assert_eq!(set_loved(&conn, id, -10).unwrap(), -1);
    }

    #[test]
    fn test_normalize_loved_clamps() {
        assert_eq!(normalize_loved(1), 1);
        assert_eq!(normalize_loved(0), 0);
        assert_eq!(normalize_loved(-1), -1);
        assert_eq!(normalize_loved(2), 1);
        assert_eq!(normalize_loved(-5), -1);
    }
}
