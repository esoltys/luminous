//! Artist discovery engine (#2297).
//!
//! Recommends artists outside the user's library using ListenBrainz Labs
//! similar-artist lookups seeded from play history, loved/highly rated tracks,
//! library samples, and explicit user feedback (`more_like_this`,
//! `less_like_this`, `not_interested`).
//!
//! Separated into a pure, deterministic scoring core
//! (`compute_recommendations`) and a stateful SQLite/network coordinator
//! (`get_or_refresh`, `get_artist_discover`, `record_feedback`).

use crate::db::Database;
use crate::models::parse_multi_value;
use crate::stats_summary::SONG_EXCLUSION_FILTER;
use luminous_remote::listenbrainz_labs::{self, SimilarArtistHit};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinSet;

const MAX_SEEDS: usize = 50;
const MAX_RECOMMENDATIONS: usize = 24;
const MAX_CONTEXTUAL_RECOMMENDATIONS: usize = 15;
const OFFICIAL_URL_CACHE_BACKFILL_CAP: usize = 12;
const ARTIST_DISCOVER_OFFICIAL_URL_CAP: usize = 5;
const MAX_REASONS_PER_CARD: usize = 4;
const SECOND_HOP_SEED_CAP: usize = 5;
const SECOND_HOP_WEIGHT_FACTOR: f64 = 0.55;
const LABS_TIMEOUT: Duration = Duration::from_millis(3000);
const LABS_CONCURRENCY: usize = 6;

const DAILY_REFRESH_SECS: i64 = 24 * 60 * 60;
const SIMILAR_CACHE_TTL_SECS: i64 = 7 * 24 * 60 * 60;
const FEEDBACK_PREF_TTL_SECS: i64 = 90 * 24 * 60 * 60;
const FEEDBACK_HIDE_TTL_SECS: i64 = 365 * 24 * 60 * 60;
const AGE_PENALTY_PER_DAY: f64 = 0.45;
const AGE_PENALTY_CAP: f64 = 18.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    MoreLikeThis,
    LessLikeThis,
    NotInterested,
}

