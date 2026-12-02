//! Computed mixes (#2295, #2296): Daily Mixes (genre-clustered around recent
//! top artists) plus On Repeat and Rewind (windowed play-count rankings),
//! computed on demand and fresh for 30 minutes. The last build is saved so it
//! can be shown at once while a newer one is made.
//!
//! Nothing is written to `playlists`, so dynamic-playlist invariants and the
//! no-refill rule are unaffected. The pure core (`cluster_artists`,
//! `build_mixes_from_clusters`, `build_rotation_mixes`) is unit-testable
//! without SQLite; `MixCache` and `get_or_build_mixes` own caching and DB
//! edges.

use crate::models::{Song, LISTENED_SOURCES_SQL};
use crate::similar_artists::{self, ArtistSeed, SimilarArtistsCache};
use crate::song_mix::{self, MixOptions, Pool, Profile};
use crate::stats::StatsExclusions;
use crate::stats_summary::{ARTIST_EXCLUSION_FILTER, SONG_EXCLUSION_FILTER};
use anyhow::Result;
use parking_lot::Mutex;
use rand::rngs::StdRng;
use rand::SeedableRng;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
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
/// `app_state` key holding the last built mixes as JSON.
const SAVED_MIXES_KEY: &str = "computed_mixes";

/// Discriminator for computed mixes shown on Home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// A generated mix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltMix {
    pub key: String,
    pub kind: MixKind,
    pub seed_artists: Vec<String>,
    pub song_ids: Vec<i64>,
    /// Unix seconds when this mix's songs last changed.
    pub updated: i64,
}

impl BuiltMix {
    fn is_daily(&self) -> bool {
        matches!(self.kind, MixKind::Daily { .. })
    }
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
    pub updated: i64,
}

/// User curation applied to one Daily Mix for the current local day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct DailyMixEdit {
    #[serde(default)]
    removed_ids: HashSet<i64>,
    #[serde(default)]
    custom_order: Option<Vec<i64>>,
}

/// Persisted snapshot under `SAVED_MIXES_KEY` (`"computed_mixes"`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct SavedMixes {
    day_number: i64,
    mixes: Vec<BuiltMix>,
    #[serde(default)]
    edits: HashMap<String, DailyMixEdit>,
}

/// Accepts both the current `SavedMixes` envelope and the legacy bare
/// `Vec<BuiltMix>` array stored by earlier builds.
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredMixes {
    Current(SavedMixes),
    Legacy(Vec<BuiltMix>),
}

struct HeldMixes {
    /// Local day number and time of the build, while it still counts as
    /// current. `None` (saved by an earlier run, expired, or degraded) is
    /// never fresh.
    built: Option<(i64, Instant)>,
    /// Local day number that `edits` belong to; edits from earlier days are
    /// discarded automatically so tomorrow's mixes build fresh.
    edits_day: i64,
    mixes: Vec<BuiltMix>,
    edits: HashMap<String, DailyMixEdit>,
}

fn apply_edit(mix: &mut BuiltMix, edit: &DailyMixEdit) {
    if !edit.removed_ids.is_empty() {
        mix.song_ids.retain(|id| !edit.removed_ids.contains(id));
    }
    if let Some(order) = &edit.custom_order {
        let mut surviving: HashSet<i64> = mix.song_ids.iter().copied().collect();
        let mut reordered = Vec::with_capacity(mix.song_ids.len());
        for &id in order {
            if surviving.remove(&id) {
                reordered.push(id);
            }
        }
        // Append any newly surfaced library tracks not present when the user reordered.
        for &id in &mix.song_ids {
            if surviving.remove(&id) {
                reordered.push(id);
            }
        }
        mix.song_ids = reordered;
    }
}

fn write_saved(conn: &Connection, held: &HeldMixes) -> Result<()> {
    let payload = SavedMixes {
        day_number: held.edits_day,
        mixes: held.mixes.clone(),
        edits: held.edits.clone(),
    };
    let json = serde_json::to_string(&payload)?;
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
        params![SAVED_MIXES_KEY, json],
    )?;
    Ok(())
}

