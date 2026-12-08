//! Multi-seed ListenBrainz similar-artist lookup and session cache (#2289).
//!
//! Resolves up to [`MAX_SEED_ARTISTS`] unique seed artists to MusicBrainz IDs,
//! fetches ListenBrainz Labs similar-artist scores in parallel for cache misses
//! (within a 5 s timeout per request, bounded to [`MAX_CONCURRENT_REQUESTS`]
//! in-flight requests on a shared HTTP client), caches per-MBID responses for
//! the session, and merges results by keeping the highest `match` per artist.
//!
//! Callers (`radio.rs`, `continue_mix.rs`) pass seed artists and receive a
//! merged `HashMap<String, f64>` ready for `song_mix::Profile::set_similar_artists`.
//! Offline mode, missing MBIDs, and network/parse failures all resolve to an
//! empty map so callers fall back to local heuristics without error handling.

use crate::db::Database;
use parking_lot::Mutex;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

/// Maximum number of distinct seed artists queried per mix generation.
pub const MAX_SEED_ARTISTS: usize = 3;

/// Maximum simultaneous in-flight ListenBrainz Labs requests across all callers.
const MAX_CONCURRENT_REQUESTS: usize = 4;

const LISTENBRAINZ_TIMEOUT: Duration = Duration::from_millis(5000);

/// Seed artist identity extracted from a song or artist name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistSeed {
    pub artist_key: String,
    pub musicbrainz_artist_id: Option<String>,
}

/// How long a failed lookup is remembered before ListenBrainz is asked again.
const FAILED_LOOKUP_RETRY: Duration = Duration::from_secs(5 * 60);

#[derive(Debug)]
struct CachedLookup {
    /// `None` for a failed lookup.
    answer: Option<HashMap<String, f64>>,
    at: Instant,
}

/// Session cache for ListenBrainz similar-artist lookups, keyed by lowercased
/// artist MBID. Empty answers are kept so artists without ListenBrainz data
/// are not re-queried on every Auto Continue top-up. Failures are kept only
/// for [`FAILED_LOOKUP_RETRY`], so an outage neither stalls every lookup nor
/// outlasts itself.
///
/// Reuses a single HTTP connection pool and bounds simultaneous in-flight
/// requests across all callers so multi-cluster lookups (such as Daily Mixes)
/// do not open an unbounded burst of cold connections to ListenBrainz Labs.
#[derive(Debug)]
pub struct SimilarArtistsCache {
    entries: Mutex<HashMap<String, CachedLookup>>,
    client: OnceLock<Option<reqwest::Client>>,
    semaphore: Arc<Semaphore>,
}

impl Default for SimilarArtistsCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SimilarArtistsCache {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            client: OnceLock::new(),
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS)),
        }
    }

    fn http_client(&self) -> Option<reqwest::Client> {
        self.client
            .get_or_init(|| {
                reqwest::Client::builder()
                    .timeout(LISTENBRAINZ_TIMEOUT)
                    .user_agent(concat!("LuminousMusicPlayer/", env!("CARGO_PKG_VERSION")))
                    .build()
                    .map_err(|e| log::warn!("Failed to build ListenBrainz HTTP client: {e}"))
                    .ok()
            })
            .clone()
    }

    /// `None` means ask ListenBrainz; `Some(None)` is a failure too recent to
    /// retry.
    fn get(&self, mbid: &str, now: Instant) -> Option<Option<HashMap<String, f64>>> {
        let entries = self.entries.lock();
        let entry = entries.get(mbid)?;
        if entry.answer.is_none() && now >= entry.at + FAILED_LOOKUP_RETRY {
            return None;
        }
        Some(entry.answer.clone())
    }

    /// `answer` is `None` when the lookup failed.
    fn insert(&self, mbid: String, answer: Option<HashMap<String, f64>>, now: Instant) {
        self.entries
            .lock()
            .insert(mbid, CachedLookup { answer, at: now });
    }
}