impl FeedbackKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MoreLikeThis => "more_like_this",
            Self::LessLikeThis => "less_like_this",
            Self::NotInterested => "not_interested",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "more_like_this" => Some(Self::MoreLikeThis),
            "less_like_this" => Some(Self::LessLikeThis),
            "not_interested" => Some(Self::NotInterested),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiscoverReason {
    pub artist_name: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiscoverRecommendation {
    pub artist_key: String,
    pub artist_name: String,
    pub musicbrainz_artist_id: Option<String>,
    pub official_url: Option<String>,
    pub score: f64,
    pub reasons: Vec<DiscoverReason>,
    pub matched_tags: Vec<String>,
    pub feedback: Option<FeedbackKind>,
    pub first_seen_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverResponse {
    pub items: Vec<DiscoverRecommendation>,
    pub online_enabled: bool,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DiscoverFeedbackInput {
    pub artist_key: String,
    pub artist_name: String,
    pub musicbrainz_artist_id: Option<String>,
    pub kind: Option<FeedbackKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedSource {
    Feedback,
    Loved,
    LocalPlays,
    LibrarySample,
}

impl SeedSource {
    fn base_weight(self) -> f64 {
        match self {
            Self::Feedback => 1.5,
            Self::Loved => 1.4,
            Self::LocalPlays => 1.25,
            Self::LibrarySample => 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiscoverSeed {
    pub artist_key: String,
    pub artist_name: String,
    pub mbid: Option<String>,
    pub source: SeedSource,
    pub play_count: u64,
    pub weight: f64,
    pub tags: Vec<String>,
}

impl DiscoverSeed {
    pub fn compute_weight(source: SeedSource, play_count: u64) -> f64 {
        let play_bonus = (0.4 * ((play_count + 1) as f64).log10()).min(1.4);
        source.base_weight() + play_bonus
    }
}

#[derive(Debug, Clone)]
pub struct FeedbackEntry {
    pub artist_key: String,
    pub artist_name: String,
    pub kind: FeedbackKind,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DiscoverInput {
    pub now: i64,
    pub seeds: Vec<DiscoverSeed>,
    /// Map from lowercased seed `artist_key` -> Labs similar-artist hits.
    pub hits_by_seed: HashMap<String, Vec<SimilarArtistHit>>,
    /// Normalized lowercased artist names in the user's library.
    pub library_artist_keys: HashSet<String>,
    /// Normalized lowercased artist MBIDs in the user's library.
    pub library_mbids: HashSet<String>,
    /// Active (unexpired) feedback entries.
    pub feedback: Vec<FeedbackEntry>,
    /// Earlier persisted recommendations (`artist_key` -> `first_seen_at`) for turnover decay.
    pub prior_first_seen: HashMap<String, i64>,
    pub max_results: usize,
}

pub fn normalize_artist_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Pure, deterministic recommendation scorer and greedy diversity re-ranker.
pub fn compute_recommendations(input: &DiscoverInput) -> Vec<DiscoverRecommendation> {
    if input.seeds.is_empty() || input.max_results == 0 {
        return Vec::new();
    }

    let seed_by_key: HashMap<String, &DiscoverSeed> = input
        .seeds
        .iter()
        .map(|s| (s.artist_key.clone(), s))
        .collect();

    // Build weighted tag profile from all seeds.
    let mut tag_profile: HashMap<String, f64> = HashMap::new();
    let mut total_seed_weight = 0.0f64;
    for seed in &input.seeds {
        total_seed_weight += seed.weight;
        for tag in &seed.tags {
            let norm = tag.trim().to_lowercase();
            if !norm.is_empty() {
                *tag_profile.entry(norm).or_insert(0.0) += seed.weight;
            }
        }
    }
    if total_seed_weight > 0.0 {
        for val in tag_profile.values_mut() {
            *val /= total_seed_weight;
        }
    }

    // Index feedback by normalized artist_key.
    let mut feedback_map: HashMap<String, &FeedbackEntry> = HashMap::new();
    let mut hidden_keys: HashSet<String> = HashSet::new();
    for fb in &input.feedback {
        if fb.kind == FeedbackKind::NotInterested {
            hidden_keys.insert(fb.artist_key.clone());
        }
        feedback_map.insert(fb.artist_key.clone(), fb);
    }

    struct Accumulator {
        artist_key: String,
        artist_name: String,
        mbid: Option<String>,
        similarity_sum: f64,
        best_match: f64,
        supporting_seeds: HashMap<String, DiscoverReason>,
    }

    let mut candidates: HashMap<String, Accumulator> = HashMap::new();

    for (seed_key, hits) in &input.hits_by_seed {
        let Some(seed) = seed_by_key.get(seed_key) else {
            continue;
        };
        for hit in hits {
            let cand_key = normalize_artist_key(&hit.name);
            if cand_key.is_empty() {
                continue;
            }
            if input.library_artist_keys.contains(&cand_key) || hidden_keys.contains(&cand_key) {
                continue;
            }
            if let Some(ref mbid) = hit.artist_mbid {
                let norm_mbid = mbid.trim().to_lowercase();
                if !norm_mbid.is_empty() && input.library_mbids.contains(&norm_mbid) {
                    continue;
                }
            }

            let entry = candidates
                .entry(cand_key.clone())
                .or_insert_with(|| Accumulator {
                    artist_key: cand_key,
                    artist_name: hit.name.trim().to_string(),
                    mbid: hit.artist_mbid.clone(),
                    similarity_sum: 0.0,
                    best_match: 0.0,
                    supporting_seeds: HashMap::new(),
                });

            if entry.mbid.is_none() && hit.artist_mbid.is_some() {
                entry.mbid = hit.artist_mbid.clone();
            }

            let match_score = hit.score.clamp(0.0, 1.0);
            entry.similarity_sum += match_score * 100.0 * seed.weight;
            entry.best_match = entry.best_match.max(match_score);

            let contribution = match_score * seed.weight;
            entry
                .supporting_seeds
                .entry(seed.artist_key.clone())
                .and_modify(|r| {
                    if contribution > r.weight {
                        r.weight = contribution;
                    }
                })
                .or_insert_with(|| DiscoverReason {
                    artist_name: seed.artist_name.clone(),
                    weight: contribution,
                });
        }
    }

    if candidates.is_empty() {
        return Vec::new();
    }

    // Score each candidate.
    struct ScoredCandidate {
        rec: DiscoverRecommendation,
        seed_keys: Vec<String>,
        tag_keys: Vec<String>,
    }

    let mut scored: Vec<ScoredCandidate> = candidates
        .into_values()
        .map(|acc| {
            let support = acc.supporting_seeds.len() as f64;
            let avg_seed_weight = if support > 0.0 {
                acc.supporting_seeds.values().map(|r| r.weight).sum::<f64>() / support
            } else {
                0.0
            };

            // Only match tags that actually belong to the candidate (never copy
            // seed tags onto outside-library candidates).
            let matched_tags: Vec<(String, f64)> = Vec::new();

            let matched_weight_sum: f64 = matched_tags.iter().map(|(_, w)| *w).sum();
            let matched_count = matched_tags.len() as f64;
            let tag_affinity = (6.0 * matched_weight_sum + 3.0 * matched_count).min(45.0);

            let seed_coverage = (8.0 * (support - 1.0) + 4.0 * avg_seed_weight).min(28.0);
            let novelty = (28.0 - 3.0 * support - 10.0 * acc.best_match + 2.0 * matched_count)
                .clamp(0.0, 30.0);
            let popularity_penalty = (2.0 * support + 8.0 * acc.best_match).min(18.0);

            let first_seen_at = input
                .prior_first_seen
                .get(&acc.artist_key)
                .copied()
                .unwrap_or(input.now);
            let days_old = ((input.now - first_seen_at).max(0) as f64) / 86_400.0;
            let age_penalty = (days_old * AGE_PENALTY_PER_DAY).min(AGE_PENALTY_CAP);

            let mut score = acc.similarity_sum + tag_affinity + seed_coverage + novelty
                - popularity_penalty
                - age_penalty;

            // Direct & neighbour feedback adjustments.
            let candidate_tag_set: HashSet<&str> =
                matched_tags.iter().map(|(t, _)| t.as_str()).collect();
            let mut explicit_feedback = None;
            for fb in &input.feedback {
                if fb.kind == FeedbackKind::NotInterested {
                    continue;
                }
                let sign = match fb.kind {
                    FeedbackKind::MoreLikeThis => 1.0,
                    FeedbackKind::LessLikeThis => -1.0,
                    FeedbackKind::NotInterested => 0.0,
                };
                if fb.artist_key == acc.artist_key {
                    explicit_feedback = Some(fb.kind);
                    score += sign * 16.0;
                } else {
                    let shared_tags = fb
                        .tags
                        .iter()
                        .filter(|t| candidate_tag_set.contains(t.as_str()))
                        .count();
                    let shares_seed = acc.supporting_seeds.contains_key(&fb.artist_key);
                    if shared_tags > 0 || shares_seed {
                        score += sign * (10.0 + 2.0 * (shared_tags as f64));
                    }
                }
            }
            if let Some(fb) = feedback_map.get(&acc.artist_key) {
                explicit_feedback = Some(fb.kind);
            }

            let mut reasons: Vec<DiscoverReason> = acc.supporting_seeds.into_values().collect();
            reasons.sort_by(|a, b| {
                b.weight
                    .partial_cmp(&a.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            reasons.truncate(MAX_REASONS_PER_CARD);

            let seed_keys: Vec<String> = reasons
                .iter()
                .map(|r| normalize_artist_key(&r.artist_name))
                .collect();
            let tag_keys: Vec<String> = matched_tags.into_iter().map(|(t, _)| t).collect();

            ScoredCandidate {
                rec: DiscoverRecommendation {
                    artist_key: acc.artist_key,
                    artist_name: acc.artist_name,
                    musicbrainz_artist_id: acc.mbid,
                    official_url: None,
                    score,
                    reasons,
                    matched_tags: tag_keys.clone(),
                    feedback: explicit_feedback,
                    first_seen_at,
                },
                seed_keys,
                tag_keys,
            }
        })
        .collect();

    // Greedy diversity re-rank: penalize candidates by 1.8 per tag already used
    // and 2.6 per supporting seed already used.
    let mut selected = Vec::with_capacity(input.max_results.min(scored.len()));
    let mut used_tags: HashMap<String, usize> = HashMap::new();
    let mut used_seeds: HashMap<String, usize> = HashMap::new();

    while !scored.is_empty() && selected.len() < input.max_results {
        let mut best_idx = 0;
        let mut best_adjusted = f64::NEG_INFINITY;

        for (idx, item) in scored.iter().enumerate() {
            let tag_overlap: usize = item
                .tag_keys
                .iter()
                .map(|t| used_tags.get(t).copied().unwrap_or(0))
                .sum();
            let seed_overlap: usize = item
                .seed_keys
                .iter()
                .map(|s| used_seeds.get(s).copied().unwrap_or(0))
                .sum();
            let adjusted =
                item.rec.score - 1.8 * (tag_overlap as f64) - 2.6 * (seed_overlap as f64);
            if adjusted > best_adjusted {
                best_adjusted = adjusted;
                best_idx = idx;
            }
        }

        let chosen = scored.swap_remove(best_idx);
        for t in chosen.tag_keys {
            *used_tags.entry(t).or_insert(0) += 1;
        }
        for s in chosen.seed_keys {
            *used_seeds.entry(s).or_insert(0) += 1;
        }
        selected.push(chosen.rec);
    }

    selected
}

// ---------------------------------------------------------------------------
// SQLite + Network Coordinator
// ---------------------------------------------------------------------------

fn collect_library_sets(conn: &Connection) -> rusqlite::Result<(HashSet<String>, HashSet<String>)> {
    let mut names = HashSet::new();
    let mut mbids = HashSet::new();

    // Every artist credited anywhere in the library, each value of a
    // multi-artist field on its own, so no one already owned is recommended.
    let mut stmt = conn.prepare(
        "SELECT DISTINCT artist, album_artist, musicbrainz_artist_id FROM songs
         WHERE COALESCE(TRIM(artist), '') != '' OR COALESCE(TRIM(album_artist), '') != ''",
    )?;
    for item in stmt.query_map([], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })? {
        let (artist, album_artist, mbid) = item?;
        for field in [artist, album_artist].into_iter().flatten() {
            names.extend(
                parse_multi_value(&field)
                    .iter()
                    .map(|a| normalize_artist_key(a)),
            );
        }
        if let Some(m) = mbid {
            let norm = m.trim().to_lowercase();
            if !norm.is_empty() {
                mbids.insert(norm);
            }
        }
    }

    let mut stmt = conn.prepare(
        "SELECT artist_key, musicbrainz_artist_id FROM artist_profiles WHERE musicbrainz_artist_id IS NOT NULL",
    )?;
    for item in stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    })? {
        let r = item?;
        if let Some(m) = r.1 {
            let norm = m.trim().to_lowercase();
            if !norm.is_empty() {
                mbids.insert(norm);
            }
        }
    }

    Ok((names, mbids))
}

fn load_artist_tags_map(conn: &Connection) -> rusqlite::Result<HashMap<String, Vec<String>>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare("SELECT artist_key, tags FROM artist_profiles")?;
    for item in stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let r = item?;
        let key = normalize_artist_key(&r.0);
        if let Ok(tags) = serde_json::from_str::<Vec<String>>(&r.1) {
            if !tags.is_empty() {
                map.insert(key, tags);
            }
        }
    }
    Ok(map)
}

fn load_active_feedback(conn: &Connection, now: i64) -> rusqlite::Result<Vec<FeedbackEntry>> {
    let tags_map = load_artist_tags_map(conn)?;
    let mut out = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT artist_key, artist_name, kind FROM discover_feedback WHERE expires_at IS NULL OR expires_at > ?1",
    )?;
    for item in stmt.query_map(params![now], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })? {
        let r = item?;
        if let Some(kind) = FeedbackKind::parse(&r.2) {
            let key = normalize_artist_key(&r.0);
            let tags = tags_map.get(&key).cloned().unwrap_or_default();
            out.push(FeedbackEntry {
                artist_key: key,
                artist_name: r.1,
                kind,
                tags,
            });
        }
    }
    Ok(out)
}

fn collect_seeds(conn: &Connection, now: i64) -> anyhow::Result<Vec<DiscoverSeed>> {
    let tags_map = load_artist_tags_map(conn)?;

    // Seeds are keyed by the first credited track artist,
    // `effective_artist_key(NULL, artist)`: the artist
    // `songs.musicbrainz_artist_id` belongs to. The album artist (the key
    // Stats and the mixes use) would seed "Various Artists" with whichever
    // track artist's MBID came first.
    //
    // artist_key -> (display_name, mbid, total_plays)
    let mut artist_meta: HashMap<String, (String, Option<String>, u64)> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT MIN(effective_artist_name(NULL, artist)), MAX(musicbrainz_artist_id),
                COALESCE(SUM(playcount), 0), effective_artist_key(NULL, artist) AS seed_key
         FROM songs
         WHERE seed_key IS NOT NULL
         GROUP BY seed_key",
    )?;
    for item in stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })? {
        let r = item?;
        let key = normalize_artist_key(&r.0);
        artist_meta.insert(
            key,
            (
                r.0.trim().to_string(),
                r.1.map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty()),
                r.2.max(0) as u64,
            ),
        );
    }

    // Fill missing MBIDs from artist_profiles.
    let mut stmt = conn.prepare(
        "SELECT artist_key, musicbrainz_artist_id FROM artist_profiles WHERE musicbrainz_artist_id IS NOT NULL",
    )?;
    for item in stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })? {
        let r = item?;
        let key = normalize_artist_key(&r.0);
        let mbid = r.1.trim().to_lowercase();
        if mbid.is_empty() {
            continue;
        }
        artist_meta
            .entry(key)
            .and_modify(|m| {
                if m.1.is_none() {
                    m.1 = Some(mbid.clone());
                }
            })
            .or_insert_with(|| (r.0.trim().to_string(), Some(mbid), 0));
    }

    // Artists excluded from Personal Stats (#130) never seed Discover on
    // their own; an explicit "more like this" below still can.
    match crate::genre_aliases::GenreAliases::load(conn)
        .and_then(|aliases| crate::stats::StatsExclusions::load(conn, &aliases))
    {
        Ok(exclusions) => artist_meta.retain(|key, _| !exclusions.excludes_artist(key)),
        Err(e) => log::warn!("Discover: failed to load stats exclusions: {e}"),
    }

    let mut chosen: HashMap<String, DiscoverSeed> = HashMap::new();

    // 1. Feedback seeds ("more_like_this"), up to ~20% (10 slots).
    let feedback_limit = MAX_SEEDS / 5;
    let mut stmt = conn.prepare(
        "SELECT artist_key, artist_name, musicbrainz_artist_id
         FROM discover_feedback
         WHERE kind = 'more_like_this' AND (expires_at IS NULL OR expires_at > ?1)
         ORDER BY created_at DESC
         LIMIT ?2",
    )?;
    for item in stmt.query_map(params![now, feedback_limit as i64], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })? {
        let r = item?;
        let key = normalize_artist_key(&r.0);
        let (name, meta_mbid, plays) = artist_meta
            .get(&key)
            .cloned()
            .unwrap_or_else(|| (r.1.clone(), None, 0));
        let mbid =
            r.2.map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .or(meta_mbid);
        if mbid.is_none() {
            continue;
        }
        let weight = DiscoverSeed::compute_weight(SeedSource::Feedback, plays);
        chosen.insert(
            key.clone(),
            DiscoverSeed {
                artist_key: key.clone(),
                artist_name: name,
                mbid,
                source: SeedSource::Feedback,
                play_count: plays,
                weight,
                tags: tags_map.get(&key).cloned().unwrap_or_default(),
            },
        );
    }

    // 2. History (90 days + all-time) and loved/highly-rated (~60% of remaining).
    let remaining_after_feedback = MAX_SEEDS.saturating_sub(chosen.len());
    let history_target = (remaining_after_feedback * 6) / 10;
    let ninety_days_ago = now - 90 * 86_400;

    let mut stmt = conn.prepare(&format!(
        "SELECT effective_artist_key(NULL, s.artist) AS seed_key, COUNT(*) AS recent_plays
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1 AND seed_key IS NOT NULL
           AND {SONG_EXCLUSION_FILTER}
         GROUP BY seed_key
         ORDER BY recent_plays DESC
         LIMIT 40"
    ))?;
    for item in stmt.query_map(params![ninety_days_ago], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })? {
        let r = item?;
        if chosen.len() >= feedback_limit + history_target {
            break;
        }
        let key = normalize_artist_key(&r.0);
        if chosen.contains_key(&key) {
            continue;
        }
        let Some((name, mbid, plays)) = artist_meta.get(&key).cloned() else {
            continue;
        };
        if mbid.is_none() {
            continue;
        }
        let weight = DiscoverSeed::compute_weight(SeedSource::LocalPlays, plays.max(r.1 as u64));
        chosen.insert(
            key.clone(),
            DiscoverSeed {
                artist_key: key.clone(),
                artist_name: name,
                mbid,
                source: SeedSource::LocalPlays,
                play_count: plays,
                weight,
                tags: tags_map.get(&key).cloned().unwrap_or_default(),
            },
        );
    }

    // Loved / highly rated artists (rating >= 4.0 or loved = 1).
    let mut stmt = conn.prepare(&format!(
        "SELECT effective_artist_key(NULL, s.artist) AS seed_key,
                MAX(s.loved) AS is_loved, MAX(s.rating) AS max_rating
         FROM songs s
         WHERE seed_key IS NOT NULL
           AND (s.loved = 1 OR s.rating >= 4.0)
           AND {SONG_EXCLUSION_FILTER}
         GROUP BY seed_key
         ORDER BY is_loved DESC, max_rating DESC
         LIMIT 40"
    ))?;
    for item in stmt.query_map([], |row| row.get::<_, String>(0))? {
        let artist = item?;
        if chosen.len() >= feedback_limit + history_target {
            break;
        }
        let key = normalize_artist_key(&artist);
        if chosen.contains_key(&key) {
            continue;
        }
        let Some((name, mbid, plays)) = artist_meta.get(&key).cloned() else {
            continue;
        };
        if mbid.is_none() {
            continue;
        }
        let weight = DiscoverSeed::compute_weight(SeedSource::Loved, plays);
        chosen.insert(
            key.clone(),
            DiscoverSeed {
                artist_key: key.clone(),
                artist_name: name,
                mbid,
                source: SeedSource::Loved,
                play_count: plays,
                weight,
                tags: tags_map.get(&key).cloned().unwrap_or_default(),
            },
        );
    }

    // 3. Library sample for the remainder up to MAX_SEEDS.
    type ArtistMetaEntry = (String, (String, Option<String>, u64));
    let mut remaining_library: Vec<ArtistMetaEntry> = artist_meta
        .into_iter()
        .filter(|(k, (_, mbid, _))| mbid.is_some() && !chosen.contains_key(k))
        .collect();
    remaining_library.sort_by(|a, b| b.1 .2.cmp(&a.1 .2).then_with(|| a.0.cmp(&b.0)));

    for (key, (name, mbid, plays)) in remaining_library {
        if chosen.len() >= MAX_SEEDS {
            break;
        }
        let source = if plays > 0 {
            SeedSource::LocalPlays
        } else {
            SeedSource::LibrarySample
        };
        let weight = DiscoverSeed::compute_weight(source, plays);
        chosen.insert(
            key.clone(),
            DiscoverSeed {
                artist_key: key.clone(),
                artist_name: name,
                mbid,
                source,
                play_count: plays,
                weight,
                tags: tags_map.get(&key).cloned().unwrap_or_default(),
            },
        );
    }

    let mut seeds: Vec<DiscoverSeed> = chosen.into_values().collect();
    seeds.sort_by(|a, b| {
        b.weight
            .partial_cmp(&a.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(seeds)
}

/// Marks the saved recommendations out of date so the next request rebuilds
/// them (e.g. after a stats exclusion changes which artists may seed them).
/// They are kept, so first-seen dates and official links carry over.
pub fn expire_cache(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute("UPDATE discover_recommendations SET updated_at = 0", [])?;
    Ok(())
}

fn load_cached_recommendations(
    conn: &Connection,
) -> rusqlite::Result<(Vec<DiscoverRecommendation>, Option<i64>)> {
    let mut items = Vec::new();
    let mut latest_updated: Option<i64> = None;

    let feedback_rows: HashMap<String, FeedbackKind> = {
        let now = crate::clock::unix_now();
        load_active_feedback(conn, now)?
            .into_iter()
            .map(|f| (f.artist_key, f.kind))
            .collect()
    };

    let mut stmt = conn.prepare(
        "SELECT artist_key, artist_name, musicbrainz_artist_id, official_url, score, reasons_json, matched_tags_json, first_seen_at, updated_at
         FROM discover_recommendations
         ORDER BY rank ASC",
    )?;
    for item in stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, f64>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, i64>(7)?,
            row.get::<_, i64>(8)?,
        ))
    })? {
        let r = item?;
        let key = normalize_artist_key(&r.0);
        if feedback_rows.get(&key) == Some(&FeedbackKind::NotInterested) {
            continue;
        }
        let reasons: Vec<DiscoverReason> = serde_json::from_str(&r.5).unwrap_or_default();
        let matched_tags: Vec<String> = serde_json::from_str(&r.6).unwrap_or_default();
        latest_updated = Some(latest_updated.map_or(r.8, |cur| cur.max(r.8)));
        items.push(DiscoverRecommendation {
            artist_key: key.clone(),
            artist_name: r.1,
            musicbrainz_artist_id: r.2,
            official_url: r.3,
            score: r.4,
            reasons,
            matched_tags,
            feedback: feedback_rows.get(&key).copied(),
            first_seen_at: r.7,
        });
    }

    Ok((items, latest_updated))
}