/// What had happened to the cache when a build started.
#[derive(Debug, Default, Clone, Copy)]
struct Ticket {
    /// Bumped by `invalidate`: the build must not bring back what was dropped.
    dropped: u64,
    /// Bumped by `expire`: the build is kept but is already out of date.
    expired: u64,
}

#[derive(Default)]
struct CacheState {
    ticket: Ticket,
    held: Option<HeldMixes>,
}

/// The current mixes: in memory, backed by a saved copy in `app_state`.
#[derive(Default)]
pub struct MixCache {
    state: Mutex<CacheState>,
    /// Held while building, so only one build runs at a time.
    building: Arc<tokio::sync::Mutex<()>>,
}

impl MixCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads `app_state` into `state.held` on first access and discards any
    /// curation edits from an earlier local day.
    fn ensure_loaded<'a>(
        state: &'a mut CacheState,
        conn: &Connection,
        day_number: i64,
    ) -> Result<Option<&'a mut HeldMixes>> {
        if state.held.is_none() {
            let saved: Option<String> = conn
                .query_row(
                    "SELECT value FROM app_state WHERE key = ?1",
                    params![SAVED_MIXES_KEY],
                    |r| r.get(0),
                )
                .optional()?;
            state.held = saved
                .and_then(|json| serde_json::from_str::<StoredMixes>(&json).ok())
                .map(|stored| match stored {
                    StoredMixes::Current(s) => {
                        let edits = if s.day_number == day_number {
                            s.edits
                        } else {
                            HashMap::new()
                        };
                        HeldMixes {
                            built: None,
                            edits_day: day_number,
                            mixes: s.mixes,
                            edits,
                        }
                    }
                    StoredMixes::Legacy(mixes) => HeldMixes {
                        built: None,
                        edits_day: day_number,
                        mixes,
                        edits: HashMap::new(),
                    },
                });
        }
        if let Some(held) = &mut state.held {
            if held.edits_day != day_number {
                held.edits.clear();
                held.edits_day = day_number;
            }
        }
        Ok(state.held.as_mut())
    }

    /// The mixes on hand and whether they are still fresh. Stale ones are
    /// still worth showing while a newer build runs.
    fn held(
        &self,
        conn: &Connection,
        day_number: i64,
        now: Instant,
    ) -> Result<Option<(Vec<BuiltMix>, bool)>> {
        let mut state = self.state.lock();
        let Some(held) = Self::ensure_loaded(&mut state, conn, day_number)? else {
            return Ok(None);
        };
        let fresh = held
            .built
            .is_some_and(|(day, at)| day == day_number && now.duration_since(at) < CACHE_TTL);
        Ok(Some((held.mixes.clone(), fresh)))
    }

    fn ticket(&self) -> Ticket {
        self.state.lock().ticket
    }

    /// Marks the mixes out of date without dropping them (library changes):
    /// they stay on screen until the next build replaces them.
    pub fn expire(&self) {
        let mut state = self.state.lock();
        state.ticket.expired += 1;
        if let Some(held) = &mut state.held {
            held.built = None;
        }
    }

    /// Holds and saves a finished build, unless `invalidate` ran since
    /// `ticket` was taken. A `degraded` build (similar-artist lookups failed)
    /// keeps the Daily Mixes already held and stays stale, so a later call
    /// tries again. Same-day user curation edits (removed songs and custom
    /// order) are preserved across rebuilds. Returns the mixes now current and
    /// whether they changed. A failure to save is logged: the build is still
    /// usable this run.
    fn store(
        &self,
        conn: &Connection,
        ticket: Ticket,
        day_number: i64,
        now: Instant,
        mut mixes: Vec<BuiltMix>,
        degraded: bool,
    ) -> (Vec<BuiltMix>, bool) {
        let mut state = self.state.lock();
        if state.ticket.dropped != ticket.dropped {
            return (mixes, false);
        }
        let edits = state
            .held
            .as_ref()
            .filter(|h| h.edits_day == day_number)
            .map(|h| h.edits.clone())
            .unwrap_or_default();

        if !degraded && !edits.is_empty() {
            for mix in &mut mixes {
                if mix.is_daily() {
                    if let Some(edit) = edits.get(&mix.key) {
                        apply_edit(mix, edit);
                    }
                }
            }
        }

        if let Some(held) = &state.held {
            if degraded && held.mixes.iter().any(BuiltMix::is_daily) {
                mixes.retain(|m| !m.is_daily());
                mixes.extend(held.mixes.iter().filter(|m| m.is_daily()).cloned());
            }
            for mix in &mut mixes {
                if let Some(old) = held.mixes.iter().find(|old| {
                    old.key == mix.key
                        && old.song_ids == mix.song_ids
                        && old.seed_artists == mix.seed_artists
                }) {
                    mix.updated = old.updated;
                }
            }
        }
        let changed = state.held.as_ref().is_none_or(|h| h.mixes != mixes);
        let fresh = !degraded && state.ticket.expired == ticket.expired;
        let held = HeldMixes {
            built: fresh.then_some((day_number, now)),
            edits_day: day_number,
            mixes: mixes.clone(),
            edits,
        };
        if let Err(e) = write_saved(conn, &held) {
            log::warn!("Failed to save mixes: {e}");
        }
        state.held = Some(held);
        (mixes, changed)
    }

    fn mutate_daily_mix<F>(
        &self,
        conn: &Connection,
        day_number: i64,
        now_unix: i64,
        mix_key: &str,
        mutate: F,
    ) -> Result<bool>
    where
        F: FnOnce(&mut BuiltMix, &mut DailyMixEdit) -> bool,
    {
        let mut state = self.state.lock();
        let Some(held) = Self::ensure_loaded(&mut state, conn, day_number)? else {
            return Ok(false);
        };
        let Some(mix) = held
            .mixes
            .iter_mut()
            .find(|m| m.key == mix_key && m.is_daily())
        else {
            return Ok(false);
        };
        let mut edit = held.edits.get(mix_key).cloned().unwrap_or_default();
        if !mutate(mix, &mut edit) {
            return Ok(false);
        }
        mix.updated = now_unix;
        held.edits.insert(mix_key.to_string(), edit);
        write_saved(conn, held)?;
        Ok(true)
    }

    /// Removes `song_ids` from a Daily Mix for the current local day and
    /// persists the edit so same-day rebuilds do not restore them. Unknown or
    /// non-daily mix keys and absent song IDs are idempotent no-ops returning
    /// `Ok(false)`.
    pub fn remove_songs(
        &self,
        conn: &Connection,
        day_number: i64,
        now_unix: i64,
        mix_key: &str,
        song_ids: &[i64],
    ) -> Result<bool> {
        if song_ids.is_empty() {
            return Ok(false);
        }
        let remove_set: HashSet<i64> = song_ids.iter().copied().collect();
        self.mutate_daily_mix(conn, day_number, now_unix, mix_key, |mix, edit| {
            let before = mix.song_ids.len();
            mix.song_ids.retain(|id| !remove_set.contains(id));
            if mix.song_ids.len() == before {
                return false;
            }
            edit.removed_ids.extend(&remove_set);
            if let Some(order) = &mut edit.custom_order {
                order.retain(|id| !edit.removed_ids.contains(id));
            }
            true
        })
    }

    /// Moves `song_ids` (in their current relative order) to immediately before
    /// `before_song_id` (or to the end when `None` or not found among remaining
    /// songs) in a Daily Mix, persisting the order across same-day rebuilds.
    /// Unknown or non-daily mix keys and no-op moves return `Ok(false)`.
    pub fn reorder_songs(
        &self,
        conn: &Connection,
        day_number: i64,
        now_unix: i64,
        mix_key: &str,
        song_ids: &[i64],
        before_song_id: Option<i64>,
    ) -> Result<bool> {
        if song_ids.is_empty() {
            return Ok(false);
        }
        let moving: HashSet<i64> = song_ids.iter().copied().collect();
        self.mutate_daily_mix(conn, day_number, now_unix, mix_key, |mix, edit| {
            let (moved, mut rest): (Vec<i64>, Vec<i64>) = mix
                .song_ids
                .iter()
                .copied()
                .partition(|id| moving.contains(id));
            if moved.is_empty() {
                return false;
            }
            let insert_at = before_song_id
                .and_then(|b| rest.iter().position(|&id| id == b))
                .unwrap_or(rest.len());
            rest.splice(insert_at..insert_at, moved);
            if rest == mix.song_ids {
                return false;
            }
            mix.song_ids = rest.clone();
            edit.custom_order = Some(rest);
            true
        })
    }

    fn drop_all(&self, conn: &Connection) -> Result<()> {
        let mut state = self.state.lock();
        state.ticket.dropped += 1;
        state.held = None;
        conn.execute(
            "DELETE FROM app_state WHERE key = ?1",
            params![SAVED_MIXES_KEY],
        )?;
        Ok(())
    }

    /// Drops the held and saved mixes, for edits that must not linger on
    /// screen (play history clear, stats exclusions). Failures are logged.
    pub async fn invalidate(self: &Arc<Self>, db: &Arc<crate::db::Database>) {
        let cache = Arc::clone(self);
        if let Err(e) = crate::db::run_blocking(db, move |conn| cache.drop_all(conn)).await {
            log::warn!("Failed to drop saved mixes: {e}");
        }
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
        matched_only: true,
        ..MixOptions::new(MIX_SONG_LIMIT, now)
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
                updated: now,
            });
        }
    }

    mixes
}

