//! Personal Stats aggregation (#130) — range-filtered Top 10 artists/albums/
//! songs/genres and listening-clock timestamps, computed live from
//! `play_history` + `songs`. Deliberately does **not** touch
//! `album_chart_history` (the Home "Top Albums" weekly chart's snapshot
//! table, #662) — that table only tracks the top 10 albums per week, so
//! summing across weeks would silently undercount anything that never
//! cracked a weekly top 10. See issue #130's comment thread.
//!
//! Counts everything listened to, including files opened from outside the
//! library (`LISTENED_SOURCES_SQL`, #1842).

use crate::models::{ListenEvent, StatsSummary, StatsTopItem, LISTENED_SOURCES_SQL};
use anyhow::Result;
use rusqlite::{params, Connection};

/// A Personal Stats time window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsRange {
    SevenDays,
    TwentyEightDays,
    OneYear,
}

impl StatsRange {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "7d" => Some(Self::SevenDays),
            "28d" => Some(Self::TwentyEightDays),
            "1y" => Some(Self::OneYear),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SevenDays => "7d",
            Self::TwentyEightDays => "28d",
            Self::OneYear => "1y",
        }
    }

    fn days(&self) -> i64 {
        match self {
            Self::SevenDays => 7,
            Self::TwentyEightDays => 28,
            Self::OneYear => 365,
        }
    }
}

const SECONDS_PER_DAY: i64 = 86_400;

/// Start of a rolling range ending `now` — plain `now - N*86400` arithmetic,
/// no calendar alignment needed (unlike the Monday-aligned weekly chart in
/// `weekly_chart::chart_week`). Split out with an explicit `now`
/// so tests can drive it deterministically.
pub fn range_start_unix(range: StatsRange, now: i64) -> i64 {
    now - range.days() * SECONDS_PER_DAY
}

const TOP_N: i64 = 10;

/// Condition on a `stats_exclusions se` row: it excludes song `s`'s artist.
/// Both sides go through `effective_artist_key` (`models::register_sql_functions`),
/// so a stored key from before that rule ("A; B") still matches its first artist.
macro_rules! artist_excluded_sql {
    () => {
        "(se.entity_type = 'artist'
          AND effective_artist_key(NULL, se.entity_key) = effective_artist_key(s.album_artist, s.artist))"
    };
}

/// SQL fragment excluding plays of songs that are flagged directly, or whose
/// album or artist is flagged in `stats_exclusions`.
pub(crate) const SONG_EXCLUSION_FILTER: &str = concat!(
    "NOT EXISTS (
    SELECT 1 FROM stats_exclusions se
    WHERE (se.entity_type = 'song' AND se.entity_key = CAST(s.id AS TEXT))
       OR (se.entity_type = 'album' AND s.album_key IS NOT NULL AND s.album_key != '' AND se.entity_key = s.album_key)
       OR ",
    artist_excluded_sql!(),
    ")"
);

/// SQL fragment excluding songs whose effective artist
/// (`models::effective_artist_key`) is flagged in `stats_exclusions`.
pub(crate) const ARTIST_EXCLUSION_FILTER: &str = concat!(
    "NOT EXISTS (SELECT 1 FROM stats_exclusions se WHERE ",
    artist_excluded_sql!(),
    ")"
);

/// Build a full Personal Stats summary for `range`, excluding any song,
/// album, artist, or genre flagged in `stats_exclusions`.
pub fn get_summary(conn: &Connection, range: StatsRange) -> Result<StatsSummary> {
    get_summary_at(conn, range, crate::clock::unix_now())
}

fn get_summary_at(conn: &Connection, range: StatsRange, now: i64) -> Result<StatsSummary> {
    let range_start = range_start_unix(range, now);
    Ok(StatsSummary {
        range: range.as_str().to_string(),
        top_songs: top_songs(conn, range_start)?,
        top_albums: top_albums(conn, range_start)?,
        top_artists: top_artists(conn, range_start)?,
        top_genres: top_genres(conn, range_start)?,
        play_timestamps: play_timestamps(conn, range_start)?,
        total_minutes: total_minutes(conn, range_start)?,
    })
}

pub fn top_songs(conn: &Connection, range_start: i64) -> Result<Vec<StatsTopItem>> {
    top_songs_with_limit(conn, range_start, TOP_N)
}

