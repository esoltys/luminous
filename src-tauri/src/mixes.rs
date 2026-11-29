//! Computed mixes (#2295, #2296): Daily Mixes (genre-clustered around recent
//! top artists) plus On Repeat and Rewind (windowed play-count rankings),
//! computed on demand and cached in memory for 30 minutes.
//!
//! Nothing is written to `playlists`, so dynamic-playlist invariants and the
//! no-refill rule are unaffected. The pure core (`cluster_artists`,
//! `build_mixes_from_clusters`, `build_rotation_mixes`) is unit-testable
//! without SQLite; `MixCache` and `get_or_build_mixes` own caching and DB
//! edges.

use crate::models::{parse_multi_value, Song, LISTENED_SOURCES_SQL};
use crate::similar_artists::{self, ArtistSeed, SimilarArtistsCache};
use crate::song_mix::{self, MixOptions, Pool, Profile, Tuning};
use crate::stats_summary::{excluded_keys, SONG_EXCLUSION_FILTER};
use anyhow::Result;
use parking_lot::Mutex;
use rand::rngs::StdRng;
use rand::SeedableRng;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

const LOOKBACK_SECS: i64 = 90 * 24 * 60 * 60;
const ON_REPEAT_WINDOW_SECS: i64 = 30 * 24 * 60 * 60;
const REWIND_WINDOW_SECS: i64 = 365 * 24 * 60 * 60;
const MIN_ROTATION_PLAYS: u32 = 2;
const TOP_ARTISTS_LIMIT: usize = 30;
const MIN_CLUSTER_ARTISTS: usize = 2;
const MAX_SEED_ARTISTS_PER_MIX: usize = 4;
const MAX_MIXES: usize = 5;
const MIX_SONG_LIMIT: usize = 50;
const MIN_MIX_SONGS: usize = 10;
const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const TUNING: Tuning = Tuning { bpm_window: 15.0 };

/// Discriminator for computed mixes shown on Home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum MixKind {
    Daily { number: u8 },
    OnRepeat,
    Rewind,
}

/// Per-song play counts across the 30-day and 365-to-30-day windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SongWindowStats {
    pub song_id: i64,
    pub plays_30d: u32,
    pub plays_365_to_30d: u32,
    pub latest_played_at: i64,
}

/// A top artist from recent play history, ranked by play count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopArtist {
    pub artist_key: String,
    pub display_name: String,
}

/// A cluster of seed artists that form one Daily Mix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixCluster {
    pub genre: Option<String>,
    pub seed_artists: Vec<TopArtist>,
}

/// A generated mix held in memory.
#[derive(Debug, Clone)]
pub struct BuiltMix {
    pub key: String,
    pub kind: MixKind,
    pub seed_artists: Vec<String>,
    pub song_ids: Vec<i64>,
}

/// Summary returned to the frontend for the Mixes cards.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixSummary {
    pub key: String,
    pub kind: MixKind,
    pub seed_artists: Vec<String>,
    pub song_count: usize,
    pub cover_songs: Vec<Song>,
}

struct CachedMixes {
    day_number: i64,
    generated_at: Instant,
    mixes: Vec<BuiltMix>,
}

/// In-memory 30-minute cache for today's computed mixes.
#[derive(Default)]
pub struct MixCache {
    inner: Mutex<Option<CachedMixes>>,
}

impl MixCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the cached mixes (e.g. after library scan, play history clear, or stats exclusion edits).
    pub fn invalidate(&self) {
        *self.inner.lock() = None;
    }

    fn get_valid(&self, day_number: i64) -> Option<Vec<BuiltMix>> {
        let guard = self.inner.lock();
        let entry = guard.as_ref()?;
        if entry.day_number == day_number && entry.generated_at.elapsed() < CACHE_TTL {
            Some(entry.mixes.clone())
        } else {
            None
        }
    }

    fn set(&self, day_number: i64, mixes: Vec<BuiltMix>) {
        *self.inner.lock() = Some(CachedMixes {
            day_number,
            generated_at: Instant::now(),
            mixes,
        });
    }
}