/// Shared 90-day play-history query backing [`load_top_artists_90d`] and
/// [`load_top_artists_for_daypart`], optionally restricted to plays whose local
/// hour falls in `daypart_filter`'s `(local_offset_secs, bucket)`.
fn load_top_artists_in_window(
    conn: &Connection,
    now: i64,
    daypart_filter: Option<(i64, &str)>,
) -> Result<Vec<TopArtist>> {
    let cutoff = now - LOOKBACK_SECS;
    let sql = format!(
        "SELECT effective_artist_name(s.album_artist, s.artist) AS effective_artist,
                ph.played_at
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1
           AND s.source IN ({lib})
           AND s.unavailable = 0
           AND effective_artist IS NOT NULL
           AND {ARTIST_EXCLUSION_FILTER}",
        lib = *LISTENED_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut counts: HashMap<String, (String, u32)> = HashMap::new();
    let rows = stmt.query_map(params![cutoff], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (display_name, played_at) = row?;
        if let Some((local_offset_secs, bucket)) = daypart_filter {
            let local_hour = ((played_at + local_offset_secs).rem_euclid(86_400) / 3600) as u32;
            if crate::playlist::daypart_bucket_for_hour(local_hour).0 != bucket {
                continue;
            }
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

/// Loads the top 30 playable artists by play count in the last 90 days,
/// respecting `stats_exclusions` and `LISTENED_SOURCES_SQL`.
pub fn load_top_artists_90d(conn: &Connection, now: i64) -> Result<Vec<TopArtist>> {
    load_top_artists_in_window(conn, now, None)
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
    load_top_artists_in_window(conn, now, Some((local_offset_secs, bucket)))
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
    let exclusions = StatsExclusions::load(conn, &crate::genre_aliases::GenreAliases::load(conn)?)?;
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
        .filter(|(_, genre)| !exclusions.excludes_genre_field(genre))
        .map(|(stats, _)| stats)
        .collect();
    Ok(rows)
}

/// Returns the current mixes (On Repeat, Rewind, and Daily Mixes) without
/// waiting whenever any are on hand: stale ones are returned as they are while
/// one background build replaces them, calling `on_replaced` if they changed.
/// Only waits for a build when there is nothing to show.
pub async fn get_or_build_mixes(
    db: &Arc<crate::db::Database>,
    cache: &Arc<MixCache>,
    similar_cache: &Arc<SimilarArtistsCache>,
    on_replaced: impl FnOnce() + Send + 'static,
) -> Result<Vec<BuiltMix>, String> {
    let day_number = local_day_number(&crate::clock::local_now());
    if let Some((mixes, fresh)) = held_mixes(db, cache, day_number).await? {
        if !fresh {
            if let Ok(building) = Arc::clone(&cache.building).try_lock_owned() {
                let (db, cache) = (Arc::clone(db), Arc::clone(cache));
                let similar_cache = Arc::clone(similar_cache);
                tokio::spawn(async move {
                    let _building = building;
                    match build_and_store(&db, &cache, &similar_cache, day_number).await {
                        Ok((_, true)) => on_replaced(),
                        Ok(_) => {}
                        Err(e) => log::warn!("Failed to refresh mixes: {e}"),
                    }
                });
            }
        }
        return Ok(mixes);
    }

    let _building = cache.building.lock().await;
    // Another caller may have built them while this one waited.
    if let Some((mixes, _)) = held_mixes(db, cache, day_number).await? {
        return Ok(mixes);
    }
    let (mixes, _) = build_and_store(db, cache, similar_cache, day_number).await?;
    Ok(mixes)
}

async fn held_mixes(
    db: &Arc<crate::db::Database>,
    cache: &Arc<MixCache>,
    day_number: i64,
) -> Result<Option<(Vec<BuiltMix>, bool)>, String> {
    let cache = Arc::clone(cache);
    crate::db::run_blocking(db, move |conn| cache.held(conn, day_number, Instant::now()))
        .await
        .map_err(|e| e.to_string())
}

/// Builds today's mixes and stores them. Returns what is now current and
/// whether it differs from the mixes held before.
async fn build_and_store(
    db: &Arc<crate::db::Database>,
    cache: &Arc<MixCache>,
    similar_cache: &Arc<SimilarArtistsCache>,
    day_number: i64,
) -> Result<(Vec<BuiltMix>, bool), String> {
    let ticket = cache.ticket();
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
    let mut degraded = false;
    if !on_repeat_ids.is_empty() {
        built.push(BuiltMix {
            key: "on_repeat".to_string(),
            kind: MixKind::OnRepeat,
            seed_artists: Vec::new(),
            song_ids: on_repeat_ids,
            updated: now,
        });
    }
    if !rewind_ids.is_empty() {
        built.push(BuiltMix {
            key: "rewind".to_string(),
            kind: MixKind::Rewind,
            seed_artists: Vec::new(),
            song_ids: rewind_ids,
            updated: now,
        });
    }

    if !top_artists.is_empty() {
        let artist_genres = artist_genres_from_pool(&pool);
        let clusters = cluster_artists(&top_artists, &artist_genres);
        let mbids = artist_mbids_from_pool(&pool);

        // One task per cluster so the network round trips overlap. Clusters
        // never share a seed artist, so no lookup is fetched twice.
        let lookups: Vec<_> = clusters
            .iter()
            .map(|cluster| {
                let seeds: Vec<ArtistSeed> = cluster
                    .seed_artists
                    .iter()
                    .take(similar_artists::MAX_SEED_ARTISTS)
                    .map(|a| ArtistSeed {
                        artist_key: a.artist_key.clone(),
                        musicbrainz_artist_id: mbids.get(&a.artist_key).cloned(),
                    })
                    .collect();
                let db = Arc::clone(db);
                let cache = Arc::clone(similar_cache);
                tokio::spawn(
                    async move { similar_artists::resolve_for_seeds(&db, &cache, seeds).await },
                )
            })
            .collect();
        // Awaited in cluster order: `build_mixes_from_clusters` matches by index.
        let mut similar_per_cluster = Vec::with_capacity(lookups.len());
        for lookup in lookups {
            let similar = lookup.await.ok().flatten();
            degraded |= similar.is_none();
            similar_per_cluster.push(similar.unwrap_or_default());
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

    let cache = Arc::clone(cache);
    crate::db::run_blocking(db, move |conn| {
        Ok(cache.store(conn, ticket, day_number, Instant::now(), built, degraded))
    })
    .await
    .map_err(|e| e.to_string())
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
            album_key: Some(format!("{}\u{1f}album {id}", artist_name.to_lowercase())),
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

    fn built(key: &str) -> BuiltMix {
        BuiltMix {
            key: key.to_string(),
            kind: MixKind::OnRepeat,
            seed_artists: Vec::new(),
            song_ids: vec![1, 2, 3],
            updated: 100,
        }
    }

    fn temp_db() -> (tempfile::TempDir, Arc<crate::db::Database>) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(crate::db::Database::new(dir.path().to_path_buf()).unwrap());
        (dir, db)
    }

    #[test]
    fn mixes_go_stale_by_age_and_day_and_a_restart_keeps_them_stale() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let start = Instant::now();
        let mixes = vec![built("on_repeat")];
        assert!(cache.held(&conn, 10, start).unwrap().is_none());
        let store = || {
            cache
                .store(&conn, Ticket::default(), 10, start, mixes.clone(), false)
                .1
        };
        assert!(store());
        assert!(!store());

        let fresh = |day, now| cache.held(&conn, day, now).unwrap().unwrap().1;
        assert!(fresh(10, start));
        assert!(!fresh(10, start + CACHE_TTL));
        assert!(!fresh(11, start));

        let restarted = MixCache::new();
        assert_eq!(
            restarted.held(&conn, 10, start).unwrap(),
            Some((mixes, false))
        );
    }

    #[test]
    fn invalidation_drops_the_saved_copy_and_rejects_builds_already_running() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let now = Instant::now();
        let mixes = vec![built("on_repeat")];
        cache.store(&conn, Ticket::default(), 10, now, mixes.clone(), false);
        let ticket = cache.ticket();

        cache.drop_all(&conn).unwrap();
        assert!(!cache.store(&conn, ticket, 10, now, mixes.clone(), false).1);

        assert!(cache.held(&conn, 10, now).unwrap().is_none());
        assert!(MixCache::new().held(&conn, 10, now).unwrap().is_none());
    }

    #[test]
    fn expiry_keeps_the_mixes_but_marks_them_and_running_builds_stale() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let now = Instant::now();
        let mixes = vec![built("on_repeat")];
        let ticket = cache.ticket();
        cache.store(&conn, ticket, 10, now, mixes.clone(), false);

        cache.expire();
        let held = cache.held(&conn, 10, now).unwrap();
        assert_eq!(held, Some((mixes.clone(), false)));

        cache.store(&conn, ticket, 10, now, mixes.clone(), false);
        assert_eq!(cache.held(&conn, 10, now).unwrap(), Some((mixes, false)));
    }

    #[test]
    fn a_degraded_build_keeps_the_saved_daily_mixes_until_one_succeeds() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let now = Instant::now();
        let daily = |songs: Vec<i64>, updated| BuiltMix {
            key: "daily:1".to_string(),
            kind: MixKind::Daily { number: 1 },
            seed_artists: Vec::new(),
            song_ids: songs,
            updated,
        };
        let store =
            |mixes, degraded| cache.store(&conn, Ticket::default(), 10, now, mixes, degraded);
        let rotation = built("on_repeat");
        store(vec![rotation.clone(), daily(vec![1], 100)], false);

        let newer_rotation = BuiltMix {
            song_ids: vec![9],
            updated: 200,
            ..rotation
        };
        let (mixes, changed) = store(vec![newer_rotation.clone(), daily(vec![2], 200)], true);
        assert!(changed);
        assert_eq!(mixes, [newer_rotation.clone(), daily(vec![1], 100)]);
        assert!(!cache.held(&conn, 10, now).unwrap().unwrap().1);

        // Unchanged songs keep the time they last changed.
        let rebuilt = BuiltMix {
            updated: 300,
            ..newer_rotation.clone()
        };
        let (mixes, _) = store(vec![rebuilt, daily(vec![2], 300)], false);
        assert_eq!(mixes, [newer_rotation, daily(vec![2], 300)]);
    }

    #[tokio::test]
    async fn saved_mixes_are_returned_at_once_then_replaced() {
        let (_dir, db) = temp_db();
        let saved = vec![built("on_repeat")];
        MixCache::new().store(
            &db.pool.get().unwrap(),
            Ticket::default(),
            10,
            Instant::now(),
            saved.clone(),
            false,
        );
        let cache = Arc::new(MixCache::new());
        let similar = Arc::new(SimilarArtistsCache::new());
        let (tx, rx) = tokio::sync::oneshot::channel();

        let first = get_or_build_mixes(&db, &cache, &similar, move || {
            let _ = tx.send(());
        })
        .await
        .unwrap();
        assert_eq!(first, saved);

        rx.await.expect("the empty library's build replaces them");
        let next = get_or_build_mixes(&db, &cache, &similar, || {})
            .await
            .unwrap();
        assert!(next.is_empty());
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
            // An alias of the excluded genre, inside a multi-value field.
            (5, "KeepArtist5", "KeepAlbum5", "Rock; Excluded Alias", 0),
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
        let mut conn = conn;
        crate::genre_aliases::set_alias(&mut conn, "Excluded Alias", "ExcludedGenre").unwrap();

        // Song 1: 2 plays in 30d, 1 play in 365-to-30d, 1 play > 365d (ignored)
        for ts in [in_30d, in_30d - 10, in_year, too_old] {
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', 1, ?1)",
                params![ts],
            )
            .unwrap();
        }
        // Songs 2-5: played in 30d, but excluded or unavailable
        for id in [2_i64, 3, 4, 5] {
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

    fn daily_mix(number: u8, song_ids: Vec<i64>, updated: i64) -> BuiltMix {
        BuiltMix {
            key: format!("daily:{number}"),
            kind: MixKind::Daily { number },
            seed_artists: vec!["Artist".to_string()],
            song_ids,
            updated,
        }
    }

    #[test]
    fn removing_songs_from_daily_mix_persists_across_rebuilds_until_next_day() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let now = Instant::now();
        cache.store(
            &conn,
            Ticket::default(),
            10,
            now,
            vec![daily_mix(1, vec![1, 2, 3, 4], 100)],
            false,
        );

        assert!(cache
            .remove_songs(&conn, 10, 200, "daily:1", &[2, 4])
            .unwrap());
        assert!(!cache.remove_songs(&conn, 10, 201, "daily:1", &[2]).unwrap());

        let (held, _) = cache.held(&conn, 10, now).unwrap().unwrap();
        assert_eq!(held[0].song_ids, vec![1, 3]);
        assert_eq!(held[0].updated, 200);

        // Restarting on the same day preserves the removal.
        let restarted = MixCache::new();
        let (reloaded, fresh) = restarted.held(&conn, 10, now).unwrap().unwrap();
        assert!(!fresh);
        assert_eq!(reloaded[0].song_ids, vec![1, 3]);

        // Same-day rebuild keeps 2 and 4 out while allowing new candidates.
        let (rebuilt, _) = restarted.store(
            &conn,
            Ticket::default(),
            10,
            now,
            vec![daily_mix(1, vec![1, 2, 3, 4, 5], 300)],
            false,
        );
        assert_eq!(rebuilt[0].song_ids, vec![1, 3, 5]);

        // Next local day clears yesterday's edits so the fresh mix stands.
        let (next_day, _) = restarted.store(
            &conn,
            Ticket::default(),
            11,
            now,
            vec![daily_mix(1, vec![1, 2, 3, 4], 400)],
            false,
        );
        assert_eq!(next_day[0].song_ids, vec![1, 2, 3, 4]);
    }

    #[test]
    fn reordering_daily_mix_persists_across_rebuilds_and_resets_on_invalidate() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let now = Instant::now();
        cache.store(
            &conn,
            Ticket::default(),
            10,
            now,
            vec![daily_mix(1, vec![1, 2, 3, 4], 100)],
            false,
        );

        // Move 3 before 1 -> [3, 1, 2, 4]
        assert!(cache
            .reorder_songs(&conn, 10, 200, "daily:1", &[3], Some(1))
            .unwrap());
        // Move [3, 2] to the end -> [1, 4, 3, 2]
        assert!(cache
            .reorder_songs(&conn, 10, 210, "daily:1", &[3, 2], None)
            .unwrap());

        let restarted = MixCache::new();
        let (reloaded, _) = restarted.held(&conn, 10, now).unwrap().unwrap();
        assert_eq!(reloaded[0].song_ids, vec![1, 4, 3, 2]);

        // Same-day rebuild keeps custom order and appends new song 5 at the end.
        let (rebuilt, _) = restarted.store(
            &conn,
            Ticket::default(),
            10,
            now,
            vec![daily_mix(1, vec![1, 2, 3, 4, 5], 300)],
            false,
        );
        assert_eq!(rebuilt[0].song_ids, vec![1, 4, 3, 2, 5]);

        // drop_all (invalidate) clears mixes and edits cleanly.
        restarted.drop_all(&conn).unwrap();
        let (fresh_after_invalidate, _) = restarted.store(
            &conn,
            Ticket::default(),
            10,
            now,
            vec![daily_mix(1, vec![1, 2, 3, 4], 400)],
            false,
        );
        assert_eq!(fresh_after_invalidate[0].song_ids, vec![1, 2, 3, 4]);
    }

    #[test]
    fn daily_mix_edits_ignore_non_daily_mixes_missing_keys_and_noops() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let cache = MixCache::new();
        let now = Instant::now();
        cache.store(
            &conn,
            Ticket::default(),
            10,
            now,
            vec![built("on_repeat"), daily_mix(1, vec![10, 20, 30], 100)],
            false,
        );

        assert!(!cache
            .remove_songs(&conn, 10, 200, "on_repeat", &[1, 2])
            .unwrap());
        assert!(!cache
            .reorder_songs(&conn, 10, 200, "on_repeat", &[3], Some(1))
            .unwrap());
        assert!(!cache
            .remove_songs(&conn, 10, 200, "daily:99", &[10])
            .unwrap());
        assert!(!cache.remove_songs(&conn, 10, 200, "daily:1", &[]).unwrap());
        assert!(!cache
            .reorder_songs(&conn, 10, 200, "daily:1", &[10], Some(20))
            .unwrap());

        let (held, _) = cache.held(&conn, 10, now).unwrap().unwrap();
        assert_eq!(held[0].song_ids, vec![1, 2, 3]);
        assert_eq!(held[1].song_ids, vec![10, 20, 30]);
        assert_eq!(held[1].updated, 100);
    }

    #[test]
    fn legacy_computed_mixes_array_loads_and_supports_edits() {
        let (_dir, db) = temp_db();
        let conn = db.pool.get().unwrap();
        let legacy = vec![daily_mix(1, vec![10, 20, 30], 100)];
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
            params![SAVED_MIXES_KEY, serde_json::to_string(&legacy).unwrap()],
        )
        .unwrap();

        let cache = MixCache::new();
        let (loaded, fresh) = cache.held(&conn, 10, Instant::now()).unwrap().unwrap();
        assert!(!fresh);
        assert_eq!(loaded, legacy);

        assert!(cache
            .remove_songs(&conn, 10, 200, "daily:1", &[20])
            .unwrap());
        assert!(cache
            .reorder_songs(&conn, 10, 210, "daily:1", &[30], Some(10))
            .unwrap());
        let (reloaded, _) = MixCache::new()
            .held(&conn, 10, Instant::now())
            .unwrap()
            .unwrap();
        assert_eq!(reloaded[0].song_ids, vec![30, 10]);
    }
}