/// Resolves an artist's MusicBrainz ID from a song tag candidate first, then
/// `artist_profiles.musicbrainz_artist_id` (case-insensitive).
fn resolve_artist_mbid(
    conn: &Connection,
    artist: &str,
    candidate_mbid: Option<&str>,
) -> Option<String> {
    if let Some(mbid) = candidate_mbid {
        let trimmed = mbid.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_lowercase());
        }
    }
    let trimmed_artist = artist.trim();
    if trimmed_artist.is_empty() {
        return None;
    }
    let profile_mbid: Option<String> = conn
        .query_row(
            "SELECT musicbrainz_artist_id FROM artist_profiles WHERE artist_key = ?1 COLLATE NOCASE",
            params![trimmed_artist],
            |r| r.get(0),
        )
        .ok()
        .flatten();
    profile_mbid
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
}

/// Fetches similar artists for one MBID from ListenBrainz Labs with a 5 s
/// timeout. `None` means the lookup failed; callers proceed with local
/// heuristics.
async fn fetch_listenbrainz_similar_artists(
    client: reqwest::Client,
    artist_mbid: String,
) -> Option<HashMap<String, f64>> {
    let hits = match luminous_remote::listenbrainz_labs::fetch_similar_artists(
        &client,
        &artist_mbid,
    )
    .await
    {
        Ok(hits) => hits,
        Err(e) => {
            log::warn!("Similar artists lookup for {artist_mbid}: {e}");
            return None;
        }
    };

    let mut map = HashMap::new();
    for hit in hits {
        let name = hit.name.trim().to_lowercase();
        if !name.is_empty() {
            map.entry(name)
                .and_modify(|v: &mut f64| *v = v.max(hit.score))
                .or_insert(hit.score);
        }
        if let Some(mbid) = hit.artist_mbid {
            let m = mbid.trim().to_lowercase();
            if !m.is_empty() {
                map.entry(m)
                    .and_modify(|v: &mut f64| *v = v.max(hit.score))
                    .or_insert(hit.score);
            }
        }
    }
    Some(map)
}

/// Merges per-seed similar-artist maps, keeping the highest `match` score for
/// each similar artist key.
fn merge_similar_artists(
    maps: impl IntoIterator<Item = HashMap<String, f64>>,
) -> HashMap<String, f64> {
    let mut merged = HashMap::new();
    for map in maps {
        for (key, score) in map {
            merged
                .entry(key)
                .and_modify(|v: &mut f64| *v = v.max(score))
                .or_insert(score);
        }
    }
    merged
}