/// Local calendar day number used to seed the daily RNG so mixes stay stable
/// all day and change at local midnight.
pub fn local_day_number(now: &jiff::ZonedDateTime) -> i64 {
    (now.date().year() as i64) * 366 + (now.date().day_of_year() as i64)
}

fn mix_rng_seed(day_number: i64, mix_id: u8) -> u64 {
    (day_number as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(mix_id as u64)
}

/// Clusters `top_artists` (ordered by rank, 0 = highest) by shared genre.
///
/// Each genre is weighted by `sum(1 / (rank + 1))` over the artists carrying
/// it. Walking genres from heaviest down, each genre with at least
/// `MIN_CLUSTER_ARTISTS` unassigned artists becomes a mix seeded by up to
/// `MAX_SEED_ARTISTS_PER_MIX` of them, stopping at `MAX_MIXES`. If nothing
/// clusters, falls back to one mix from the top 4 artists.
pub fn cluster_artists(
    top_artists: &[TopArtist],
    artist_genres: &HashMap<String, HashSet<String>>,
) -> Vec<MixCluster> {
    if top_artists.is_empty() {
        return Vec::new();
    }

    let mut genre_weights: HashMap<&str, f64> = HashMap::new();
    for (rank, artist) in top_artists.iter().enumerate() {
        let weight = 1.0 / (rank as f64 + 1.0);
        if let Some(genres) = artist_genres.get(&artist.artist_key) {
            for g in genres {
                *genre_weights.entry(g.as_str()).or_default() += weight;
            }
        }
    }

    let mut ranked_genres: Vec<(&str, f64)> = genre_weights.into_iter().collect();
    ranked_genres.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let mut assigned = vec![false; top_artists.len()];
    let mut clusters = Vec::new();

    for (genre, _) in ranked_genres {
        if clusters.len() >= MAX_MIXES {
            break;
        }
        let matching: Vec<usize> = top_artists
            .iter()
            .enumerate()
            .filter(|(idx, artist)| {
                !assigned[*idx]
                    && artist_genres
                        .get(&artist.artist_key)
                        .is_some_and(|gs| gs.contains(genre))
            })
            .map(|(idx, _)| idx)
            .collect();

        if matching.len() < MIN_CLUSTER_ARTISTS {
            continue;
        }

        let mut seeds = Vec::with_capacity(MAX_SEED_ARTISTS_PER_MIX);
        for idx in matching.into_iter().take(MAX_SEED_ARTISTS_PER_MIX) {
            assigned[idx] = true;
            seeds.push(top_artists[idx].clone());
        }
        clusters.push(MixCluster {
            genre: Some(genre.to_string()),
            seed_artists: seeds,
        });
    }

    if clusters.is_empty() {
        clusters.push(MixCluster {
            genre: None,
            seed_artists: top_artists
                .iter()
                .take(MAX_SEED_ARTISTS_PER_MIX)
                .cloned()
                .collect(),
        });
    }

    clusters
}

/// Derives each artist's canonicalised lowercased genres from the playable
/// library pool so clustering and `song_mix` share one genre view.
pub fn artist_genres_from_pool(pool: &Pool) -> HashMap<String, HashSet<String>> {
    let mut map: HashMap<String, HashSet<String>> = HashMap::new();
    for c in &pool.candidates {
        if c.genres.is_empty() {
            continue;
        }
        if let Some(key) = &c.artist_key {
            map.entry(key.clone())
                .or_default()
                .extend(c.genres.iter().cloned());
        }
        for a in &c.artists {
            map.entry(a.clone())
                .or_default()
                .extend(c.genres.iter().cloned());
        }
    }
    map
}

/// Picks up to `MIX_SONG_LIMIT` songs for a single [`MixCluster`] using
/// `song_mix::pick` with a deterministic `(day_number, mix_id)` RNG.
pub fn build_cluster_song_ids(
    cluster: &MixCluster,
    artist_genres: &HashMap<String, HashSet<String>>,
    pool: &Pool,
    similar_artists: Option<&HashMap<String, f64>>,
    day_number: i64,
    mix_id: u8,
    now: i64,
) -> Vec<i64> {
    let mut profile = Profile::default();
    for seed in &cluster.seed_artists {
        profile.add_artist(&seed.artist_key, pool);
        if cluster.genre.is_none() {
            if let Some(gs) = artist_genres.get(&seed.artist_key) {
                profile.add_genres(gs.iter().cloned());
            }
        }
    }
    if let Some(genre) = &cluster.genre {
        profile.add_genres(std::iter::once(genre.clone()));
    }
    if let Some(similar) = similar_artists.filter(|s| !s.is_empty()) {
        profile.set_similar_artists(similar.clone());
    }

    let opts = MixOptions {
        limit: MIX_SONG_LIMIT,
        lead_with_seed: false,
        now,
        after_artist: None,
        matched_only: true,
        tuning: &TUNING,
    };
    let mut rng = StdRng::seed_from_u64(mix_rng_seed(day_number, mix_id));
    song_mix::pick(&profile, pool, &opts, &mut rng)
}

/// Pure mix builder: picks up to 50 songs per cluster using `song_mix::pick`
/// with a deterministic `(day_number, mix_id)` RNG. Each cluster uses only its
/// own `similar` artists and its clustered genre (falling back to the seed
/// artists' genres only for unclustered fallback mixes). Mixes with fewer than
/// `MIN_MIX_SONGS` (10) are omitted.
pub fn build_mixes_from_clusters(
    clusters: &[MixCluster],
    artist_genres: &HashMap<String, HashSet<String>>,
    pool: &Pool,
    similar_per_cluster: &[HashMap<String, f64>],
    day_number: i64,
    now: i64,
) -> Vec<BuiltMix> {
    let mut mixes = Vec::new();

    for (idx, cluster) in clusters.iter().enumerate() {
        let next_id = (mixes.len() + 1) as u8;
        let song_ids = build_cluster_song_ids(
            cluster,
            artist_genres,
            pool,
            similar_per_cluster.get(idx),
            day_number,
            next_id,
            now,
        );
        if song_ids.len() >= MIN_MIX_SONGS {
            let seed_names = cluster
                .seed_artists
                .iter()
                .map(|s| s.display_name.clone())
                .collect();
            mixes.push(BuiltMix {
                key: format!("daily:{next_id}"),
                kind: MixKind::Daily { number: next_id },
                seed_artists: seed_names,
                song_ids,
            });
        }
    }

    mixes
}

/// Loads the top 30 playable artists by play count in the last 90 days,
/// respecting `stats_exclusions` and `LISTENED_SOURCES_SQL`.
pub fn load_top_artists_90d(conn: &Connection, now: i64) -> Result<Vec<TopArtist>> {
    let cutoff = now - LOOKBACK_SECS;
    let sql = format!(
        "SELECT COALESCE(NULLIF(s.album_artist, ''), s.artist, '') AS effective_artist,
                COUNT(*) AS play_count
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib})
           AND s.unavailable = 0
           AND COALESCE(NULLIF(s.album_artist, ''), s.artist, '') != ''
           AND NOT EXISTS (
               SELECT 1 FROM stats_exclusions se
               WHERE se.entity_type = 'artist'
                 AND se.entity_key = COALESCE(NULLIF(s.album_artist, ''), s.artist, '') COLLATE NOCASE
           )
         GROUP BY effective_artist COLLATE NOCASE
         ORDER BY play_count DESC, effective_artist COLLATE NOCASE ASC
         LIMIT ?2",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![cutoff, TOP_ARTISTS_LIMIT as i64], |row| {
            let display_name: String = row.get(0)?;
            let artist_key = display_name.trim().to_lowercase();
            Ok(TopArtist {
                artist_key,
                display_name,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

/// Loads the top 30 playable artists played during the given daypart `bucket`
/// (`"morning"`, `"afternoon"`, `"evening"`, `"latenight"`) over the last 90 days,
/// using `local_offset_secs` to map UTC `played_at` timestamps to local hours.
pub fn load_top_artists_for_daypart(
    conn: &Connection,
    now: i64,
    local_offset_secs: i64,
    bucket: &str,
) -> Result<Vec<TopArtist>> {
    let cutoff = now - LOOKBACK_SECS;
    let sql = format!(
        "SELECT COALESCE(NULLIF(s.album_artist, ''), s.artist, '') AS effective_artist,
                ph.played_at
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib})
           AND s.unavailable = 0
           AND COALESCE(NULLIF(s.album_artist, ''), s.artist, '') != ''
           AND NOT EXISTS (
               SELECT 1 FROM stats_exclusions se
               WHERE se.entity_type = 'artist'
                 AND se.entity_key = COALESCE(NULLIF(s.album_artist, ''), s.artist, '') COLLATE NOCASE
           )",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut counts: HashMap<String, (String, u32)> = HashMap::new();
    let rows = stmt.query_map(params![cutoff], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (display_name, played_at) = row?;
        let local_hour = ((played_at + local_offset_secs).rem_euclid(86_400) / 3600) as u32;
        if crate::playlist::daypart_bucket_for_hour(local_hour).0 != bucket {
            continue;
        }
        let artist_key = display_name.trim().to_lowercase();
        counts
            .entry(artist_key)
            .and_modify(|(_, count)| *count += 1)
            .or_insert((display_name, 1));
    }

    let mut ranked: Vec<(String, String, u32)> = counts
        .into_iter()
        .map(|(key, (display_name, count))| (key, display_name, count))
        .collect();
    ranked.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(TOP_ARTISTS_LIMIT);

    Ok(ranked
        .into_iter()
        .map(|(artist_key, display_name, _)| TopArtist {
            artist_key,
            display_name,
        })
        .collect())
}

/// Derives each artist's MusicBrainz artist ID from `pool.candidates` so we
/// don't re-query `songs` separately for `similar_artists` seeds.
fn artist_mbids_from_pool(pool: &Pool) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for c in &pool.candidates {
        if let (Some(key), Some(mbid)) = (&c.artist_key, &c.musicbrainz_artist_id) {
            out.entry(key.clone()).or_insert_with(|| mbid.clone());
        }
    }
    out
}

fn rank_window<F>(stats: &[SongWindowStats], count_for: F) -> Vec<i64>
where
    F: Fn(&SongWindowStats) -> Option<u32>,
{
    let mut ranked: Vec<(u32, i64, i64)> = stats
        .iter()
        .filter_map(|s| count_for(s).map(|count| (count, s.latest_played_at, s.song_id)))
        .collect();
    if ranked.len() < MIN_MIX_SONGS {
        return Vec::new();
    }
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    ranked
        .into_iter()
        .take(MIX_SONG_LIMIT)
        .map(|(_, _, song_id)| song_id)
        .collect()
}

/// Ranks On Repeat and Rewind song IDs from per-song window stats.
///
/// - **On Repeat**: `plays_30d >= 2`, ordered by `plays_30d DESC`, `latest_played_at DESC`, `song_id ASC`.
/// - **Rewind**: `plays_30d == 0 && plays_365_to_30d >= 2`, ordered by `plays_365_to_30d DESC`, `latest_played_at DESC`, `song_id ASC`.
///
/// Each mix is capped at `MIX_SONG_LIMIT` (50) and omitted (empty) below `MIN_MIX_SONGS` (10).
pub fn build_rotation_mixes(stats: &[SongWindowStats]) -> (Vec<i64>, Vec<i64>) {
    let on_repeat_ids = rank_window(stats, |s| {
        (s.plays_30d >= MIN_ROTATION_PLAYS).then_some(s.plays_30d)
    });
    let rewind_ids = rank_window(stats, |s| {
        (s.plays_30d == 0 && s.plays_365_to_30d >= MIN_ROTATION_PLAYS).then_some(s.plays_365_to_30d)
    });
    (on_repeat_ids, rewind_ids)
}

/// Loads per-song play counts for the last 30 days and the 365-to-30-day window
/// in a single grouped `play_history` query, respecting `stats_exclusions`
/// (`song`, `album`, `artist`, `genre`) and skipping unavailable/non-library songs.
pub fn load_song_window_stats(conn: &Connection, now: i64) -> Result<Vec<SongWindowStats>> {
    let cutoff_30d = now - ON_REPEAT_WINDOW_SECS;
    let cutoff_365d = now - REWIND_WINDOW_SECS;
    let excluded_genres = excluded_keys(conn, "genre")?;
    let sql = format!(
        "SELECT ph.song_id,
                SUM(CASE WHEN ph.played_at >= ?1 THEN 1 ELSE 0 END) AS plays_30d,
                SUM(CASE WHEN ph.played_at >= ?2 AND ph.played_at < ?1 THEN 1 ELSE 0 END) AS plays_365_to_30d,
                MAX(ph.played_at) AS latest_played_at,
                COALESCE(s.genre, '') AS genre
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?2
           AND s.source IN ({lib})
           AND s.unavailable = 0
           AND {excl}
         GROUP BY ph.song_id",
        lib = *LISTENED_SOURCES_SQL,
        excl = SONG_EXCLUSION_FILTER,
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![cutoff_30d, cutoff_365d], |row| {
            Ok((
                SongWindowStats {
                    song_id: row.get(0)?,
                    plays_30d: row.get::<_, i64>(1)?.max(0) as u32,
                    plays_365_to_30d: row.get::<_, i64>(2)?.max(0) as u32,
                    latest_played_at: row.get(3)?,
                },
                row.get::<_, String>(4)?,
            ))
        })?
        .filter_map(|r| r.ok())
        .filter(|(_, genre)| {
            excluded_genres.is_empty()
                || !parse_multi_value(genre)
                    .into_iter()
                    .any(|g| excluded_genres.contains(&g.to_lowercase()))
        })
        .map(|(stats, _)| stats)
        .collect();
    Ok(rows)
}

/// Returns today's computed mixes (On Repeat, Rewind, and Daily Mixes) from the
/// 30-minute cache or computes them on demand.
pub async fn get_or_build_mixes(
    db: &Arc<crate::db::Database>,
    cache: &Arc<MixCache>,
    similar_cache: &Arc<SimilarArtistsCache>,
) -> Result<Vec<BuiltMix>, String> {
    let local_now = crate::clock::local_now();
    let day_number = local_day_number(&local_now);
    if let Some(cached) = cache.get_valid(day_number) {
        return Ok(cached);
    }

    let now = crate::clock::unix_now();
    let (window_stats, top_artists, pool) = crate::db::run_blocking(db, move |conn| {
        let stats = load_song_window_stats(conn, now)?;
        let top = load_top_artists_90d(conn, now)?;
        let pool = Pool::load(conn)?;
        Ok((stats, top, pool))
    })
    .await
    .map_err(|e| e.to_string())?;

    let (on_repeat_ids, rewind_ids) = build_rotation_mixes(&window_stats);

    let mut built = Vec::new();
    if !on_repeat_ids.is_empty() {
        built.push(BuiltMix {
            key: "on_repeat".to_string(),
            kind: MixKind::OnRepeat,
            seed_artists: Vec::new(),
            song_ids: on_repeat_ids,
        });
    }
    if !rewind_ids.is_empty() {
        built.push(BuiltMix {
            key: "rewind".to_string(),
            kind: MixKind::Rewind,
            seed_artists: Vec::new(),
            song_ids: rewind_ids,
        });
    }

    if !top_artists.is_empty() {
        let artist_genres = artist_genres_from_pool(&pool);
        let clusters = cluster_artists(&top_artists, &artist_genres);
        let mbids = artist_mbids_from_pool(&pool);

        let mut similar_per_cluster = Vec::with_capacity(clusters.len());
        for cluster in &clusters {
            let seeds: Vec<ArtistSeed> = cluster
                .seed_artists
                .iter()
                .take(similar_artists::MAX_SEED_ARTISTS)
                .map(|a| ArtistSeed {
                    artist_key: a.artist_key.clone(),
                    musicbrainz_artist_id: mbids.get(&a.artist_key).cloned(),
                })
                .collect();
            similar_per_cluster
                .push(similar_artists::resolve_for_seeds(db, similar_cache, seeds).await);
        }

        built.extend(build_mixes_from_clusters(
            &clusters,
            &artist_genres,
            &pool,
            &similar_per_cluster,
            day_number,
            now,
        ));
    }

    cache.set(day_number, built.clone());
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song_mix::Candidate;

    fn artist(name: &str) -> TopArtist {
        TopArtist {
            artist_key: name.to_lowercase(),
            display_name: name.to_string(),
        }
    }

    fn song_cand(id: i64, artist_name: &str, genres: &[&str]) -> Candidate {
        Candidate {
            id,
            title: Some(format!("Song {id}")),
            artists: vec![artist_name.to_lowercase()],
            artist_key: Some(artist_name.to_lowercase()),
            album: Some(format!("Album {id}")),
            genres: genres.iter().map(|g| g.to_lowercase()).collect(),
            decade: Some(2020),
            bpm: Some(120.0),
            rating: -1.0,
            loved: 0,
            lastplayed: None,
            musicbrainz_artist_id: None,
        }
    }

    #[test]
    fn clusters_by_weighted_genre_and_caps_at_four_seeds() {
        let top = vec![
            artist("A1"),
            artist("A2"),
            artist("A3"),
            artist("A4"),
            artist("A5"),
            artist("B1"),
            artist("B2"),
        ];
        let mut genres = HashMap::new();
        for a in ["a1", "a2", "a3", "a4", "a5"] {
            genres.insert(a.to_string(), HashSet::from(["rock".to_string()]));
        }
        for b in ["b1", "b2"] {
            genres.insert(b.to_string(), HashSet::from(["jazz".to_string()]));
        }

        let clusters = cluster_artists(&top, &genres);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].genre.as_deref(), Some("rock"));
        assert_eq!(clusters[0].seed_artists.len(), 4);
        assert_eq!(clusters[1].genre.as_deref(), Some("jazz"));
        assert_eq!(clusters[1].seed_artists.len(), 2);
    }

    #[test]
    fn falls_back_to_top_four_when_nothing_clusters() {
        let top = vec![
            artist("Solo1"),
            artist("Solo2"),
            artist("Solo3"),
            artist("Solo4"),
            artist("Solo5"),
        ];
        let mut genres = HashMap::new();
        genres.insert("solo1".to_string(), HashSet::from(["g1".to_string()]));
        genres.insert("solo2".to_string(), HashSet::from(["g2".to_string()]));
        genres.insert("solo3".to_string(), HashSet::from(["g3".to_string()]));

        let clusters = cluster_artists(&top, &genres);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].genre, None);
        assert_eq!(clusters[0].seed_artists.len(), 4);
        assert_eq!(clusters[0].seed_artists[0].display_name, "Solo1");
    }

    #[test]
    fn build_daily_mixes_is_deterministic_per_day_and_filters_under_ten_songs() {
        let top = vec![
            artist("Alpha"),
            artist("Beta"),
            artist("Tiny1"),
            artist("Tiny2"),
        ];
        let mut candidates = Vec::new();
        for i in 1..=12 {
            candidates.push(song_cand(i, "Alpha", &["Indie"]));
        }
        for i in 13..=24 {
            candidates.push(song_cand(i, "Beta", &["Indie"]));
        }
        // Only 4 songs for Ambient -> below 10-song minimum, should be omitted.
        for i in 25..=26 {
            candidates.push(song_cand(i, "Tiny1", &["Ambient"]));
        }
        for i in 27..=28 {
            candidates.push(song_cand(i, "Tiny2", &["Ambient"]));
        }

        let pool = Pool {
            candidates,
            ..Default::default()
        };
        let artist_genres = artist_genres_from_pool(&pool);
        let clusters = cluster_artists(&top, &artist_genres);

        let day1_a =
            build_mixes_from_clusters(&clusters, &artist_genres, &pool, &[], 100, 1_700_000_000);
        let day1_b =
            build_mixes_from_clusters(&clusters, &artist_genres, &pool, &[], 100, 1_700_000_000);
        let day2 =
            build_mixes_from_clusters(&clusters, &artist_genres, &pool, &[], 101, 1_700_086_400);

        assert_eq!(day1_a.len(), 1);
        assert_eq!(day1_a[0].key, "daily:1");
        assert_eq!(day1_a[0].kind, MixKind::Daily { number: 1 });
        assert_eq!(day1_a[0].song_ids, day1_b[0].song_ids);
        assert!(day1_a[0].song_ids.len() >= MIN_MIX_SONGS);
        assert_ne!(day1_a[0].song_ids, day2[0].song_ids);
    }

    #[test]
    fn cache_respects_day_and_invalidation() {
        let cache = MixCache::new();
        cache.set(10, vec![]);
        assert!(cache.get_valid(10).is_some());
        assert!(cache.get_valid(11).is_none());
        cache.invalidate();
        assert!(cache.get_valid(10).is_none());
    }

    #[test]
    fn build_rotation_mixes_ranks_filters_and_caps() {
        let mut stats = Vec::new();
        // 12 songs with >=2 plays in 30d (should appear in On Repeat, not Rewind)
        for i in 1..=12 {
            stats.push(SongWindowStats {
                song_id: i,
                plays_30d: (i as u32) + 1, // 2..=13
                plays_365_to_30d: 10,      // even with prior plays, 30d > 0 excludes from Rewind
                latest_played_at: 1000 + i,
            });
        }
        // Single-play in 30d -> excluded from both
        stats.push(SongWindowStats {
            song_id: 999,
            plays_30d: 1,
            plays_365_to_30d: 5,
            latest_played_at: 2000,
        });
        // 55 songs with 0 plays in 30d and >=2 plays in 365-to-30d -> Rewind capped at 50
        for i in 100..155 {
            stats.push(SongWindowStats {
                song_id: i,
                plays_30d: 0,
                plays_365_to_30d: (i as u32) - 98, // 2..=56
                latest_played_at: 500 + i,
            });
        }

        let (on_repeat, rewind) = build_rotation_mixes(&stats);
        assert_eq!(on_repeat.len(), 12);
        assert_eq!(on_repeat[0], 12); // highest plays_30d (13)
        assert_eq!(on_repeat[11], 1); // lowest plays_30d (2)
        assert!(!on_repeat.contains(&999));

        assert_eq!(rewind.len(), MIX_SONG_LIMIT);
        assert_eq!(rewind[0], 154); // highest plays_365_to_30d (56)
        assert!(!rewind.contains(&1)); // played in last 30d
    }

    #[test]
    fn build_rotation_mixes_omits_below_ten_songs() {
        let stats: Vec<SongWindowStats> = (1..=9)
            .map(|id| SongWindowStats {
                song_id: id,
                plays_30d: 3,
                plays_365_to_30d: 0,
                latest_played_at: 1000,
            })
            .collect();
        let (on_repeat, rewind) = build_rotation_mixes(&stats);
        assert!(on_repeat.is_empty());
        assert!(rewind.is_empty());
    }

    #[test]
    fn load_song_window_stats_respects_windows_exclusions_and_availability() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = crate::db::Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let now = 1_800_000_000_i64;
        let in_30d = now - 5 * 86_400;
        let in_year = now - 60 * 86_400;
        let too_old = now - 400 * 86_400;

        for (id, artist, album, genre, unavail) in [
            (1, "KeepArtist", "KeepAlbum", "Rock", 0),
            (2, "ExclArtist", "KeepAlbum2", "Rock", 0),
            (3, "KeepArtist3", "KeepAlbum3", "ExcludedGenre", 0),
            (4, "KeepArtist4", "KeepAlbum4", "Rock", 1),
        ] {
            conn.execute(
                "INSERT INTO songs (id, path, title, artist, album, album_key, genre, source, unavailable)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
                params![id, format!("/music/{id}.flac"), format!("T{id}"), artist, album, album.to_lowercase(), genre, unavail],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('artist', 'exclartist'), ('genre', 'excludedgenre')",
            [],
        )
        .unwrap();

        // Song 1: 2 plays in 30d, 1 play in 365-to-30d, 1 play > 365d (ignored)
        for ts in [in_30d, in_30d - 10, in_year, too_old] {
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', 1, ?1)",
                params![ts],
            )
            .unwrap();
        }
        // Songs 2, 3, 4: played in 30d, but excluded or unavailable
        for id in [2_i64, 3, 4] {
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, ?2)",
                params![id, in_30d],
            )
            .unwrap();
        }

        let rows = load_song_window_stats(&conn, now).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].song_id, 1);
        assert_eq!(rows[0].plays_30d, 2);
        assert_eq!(rows[0].plays_365_to_30d, 1);
        assert_eq!(rows[0].latest_played_at, in_30d);
    }
}