fn persist_recommendations(
    conn: &Connection,
    items: &[DiscoverRecommendation],
    now: i64,
) -> Result<(), String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM discover_recommendations", [])
        .map_err(|e| e.to_string())?;

    for (idx, item) in items.iter().enumerate() {
        let reasons_json = serde_json::to_string(&item.reasons).unwrap_or_else(|_| "[]".into());
        let tags_json = serde_json::to_string(&item.matched_tags).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO discover_recommendations
             (artist_key, artist_name, musicbrainz_artist_id, official_url, score, reasons_json, matched_tags_json, first_seen_at, updated_at, rank)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                item.artist_key,
                item.artist_name,
                item.musicbrainz_artist_id,
                item.official_url,
                item.score,
                reasons_json,
                tags_json,
                item.first_seen_at,
                now,
                idx as i64,
            ],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.commit().map_err(|e| e.to_string())
}

async fn resolve_labs_hits_for_mbids(
    db: &Arc<Database>,
    mbids: Vec<String>,
    online_enabled: bool,
    now: i64,
) -> HashMap<String, Vec<SimilarArtistHit>> {
    let mut hits_by_mbid: HashMap<String, Vec<SimilarArtistHit>> = HashMap::new();
    let mut misses = Vec::new();

    let cached = crate::db::run_blocking(db, {
        let mbids = mbids.clone();
        move |conn| {
            let mut out = HashMap::new();
            let mut stmt = conn.prepare(
                "SELECT payload_json, fetched_at FROM discover_similar_cache WHERE seed_mbid = ?1",
            )?;
            for mbid in mbids {
                if let Ok((json, fetched_at)) = stmt.query_row(params![&mbid], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                }) {
                    if now - fetched_at < SIMILAR_CACHE_TTL_SECS {
                        if let Ok(hits) = serde_json::from_str::<Vec<SimilarArtistHit>>(&json) {
                            out.insert(mbid, hits);
                        }
                    }
                }
            }
            Ok(out)
        }
    })
    .await
    .unwrap_or_else(|e| {
        // Fetch everything rather than recommend from nothing.
        log::warn!("Discover: failed to read the similar-artist cache: {e}");
        HashMap::new()
    });
    for mbid in mbids {
        if let Some(hits) = cached.get(&mbid) {
            hits_by_mbid.insert(mbid, hits.clone());
        } else {
            misses.push(mbid);
        }
    }

    if misses.is_empty() || !online_enabled {
        return hits_by_mbid;
    }

    let Ok(client) = reqwest::Client::builder()
        .timeout(LABS_TIMEOUT)
        .user_agent(crate::APP_USER_AGENT)
        .build()
    else {
        return hits_by_mbid;
    };

    let mut fetched_to_cache: Vec<(String, Vec<SimilarArtistHit>)> = Vec::new();
    for chunk in misses.chunks(LABS_CONCURRENCY) {
        let mut join_set = JoinSet::new();
        for mbid in chunk {
            let client = client.clone();
            let mbid = mbid.clone();
            join_set.spawn(async move {
                let hits = listenbrainz_labs::fetch_similar_artists(&client, &mbid).await;
                (mbid, hits)
            });
        }
        while let Some(res) = join_set.join_next().await {
            match res {
                Ok((mbid, Ok(hits))) => {
                    hits_by_mbid.insert(mbid.clone(), hits.clone());
                    fetched_to_cache.push((mbid, hits));
                }
                // Not cached, so the next refresh asks again instead of
                // treating a failed lookup as "no similar artists" for a week.
                Ok((mbid, Err(e))) => {
                    log::debug!("Discover: similar artists for {mbid} unavailable: {e}")
                }
                Err(e) => log::warn!("Discover: similar-artist lookup task failed: {e}"),
            }
        }
    }

    if !fetched_to_cache.is_empty() {
        if let Err(e) = crate::db::run_blocking(db, move |conn| {
            let mut stmt = conn.prepare(
                "INSERT INTO discover_similar_cache (seed_mbid, payload_json, fetched_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(seed_mbid) DO UPDATE SET payload_json = excluded.payload_json, fetched_at = excluded.fetched_at",
            )?;
            for (mbid, hits) in fetched_to_cache {
                stmt.execute(params![mbid, serde_json::to_string(&hits)?, now])?;
            }
            Ok(())
        })
        .await
        {
            log::warn!("Discover: failed to cache similar artists: {e}");
        }
    }

    hits_by_mbid
}