/// Deduplicates MBIDs (preserving order), caps at [`MAX_SEED_ARTISTS`], serves
/// cache hits from `cache`, fetches misses in parallel via `fetch`, caches the
/// results, and merges all maps by max score.
async fn resolve_for_mbids_with<F, Fut>(
    cache: &SimilarArtistsCache,
    mbids: Vec<String>,
    now: Instant,
    fetch: F,
) -> Option<HashMap<String, f64>>
where
    F: Fn(String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Option<HashMap<String, f64>>> + Send + 'static,
{
    let mut seen = HashSet::new();
    let mut unique_mbids = Vec::with_capacity(MAX_SEED_ARTISTS);
    for raw in mbids {
        let norm = raw.trim().to_lowercase();
        if norm.is_empty() || !seen.insert(norm.clone()) {
            continue;
        }
        unique_mbids.push(norm);
        if unique_mbids.len() >= MAX_SEED_ARTISTS {
            break;
        }
    }

    if unique_mbids.is_empty() {
        return Some(HashMap::new());
    }

    let mut maps = Vec::with_capacity(unique_mbids.len());
    let mut misses = Vec::new();
    for mbid in unique_mbids {
        if let Some(cached) = cache.get(&mbid, now) {
            maps.extend(cached);
        } else {
            misses.push(mbid);
        }
    }

    if !misses.is_empty() {
        let fetch = Arc::new(fetch);
        let mut join_set = JoinSet::new();
        for mbid in misses {
            let fetch = Arc::clone(&fetch);
            let semaphore = Arc::clone(&cache.semaphore);
            join_set.spawn(async move {
                let Ok(_permit) = semaphore.acquire_owned().await else {
                    return (mbid, None);
                };
                let answer = fetch(mbid.clone()).await;
                (mbid, answer)
            });
        }
        while let Some(res) = join_set.join_next().await {
            if let Ok((mbid, answer)) = res {
                cache.insert(mbid, answer.clone(), now);
                maps.extend(answer);
            }
        }
    }

    (!maps.is_empty()).then(|| merge_similar_artists(maps))
}

/// Resolves up to [`MAX_SEED_ARTISTS`] unique seed artists' MBIDs, fetches
/// ListenBrainz similar artists in parallel for cache misses, and merges
/// results by keeping the highest `match` score per similar artist.
///
/// Returns an empty map when offline or when no MBIDs or matches are available,
/// and `None` when every lookup failed.
pub async fn resolve_for_seeds(
    db: &Arc<Database>,
    cache: &SimilarArtistsCache,
    seeds: Vec<ArtistSeed>,
) -> Option<HashMap<String, f64>> {
    if seeds.is_empty() {
        return Some(HashMap::new());
    }

    let mbids = match crate::db::run_blocking(db, move |conn| {
        if !crate::commands::context::is_online_enabled(conn) {
            return Ok(Vec::new());
        }
        let mut seen_artists = HashSet::new();
        let mut seen_mbids = HashSet::new();
        let mut resolved = Vec::with_capacity(MAX_SEED_ARTISTS);
        for seed in seeds {
            let artist_norm = seed.artist_key.trim().to_lowercase();
            if !artist_norm.is_empty() && !seen_artists.insert(artist_norm.clone()) {
                continue;
            }
            if let Some(mbid) = resolve_artist_mbid(
                conn,
                &seed.artist_key,
                seed.musicbrainz_artist_id.as_deref(),
            ) {
                if seen_mbids.insert(mbid.clone()) {
                    resolved.push(mbid);
                    if resolved.len() >= MAX_SEED_ARTISTS {
                        break;
                    }
                }
            }
        }
        Ok(resolved)
    })
    .await
    {
        Ok(m) => m,
        Err(_) => return None,
    };

    if mbids.is_empty() {
        return Some(HashMap::new());
    }

    let client = cache.http_client()?;

    resolve_for_mbids_with(cache, mbids, Instant::now(), move |mbid| {
        fetch_listenbrainz_similar_artists(client.clone(), mbid)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn merge_keeps_highest_match_across_seeds() {
        let map_a = HashMap::from([("shared".to_string(), 0.4), ("only_a".to_string(), 0.7)]);
        let map_b = HashMap::from([("shared".to_string(), 0.9), ("only_b".to_string(), 0.6)]);
        let map_c = HashMap::from([("shared".to_string(), 0.5)]);

        let merged = merge_similar_artists([map_a, map_b, map_c]);
        assert_eq!(merged.get("shared"), Some(&0.9));
        assert_eq!(merged.get("only_a"), Some(&0.7));
        assert_eq!(merged.get("only_b"), Some(&0.6));
    }

    #[tokio::test]
    async fn resolve_for_mbids_caches_and_caps_at_three_unique_seeds() {
        let cache = SimilarArtistsCache::new();
        let fetch_count = Arc::new(AtomicUsize::new(0));

        let count_ref = Arc::clone(&fetch_count);
        let now = Instant::now();
        let first = resolve_for_mbids_with(
            &cache,
            vec![
                "mbid-1".into(),
                "MBID-1".into(), // duplicate (case-insensitive)
                "mbid-2".into(),
                "mbid-3".into(),
                "mbid-4".into(), // 4th unique seed: must be capped out
            ],
            now,
            move |mbid| {
                let count = Arc::clone(&count_ref);
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    Some(match mbid.as_str() {
                        "mbid-1" => HashMap::from([("sim".into(), 0.4)]),
                        "mbid-2" => HashMap::from([("sim".into(), 0.85)]),
                        "mbid-3" => HashMap::from([("other".into(), 0.6)]),
                        "mbid-4" => HashMap::from([("capped".into(), 1.0)]),
                        _ => HashMap::new(),
                    })
                }
            },
        )
        .await;

        let first = first.expect("lookups answered");
        assert_eq!(fetch_count.load(Ordering::SeqCst), 3);
        assert_eq!(first.get("sim"), Some(&0.85));
        assert_eq!(first.get("other"), Some(&0.6));
        assert!(!first.contains_key("capped"));

        // Second top-up with overlapping MBIDs must hit the session cache.
        let count_ref2 = Arc::clone(&fetch_count);
        let second = resolve_for_mbids_with(
            &cache,
            vec!["mbid-1".into(), "mbid-2".into()],
            now + FAILED_LOOKUP_RETRY * 2,
            move |_mbid| {
                let count = Arc::clone(&count_ref2);
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    Some(HashMap::new())
                }
            },
        )
        .await;

        assert_eq!(
            fetch_count.load(Ordering::SeqCst),
            3,
            "second lookup must hit cache without fetching"
        );
        assert_eq!(second.unwrap().get("sim"), Some(&0.85));
    }

    #[tokio::test]
    async fn failed_lookup_is_retried_only_after_the_back_off() {
        let cache = SimilarArtistsCache::new();
        let start = Instant::now();
        let fetch_count = Arc::new(AtomicUsize::new(0));
        let lookup = |now: Instant, answer: Option<f64>| {
            let count = Arc::clone(&fetch_count);
            resolve_for_mbids_with(&cache, vec!["mbid-1".into()], now, move |_| {
                let count = Arc::clone(&count);
                async move {
                    count.fetch_add(1, Ordering::SeqCst);
                    answer.map(|score| HashMap::from([("sim".to_string(), score)]))
                }
            })
        };

        assert!(lookup(start, None).await.is_none());
        let during = start + FAILED_LOOKUP_RETRY - Duration::from_secs(1);
        assert!(lookup(during, Some(0.5)).await.is_none());
        assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

        let after = start + FAILED_LOOKUP_RETRY;
        let answered = lookup(after, Some(0.5)).await.unwrap();
        assert_eq!(answered.get("sim"), Some(&0.5));
        assert_eq!(fetch_count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn concurrent_callers_respect_semaphore_bound() {
        let cache = Arc::new(SimilarArtistsCache::new());
        let in_flight = Arc::new(AtomicUsize::new(0));
        let max_in_flight = Arc::new(AtomicUsize::new(0));

        let mut tasks = JoinSet::new();
        for cluster in 0..4 {
            let cache = Arc::clone(&cache);
            let in_flight = Arc::clone(&in_flight);
            let max_in_flight = Arc::clone(&max_in_flight);
            tasks.spawn(async move {
                let mbids = (0..MAX_SEED_ARTISTS)
                    .map(|i| format!("mbid-{cluster}-{i}"))
                    .collect();
                resolve_for_mbids_with(&cache, mbids, Instant::now(), move |_| {
                    let in_flight = Arc::clone(&in_flight);
                    let max_in_flight = Arc::clone(&max_in_flight);
                    async move {
                        let current = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                        max_in_flight.fetch_max(current, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        in_flight.fetch_sub(1, Ordering::SeqCst);
                        Some(HashMap::from([("sim".to_string(), 0.9)]))
                    }
                })
                .await
            });
        }

        while let Some(res) = tasks.join_next().await {
            assert!(res.unwrap().is_some());
        }

        let observed_max = max_in_flight.load(Ordering::SeqCst);
        assert!(
            observed_max <= MAX_CONCURRENT_REQUESTS,
            "expected at most {MAX_CONCURRENT_REQUESTS} concurrent fetches, saw {observed_max}"
        );
        assert!(observed_max >= 2, "expected parallel fetches up to cap");
    }
}
