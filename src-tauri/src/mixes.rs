//! Daily Mixes (#2295): genre-clustered mixes around the user's recent top
//! artists, computed on demand and cached in memory for 30 minutes.
//!
//! Nothing is written to `playlists`, so dynamic-playlist invariants and the
//! no-refill rule are unaffected. The pure core (`cluster_artists`,
//! `build_daily_mixes`) is unit-testable without SQLite; `DailyMixCache` and
//! `load_or_generate` own the caching and DB/network edges.

use crate::models::{Song, LISTENED_SOURCES_SQL};
use crate::similar_artists::{self, ArtistSeed, SimilarArtistsCache};
use crate::song_mix::{self, MixOptions, Pool, Profile, Tuning};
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
const TOP_ARTISTS_LIMIT: usize = 30;
const MIN_CLUSTER_ARTISTS: usize = 2;
const MAX_SEED_ARTISTS_PER_MIX: usize = 4;
const MAX_MIXES: usize = 6;
const MIX_SONG_LIMIT: usize = 50;
const MIN_MIX_SONGS: usize = 10;
const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const TUNING: Tuning = Tuning { bpm_window: 15.0 };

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

/// A generated Daily Mix held in memory.
#[derive(Debug, Clone)]
pub struct BuiltMix {
    pub id: u8,
    pub seed_artists: Vec<String>,
    pub song_ids: Vec<i64>,
}

/// Summary returned to the frontend for the Daily Mixes cards.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyMixSummary {
    pub id: u8,
    pub seed_artists: Vec<String>,
    pub song_count: usize,
    pub cover_songs: Vec<Song>,
}

struct CachedDailyMixes {
    day_number: i64,
    generated_at: Instant,
    mixes: Vec<BuiltMix>,
}

/// In-memory 30-minute cache for today's computed Daily Mixes.
#[derive(Default)]
pub struct DailyMixCache {
    inner: Mutex<Option<CachedDailyMixes>>,
}

impl DailyMixCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the cached mixes (e.g. after library scan or stats exclusion edits).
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
        *self.inner.lock() = Some(CachedDailyMixes {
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
        let mut profile = Profile::default();
        let mut seed_names = Vec::with_capacity(cluster.seed_artists.len());
        for seed in &cluster.seed_artists {
            profile.add_artist(&seed.artist_key, pool);
            if cluster.genre.is_none() {
                if let Some(gs) = artist_genres.get(&seed.artist_key) {
                    profile.add_genres(gs.iter().cloned());
                }
            }
            seed_names.push(seed.display_name.clone());
        }
        if let Some(genre) = &cluster.genre {
            profile.add_genres(std::iter::once(genre.clone()));
        }
        if let Some(similar) = similar_per_cluster.get(idx).filter(|s| !s.is_empty()) {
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
        let mut rng = StdRng::seed_from_u64(mix_rng_seed(day_number, next_id));
        let song_ids = song_mix::pick(&profile, pool, &opts, &mut rng);
        if song_ids.len() >= MIN_MIX_SONGS {
            mixes.push(BuiltMix {
                id: next_id,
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

/// Returns today's Daily Mixes from the 30-minute cache or computes them on demand.
pub async fn get_or_build_mixes(
    db: &Arc<crate::db::Database>,
    cache: &Arc<DailyMixCache>,
    similar_cache: &Arc<SimilarArtistsCache>,
) -> Result<Vec<BuiltMix>, String> {
    let local_now = crate::clock::local_now();
    let day_number = local_day_number(&local_now);
    if let Some(cached) = cache.get_valid(day_number) {
        return Ok(cached);
    }

    let now = crate::clock::unix_now();
    let (top_artists, pool) = crate::db::run_blocking(db, move |conn| {
        let top = load_top_artists_90d(conn, now)?;
        let pool = Pool::load(conn)?;
        Ok((top, pool))
    })
    .await
    .map_err(|e| e.to_string())?;

    if top_artists.is_empty() {
        cache.set(day_number, Vec::new());
        return Ok(Vec::new());
    }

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

    let built = build_mixes_from_clusters(
        &clusters,
        &artist_genres,
        &pool,
        &similar_per_cluster,
        day_number,
        now,
    );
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
        assert_eq!(day1_a[0].id, 1);
        assert_eq!(day1_a[0].song_ids, day1_b[0].song_ids);
        assert!(day1_a[0].song_ids.len() >= MIN_MIX_SONGS);
        assert_ne!(day1_a[0].song_ids, day2[0].song_ids);
    }

    #[test]
    fn cache_respects_day_and_invalidation() {
        let cache = DailyMixCache::new();
        cache.set(10, vec![]);
        assert!(cache.get_valid(10).is_some());
        assert!(cache.get_valid(11).is_none());
        cache.invalidate();
        assert!(cache.get_valid(10).is_none());
    }
}