/// Returns daily-cached library-wide artist recommendations, refreshing from
/// ListenBrainz Labs when stale (>24 h) or `force_refresh` is true and online
/// services are enabled.
pub async fn get_or_refresh(
    db: &Arc<Database>,
    force_refresh: bool,
) -> Result<DiscoverResponse, String> {
    let now = crate::clock::unix_now();
    let (online_enabled, mut cached_items, cached_updated) = crate::db::run_blocking(db, |conn| {
        let online = crate::commands::context::is_online_enabled(conn);
        let (items, updated) = load_cached_recommendations(conn)?;
        Ok((online, items, updated))
    })
    .await
    .map_err(|e| e.to_string())?;

    let is_fresh = cached_updated.is_some_and(|ts| now - ts < DAILY_REFRESH_SECS);
    if !online_enabled || (!force_refresh && is_fresh && !cached_items.is_empty()) {
        if online_enabled
            && cached_items
                .iter()
                .any(|i| i.official_url.is_none() && i.musicbrainz_artist_id.is_some())
        {
            // Backfill missing official_url entries on cached recommendations
            // (e.g. items ranked #9+ from older caches or prior transient 503s).
            let newly_resolved = enrich_official_urls(
                &mut cached_items,
                &HashMap::new(),
                OFFICIAL_URL_CACHE_BACKFILL_CAP,
            )
            .await;
            if !newly_resolved.is_empty() {
                // Best effort: the links are already on the items returned.
                if let Err(e) = crate::db::run_blocking(db, move |conn| {
                    let mut stmt = conn.prepare(
                        "UPDATE discover_recommendations SET official_url = ?1 WHERE artist_key = ?2",
                    )?;
                    for (key, url) in newly_resolved {
                        stmt.execute(params![url, key])?;
                    }
                    Ok(())
                })
                .await
                {
                    log::warn!("Discover: failed to save official links: {e}");
                }
            }
        }
        return Ok(DiscoverResponse {
            items: cached_items,
            online_enabled,
            updated_at: cached_updated,
        });
    }

    let (seeds, library_artist_keys, library_mbids, feedback, prior_first_seen) =
        crate::db::run_blocking(db, move |conn| {
            let seeds = collect_seeds(conn, now)?;
            let (lib_keys, lib_mbids) = collect_library_sets(conn)?;
            let feedback = load_active_feedback(conn, now)?;
            let mut prior = HashMap::new();
            let mut stmt =
                conn.prepare("SELECT artist_key, first_seen_at FROM discover_recommendations")?;
            for item in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                let (key, first_seen) = item?;
                prior.insert(normalize_artist_key(&key), first_seen);
            }
            Ok((seeds, lib_keys, lib_mbids, feedback, prior))
        })
        .await
        .map_err(|e| e.to_string())?;

    let seed_mbids: Vec<String> = seeds
        .iter()
        .filter_map(|s| s.mbid.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let hits_by_mbid = resolve_labs_hits_for_mbids(db, seed_mbids, online_enabled, now).await;

    let mut hits_by_seed: HashMap<String, Vec<SimilarArtistHit>> = HashMap::new();
    for seed in &seeds {
        if let Some(ref mbid) = seed.mbid {
            if let Some(hits) = hits_by_mbid.get(mbid) {
                hits_by_seed.insert(seed.artist_key.clone(), hits.clone());
            }
        }
    }

    // First hop scoring.
    let hop1 = compute_recommendations(&DiscoverInput {
        now,
        seeds: seeds.clone(),
        hits_by_seed: hits_by_seed.clone(),
        library_artist_keys: library_artist_keys.clone(),
        library_mbids: library_mbids.clone(),
        feedback: feedback.clone(),
        prior_first_seen: prior_first_seen.clone(),
        max_results: MAX_RECOMMENDATIONS,
    });

    // Optional second hop: top results with MBIDs become seeds at 0.55x weight.
    let mut second_hop_seeds = seeds;
    let mut second_hop_mbids = Vec::new();
    for rec in hop1.iter().take(SECOND_HOP_SEED_CAP) {
        if let Some(ref mbid) = rec.musicbrainz_artist_id {
            if !hits_by_mbid.contains_key(mbid) {
                second_hop_mbids.push(mbid.clone());
            }
            second_hop_seeds.push(DiscoverSeed {
                artist_key: rec.artist_key.clone(),
                artist_name: rec.artist_name.clone(),
                mbid: Some(mbid.clone()),
                source: SeedSource::LibrarySample,
                play_count: 0,
                weight: SECOND_HOP_WEIGHT_FACTOR,
                tags: rec.matched_tags.clone(),
            });
        }
    }

    let mut final_items = if !second_hop_mbids.is_empty() {
        let hop2_hits =
            resolve_labs_hits_for_mbids(db, second_hop_mbids, online_enabled, now).await;
        for seed in &second_hop_seeds {
            if !hits_by_seed.contains_key(&seed.artist_key) {
                if let Some(ref mbid) = seed.mbid {
                    if let Some(hits) = hop2_hits.get(mbid) {
                        hits_by_seed.insert(seed.artist_key.clone(), hits.clone());
                    }
                }
            }
        }
        compute_recommendations(&DiscoverInput {
            now,
            seeds: second_hop_seeds,
            hits_by_seed,
            library_artist_keys,
            library_mbids,
            feedback,
            prior_first_seen,
            max_results: MAX_RECOMMENDATIONS,
        })
    } else {
        hop1
    };

    // Enrich all recommendations with their official homepage from MusicBrainz
    // (preserving any already-cached official_url).
    let prior_urls: HashMap<String, Option<String>> = cached_items
        .iter()
        .map(|c| (c.artist_key.clone(), c.official_url.clone()))
        .collect();
    enrich_official_urls(&mut final_items, &prior_urls, MAX_RECOMMENDATIONS).await;

    let items_to_store = final_items.clone();
    crate::db::run_blocking(db, move |conn| {
        persist_recommendations(conn, &items_to_store, now).map_err(anyhow::Error::msg)?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(DiscoverResponse {
        items: final_items,
        online_enabled,
        updated_at: Some(now),
    })
}

/// Enriches `items` (up to `max_lookups` MusicBrainz requests) with their
/// primary official homepage URL, reusing `prior_urls` when available and
/// returning `(artist_key, official_url)` pairs for newly resolved items.
async fn enrich_official_urls(
    items: &mut [DiscoverRecommendation],
    prior_urls: &HashMap<String, Option<String>>,
    max_lookups: usize,
) -> Vec<(String, String)> {
    let ctx_client = crate::context::ContextManager::new();
    let mut newly_resolved = Vec::new();
    let mut lookups = 0;

    for item in items.iter_mut() {
        if item.official_url.is_some() {
            continue;
        }
        if let Some(Some(existing)) = prior_urls.get(&item.artist_key) {
            item.official_url = Some(existing.clone());
            continue;
        }
        if lookups >= max_lookups {
            continue;
        }
        let Some(ref mbid) = item.musicbrainz_artist_id else {
            continue;
        };
        lookups += 1;
        if let Ok(lookup) = ctx_client.fetch_musicbrainz_artist_relations(mbid).await {
            if let Some(url) =
                crate::context::resolve_primary_official_homepage(&lookup.url_relations)
            {
                item.official_url = Some(url.clone());
                newly_resolved.push((item.artist_key.clone(), url));
            }
        }
    }

    newly_resolved
}

/// Returns contextual outside-library recommendations for a single artist
/// (for the Info Sidebar), using cached/live Labs similar artists for that
/// artist's MBID and applying active user feedback.
pub async fn get_artist_discover(
    db: &Arc<Database>,
    artist_name: &str,
) -> Result<DiscoverResponse, String> {
    let trimmed = artist_name.trim().to_string();
    if trimmed.is_empty() {
        return Ok(DiscoverResponse {
            items: Vec::new(),
            online_enabled: false,
            updated_at: None,
        });
    }

    let now = crate::clock::unix_now();
    let (
        online_enabled,
        mbid,
        tags,
        library_artist_keys,
        library_mbids,
        feedback,
        cached_official_urls,
    ) = crate::db::run_blocking(db, {
        let trimmed = trimmed.clone();
        move |conn| {
            let online = crate::commands::context::is_online_enabled(conn);
            let mbid: Option<String> = conn
                .query_row(
                    "SELECT musicbrainz_artist_id FROM artist_profiles WHERE artist_key = ?1 COLLATE NOCASE",
                    params![&trimmed],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten();
            let mbid = match mbid {
                Some(m) => Some(m),
                None => conn
                    .query_row(
                        "SELECT musicbrainz_artist_id FROM songs
                         WHERE artist = ?1 COLLATE NOCASE AND musicbrainz_artist_id IS NOT NULL
                         LIMIT 1",
                        params![&trimmed],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?,
            }
            .map(|s: String| s.trim().to_lowercase())
                .filter(|s| !s.is_empty());

            let tags_map = load_artist_tags_map(conn)?;
            let tags = tags_map
                .get(&normalize_artist_key(&trimmed))
                .cloned()
                .unwrap_or_default();
            let (lib_keys, lib_mbids) = collect_library_sets(conn)?;
            let feedback = load_active_feedback(conn, now)?;

            let mut cached_urls: HashMap<String, Option<String>> = HashMap::new();
            let mut stmt = conn.prepare(
                "SELECT artist_key, official_url FROM discover_recommendations WHERE official_url IS NOT NULL",
            )?;
            for item in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (k, v) = item?;
                cached_urls.insert(normalize_artist_key(&k), Some(v));
            }

            Ok((online, mbid, tags, lib_keys, lib_mbids, feedback, cached_urls))
        }
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(mbid) = mbid else {
        return Ok(DiscoverResponse {
            items: Vec::new(),
            online_enabled,
            updated_at: None,
        });
    };

    let hits_by_mbid =
        resolve_labs_hits_for_mbids(db, vec![mbid.clone()], online_enabled, now).await;
    let seed_key = normalize_artist_key(&trimmed);
    let mut hits_by_seed = HashMap::new();
    if let Some(hits) = hits_by_mbid.get(&mbid) {
        hits_by_seed.insert(seed_key.clone(), hits.clone());
    }

    let mut items = compute_recommendations(&DiscoverInput {
        now,
        seeds: vec![DiscoverSeed {
            artist_key: seed_key,
            artist_name: trimmed,
            mbid: Some(mbid),
            source: SeedSource::Loved,
            play_count: 0,
            weight: 1.4,
            tags,
        }],
        hits_by_seed,
        library_artist_keys,
        library_mbids,
        feedback,
        prior_first_seen: HashMap::new(),
        max_results: MAX_CONTEXTUAL_RECOMMENDATIONS,
    });

    let official_url_cap = if online_enabled {
        ARTIST_DISCOVER_OFFICIAL_URL_CAP
    } else {
        0
    };
    enrich_official_urls(&mut items, &cached_official_urls, official_url_cap).await;

    Ok(DiscoverResponse {
        items,
        online_enabled,
        updated_at: Some(now),
    })
}

/// Persists (or clears when `kind` is `None`) user feedback for a recommended
/// artist and returns the updated cached recommendations.
pub async fn record_feedback(
    db: &Arc<Database>,
    input: DiscoverFeedbackInput,
) -> Result<DiscoverResponse, String> {
    let now = crate::clock::unix_now();
    let key = normalize_artist_key(&input.artist_key);
    if key.is_empty() {
        return Err("artist_key cannot be empty".into());
    }

    let (online_enabled, updated_items, updated_at) = crate::db::run_blocking(db, move |conn| {
        if let Some(kind) = input.kind {
            let ttl = match kind {
                FeedbackKind::MoreLikeThis | FeedbackKind::LessLikeThis => FEEDBACK_PREF_TTL_SECS,
                FeedbackKind::NotInterested => FEEDBACK_HIDE_TTL_SECS,
            };
            conn.execute(
                "INSERT INTO discover_feedback
                 (artist_key, artist_name, musicbrainz_artist_id, kind, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(artist_key) DO UPDATE SET
                   artist_name = excluded.artist_name,
                   musicbrainz_artist_id = COALESCE(excluded.musicbrainz_artist_id, discover_feedback.musicbrainz_artist_id),
                   kind = excluded.kind,
                   created_at = excluded.created_at,
                   expires_at = excluded.expires_at",
                params![
                    key,
                    input.artist_name.trim(),
                    input.musicbrainz_artist_id,
                    kind.as_str(),
                    now,
                    now + ttl,
                ],
            )?;
            if kind == FeedbackKind::NotInterested {
                crate::sync::record_best_effort(
                    conn,
                    luminous_sync::LocalChange::SetDismissal {
                        dismissal_key: format!("discover:{key}"),
                        dismissed: true,
                    },
                );
            }
        } else {
            let deleted = conn.execute(
                "DELETE FROM discover_feedback WHERE artist_key = ?1 COLLATE NOCASE",
                params![key],
            )?;
            if deleted > 0 {
                crate::sync::record_best_effort(
                    conn,
                    luminous_sync::LocalChange::SetDismissal {
                        dismissal_key: format!("discover:{key}"),
                        dismissed: false,
                    },
                );
            }
        }

        let online = crate::commands::context::is_online_enabled(conn);
        let (items, updated) = load_cached_recommendations(conn)?;
        Ok((online, items, updated))
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(DiscoverResponse {
        items: updated_items,
        online_enabled,
        updated_at,
    })
}

/// Marks an artist "not interested", or clears that, as another PC did.
pub(crate) fn apply_synced_dismissal(
    conn: &Connection,
    artist: &str,
    dismissed: bool,
) -> rusqlite::Result<()> {
    let name = artist.trim();
    let key = name.to_lowercase();
    if key.is_empty() {
        return Ok(());
    }
    if dismissed {
        let now = crate::clock::unix_now();
        let ttl: i64 = 180 * 86_400;
        conn.execute(
            "INSERT INTO discover_feedback (artist_key, artist_name, musicbrainz_artist_id, kind, created_at, expires_at)
             VALUES (?1, ?2, NULL, 'not_interested', ?3, ?4)
             ON CONFLICT(artist_key) DO UPDATE SET
                kind = 'not_interested',
                created_at = excluded.created_at,
                expires_at = excluded.expires_at",
            rusqlite::params![key, name, now, now + ttl],
        )?;
    } else {
        conn.execute(
            "DELETE FROM discover_feedback WHERE artist_key = ?1 COLLATE NOCASE",
            rusqlite::params![key],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_seed(name: &str, weight: f64, tags: &[&str]) -> DiscoverSeed {
        DiscoverSeed {
            artist_key: normalize_artist_key(name),
            artist_name: name.to_string(),
            mbid: Some(format!("mbid-{}", normalize_artist_key(name))),
            source: SeedSource::LocalPlays,
            play_count: 10,
            weight,
            tags: tags.iter().map(|t| t.to_string()).collect(),
        }
    }

    fn make_hit(name: &str, score: f64) -> SimilarArtistHit {
        SimilarArtistHit {
            artist_mbid: Some(format!("mbid-{}", normalize_artist_key(name))),
            name: name.to_string(),
            score,
        }
    }

    #[test]
    fn collect_seeds_skips_stats_excluded_artists() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let now = 1_800_000_000_i64;
        for (id, artist) in [(1, "Kept Band"), (2, "Hidden Band")] {
            conn.execute(
                "INSERT INTO songs (id, path, title, artist, musicbrainz_artist_id, playcount, loved)
                 VALUES (?1, ?2, 'T', ?3, ?4, 5, 1)",
                params![id, format!("/m/{id}.flac"), artist, format!("mbid-{id}")],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, ?2)",
                params![id, now - 86_400],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO stats_exclusions (entity_type, entity_key) VALUES ('artist', 'Hidden Band')",
            [],
        )
        .unwrap();

        let seeds = collect_seeds(&conn, now).unwrap();
        let keys: Vec<&str> = seeds.iter().map(|s| s.artist_key.as_str()).collect();
        assert_eq!(keys, vec!["kept band"]);
        assert_eq!(seeds[0].play_count, 5);
    }

    #[test]
    fn multi_artist_songs_seed_their_first_artist_and_own_every_artist() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (id, path, title, artist, album_artist, musicbrainz_artist_id, playcount)
             VALUES (1, '/1.flac', 'T', 'Lead; Guest', 'Various Artists', 'mbid-lead', 3)",
            [],
        )
        .unwrap();

        let seeds = collect_seeds(&conn, 1_800_000_000).unwrap();
        let named: Vec<(&str, &str)> = seeds
            .iter()
            .map(|s| (s.artist_key.as_str(), s.artist_name.as_str()))
            .collect();
        assert_eq!(named, vec![("lead", "Lead")]);

        let (names, _) = collect_library_sets(&conn).unwrap();
        for artist in ["lead", "guest", "various artists"] {
            assert!(names.contains(artist), "{artist} missing from {names:?}");
        }
    }

    #[test]
    fn excludes_library_and_not_interested_artists() {
        let seeds = vec![make_seed("Slowdive", 1.5, &["shoegaze", "dream pop"])];
        let mut hits_by_seed = HashMap::new();
        hits_by_seed.insert(
            "slowdive".into(),
            vec![
                make_hit("Beach House", 0.9), // in library
                make_hit("Grouper", 0.8),     // not interested
                make_hit("Cocteau Twins", 0.85),
            ],
        );

        let recs = compute_recommendations(&DiscoverInput {
            now: 1_000_000,
            seeds,
            hits_by_seed,
            library_artist_keys: HashSet::from(["beach house".into()]),
            library_mbids: HashSet::new(),
            feedback: vec![FeedbackEntry {
                artist_key: "grouper".into(),
                artist_name: "Grouper".into(),
                kind: FeedbackKind::NotInterested,
                tags: vec![],
            }],
            prior_first_seen: HashMap::new(),
            max_results: 10,
        });

        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].artist_name, "Cocteau Twins");
        assert_eq!(recs[0].reasons[0].artist_name, "Slowdive");
    }

    #[test]
    fn feedback_more_and_less_adjusts_ranking() {
        let seeds = vec![make_seed("Slowdive", 1.5, &["shoegaze"])];
        let mut hits_by_seed = HashMap::new();
        hits_by_seed.insert(
            "slowdive".into(),
            vec![make_hit("Artist A", 0.85), make_hit("Artist B", 0.80)],
        );

        let recs = compute_recommendations(&DiscoverInput {
            now: 1_000_000,
            seeds,
            hits_by_seed,
            library_artist_keys: HashSet::new(),
            library_mbids: HashSet::new(),
            feedback: vec![
                FeedbackEntry {
                    artist_key: "artist a".into(),
                    artist_name: "Artist A".into(),
                    kind: FeedbackKind::LessLikeThis,
                    tags: vec![],
                },
                FeedbackEntry {
                    artist_key: "artist b".into(),
                    artist_name: "Artist B".into(),
                    kind: FeedbackKind::MoreLikeThis,
                    tags: vec![],
                },
            ],
            prior_first_seen: HashMap::new(),
            max_results: 10,
        });

        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].artist_name, "Artist B");
        assert_eq!(recs[0].feedback, Some(FeedbackKind::MoreLikeThis));
        assert_eq!(recs[1].artist_name, "Artist A");
        assert_eq!(recs[1].feedback, Some(FeedbackKind::LessLikeThis));
    }

    #[test]
    fn age_penalty_decays_older_picks() {
        let seeds = vec![make_seed("Slowdive", 1.5, &["shoegaze"])];
        let mut hits_by_seed = HashMap::new();
        hits_by_seed.insert(
            "slowdive".into(),
            vec![make_hit("Old Pick", 0.85), make_hit("Fresh Pick", 0.84)],
        );

        let now = 1_000_000;
        let recs = compute_recommendations(&DiscoverInput {
            now,
            seeds,
            hits_by_seed,
            library_artist_keys: HashSet::new(),
            library_mbids: HashSet::new(),
            feedback: vec![],
            prior_first_seen: HashMap::from([("old pick".into(), now - 10 * 86_400)]),
            max_results: 10,
        });

        assert_eq!(recs[0].artist_name, "Fresh Pick");
    }

    #[test]
    fn diversity_rerank_penalizes_repeated_seeds_and_tags() {
        let seeds = vec![
            make_seed("Slowdive", 1.5, &["shoegaze"]),
            make_seed("Burial", 1.5, &["dubstep"]),
        ];
        let mut hits_by_seed = HashMap::new();
        hits_by_seed.insert(
            "slowdive".into(),
            vec![make_hit("Shoegaze 1", 0.90), make_hit("Shoegaze 2", 0.89)],
        );
        hits_by_seed.insert("burial".into(), vec![make_hit("Dubstep 1", 0.88)]);

        let recs = compute_recommendations(&DiscoverInput {
            now: 1_000_000,
            seeds,
            hits_by_seed,
            library_artist_keys: HashSet::new(),
            library_mbids: HashSet::new(),
            feedback: vec![],
            prior_first_seen: HashMap::new(),
            max_results: 3,
        });

        assert_eq!(recs.len(), 3);
        // Second pick should be Dubstep 1 rather than Shoegaze 2 due to seed+tag diversity penalty.
        assert_eq!(recs[0].artist_name, "Shoegaze 1");
        assert_eq!(recs[1].artist_name, "Dubstep 1");
    }
}