pub fn top_songs_with_limit(
    conn: &Connection,
    range_start: i64,
    limit: i64,
) -> Result<Vec<StatsTopItem>> {
    let sql = format!(
        "SELECT s.id, s.title, s.artist, COUNT(*) AS play_count, s.album,
                COALESCE(SUM(COALESCE(NULLIF(ph.duration_secs, 0), s.length_nanosec / 1000000000, 0)), 0) AS total_secs,
                s.art_embedded, s.art_automatic, s.art_manual, s.year, s.rating, s.loved
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND {SONG_EXCLUSION_FILTER}
         GROUP BY s.id
         ORDER BY total_secs DESC, play_count DESC, s.title COLLATE NOCASE ASC
         LIMIT ?2",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![range_start, limit], |row| {
            let song_id: i64 = row.get(0)?;
            let total_secs: i64 = row.get(5)?;
            Ok(StatsTopItem {
                key: song_id.to_string(),
                label: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                secondary: row.get(2)?,
                play_count: row.get(3)?,
                minutes: total_secs / 60,
                excluded: false,
                album: row.get(4)?,
                song_id: Some(song_id),
                sample_song_id: None,
                art_embedded: row.get::<_, bool>(6)?,
                art_automatic: row.get(7)?,
                art_manual: row.get(8)?,
                year: row.get(9)?,
                originalyear: None,
                rating: row
                    .get::<_, Option<f32>>(10)?
                    .unwrap_or(crate::stats::RATING_UNRATED),
                loved: row.get(11)?,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

/// Top albums aggregated by total listening time (#951) across all tracks belonging
/// to that album in the given range.
pub fn top_albums(conn: &Connection, range_start: i64) -> Result<Vec<StatsTopItem>> {
    top_albums_with_limit(conn, range_start, TOP_N)
}

pub fn top_albums_with_limit(
    conn: &Connection,
    range_start: i64,
    limit: i64,
) -> Result<Vec<StatsTopItem>> {
    let sql = format!(
        "SELECT {display},
                MIN(COALESCE(NULLIF(s.album_artist, ''), s.artist, '')),
                COUNT(*) AS play_count,
                COALESCE(SUM(COALESCE(NULLIF(ph.duration_secs, 0), s.length_nanosec / 1000000000, 0)), 0) AS total_secs,
                (
                    SELECT s_sample.id
                    FROM songs s_sample
                    WHERE s_sample.album_key = s.album_key
                      AND s_sample.source IN ({lib}) AND s_sample.unavailable = 0
                    ORDER BY (s_sample.art_manual IS NOT NULL OR s_sample.art_automatic IS NOT NULL OR s_sample.art_embedded = 1) DESC,
                             s_sample.disc ASC, s_sample.track ASC, s_sample.id ASC
                    LIMIT 1
                ) AS sample_song_id,
                (
                    SELECT s_sample.art_embedded
                    FROM songs s_sample
                    WHERE s_sample.album_key = s.album_key
                      AND s_sample.source IN ({lib}) AND s_sample.unavailable = 0
                    ORDER BY (s_sample.art_manual IS NOT NULL OR s_sample.art_automatic IS NOT NULL OR s_sample.art_embedded = 1) DESC,
                             s_sample.disc ASC, s_sample.track ASC, s_sample.id ASC
                    LIMIT 1
                ) AS art_embedded,
                (
                    SELECT s_sample.art_automatic
                    FROM songs s_sample
                    WHERE s_sample.album_key = s.album_key
                      AND s_sample.source IN ({lib}) AND s_sample.unavailable = 0
                    ORDER BY (s_sample.art_manual IS NOT NULL OR s_sample.art_automatic IS NOT NULL OR s_sample.art_embedded = 1) DESC,
                             s_sample.disc ASC, s_sample.track ASC, s_sample.id ASC
                    LIMIT 1
                ) AS art_automatic,
                (
                    SELECT s_sample.art_manual
                    FROM songs s_sample
                    WHERE s_sample.album_key = s.album_key
                      AND s_sample.source IN ({lib}) AND s_sample.unavailable = 0
                    ORDER BY (s_sample.art_manual IS NOT NULL OR s_sample.art_automatic IS NOT NULL OR s_sample.art_embedded = 1) DESC,
                             s_sample.disc ASC, s_sample.track ASC, s_sample.id ASC
                    LIMIT 1
                ) AS art_manual,
                MIN(NULLIF(s.year, 0)) AS year,
                MIN(NULLIF(s.originalyear, 0)) AS originalyear
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND s.album_key IS NOT NULL AND s.album_key != ''
           AND NOT EXISTS (
               SELECT 1 FROM stats_exclusions se
               WHERE (se.entity_type = 'album' AND se.entity_key = s.album_key)
                  OR {artist_excluded}
           )
         GROUP BY s.album_key
         ORDER BY total_secs DESC, play_count DESC, s.album_key ASC
         LIMIT ?2",
        lib = *LISTENED_SOURCES_SQL,
        display = crate::album_key::album_display_sql("s.album_key"),
        artist_excluded = artist_excluded_sql!(),
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows: Vec<StatsTopItem> = stmt
        .query_map(params![range_start, limit], |row| {
            let album_name: String = row.get(0)?;
            let total_secs: i64 = row.get(3)?;
            Ok(StatsTopItem {
                key: album_name.clone(),
                label: album_name,
                secondary: row.get(1)?,
                play_count: row.get(2)?,
                minutes: total_secs / 60,
                excluded: false,
                album: None,
                song_id: None,
                sample_song_id: row.get(4)?,
                art_embedded: row.get::<_, Option<bool>>(5)?.unwrap_or(false),
                art_automatic: row.get(6)?,
                art_manual: row.get(7)?,
                year: row.get(8)?,
                originalyear: row.get(9)?,
                rating: crate::stats::RATING_UNRATED,
                loved: None,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    for item in &mut rows {
        item.rating =
            crate::stats::get_album_rating(conn, &item.key).unwrap_or(crate::stats::RATING_UNRATED);
    }

    Ok(rows)
}

fn top_artists(conn: &Connection, range_start: i64) -> Result<Vec<StatsTopItem>> {
    let sql = format!(
        "SELECT MIN(effective_artist_name(s.album_artist, s.artist)) AS display_name,
                COUNT(*) AS play_count,
                COALESCE(SUM(COALESCE(NULLIF(ph.duration_secs, 0), s.length_nanosec / 1000000000, 0)), 0) AS total_secs,
                effective_artist_key(s.album_artist, s.artist) AS artist_key
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND artist_key IS NOT NULL
           AND {ARTIST_EXCLUSION_FILTER}
         GROUP BY artist_key
         ORDER BY total_secs DESC, play_count DESC, artist_key ASC
         LIMIT ?2",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![range_start, TOP_N], |row| {
            let total_secs: i64 = row.get(2)?;
            Ok(StatsTopItem::new(
                row.get(0)?,
                row.get(0)?,
                None,
                row.get(1)?,
                total_secs / 60,
                None,
            ))
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

#[derive(Clone)]
struct GenreArt {
    sample_song_id: i64,
    art_embedded: bool,
    art_automatic: Option<String>,
    art_manual: Option<String>,
}

#[derive(Default)]
struct PlayTally {
    play_count: i64,
    total_secs: i64,
}

fn cmp_tally_desc(a: (&str, &PlayTally), b: (&str, &PlayTally)) -> std::cmp::Ordering {
    b.1.total_secs
        .cmp(&a.1.total_secs)
        .then_with(|| b.1.play_count.cmp(&a.1.play_count))
        .then_with(|| a.0.cmp(b.0))
}

/// Picks a genre's representative cover art: its highest-ranked album with art
/// not already claimed by a higher-ranked genre, falling back to its #1 album
/// with art and finally to its top-listened song with art (for albumless singles).
fn pick_genre_art(
    albums: std::collections::HashMap<String, PlayTally>,
    songs_with_art: std::collections::HashMap<i64, (PlayTally, GenreArt)>,
    album_art_stmt: &mut rusqlite::Statement<'_>,
    album_art_cache: &mut std::collections::HashMap<String, Option<GenreArt>>,
    claimed_albums: &mut std::collections::HashSet<String>,
) -> Option<GenreArt> {
    let mut albums_ranked: Vec<(String, PlayTally)> = albums.into_iter().collect();
    albums_ranked.sort_by(|a, b| cmp_tally_desc((&a.0, &a.1), (&b.0, &b.1)));

    let mut first_with_art: Option<GenreArt> = None;
    for (album_key, _) in albums_ranked {
        let art = album_art_cache
            .entry(album_key.clone())
            .or_insert_with(|| {
                album_art_stmt
                    .query_row(params![&album_key], |row| {
                        Ok(GenreArt {
                            sample_song_id: row.get(0)?,
                            art_embedded: row.get(1)?,
                            art_automatic: row.get(2)?,
                            art_manual: row.get(3)?,
                        })
                    })
                    .ok()
            })
            .clone();
        if let Some(art) = art {
            if first_with_art.is_none() {
                first_with_art = Some(art.clone());
            }
            if claimed_albums.insert(album_key) {
                return Some(art);
            }
        }
    }

    first_with_art.or_else(|| {
        songs_with_art
            .into_iter()
            .max_by(|(id_a, (ta, _)), (id_b, (tb, _))| {
                ta.total_secs
                    .cmp(&tb.total_secs)
                    .then_with(|| ta.play_count.cmp(&tb.play_count))
                    .then_with(|| id_b.cmp(id_a))
            })
            .map(|(_, (_, art))| art)
    })
}

/// `songs.genre` is a `; `-delimited multi-value string (see
/// `crate::models::parse_multi_value`/`crate::tags::TagManager`), so genre
/// counting can't be a plain SQL `GROUP BY` — each play's duration is attributed
/// to every genre tag on its song, then summed and ranked by listening time in Rust (#951).
///
/// Each ranked genre also carries artwork (`sample_song_id` + `art_*`) from its
/// top-listened album in range so Stats share cards can render a Top Genres cover
/// mosaic (#2550).
fn top_genres(conn: &Connection, range_start: i64) -> Result<Vec<StatsTopItem>> {
    use std::collections::{HashMap, HashSet};

    let sql = format!(
        "SELECT s.genre,
                COALESCE(NULLIF(ph.duration_secs, 0), s.length_nanosec / 1000000000, 0) AS duration_secs,
                s.album_key,
                s.id,
                s.art_embedded,
                s.art_automatic,
                s.art_manual
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND s.genre IS NOT NULL AND s.genre != ''
           AND {SONG_EXCLUSION_FILTER}",
        lib = *LISTENED_SOURCES_SQL
    );
    struct GenrePlayRow {
        genre: String,
        duration_secs: i64,
        album_key: Option<String>,
        song_id: i64,
        art_embedded: bool,
        art_automatic: Option<String>,
        art_manual: Option<String>,
    }
    let mut stmt = conn.prepare(&sql)?;
    let genre_rows: Vec<GenrePlayRow> = stmt
        .query_map(params![range_start], |row| {
            Ok(GenrePlayRow {
                genre: row.get(0)?,
                duration_secs: row.get(1)?,
                album_key: row.get(2)?,
                song_id: row.get(3)?,
                art_embedded: row.get(4)?,
                art_automatic: row.get(5)?,
                art_manual: row.get(6)?,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    let aliases = crate::genre_aliases::GenreAliases::load(conn)?;
    let exclusions = crate::stats::StatsExclusions::load(conn, &aliases)?;

    #[derive(Default)]
    struct GenreAccumulator {
        tally: PlayTally,
        albums: HashMap<String, PlayTally>,
        songs_with_art: HashMap<i64, (PlayTally, GenreArt)>,
    }

    let mut counts: HashMap<String, GenreAccumulator> = HashMap::new();
    for row in genre_rows {
        let has_art = row.art_manual.is_some() || row.art_automatic.is_some() || row.art_embedded;
        let album_key = row.album_key.filter(|k| !k.is_empty());
        for genre in aliases.canonical_genres(&row.genre) {
            if exclusions.excludes_genre(&genre) {
                continue;
            }
            let entry = counts.entry(genre).or_default();
            entry.tally.play_count += 1;
            entry.tally.total_secs += row.duration_secs;
            if let Some(ref key) = album_key {
                let album_entry = entry.albums.entry(key.clone()).or_default();
                album_entry.play_count += 1;
                album_entry.total_secs += row.duration_secs;
            }
            if has_art {
                let song_entry = entry.songs_with_art.entry(row.song_id).or_insert_with(|| {
                    (
                        PlayTally::default(),
                        GenreArt {
                            sample_song_id: row.song_id,
                            art_embedded: row.art_embedded,
                            art_automatic: row.art_automatic.clone(),
                            art_manual: row.art_manual.clone(),
                        },
                    )
                });
                song_entry.0.play_count += 1;
                song_entry.0.total_secs += row.duration_secs;
            }
        }
    }

    let mut ranked: Vec<(String, GenreAccumulator)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| cmp_tally_desc((&a.0, &a.1.tally), (&b.0, &b.1.tally)));
    ranked.truncate(TOP_N as usize);

    // Resolve each ranked genre's representative album cover across any track of its
    // top-listened album (matching top_albums_with_limit's track-art lookup).
    let album_art_sql = format!(
        "SELECT s.id, s.art_embedded, s.art_automatic, s.art_manual
         FROM songs s
         WHERE s.album_key = ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND (s.art_manual IS NOT NULL OR s.art_automatic IS NOT NULL OR s.art_embedded = 1)
         ORDER BY s.disc ASC, s.track ASC, s.id ASC
         LIMIT 1",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut album_art_stmt = conn.prepare(&album_art_sql)?;
    let mut album_art_cache: HashMap<String, Option<GenreArt>> = HashMap::new();
    let mut claimed_albums: HashSet<String> = HashSet::new();

    Ok(ranked
        .into_iter()
        .map(|(genre, acc)| {
            let chosen_art = pick_genre_art(
                acc.albums,
                acc.songs_with_art,
                &mut album_art_stmt,
                &mut album_art_cache,
                &mut claimed_albums,
            );

            let mut item = StatsTopItem::new(
                genre.clone(),
                genre,
                None,
                acc.tally.play_count,
                acc.tally.total_secs / 60,
                None,
            );
            if let Some(art) = chosen_art {
                item.sample_song_id = Some(art.sample_song_id);
                item.art_embedded = art.art_embedded;
                item.art_automatic = art.art_automatic;
                item.art_manual = art.art_manual;
            }
            item
        })
        .collect())
}

/// Raw `played_at` timestamps for every non-excluded, in-range play, for the
/// frontend to bucket into a local-time listening clock. Bucketing happens
/// client-side (`new Date(ts * 1000).getHours()`) rather than via a
/// server-side UTC-offset param — simpler, no DST logic, and immune to
/// stale-offset bugs if the user's timezone changes between listen-time and
/// view-time.
fn play_timestamps(conn: &Connection, range_start: i64) -> Result<Vec<i64>> {
    let sql = format!(
        "SELECT ph.played_at
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND {SONG_EXCLUSION_FILTER}",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![range_start], |row| row.get(0))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

/// Total minutes listened across every in-range, non-excluded play — same
/// exclusion/library filtering as `play_timestamps`, rounded down to whole
/// minutes.
fn total_minutes(conn: &Connection, range_start: i64) -> Result<i64> {
    let sql = format!(
        "SELECT COALESCE(SUM(COALESCE(NULLIF(ph.duration_secs, 0), s.length_nanosec / 1000000000, 0)), 0)
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND {SONG_EXCLUSION_FILTER}",
        lib = *LISTENED_SOURCES_SQL
    );
    let total_secs: i64 = conn.query_row(&sql, params![range_start], |row| row.get(0))?;
    Ok(total_secs / 60)
}

/// Raw `(played_at, duration_secs)` pairs for every non-excluded play since
/// `since_unix`, for the daily listening heatmap (#890) to bucket into local
/// calendar days and sum minutes played client-side — same rationale as
/// `play_timestamps` above (no server-side UTC-offset day math).
pub fn listening_activity(conn: &Connection, since_unix: i64) -> Result<Vec<ListenEvent>> {
    let sql = format!(
        "SELECT ph.played_at, COALESCE(NULLIF(ph.duration_secs, 0), s.length_nanosec / 1000000000, 0)
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib}) AND s.unavailable = 0
           AND {SONG_EXCLUSION_FILTER}",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![since_unix], |row| {
            Ok(ListenEvent {
                played_at: row.get(0)?,
                duration_secs: row.get(1)?,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn test_db() -> (tempfile::TempDir, Database) {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_stats_summary_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        (temp_dir, db)
    }

    fn insert_song(
        conn: &Connection,
        path: &str,
        title: &str,
        artist: &str,
        album: &str,
        genre: &str,
    ) -> i64 {
        conn.execute(
            "INSERT INTO songs (path, title, artist, album, album_key, genre, source, unavailable)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 0)",
            params![
                path,
                title,
                artist,
                album,
                crate::album_key::album_key(album),
                genre
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn insert_play(conn: &Connection, song_id: i64, played_at: i64) {
        insert_play_with_duration(conn, song_id, played_at, 0);
    }

    fn insert_play_with_duration(
        conn: &Connection,
        song_id: i64,
        played_at: i64,
        duration_secs: i64,
    ) {
        conn.execute(
            "INSERT INTO play_history (context_type, song_id, played_at, duration_secs) VALUES ('song', ?1, ?2, ?3)",
            params![song_id, played_at, duration_secs],
        )
        .unwrap();
    }

    #[test]
    fn test_range_start_unix() {
        let now = 1_700_000_000;
        assert_eq!(
            range_start_unix(StatsRange::SevenDays, now),
            now - 7 * SECONDS_PER_DAY
        );
        assert_eq!(
            range_start_unix(StatsRange::TwentyEightDays, now),
            now - 28 * SECONDS_PER_DAY
        );
        assert_eq!(
            range_start_unix(StatsRange::OneYear, now),
            now - 365 * SECONDS_PER_DAY
        );
    }

    #[test]
    fn test_stats_range_parse() {
        assert_eq!(StatsRange::parse("7d"), Some(StatsRange::SevenDays));
        assert_eq!(StatsRange::parse("28d"), Some(StatsRange::TwentyEightDays));
        assert_eq!(StatsRange::parse("1y"), Some(StatsRange::OneYear));
        assert_eq!(StatsRange::parse("bogus"), None);
    }

    #[test]
    fn test_top_songs_excludes_out_of_range_and_flagged_songs() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let in_range = insert_song(&conn, "/a.flac", "In Range", "Artist A", "Album A", "Rock");
        let out_of_range = insert_song(&conn, "/b.flac", "Out", "Artist B", "Album B", "Pop");
        let excluded = insert_song(&conn, "/c.flac", "Excluded", "Artist C", "Album C", "Jazz");

        insert_play(&conn, in_range, range_start + 10);
        insert_play(&conn, out_of_range, range_start - 10);
        insert_play(&conn, excluded, range_start + 10);
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('song', ?1)",
            params![excluded.to_string()],
        )
        .unwrap();

        let songs = top_songs(&conn, range_start).unwrap();
        let labels: Vec<&str> = songs.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["In Range"]);
    }

    #[test]
    fn test_top_albums_sums_album_plays_and_minutes() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        // Track 1 played 5x (120s each = 600s), track 2 played 1x (60s).
        // Total plays = 6, total minutes = 660 / 60 = 11.
        let t1 = insert_song(&conn, "/t1.flac", "T1", "Artist", "Album", "Rock");
        let t2 = insert_song(&conn, "/t2.flac", "T2", "Artist", "Album", "Rock");
        for _ in 0..5 {
            insert_play_with_duration(&conn, t1, range_start + 10, 120);
        }
        insert_play_with_duration(&conn, t2, range_start + 10, 60);

        let albums = top_albums(&conn, range_start).unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].play_count, 6);
        assert_eq!(albums[0].minutes, 11);
    }

    #[test]
    fn test_top_artists_ranks_by_duration() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        // Artist A: 1 play of 600s (10 min).
        // Artist B: 3 plays of 60s (3 min total).
        let s_a = insert_song(&conn, "/a.flac", "Song A", "Artist A", "Album A", "Rock");
        let s_b = insert_song(&conn, "/b.flac", "Song B", "Artist B", "Album B", "Pop");

        insert_play_with_duration(&conn, s_a, range_start + 10, 600);
        for _ in 0..3 {
            insert_play_with_duration(&conn, s_b, range_start + 10, 60);
        }

        let artists = top_artists(&conn, range_start).unwrap();
        assert_eq!(artists.len(), 2);
        assert_eq!(artists[0].label, "Artist A");
        assert_eq!(artists[0].minutes, 10);
        assert_eq!(artists[0].play_count, 1);

        assert_eq!(artists[1].label, "Artist B");
        assert_eq!(artists[1].minutes, 3);
        assert_eq!(artists[1].play_count, 3);
    }

    #[test]
    fn test_top_albums_ranks_by_duration() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        // Album A: 1 play of 600s (10 min).
        // Album B: 4 plays of 60s (4 min total).
        let s_a = insert_song(&conn, "/a.flac", "Song A", "Artist A", "Album A", "Rock");
        let s_b = insert_song(&conn, "/b.flac", "Song B", "Artist B", "Album B", "Pop");

        insert_play_with_duration(&conn, s_a, range_start + 10, 600);
        for _ in 0..4 {
            insert_play_with_duration(&conn, s_b, range_start + 10, 60);
        }

        let albums = top_albums(&conn, range_start).unwrap();
        assert_eq!(albums.len(), 2);
        assert_eq!(albums[0].label, "Album A");
        assert_eq!(albums[0].minutes, 10);
        assert_eq!(albums[0].play_count, 1);

        assert_eq!(albums[1].label, "Album B");
        assert_eq!(albums[1].minutes, 4);
        assert_eq!(albums[1].play_count, 4);
    }

    #[test]
    fn test_top_genres_ranks_by_duration() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        // Genre Rock: 1 play of 600s (10 min).
        // Genre Pop: 3 plays of 60s (3 min total).
        let s_rock = insert_song(&conn, "/rock.flac", "Rock Song", "Artist", "Album", "Rock");
        let s_pop = insert_song(&conn, "/pop.flac", "Pop Song", "Artist", "Album", "Pop");

        insert_play_with_duration(&conn, s_rock, range_start + 10, 600);
        for _ in 0..3 {
            insert_play_with_duration(&conn, s_pop, range_start + 10, 60);
        }

        let genres = top_genres(&conn, range_start).unwrap();
        assert_eq!(genres.len(), 2);
        assert_eq!(genres[0].label, "Rock");
        assert_eq!(genres[0].minutes, 10);
        assert_eq!(genres[0].play_count, 1);

        assert_eq!(genres[1].label, "Pop");
        assert_eq!(genres[1].minutes, 3);
        assert_eq!(genres[1].play_count, 3);
    }

    #[test]
    fn test_top_songs_ranks_by_duration() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        // Song A: 1 play of 600s (10 min).
        // Song B: 4 plays of 60s (4 min total).
        let s_a = insert_song(&conn, "/a.flac", "Song A", "Artist A", "Album A", "Rock");
        let s_b = insert_song(&conn, "/b.flac", "Song B", "Artist B", "Album B", "Pop");

        insert_play_with_duration(&conn, s_a, range_start + 10, 600);
        for _ in 0..4 {
            insert_play_with_duration(&conn, s_b, range_start + 10, 60);
        }

        let songs = top_songs(&conn, range_start).unwrap();
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].label, "Song A");
        assert_eq!(songs[0].minutes, 10);
        assert_eq!(songs[0].play_count, 1);

        assert_eq!(songs[1].label, "Song B");
        assert_eq!(songs[1].minutes, 4);
        assert_eq!(songs[1].play_count, 4);
    }

    #[test]
    fn test_top_genres_splits_multi_value_and_respects_exclusions() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let song = insert_song(
            &conn,
            "/multi.flac",
            "Multi",
            "Artist",
            "Album",
            "Metal; Symphonic Metal",
        );
        insert_play(&conn, song, range_start + 10);
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('genre', 'symphonic metal')",
            params![],
        )
        .unwrap();

        let genres = top_genres(&conn, range_start).unwrap();
        let labels: Vec<&str> = genres.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(labels, vec!["Metal"]);
    }

    #[test]
    fn test_listening_activity_excludes_out_of_range_and_flagged_songs() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let in_range = insert_song(&conn, "/d.flac", "In Range", "Artist D", "Album D", "Rock");
        let out_of_range = insert_song(&conn, "/e.flac", "Out", "Artist E", "Album E", "Pop");
        let excluded = insert_song(&conn, "/f.flac", "Excluded", "Artist F", "Album F", "Jazz");

        insert_play_with_duration(&conn, in_range, range_start + 10, 200);
        insert_play_with_duration(&conn, out_of_range, range_start - 10, 200);
        insert_play_with_duration(&conn, excluded, range_start + 10, 200);
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('song', ?1)",
            params![excluded.to_string()],
        )
        .unwrap();

        let events = listening_activity(&conn, range_start).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].played_at, range_start + 10);
        assert_eq!(events[0].duration_secs, 200);
    }

    #[test]
    fn test_get_summary_at_returns_all_sections() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let song = insert_song(&conn, "/s.flac", "Song", "Artist", "Album", "Rock");
        insert_play_with_duration(&conn, song, range_start + 10, 180);

        let summary = get_summary_at(&conn, StatsRange::SevenDays, now).unwrap();
        assert_eq!(summary.range, "7d");
        assert_eq!(summary.top_songs.len(), 1);
        assert_eq!(summary.top_albums.len(), 1);
        assert_eq!(summary.top_artists.len(), 1);
        assert_eq!(summary.top_genres.len(), 1);
        assert_eq!(summary.play_timestamps, vec![range_start + 10]);
        assert_eq!(summary.total_minutes, 3);
    }

    #[test]
    fn test_total_minutes_excludes_out_of_range_and_flagged_songs() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let in_range = insert_song(&conn, "/g.flac", "In Range", "Artist G", "Album G", "Rock");
        let out_of_range = insert_song(&conn, "/h.flac", "Out", "Artist H", "Album H", "Pop");
        let excluded = insert_song(&conn, "/i.flac", "Excluded", "Artist I", "Album I", "Jazz");

        insert_play_with_duration(&conn, in_range, range_start + 10, 120);
        insert_play_with_duration(&conn, out_of_range, range_start - 10, 600);
        insert_play_with_duration(&conn, excluded, range_start + 10, 600);
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('song', ?1)",
            params![excluded.to_string()],
        )
        .unwrap();

        assert_eq!(total_minutes(&conn, range_start).unwrap(), 2);
    }

    #[test]
    fn test_top_albums_and_songs_populate_art_and_ratings() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let song_id = insert_song(
            &conn,
            "/art.flac",
            "Art Song",
            "Art Artist",
            "Art Album",
            "Rock",
        );
        conn.execute(
            "UPDATE songs SET art_embedded = 1, art_manual = 'cover.jpg', year = 2024, originalyear = 1999, rating = 4.5 WHERE id = ?1",
            params![song_id],
        ).unwrap();
        crate::stats::set_album_rating(&conn, "Art Album", 5.0).unwrap();

        insert_play_with_duration(&conn, song_id, range_start + 10, 180);

        let songs = top_songs(&conn, range_start).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].song_id, Some(song_id));
        assert!(songs[0].art_embedded);
        assert_eq!(songs[0].art_manual.as_deref(), Some("cover.jpg"));
        assert_eq!(songs[0].year, Some(2024));
        assert_eq!(songs[0].rating, 4.5);

        let albums = top_albums(&conn, range_start).unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].sample_song_id, Some(song_id));
        assert!(albums[0].art_embedded);
        assert_eq!(albums[0].art_manual.as_deref(), Some("cover.jpg"));
        assert_eq!(albums[0].year, Some(2024));
        assert_eq!(albums[0].originalyear, Some(1999));
        assert_eq!(albums[0].rating, 5.0);
    }

    #[test]
    fn test_top_songs_and_total_minutes_exclude_songs_from_excluded_albums_and_artists() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let s_normal = insert_song(
            &conn,
            "/normal.flac",
            "Normal",
            "Normal Artist",
            "Normal Album",
            "Rock",
        );
        let s_album_ex = insert_song(
            &conn,
            "/album_ex.flac",
            "Track Ex",
            "Artist",
            "Excluded Album",
            "Rock",
        );
        let s_artist_ex = insert_song(
            &conn,
            "/artist_ex.flac",
            "Artist Ex",
            "Excluded Artist",
            "Some Album",
            "Rock",
        );

        insert_play_with_duration(&conn, s_normal, range_start + 10, 100);
        insert_play_with_duration(&conn, s_album_ex, range_start + 10, 200);
        insert_play_with_duration(&conn, s_artist_ex, range_start + 10, 300);

        crate::stats::set_stats_excluded(&conn, "album", "Excluded Album", true).unwrap();
        crate::stats::set_stats_excluded(&conn, "artist", "Excluded Artist", true).unwrap();

        let songs = top_songs(&conn, range_start).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].label, "Normal");

        assert_eq!(total_minutes(&conn, range_start).unwrap(), 1);

        let albums = top_albums(&conn, range_start).unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].label, "Normal Album");
    }

    #[test]
    fn top_artists_count_a_multi_artist_song_under_its_first_artist() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        let solo = insert_song(&conn, "/a.flac", "Solo", "Artist A", "One", "Rock");
        let duet = insert_song(
            &conn,
            "/b.flac",
            "Duet",
            "artist a; Artist B",
            "Two",
            "Rock",
        );
        let other = insert_song(
            &conn,
            "/c.flac",
            "Other",
            "Artist C; Artist A",
            "Three",
            "Rock",
        );
        for id in [solo, duet, other] {
            insert_play(&conn, id, range_start + 10);
        }

        let artists = top_artists(&conn, range_start).unwrap();
        let ranked: Vec<(&str, i64)> = artists
            .iter()
            .map(|a| (a.label.as_str(), a.play_count))
            .collect();
        assert_eq!(ranked, vec![("Artist A", 2), ("Artist C", 1)]);

        // An exclusion saved before this rule, as the whole field, still
        // names the first artist.
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('artist', 'Artist C; Artist A')",
            [],
        )
        .unwrap();
        let artists = top_artists(&conn, range_start).unwrap();
        let labels: Vec<&str> = artists.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, vec!["Artist A"]);
    }

    #[test]
    fn test_top_genres_resolves_top_album_art_with_fallback_and_dedup() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let now = 1_700_000_000;
        let range_start = range_start_unix(StatsRange::SevenDays, now);

        // Rock's top album ("NoArt Rock") has no artwork; its #2 album ("Rock Art")
        // has art on another track (track 1), even though track 2 was played.
        let rock_no_art = insert_song(&conn, "/r0.flac", "NoArt", "A", "NoArt Rock", "Rock");
        let rock_art_t1 = insert_song(&conn, "/r1.flac", "R1", "A", "Rock Art", "Rock");
        let rock_art_t2 = insert_song(&conn, "/r2.flac", "R2", "A", "Rock Art", "Rock");
        conn.execute(
            "UPDATE songs SET disc = 1, track = 1, art_manual = 'rock_art.jpg' WHERE id = ?1",
            params![rock_art_t1],
        )
        .unwrap();
        conn.execute(
            "UPDATE songs SET disc = 1, track = 2 WHERE id = ?1",
            params![rock_art_t2],
        )
        .unwrap();

        // Crossover album ("Rock Art") is #1 in Pop, while Pop also has its own
        // album ("Pop Second") with art.
        let pop_shared = insert_song(&conn, "/p1.flac", "P1", "B", "Rock Art", "Pop");
        conn.execute(
            "UPDATE songs SET disc = 1, track = 3, art_manual = 'rock_art.jpg' WHERE id = ?1",
            params![pop_shared],
        )
        .unwrap();
        let pop_second = insert_song(&conn, "/p2.flac", "P2", "B", "Pop Second", "Pop");
        conn.execute(
            "UPDATE songs SET art_automatic = 'pop_second.jpg' WHERE id = ?1",
            params![pop_second],
        )
        .unwrap();

        // Jazz only has an albumless single with embedded art.
        let jazz_single = insert_song(&conn, "/j1.flac", "J1", "C", "", "Jazz");
        conn.execute(
            "UPDATE songs SET art_embedded = 1 WHERE id = ?1",
            params![jazz_single],
        )
        .unwrap();

        insert_play_with_duration(&conn, rock_no_art, range_start + 10, 500);
        insert_play_with_duration(&conn, rock_art_t2, range_start + 20, 400);
        insert_play_with_duration(&conn, pop_shared, range_start + 30, 300);
        insert_play_with_duration(&conn, pop_second, range_start + 40, 200);
        insert_play_with_duration(&conn, jazz_single, range_start + 50, 100);

        let genres = top_genres(&conn, range_start).unwrap();
        assert_eq!(genres.len(), 3);

        // Rock (#1): skips "NoArt Rock" and picks "Rock Art" via track 1.
        assert_eq!(genres[0].label, "Rock");
        assert_eq!(genres[0].sample_song_id, Some(rock_art_t1));
        assert_eq!(genres[0].art_manual.as_deref(), Some("rock_art.jpg"));

        // Pop (#2): "Rock Art" is already claimed by Rock, so Pop gets "Pop Second".
        assert_eq!(genres[1].label, "Pop");
        assert_eq!(genres[1].sample_song_id, Some(pop_second));
        assert_eq!(genres[1].art_automatic.as_deref(), Some("pop_second.jpg"));

        // Jazz (#3): falls back to the albumless single's embedded art.
        assert_eq!(genres[2].label, "Jazz");
        assert_eq!(genres[2].sample_song_id, Some(jazz_single));
        assert!(genres[2].art_embedded);
    }
}
