//! Live "context" enrichment for the Details pane — MusicBrainz release-group
//! ratings/genres/tags, an artist's Wikidata-linked Wikipedia bio, and
//! CritiqueBrainz reviews. Each fetch function here is independently
//! fallible; callers (see `commands::context::get_song_context`) treat a
//! failure in one source as "nothing from that source" rather than failing
//! the whole request, so one dead API never blanks out the rest of the panel.
//!
//! TheAudioDB is deliberately not included: its free tier shares a single
//! rate-limited test key across every app that uses it, which doesn't scale
//! to Luminous's whole userbase hitting it at once (see issue #23).

use crate::user_error::UserError;
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::sync::watch;

// ---------------------------------------------------------------------------
// In-flight request coalescer (SingleFlight) — ensures that concurrent
// calls for the same artist or release group share a single in-flight operation
// rather than duplicating network requests or racing writes.
// ---------------------------------------------------------------------------

struct FlightGuard<T: Clone> {
    in_flight: Arc<Mutex<HashMap<String, watch::Receiver<Option<T>>>>>,
    key: String,
}

impl<T: Clone> Drop for FlightGuard<T> {
    fn drop(&mut self) {
        let mut map = self.in_flight.lock();
        map.remove(&self.key);
    }
}

#[derive(Clone, Default)]
pub struct FlightGroup<T: Clone> {
    in_flight: Arc<Mutex<HashMap<String, watch::Receiver<Option<T>>>>>,
}

impl<T: Clone + Send + 'static> FlightGroup<T> {
    pub fn new() -> Self {
        Self {
            in_flight: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn work<F, Fut>(&self, key: &str, f: F) -> T
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = T>,
    {
        enum FlightAction<T> {
            Wait(watch::Receiver<Option<T>>),
            Leader(watch::Sender<Option<T>>),
        }

        let action = {
            let mut map = self.in_flight.lock();
            if let Some(rx) = map.get(key) {
                FlightAction::Wait(rx.clone())
            } else {
                let (tx, rx) = watch::channel(None);
                map.insert(key.to_string(), rx);
                FlightAction::Leader(tx)
            }
        };

        match action {
            FlightAction::Leader(tx) => {
                let _guard = FlightGuard {
                    in_flight: self.in_flight.clone(),
                    key: key.to_string(),
                };
                let result = f().await;
                let _ = tx.send(Some(result.clone()));
                result
            }
            FlightAction::Wait(mut rx) => {
                while rx.borrow().is_none() {
                    if rx.changed().await.is_err() {
                        break;
                    }
                }
                if let Some(val) = rx.borrow().clone() {
                    return val;
                }
                f().await
            }
        }
    }
}

type ArtistFlightResult = (
    Result<MusicBrainzArtistDetails, String>,
    Result<Option<WikipediaSummary>, String>,
);

pub static ARTIST_FLIGHT: LazyLock<FlightGroup<ArtistFlightResult>> =
    LazyLock::new(FlightGroup::new);

type ReleaseGroupFlightResult = (
    Result<MusicBrainzReleaseGroupData, String>,
    Result<CritiqueBrainzData, String>,
);

pub static RELEASE_GROUP_FLIGHT: LazyLock<FlightGroup<ReleaseGroupFlightResult>> =
    LazyLock::new(FlightGroup::new);

pub static ARTIST_EVENTS_FLIGHT: LazyLock<FlightGroup<Result<Vec<ArtistEvent>, String>>> =
    LazyLock::new(FlightGroup::new);

pub static STATION_CONTEXT_FLIGHT: LazyLock<
    FlightGroup<Result<StationContextLookupResult, String>>,
> = LazyLock::new(FlightGroup::new);

// ---------------------------------------------------------------------------
// MusicBrainz rate limiting — MetaBrainz asks for roughly one request per
// second per client. This is a process-global constraint (their servers
// don't care which `ContextManager` instance made the call), so the limiter
// is a module-level static rather than per-instance state.
// ---------------------------------------------------------------------------

const MB_MIN_INTERVAL: Duration = Duration::from_millis(1100);

static MB_NEXT_SLOT: LazyLock<Mutex<Instant>> = LazyLock::new(|| Mutex::new(Instant::now()));

/// Reserves the next available MusicBrainz request slot and returns how long
/// the caller should wait before sending. Pure w.r.t. `last`/`now`/`min_interval`
/// so the serialization behavior is unit-testable without real sleeping —
/// see `test_reserve_next_slot_serializes_calls`.
fn reserve_next_slot(last: &mut Instant, now: Instant, min_interval: Duration) -> Duration {
    let next_available = if *last > now { *last } else { now };
    let wait = next_available.saturating_duration_since(now);
    *last = next_available + min_interval;
    wait
}

async fn throttle_musicbrainz() {
    let wait = {
        let mut slot = MB_NEXT_SLOT.lock();
        reserve_next_slot(&mut slot, Instant::now(), MB_MIN_INTERVAL)
    };
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

// ---------------------------------------------------------------------------
// Public result types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MusicBrainzReleaseGroupData {
    pub rating: Option<f32>,
    pub rating_votes: Option<u32>,
    /// Merged, de-duplicated genres + tags, most-tagged first, capped to a
    /// UI-friendly count.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CritiqueBrainzData {
    pub average_rating: Option<f32>,
    pub review_count: u32,
    pub review_links: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WikipediaSummary {
    pub extract: String,
    pub page_url: Option<String>,
    pub thumbnail_url: Option<String>,
    /// English shown because the requested language's article failed to load, so it
    /// must not be cached as that language's answer.
    pub stand_in: bool,
}

/// Wikipedia answered and has no summary to give, so asking again won't help.
#[derive(Debug)]
struct NoSummary;

impl std::fmt::Display for NoSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Wikipedia has no summary for this article")
    }
}

impl std::error::Error for NoSummary {}

/// Tries `lang`'s article first, then English. A localized article that is missing,
/// errors out, or has an empty extract falls through to English; the English
/// attempt's own error is what propagates. English returned after the translation
/// failed for a passing reason, not [`NoSummary`], is marked as a stand-in.
async fn pick_localized_summary<F, Fut>(
    sitelinks: &HashMap<String, String>,
    lang: &str,
    fetch: F,
) -> Result<Option<WikipediaSummary>>
where
    F: Fn(String, String) -> Fut,
    Fut: std::future::Future<Output = Result<WikipediaSummary>>,
{
    let mut stand_in = false;
    if lang != "en" {
        if let Some(title) = sitelinks.get(&format!("{lang}wiki")) {
            match fetch(lang.to_string(), title.clone()).await {
                Ok(summary) => return Ok(Some(summary)),
                Err(e) => stand_in = !e.is::<NoSummary>(),
            }
        }
    }
    let Some(title) = sitelinks.get("enwiki") else {
        return Ok(None);
    };
    let summary = fetch("en".to_string(), title.clone()).await?;
    Ok(Some(WikipediaSummary {
        stand_in,
        ..summary
    }))
}

/// Station enrichment fetched from Wikidata / Wikipedia.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StationContextLookupResult {
    pub wikidata_id: Option<String>,
    pub wikipedia: Option<WikipediaSummary>,
    pub social_links: Vec<crate::models::ArtistSocialLink>,
}

// ---------------------------------------------------------------------------
// Wire-format structs (kept `Option`/`#[serde(default)]`-heavy so an
// unexpected/missing field degrades to "no data" instead of a parse error).
// ---------------------------------------------------------------------------

#[derive(Deserialize, Debug, Default)]
struct MbRating {
    value: Option<f32>,
    #[serde(rename = "votes-count")]
    votes_count: Option<u32>,
}

#[derive(Deserialize, Debug, Default)]
struct MbTagOrGenre {
    name: String,
    #[serde(default)]
    count: i64,
}

#[derive(Deserialize, Debug, Default)]
struct MbReleaseGroupResponse {
    #[serde(default)]
    rating: Option<MbRating>,
    #[serde(default)]
    tags: Vec<MbTagOrGenre>,
    #[serde(default)]
    genres: Vec<MbTagOrGenre>,
}

#[derive(Deserialize, Debug, Default)]
struct MbUrlRef {
    resource: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct MbRelation {
    #[serde(rename = "type")]
    rel_type: Option<String>,
    #[serde(default)]
    url: Option<MbUrlRef>,
    /// True when MusicBrainz editors have marked this relationship as no
    /// longer current (e.g. a label's official site died and was replaced by
    /// an archive.org snapshot, or an artist changed labels/socials).
    /// Relations we surface as live links (official homepage, social links,
    /// etc.) are filtered to `!ended` so a defunct/archival URL doesn't get
    /// presented as the current one.
    #[serde(default)]
    ended: bool,
}

#[derive(Deserialize, Debug, Default)]
struct MbLifeSpan {
    begin: Option<String>,
    end: Option<String>,
    ended: Option<bool>,
}

#[derive(Deserialize, Debug, Default)]
struct MbArea {
    id: Option<String>,
    name: Option<String>,
    /// Present only when the area *is* a country (a city or state has none).
    #[serde(default, rename = "iso-3166-1-codes")]
    iso_3166_1_codes: Vec<String>,
}

#[derive(Deserialize, Debug, Default)]
struct MbArtistResponse {
    /// ISO 3166-1 alpha-2 code MusicBrainz derives from the area hierarchy, so
    /// it is set even when `area` is a city or state (#2095).
    country: Option<String>,
    #[serde(rename = "sort-name")]
    sort_name: Option<String>,
    #[serde(rename = "type")]
    artist_type: Option<String>,
    gender: Option<String>,
    #[serde(rename = "life-span")]
    life_span: Option<MbLifeSpan>,
    #[serde(rename = "begin-area")]
    begin_area: Option<MbArea>,
    area: Option<MbArea>,
    #[serde(default)]
    relations: Vec<MbRelation>,
}

impl MbArtistResponse {
    /// The artist's country as an uppercase alpha-2 code: MusicBrainz's own
    /// `country`, else the code of `area` when that area is itself a country.
    /// A city or state name is never read as a country (#2095).
    fn country_code(&self) -> Option<String> {
        let area_code = self
            .area
            .as_ref()
            .and_then(|a| a.iso_3166_1_codes.first())
            .map(String::as_str);
        [self.country.as_deref(), area_code]
            .into_iter()
            .find_map(crate::profiles::normalize_country_code)
    }
}

/// What "Retrieve Artist Details" reads from one MusicBrainz artist lookup:
/// the `(rel_type, url)` pairs and the artist's country code (#1123, #2095).
#[derive(Debug, Default)]
pub struct MusicBrainzArtistLookup {
    pub url_relations: Vec<(String, String)>,
    pub country: Option<String>,
}

const BLOCKED_LINK_DOMAINS: &[&str] = &["x.com", "twitter.com", "rateyourmusic.com"];

pub(crate) fn is_blacklisted_link_url(url: &str) -> bool {
    let host = match url.split("://").nth(1) {
        Some(after_scheme) => after_scheme
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_lowercase(),
        None => url
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_lowercase(),
    };
    BLOCKED_LINK_DOMAINS
        .iter()
        .any(|&domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// Normalizes a URL for duplicate detection: lowercased, scheme stripped,
/// `www.` stripped, trailing slash stripped (#1123).
pub(crate) fn normalize_url_for_dedup(url: &str) -> String {
    let mut s = url.trim().to_lowercase();
    for prefix in ["https://", "http://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    if let Some(rest) = s.strip_prefix("www.") {
        s = rest.to_string();
    }
    while s.ends_with('/') {
        s.pop();
    }
    s
}

/// Collects every `"official homepage"` relation's URL, deduped by
/// `normalize_url_for_dedup` and dropping blacklisted domains (#1123).
pub(crate) fn dedupe_official_homepages(relations: &[(String, String)]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    relations
        .iter()
        .filter(|(rel_type, _)| rel_type.eq_ignore_ascii_case("official homepage"))
        .map(|(_, url)| url.clone())
        .filter(|url| !is_blacklisted_link_url(url))
        .filter(|url| seen.insert(normalize_url_for_dedup(url)))
        .collect()
}

/// Resolves a set of candidate homepage URLs down to the ones worth keeping
/// (#1123): drops `web.archive.org` snapshots once any live homepage is known,
/// or keeps at most one archive snapshot otherwise.
pub(crate) fn resolve_homepage_urls(mut urls: Vec<String>) -> Vec<String> {
    urls.sort();
    let mut seen = std::collections::HashSet::new();
    urls.retain(|url| seen.insert(normalize_url_for_dedup(url)));
    let has_live_homepage = urls.iter().any(|u| !u.contains("web.archive.org"));
    if has_live_homepage {
        urls.retain(|u| !u.contains("web.archive.org"));
    } else {
        urls.truncate(1);
    }
    urls
}

/// Picks the single best official homepage URL from MusicBrainz `url-rels`.
pub(crate) fn resolve_primary_official_homepage(relations: &[(String, String)]) -> Option<String> {
    resolve_homepage_urls(dedupe_official_homepages(relations))
        .into_iter()
        .next()
}

/// Structured biographical details fetched from MusicBrainz's artist lookup (#1128).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct MusicBrainzArtistDetails {
    pub sort_name: Option<String>,
    pub artist_type: Option<String>,
    pub gender: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub ended: Option<bool>,
    pub begin_area_name: Option<String>,
    pub begin_area_mbid: Option<String>,
    pub area_name: Option<String>,
    pub area_mbid: Option<String>,
    /// The artist's country as an uppercase alpha-2 code (see
    /// `MbArtistResponse::country_code`), never read off a city or state (#2095).
    pub country: Option<String>,
}

impl From<MbArtistResponse> for MusicBrainzArtistDetails {
    fn from(res: MbArtistResponse) -> Self {
        let country = res.country_code();
        let (begin_date, end_date, ended) = match res.life_span {
            Some(ls) => (ls.begin, ls.end, ls.ended),
            None => (None, None, None),
        };
        let (begin_area_mbid, begin_area_name) = match res.begin_area {
            Some(a) => (a.id, a.name),
            None => (None, None),
        };
        let (area_mbid, area_name) = match res.area {
            Some(a) => (a.id, a.name),
            None => (None, None),
        };
        Self {
            sort_name: res.sort_name,
            artist_type: res.artist_type,
            gender: res.gender,
            begin_date,
            end_date,
            ended,
            begin_area_name,
            begin_area_mbid,
            area_name,
            area_mbid,
            country,
        }
    }
}

/// Structured live concert/event details fetched from MusicBrainz's event browse (#1431).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct ArtistEvent {
    pub id: String,
    pub name: String,
    pub event_type: Option<String>,
    pub begin_date: Option<String>,
    pub end_date: Option<String>,
    pub time: Option<String>,
    pub cancelled: bool,
    pub venue_name: Option<String>,
    pub venue_address: Option<String>,
    pub venue_city: Option<String>,
    pub venue_country: Option<String>,
    pub venue_latitude: Option<f64>,
    pub venue_longitude: Option<f64>,
    #[serde(default)]
    pub ticket_urls: Vec<String>,
    #[serde(default)]
    pub event_urls: Vec<String>,
    pub disambiguation: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct MbEventResponse {
    #[serde(default)]
    events: Vec<MbEventItem>,
}

#[derive(Deserialize, Debug, Default)]
struct MbCoordinates {
    latitude: Option<f64>,
    longitude: Option<f64>,
}

#[derive(Deserialize, Debug, Default)]
struct MbEventPlace {
    #[allow(dead_code)]
    id: Option<String>,
    name: Option<String>,
    address: Option<String>,
    coordinates: Option<MbCoordinates>,
    area: Option<MbArea>,
}

#[derive(Deserialize, Debug, Default)]
struct MbEventRelation {
    #[serde(rename = "type", default)]
    rel_type: Option<String>,
    #[serde(default)]
    place: Option<MbEventPlace>,
    #[serde(default)]
    area: Option<MbArea>,
    #[serde(default)]
    url: Option<MbUrlRef>,
}

#[derive(Deserialize, Debug, Default)]
struct MbEventItem {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    event_type: Option<String>,
    #[serde(default)]
    disambiguation: Option<String>,
    #[serde(default)]
    time: Option<String>,
    #[serde(default)]
    cancelled: Option<bool>,
    #[serde(rename = "life-span", default)]
    life_span: Option<MbLifeSpan>,
    #[serde(default)]
    relations: Vec<MbEventRelation>,
}

impl From<MbEventItem> for ArtistEvent {
    fn from(item: MbEventItem) -> Self {
        let (begin_date, end_date) = match item.life_span {
            Some(ls) => (ls.begin, ls.end),
            None => (None, None),
        };

        let mut venue_name = None;
        let mut venue_address = None;
        let mut venue_city = None;
        let mut venue_country = None;
        let mut venue_latitude = None;
        let mut venue_longitude = None;
        let mut ticket_urls = Vec::new();
        let mut event_urls = Vec::new();

        for rel in item.relations {
            if let Some(place) = rel.place {
                if venue_name.is_none() {
                    venue_name = place.name;
                }
                if venue_address.is_none() {
                    venue_address = place.address.filter(|s| !s.trim().is_empty());
                }
                if let Some(coords) = place.coordinates {
                    if venue_latitude.is_none() {
                        venue_latitude = coords.latitude;
                    }
                    if venue_longitude.is_none() {
                        venue_longitude = coords.longitude;
                    }
                }
                if let Some(area) = place.area {
                    if venue_city.is_none() {
                        venue_city = area.name;
                    }
                }
            }
            if let Some(area) = rel.area {
                if rel.rel_type.as_deref() == Some("held in") || venue_city.is_none() {
                    if venue_city.is_none() {
                        venue_city = area.name;
                    } else if venue_country.is_none() {
                        venue_country = area.name;
                    }
                }
            }
            if let Some(url_ref) = rel.url.and_then(|u| u.resource) {
                if !url_ref.trim().is_empty() {
                    let rel_type = rel.rel_type.as_deref().unwrap_or("").to_lowercase();
                    if rel_type.contains("ticket") {
                        if !ticket_urls.contains(&url_ref) {
                            ticket_urls.push(url_ref);
                        }
                    } else if !event_urls.contains(&url_ref) {
                        event_urls.push(url_ref);
                    }
                }
            }
        }

        ArtistEvent {
            id: item.id,
            name: item.name,
            event_type: item.event_type,
            begin_date,
            end_date,
            time: item.time.filter(|s| !s.trim().is_empty()),
            cancelled: item.cancelled.unwrap_or(false),
            venue_name,
            venue_address,
            venue_city,
            venue_country,
            venue_latitude,
            venue_longitude,
            ticket_urls,
            event_urls,
            disambiguation: item.disambiguation.filter(|s| !s.trim().is_empty()),
        }
    }
}

#[derive(Deserialize, Debug, Default)]
struct MbArtistCreditArtist {
    id: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct MbArtistCreditItem {
    artist: Option<MbArtistCreditArtist>,
}

#[derive(Deserialize, Debug, Default)]
struct MbReleaseGroupRelationsResponse {
    #[serde(default)]
    relations: Vec<MbRelation>,
    #[serde(default, rename = "artist-credit")]
    artist_credit: Vec<MbArtistCreditItem>,
}

/// Result of [`ContextManager::fetch_musicbrainz_release_group_relations`]:
/// the release-group's `url-rels` relations, plus the MusicBrainz artist
/// ID(s) from its `artist-credit` — authoritative for the album's artist(s),
/// distinct from (and potentially more reliable than) whatever
/// `musicbrainz_artist_id` happens to be embedded in each song's own tags
/// (#1123).
#[derive(Debug, Default, Clone)]
pub struct MusicBrainzReleaseGroupRelations {
    pub relations: Vec<(String, String)>,
    pub artist_credit_ids: Vec<String>,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataSitelink {
    title: String,
}

/// A Wikidata claim's `mainsnak.datavalue.value` — left as an untyped
/// `serde_json::Value` since its shape depends on the property (a plain
/// string for `P18`/image filename, an object for e.g. a quantity or
/// coordinate property this app doesn't otherwise consume).
#[derive(Deserialize, Debug, Default)]
struct WikidataDataValue {
    value: Option<serde_json::Value>,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataMainsnak {
    datavalue: Option<WikidataDataValue>,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataClaim {
    mainsnak: Option<WikidataMainsnak>,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataEntity {
    #[serde(default)]
    sitelinks: HashMap<String, WikidataSitelink>,
    #[serde(default)]
    claims: HashMap<String, Vec<WikidataClaim>>,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataEntityData {
    #[serde(default)]
    entities: HashMap<String, WikidataEntity>,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataSearchHit {
    id: String,
}

#[derive(Deserialize, Debug, Default)]
struct WikidataSearchResponse {
    #[serde(default)]
    search: Vec<WikidataSearchHit>,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaSearchHit {
    title: String,
    #[serde(default)]
    snippet: String,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaSearchQuery {
    #[serde(default)]
    search: Vec<WikipediaSearchHit>,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaSearchResponse {
    #[serde(default)]
    query: Option<WikipediaSearchQuery>,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaDesktopUrls {
    page: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaContentUrls {
    desktop: Option<WikipediaDesktopUrls>,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaThumbnail {
    source: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct WikipediaSummaryResponse {
    extract: Option<String>,
    #[serde(default)]
    content_urls: Option<WikipediaContentUrls>,
    #[serde(default)]
    thumbnail: Option<WikipediaThumbnail>,
}

#[derive(Deserialize, Debug, Default)]
struct CritiqueBrainzAverageRating {
    rating: Option<f32>,
}

#[derive(Deserialize, Debug, Default)]
struct CritiqueBrainzReview {
    id: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct CritiqueBrainzResponse {
    #[serde(default)]
    count: u32,
    #[serde(default)]
    average_rating: Option<CritiqueBrainzAverageRating>,
    #[serde(default)]
    reviews: Vec<CritiqueBrainzReview>,
}

const CRITIQUEBRAINZ_REVIEW_LIMIT: usize = 5;

/// Review links with `preferred` (same-language) reviews first, then the
/// remaining `others`, de-duplicated and capped at the review limit.
fn merge_review_links(
    preferred: &[CritiqueBrainzReview],
    others: &[CritiqueBrainzReview],
) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    preferred
        .iter()
        .chain(others)
        .filter_map(|r| r.id.as_ref())
        .filter(|id| seen.insert(id.as_str()))
        .take(CRITIQUEBRAINZ_REVIEW_LIMIT)
        .map(|id| format!("https://critiquebrainz.org/review/{id}"))
        .collect()
}

/// Extracts a Wikidata QID (e.g. `"Q11649"`) from a `wikidata` relation's
/// resource URL (`https://www.wikidata.org/wiki/Q11649`).
fn extract_wikidata_qid(resource_url: &str) -> Option<String> {
    let candidate = resource_url.rsplit('/').next()?;
    let candidate = candidate.trim();
    if candidate.len() > 1
        && candidate.starts_with('Q')
        && candidate[1..].chars().all(|c| c.is_ascii_digit())
    {
        Some(candidate.to_string())
    } else {
        None
    }
}

/// Merges MusicBrainz genres + tags into one de-duplicated list, most-used
/// first, capped so the UI never has to render an unbounded chip list.
fn merge_tags(genres: Vec<MbTagOrGenre>, tags: Vec<MbTagOrGenre>, cap: usize) -> Vec<String> {
    let mut merged: Vec<MbTagOrGenre> = genres;
    for tag in tags {
        if !merged
            .iter()
            .any(|g| g.name.eq_ignore_ascii_case(&tag.name))
        {
            merged.push(tag);
        }
    }
    merged.sort_by_key(|b| std::cmp::Reverse(b.count));
    merged.into_iter().take(cap).map(|t| t.name).collect()
}

/// True when a cached row's `fetched_at` (unix seconds) is still within the
/// 30-day TTL relative to `now` (unix seconds). Pure so it's testable
/// without touching the database or wall-clock time.
/// Wikipedia language edition for a BCP 47 locale tag (`fr-CA` -> `fr`,
/// `uk` -> `uk`), used as the `{lang}.wikipedia.org` subdomain and the
/// `{lang}wiki` Wikidata sitelink key. Anything that isn't a plain 2-3 letter
/// code falls back to `en`, which also keeps the value safe to interpolate
/// into a URL host (#1480).
pub fn wikipedia_language(locale: Option<&str>) -> String {
    let primary = locale
        .and_then(|l| l.split(['-', '_']).next())
        .map(|p| p.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match primary.as_str() {
        // Wikipedia has no nbwiki/nnwiki; Bokmål and Nynorsk are `no`/`nn`.
        "nb" => "no".to_string(),
        p if (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase()) => {
            p.to_string()
        }
        _ => "en".to_string(),
    }
}

pub fn is_cache_fresh(fetched_at: i64, now: i64) -> bool {
    const TTL_SECONDS: i64 = 30 * 24 * 3600;
    now.saturating_sub(fetched_at) < TTL_SECONDS
}

/// True when an artist event cache row's `fetched_at` (unix seconds) is within
/// the 7-day TTL relative to `now` (unix seconds) (#1431).
pub fn is_events_cache_fresh(fetched_at: i64, now: i64) -> bool {
    const EVENTS_TTL_SECONDS: i64 = 7 * 24 * 3600;
    now.saturating_sub(fetched_at) < EVENTS_TTL_SECONDS
}

/// Holds the shared HTTP client used for every source. Cheap to construct
/// (no state beyond the client), so callers can create one per-lookup rather
/// than needing to share an instance — matches `LyricsManager`.
#[derive(Clone)]
pub struct ContextManager {
    client: Client,
}

impl Default for ContextManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextManager {
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(6))
                .user_agent(crate::APP_USER_AGENT)
                .build()
                .unwrap_or_default(),
        }
    }

    /// Release-group ratings + merged genres/tags. `inc=ratings+tags+genres`
    /// needs no auth beyond the User-Agent header; throttled to MusicBrainz's
    /// ~1 req/sec limit.
    pub async fn fetch_musicbrainz_release_group(
        &self,
        release_group_id: &str,
    ) -> Result<MusicBrainzReleaseGroupData> {
        throttle_musicbrainz().await;
        let url = format!(
            "https://musicbrainz.org/ws/2/release-group/{}?inc=ratings+tags+genres&fmt=json",
            percent_encoding::utf8_percent_encode(
                release_group_id,
                percent_encoding::NON_ALPHANUMERIC
            )
        );
        let response = self.client.get(&url).send().await?;
        // An unknown release group is an answer, not a failure to retry.
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(MusicBrainzReleaseGroupData::default());
        }
        if !response.status().is_success() {
            return Err(anyhow!(
                "MusicBrainz release-group lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: MbReleaseGroupResponse = response.json().await?;
        Ok(MusicBrainzReleaseGroupData {
            rating: parsed.rating.as_ref().and_then(|r| r.value),
            rating_votes: parsed.rating.as_ref().and_then(|r| r.votes_count),
            tags: merge_tags(parsed.genres, parsed.tags, 12),
        })
    }

    /// Looks up the artist's `wikidata` URL relation, if any. Returns `None`
    /// (not an error) when the artist simply has no such relation in
    /// MusicBrainz — that's the common case, not a failure.
    pub async fn fetch_musicbrainz_artist_wikidata_id(
        &self,
        artist_id: &str,
    ) -> Result<Option<String>> {
        throttle_musicbrainz().await;
        let url = format!(
            "https://musicbrainz.org/ws/2/artist/{}?inc=url-rels&fmt=json",
            percent_encoding::utf8_percent_encode(artist_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "MusicBrainz artist lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: MbArtistResponse = response.json().await?;
        let qid = parsed
            .relations
            .into_iter()
            .find(|r| r.rel_type.as_deref() == Some("wikidata"))
            .and_then(|r| r.url)
            .and_then(|u| u.resource)
            .and_then(|resource| extract_wikidata_qid(&resource));
        Ok(qid)
    }

    /// A throttled MusicBrainz request for something the user asked for by name.
    /// A busy server is retried once; a server that can't be reached, times out or
    /// answers 5xx fails as [`UserError::MusicBrainzUnavailable`], which the UI
    /// treats as a passing notice and not as a fault.
    async fn get_requested_lookup<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        what: &str,
    ) -> Result<T> {
        let unreachable = |e: reqwest::Error| {
            if e.is_connect() || e.is_timeout() {
                anyhow::Error::msg(UserError::MusicBrainzUnavailable)
            } else {
                e.into()
            }
        };
        throttle_musicbrainz().await;
        let mut response = self.client.get(url).send().await.map_err(unreachable)?;
        if response.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            throttle_musicbrainz().await;
            response = self.client.get(url).send().await.map_err(unreachable)?;
        }
        if response.status().is_server_error() {
            return Err(anyhow::Error::msg(UserError::MusicBrainzUnavailable));
        }
        if !response.status().is_success() {
            return Err(anyhow!(
                "MusicBrainz {what} lookup failed: HTTP {}",
                response.status()
            ));
        }
        response.json().await.map_err(unreachable)
    }

    /// Looks up a release-group's `url-rels` relations (Discogs, AllMusic,
    /// Wikidata, lyrics sites, other databases, ...) plus its `artist-credit`
    /// MBID(s), for the album details overflow menu's "Retrieve Album
    /// Details" action. Returns every `(rel_type, url)` pair MusicBrainz has
    /// on file; callers filter down to the relation types they care about —
    /// unlike the artist Wikidata lookup, this isn't narrowed to one
    /// relation here, since multiple relation types (and multiple relations
    /// of the same type, e.g. several lyrics sites) are all potentially
    /// useful. The artist-credit MBID(s) let `retrieve_album_details`
    /// backfill `ArtistProfile.musicbrainz_artist_id` (#1123) without
    /// depending on a song having a usable tagged MBID.
    pub async fn fetch_musicbrainz_release_group_relations(
        &self,
        release_group_id: &str,
    ) -> Result<MusicBrainzReleaseGroupRelations> {
        let url = format!(
            "https://musicbrainz.org/ws/2/release-group/{}?inc=url-rels+artist-credits&fmt=json",
            percent_encoding::utf8_percent_encode(
                release_group_id,
                percent_encoding::NON_ALPHANUMERIC
            )
        );
        let parsed: MbReleaseGroupRelationsResponse = self
            .get_requested_lookup(&url, "release-group relations")
            .await?;
        Ok(MusicBrainzReleaseGroupRelations {
            relations: parsed
                .relations
                .into_iter()
                .filter(|r| !r.ended)
                .filter_map(|r| Some((r.rel_type?, r.url?.resource?)))
                .collect(),
            artist_credit_ids: parsed
                .artist_credit
                .into_iter()
                .filter_map(|c| c.artist?.id)
                .collect(),
        })
    }

    /// Looks up an artist's `url-rels` relations (Discogs, AllMusic,
    /// Wikidata, IMDb, social links, ...) for the artist detail overflow
    /// menu's "Retrieve Artist Details" action (#1123) — the artist-level
    /// equivalent of `fetch_musicbrainz_release_group_relations`. Returns
    /// every `(rel_type, url)` pair MusicBrainz has on file; callers filter
    /// down to the relation types they care about.
    pub async fn fetch_musicbrainz_artist_relations(
        &self,
        artist_id: &str,
    ) -> Result<MusicBrainzArtistLookup> {
        let url = format!(
            "https://musicbrainz.org/ws/2/artist/{}?inc=url-rels&fmt=json",
            percent_encoding::utf8_percent_encode(artist_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let parsed: MbArtistResponse = self.get_requested_lookup(&url, "artist relations").await?;
        let country = parsed.country_code();
        Ok(MusicBrainzArtistLookup {
            url_relations: parsed
                .relations
                .into_iter()
                .filter(|r| !r.ended)
                .filter_map(|r| Some((r.rel_type?, r.url?.resource?)))
                .collect(),
            country,
        })
    }

    /// Looks up an artist's biographical details (sort name, gender,
    /// birth/formation date, birth/formation place, and country) from
    /// MusicBrainz (#1128).
    pub async fn fetch_musicbrainz_artist_details(
        &self,
        artist_id: &str,
    ) -> Result<MusicBrainzArtistDetails> {
        throttle_musicbrainz().await;
        let url = format!(
            "https://musicbrainz.org/ws/2/artist/{}?fmt=json",
            percent_encoding::utf8_percent_encode(artist_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "MusicBrainz artist details lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: MbArtistResponse = response.json().await?;
        Ok(parsed.into())
    }

    /// Looks up both the artist's biographical details AND their Wikidata QID
    /// in a single MusicBrainz API call with `?inc=url-rels&fmt=json` (#1128),
    /// avoiding duplicate rate-limited calls to MusicBrainz.
    pub async fn fetch_musicbrainz_artist_details_and_wikidata_id(
        &self,
        artist_id: &str,
    ) -> Result<(MusicBrainzArtistDetails, Option<String>)> {
        throttle_musicbrainz().await;
        let url = format!(
            "https://musicbrainz.org/ws/2/artist/{}?inc=url-rels&fmt=json",
            percent_encoding::utf8_percent_encode(artist_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "MusicBrainz artist details lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: MbArtistResponse = response.json().await?;
        let qid = parsed
            .relations
            .iter()
            .find(|r| r.rel_type.as_deref() == Some("wikidata"))
            .and_then(|r| r.url.as_ref())
            .and_then(|u| u.resource.as_ref())
            .and_then(|resource| extract_wikidata_qid(resource));
        Ok((parsed.into(), qid))
    }

    /// Resolves a Wikidata QID to a Wikipedia summary (#1128), preferring the
    /// article in `lang` (see [`wikipedia_language`]) and falling back to
    /// English (#1480).
    pub async fn fetch_wikipedia_bio_from_wikidata_id(
        &self,
        wikidata_id: &str,
        lang: &str,
    ) -> Result<Option<WikipediaSummary>> {
        let sitelinks = self.fetch_wikipedia_sitelinks(wikidata_id).await?;
        self.fetch_localized_wikipedia_summary(&sitelinks, lang)
            .await
    }

    async fn fetch_localized_wikipedia_summary(
        &self,
        sitelinks: &HashMap<String, String>,
        lang: &str,
    ) -> Result<Option<WikipediaSummary>> {
        pick_localized_summary(sitelinks, lang, |wiki, title| async move {
            self.fetch_wikipedia_summary(&wiki, &title).await
        })
        .await
    }

    /// Returns the entity's Wikipedia sitelinks as `{site -> article title}`
    /// (e.g. `enwiki`, `frwiki`). Empty when the entity has none.
    async fn fetch_wikipedia_sitelinks(
        &self,
        wikidata_id: &str,
    ) -> Result<HashMap<String, String>> {
        let url = format!(
            "https://www.wikidata.org/wiki/Special:EntityData/{}.json",
            percent_encoding::utf8_percent_encode(wikidata_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "Wikidata entity lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: WikidataEntityData = response.json().await?;
        Ok(parsed
            .entities
            .get(wikidata_id)
            .map(|e| {
                e.sitelinks
                    .iter()
                    .map(|(site, s)| (site.clone(), s.title.clone()))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Resolves a Wikidata QID's `P18` (image) claim to the raw Wikimedia
    /// Commons filename (e.g. `"Nirvana 1992 crop.jpg"`), for the Wikidata
    /// fallback artist image lookup (#1127) used when no fanart.tv API key is
    /// configured. Returns `None` — not an error — when the entity simply has
    /// no `P18` claim, the common case for most artists.
    pub async fn fetch_wikidata_image_filename(&self, wikidata_id: &str) -> Result<Option<String>> {
        let url = format!(
            "https://www.wikidata.org/wiki/Special:EntityData/{}.json",
            percent_encoding::utf8_percent_encode(wikidata_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "Wikidata entity lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: WikidataEntityData = response.json().await?;
        Ok(parsed
            .entities
            .get(wikidata_id)
            .and_then(|e| e.claims.get("P18"))
            .and_then(|claims| claims.first())
            .and_then(|c| c.mainsnak.as_ref())
            .and_then(|m| m.datavalue.as_ref())
            .and_then(|d| d.value.as_ref())
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()))
    }

    /// Full chain: artist MusicBrainz ID -> Wikidata QID -> Wikipedia title
    /// -> summary. Any missing link along the way yields `Ok(None)`, not an
    /// error — most artists simply won't have a Wikidata/Wikipedia entry.
    pub async fn fetch_wikipedia_bio_for_artist(
        &self,
        artist_id: &str,
        lang: &str,
    ) -> Result<Option<WikipediaSummary>> {
        let Some(wikidata_id) = self.fetch_musicbrainz_artist_wikidata_id(artist_id).await? else {
            return Ok(None);
        };
        self.fetch_wikipedia_bio_from_wikidata_id(&wikidata_id, lang)
            .await
    }

    async fn fetch_wikipedia_summary(&self, lang: &str, title: &str) -> Result<WikipediaSummary> {
        let url = format!(
            "https://{lang}.wikipedia.org/api/rest_v1/page/summary/{}",
            percent_encoding::utf8_percent_encode(title, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(NoSummary.into());
        }
        if !response.status().is_success() {
            return Err(anyhow!(
                "Wikipedia summary lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: WikipediaSummaryResponse = response.json().await?;
        let extract = parsed.extract.unwrap_or_default();
        if extract.trim().is_empty() {
            return Err(NoSummary.into());
        }
        Ok(WikipediaSummary {
            extract,
            page_url: parsed
                .content_urls
                .and_then(|c| c.desktop)
                .and_then(|d| d.page),
            thumbnail_url: parsed.thumbnail.and_then(|t| t.source),
            stand_in: false,
        })
    }

    /// Resolves a radio station's Wikidata entry, Wikipedia summary, and
    /// external/social links. Prefers Wikidata entities whose `P856` official
    /// website host matches `homepage` or whose `P31` (instance of) is a radio
    /// station/network/broadcaster, falling back to a guarded Wikipedia search.
    pub async fn fetch_station_context(
        &self,
        station_name: &str,
        homepage: Option<&str>,
        lang: &str,
    ) -> Result<StationContextLookupResult> {
        let candidates = station_name_candidates(station_name);
        if candidates.is_empty() {
            return Ok(StationContextLookupResult::default());
        }
        let homepage_host = homepage.and_then(normalize_url_host);

        for query in &candidates {
            if let Some(matched) = self
                .search_wikidata_station(query, homepage_host.as_deref(), lang)
                .await?
            {
                return Ok(matched);
            }
        }

        // Fallback: guarded Wikipedia search when Wikidata has no match.
        for query in &candidates {
            if let Some(wiki) = self.search_wikipedia_station(query, lang).await? {
                return Ok(StationContextLookupResult {
                    wikidata_id: None,
                    wikipedia: Some(wiki),
                    social_links: Vec::new(),
                });
            }
        }

        Ok(StationContextLookupResult::default())
    }

    async fn search_wikidata_station(
        &self,
        query: &str,
        homepage_host: Option<&str>,
        lang: &str,
    ) -> Result<Option<StationContextLookupResult>> {
        let search_url = format!(
            "https://www.wikidata.org/w/api.php?action=wbsearchentities&search={}&language={}&uselang={}&format=json&limit=5",
            percent_encoding::utf8_percent_encode(query, percent_encoding::NON_ALPHANUMERIC),
            percent_encoding::utf8_percent_encode(lang, percent_encoding::NON_ALPHANUMERIC),
            percent_encoding::utf8_percent_encode(lang, percent_encoding::NON_ALPHANUMERIC),
        );
        let resp = self.client.get(&search_url).send().await?;
        if !resp.status().is_success() {
            return Ok(None);
        }
        let search_data: WikidataSearchResponse = resp.json().await?;
        let ids: Vec<String> = search_data.search.into_iter().map(|h| h.id).collect();
        if ids.is_empty() {
            return Ok(None);
        }

        let ids_param = ids.join("|");
        let entities_url = format!(
            "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=claims|sitelinks&format=json",
            percent_encoding::utf8_percent_encode(&ids_param, percent_encoding::NON_ALPHANUMERIC),
        );
        let ent_resp = self.client.get(&entities_url).send().await?;
        if !ent_resp.status().is_success() {
            return Ok(None);
        }
        let ent_data: WikidataEntityData = ent_resp.json().await?;

        // Prefer an entity whose P856 website host matches the station's homepage,
        // otherwise pick the first radio/broadcaster entity in search order.
        let mut fallback_qid: Option<(&str, &WikidataEntity)> = None;
        let mut matched_qid: Option<(&str, &WikidataEntity)> = None;
        for qid in &ids {
            let Some(entity) = ent_data.entities.get(qid) else {
                continue;
            };
            if let Some(target_host) = homepage_host {
                let has_host_match = wikidata_claim_strings(entity, "P856")
                    .into_iter()
                    .filter_map(|u| normalize_url_host(&u))
                    .any(|h| h == target_host);
                if has_host_match {
                    matched_qid = Some((qid.as_str(), entity));
                    break;
                }
            }
            if fallback_qid.is_none() && is_radio_wikidata_entity(entity) {
                fallback_qid = Some((qid.as_str(), entity));
            }
        }

        let Some((qid, entity)) = matched_qid.or(fallback_qid) else {
            return Ok(None);
        };

        let sitelinks: HashMap<String, String> = entity
            .sitelinks
            .iter()
            .map(|(site, s)| (site.clone(), s.title.clone()))
            .collect();
        let wikipedia = self
            .fetch_localized_wikipedia_summary(&sitelinks, lang)
            .await
            .ok()
            .flatten();
        let social_links = extract_station_social_links(entity);

        Ok(Some(StationContextLookupResult {
            wikidata_id: Some(qid.to_string()),
            wikipedia,
            social_links,
        }))
    }

    async fn search_wikipedia_station(
        &self,
        query: &str,
        lang: &str,
    ) -> Result<Option<WikipediaSummary>> {
        let langs: Vec<&str> = if lang == "en" {
            vec!["en"]
        } else {
            vec![lang, "en"]
        };
        let search_term = format!("{query} radio station");
        for wiki_lang in langs {
            let url = format!(
                "https://{wiki_lang}.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit=3&format=json",
                percent_encoding::utf8_percent_encode(
                    &search_term,
                    percent_encoding::NON_ALPHANUMERIC
                ),
            );
            let Ok(resp) = self.client.get(&url).send().await else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(parsed) = resp.json::<WikipediaSearchResponse>().await else {
                continue;
            };
            let Some(hits) = parsed.query.map(|q| q.search) else {
                continue;
            };
            for hit in hits {
                if !looks_like_radio_text(&hit.title) && !looks_like_radio_text(&hit.snippet) {
                    continue;
                }
                if let Ok(summary) = self.fetch_wikipedia_summary(wiki_lang, &hit.title).await {
                    if looks_like_radio_text(&summary.extract) {
                        return Ok(Some(summary));
                    }
                }
            }
        }
        Ok(None)
    }

    /// Aggregate rating + a handful of review links for a release-group.
    /// CritiqueBrainz has no MusicBrainz-style rate limit; a single lookup
    /// per song view doesn't need throttling.
    ///
    /// For a non-English `lang`, reviews written in that language are listed
    /// first, followed by the rest; the rating and count always cover all
    /// languages (#1480).
    pub async fn fetch_critiquebrainz_reviews(
        &self,
        release_group_id: &str,
        lang: &str,
    ) -> Result<CritiqueBrainzData> {
        let parsed = self
            .fetch_critiquebrainz_page(release_group_id, None)
            .await?;
        // The localized lookup only reorders links, so its failure is not an error.
        let preferred = if lang == "en" {
            None
        } else {
            self.fetch_critiquebrainz_page(release_group_id, Some(lang))
                .await
                .ok()
        };
        let review_links = merge_review_links(
            preferred.as_ref().map_or(&[][..], |p| &p.reviews[..]),
            &parsed.reviews,
        );
        Ok(CritiqueBrainzData {
            average_rating: parsed.average_rating.and_then(|a| a.rating),
            review_count: parsed.count,
            review_links,
        })
    }

    async fn fetch_critiquebrainz_page(
        &self,
        release_group_id: &str,
        lang: Option<&str>,
    ) -> Result<CritiqueBrainzResponse> {
        let mut url = format!(
            "https://critiquebrainz.org/ws/1/review/?entity_id={}&entity_type=release_group&limit={}",
            percent_encoding::utf8_percent_encode(
                release_group_id,
                percent_encoding::NON_ALPHANUMERIC
            ),
            CRITIQUEBRAINZ_REVIEW_LIMIT
        );
        if let Some(lang) = lang {
            url.push_str("&language=");
            url.push_str(lang);
        }
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "CritiqueBrainz review lookup failed: HTTP {}",
                response.status()
            ));
        }
        Ok(response.json().await?)
    }

    /// Looks up events, concerts, and festival appearances for an artist
    /// using their MusicBrainz artist MBID (#1431).
    pub async fn fetch_musicbrainz_artist_events(
        &self,
        artist_id: &str,
    ) -> Result<Vec<ArtistEvent>> {
        throttle_musicbrainz().await;
        let url = format!(
            "https://musicbrainz.org/ws/2/event?artist={}&inc=place-rels+area-rels+url-rels&limit=100&fmt=json",
            percent_encoding::utf8_percent_encode(artist_id, percent_encoding::NON_ALPHANUMERIC)
        );
        let response = self.client.get(&url).send().await?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "MusicBrainz artist events lookup failed: HTTP {}",
                response.status()
            ));
        }
        let parsed: MbEventResponse = response.json().await?;
        let mut events: Vec<ArtistEvent> =
            parsed.events.into_iter().map(ArtistEvent::from).collect();
        events.sort_by(|a, b| match (&a.begin_date, &b.begin_date) {
            (Some(d1), Some(d2)) => d1.cmp(d2),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name.cmp(&b.name),
        });
        Ok(events)
    }
}

/// Builds ordered search candidates from a radio station display name,
/// stripping trailing `, Region` and frequency/city noise as fallbacks so
/// names like `"CFOX 99.3 Vancouver, BC"` still match `"CFOX"`.
fn station_name_candidates(name: &str) -> Vec<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = vec![trimmed.to_string()];

    // Strip trailing `, City/State` suffix (e.g. "CFOX 99.3 Vancouver, BC" -> "CFOX 99.3 Vancouver").
    let without_comma = trimmed
        .split(',')
        .next()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if !without_comma.is_empty() && !out.contains(&without_comma) {
        out.push(without_comma.clone());
    }

    // If the name has a frequency token (digits with `.` or `FM`/`AM`), try the
    // prefix before the frequency token (e.g. "CFOX 99.3 Vancouver" -> "CFOX").
    let tokens: Vec<&str> = without_comma.split_whitespace().collect();
    if let Some(freq_idx) = tokens.iter().position(|t| {
        let lower = t.to_ascii_lowercase();
        (t.chars().any(|c| c.is_ascii_digit()) && t.contains('.')) || lower == "fm" || lower == "am"
    }) {
        if freq_idx > 0 {
            let prefix = tokens[..freq_idx].join(" ");
            if !prefix.is_empty() && !out.contains(&prefix) {
                out.push(prefix);
            }
        }
    }

    out
}

fn normalize_url_host(raw: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(raw.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

fn wikidata_claim_strings(entity: &WikidataEntity, prop: &str) -> Vec<String> {
    entity
        .claims
        .get(prop)
        .into_iter()
        .flatten()
        .filter_map(|c| c.mainsnak.as_ref())
        .filter_map(|m| m.datavalue.as_ref())
        .filter_map(|d| d.value.as_ref())
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn is_radio_wikidata_entity(entity: &WikidataEntity) -> bool {
    const RADIO_QIDS: &[&str] = &[
        "Q14350",    // radio station
        "Q192630",   // internet radio station
        "Q141683",   // radio network
        "Q15265344", // broadcaster
        "Q1616075",  // television/radio station
        "Q27968055", // FM radio station
    ];
    entity
        .claims
        .get("P31")
        .into_iter()
        .flatten()
        .filter_map(|c| c.mainsnak.as_ref())
        .filter_map(|m| m.datavalue.as_ref())
        .filter_map(|d| d.value.as_ref())
        .filter_map(|v| v.get("id").and_then(|id| id.as_str()))
        .any(|qid| RADIO_QIDS.contains(&qid))
}

fn extract_station_social_links(entity: &WikidataEntity) -> Vec<crate::models::ArtistSocialLink> {
    let mut links = Vec::new();
    for url in wikidata_claim_strings(entity, "P856") {
        links.push(crate::models::ArtistSocialLink {
            platform: "website".to_string(),
            handle_or_url: url,
        });
    }
    for handle in wikidata_claim_strings(entity, "P2003") {
        links.push(crate::models::ArtistSocialLink {
            platform: "instagram".to_string(),
            handle_or_url: handle,
        });
    }
    for handle in wikidata_claim_strings(entity, "P2013") {
        links.push(crate::models::ArtistSocialLink {
            platform: "facebook".to_string(),
            handle_or_url: handle,
        });
    }
    for channel_id in wikidata_claim_strings(entity, "P2397") {
        links.push(crate::models::ArtistSocialLink {
            platform: "youtube".to_string(),
            handle_or_url: format!("https://www.youtube.com/channel/{channel_id}"),
        });
    }
    links
}

fn looks_like_radio_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "radio",
        "broadcast",
        "fm ",
        " am ",
        "station",
        "webradio",
        "internet radio",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn english_shown_after_a_translation_error_is_marked_a_stand_in() {
        let sitelinks = HashMap::from([
            ("arwiki".to_string(), "A".to_string()),
            ("enwiki".to_string(), "E".to_string()),
        ]);
        let fetch = |wiki: String, _title: String| async move {
            if wiki == "en" {
                Ok(WikipediaSummary::default())
            } else {
                Err(anyhow!("HTTP 429"))
            }
        };

        let after_error = pick_localized_summary(&sitelinks, "ar", fetch).await;
        assert!(after_error.unwrap().unwrap().stand_in);
        let no_article = pick_localized_summary(&sitelinks, "fr", fetch).await;
        assert!(!no_article.unwrap().unwrap().stand_in);

        let empty = |wiki: String, _title: String| async move {
            if wiki == "en" {
                Ok(WikipediaSummary::default())
            } else {
                Err(NoSummary.into())
            }
        };
        let empty_translation = pick_localized_summary(&sitelinks, "ar", empty).await;
        assert!(!empty_translation.unwrap().unwrap().stand_in);
    }

    #[test]
    fn test_is_events_cache_fresh() {
        let now = 1_700_000_000;
        let six_days_ago = now - 6 * 24 * 3600;
        let eight_days_ago = now - 8 * 24 * 3600;
        assert!(is_events_cache_fresh(six_days_ago, now));
        assert!(!is_events_cache_fresh(eight_days_ago, now));
    }

    #[test]
    fn test_artist_event_deserialization() {
        let json_data = r#"{
            "events": [
                {
                    "id": "e1",
                    "name": "Live at Stadium",
                    "type": "Concert",
                    "time": "20:00",
                    "cancelled": false,
                    "life-span": {
                        "begin": "2026-11-01",
                        "end": "2026-11-01",
                        "ended": false
                    },
                    "relations": [
                        {
                            "type": "held at",
                            "place": {
                                "id": "p1",
                                "name": "Wembley Stadium",
                                "address": "London HA9 0WS",
                                "coordinates": {
                                    "latitude": 51.556,
                                    "longitude": -0.279
                                },
                                "area": {
                                    "id": "a1",
                                    "name": "London"
                                }
                            }
                        },
                        {
                            "type": "held in",
                            "area": {
                                "id": "a2",
                                "name": "United Kingdom"
                            }
                        },
                        {
                            "type": "ticket sales",
                            "url": {
                                "resource": "https://tickets.example.com/e1"
                            }
                        }
                    ]
                }
            ]
        }"#;

        let parsed: MbEventResponse = serde_json::from_str(json_data).unwrap();
        assert_eq!(parsed.events.len(), 1);
        let event = ArtistEvent::from(parsed.events.into_iter().next().unwrap());
        assert_eq!(event.id, "e1");
        assert_eq!(event.name, "Live at Stadium");
        assert_eq!(event.event_type.as_deref(), Some("Concert"));
        assert_eq!(event.begin_date.as_deref(), Some("2026-11-01"));
        assert_eq!(event.time.as_deref(), Some("20:00"));
        assert!(!event.cancelled);
        assert_eq!(event.venue_name.as_deref(), Some("Wembley Stadium"));
        assert_eq!(event.venue_address.as_deref(), Some("London HA9 0WS"));
        assert_eq!(event.venue_city.as_deref(), Some("London"));
        assert_eq!(event.venue_country.as_deref(), Some("United Kingdom"));
        assert_eq!(event.venue_latitude, Some(51.556));
        assert_eq!(event.venue_longitude, Some(-0.279));
        assert_eq!(
            event.ticket_urls,
            vec!["https://tickets.example.com/e1".to_string()]
        );
    }

    #[test]
    fn test_wikipedia_language_from_locale_tag() {
        assert_eq!(wikipedia_language(Some("fr-CA")), "fr");
        assert_eq!(wikipedia_language(Some("de_DE")), "de");
        assert_eq!(wikipedia_language(Some("uk")), "uk");
        assert_eq!(wikipedia_language(Some("nb-NO")), "no");
        assert_eq!(wikipedia_language(Some("EN-ca")), "en");
        assert_eq!(wikipedia_language(None), "en");
        assert_eq!(wikipedia_language(Some("")), "en");
        assert_eq!(wikipedia_language(Some("../evil")), "en");
        assert_eq!(wikipedia_language(Some("x1")), "en");
    }

    #[test]
    fn test_extract_wikidata_qid() {
        assert_eq!(
            extract_wikidata_qid("https://www.wikidata.org/wiki/Q11649"),
            Some("Q11649".to_string())
        );
        assert_eq!(extract_wikidata_qid("https://www.wikidata.org/wiki/"), None);
        assert_eq!(
            extract_wikidata_qid("https://www.wikipedia.org/wiki/Nirvana"),
            None
        );
    }

    #[test]
    fn test_merge_tags_dedupes_prefers_genres_and_sorts_by_count() {
        let genres = vec![
            MbTagOrGenre {
                name: "progressive rock".to_string(),
                count: 42,
            },
            MbTagOrGenre {
                name: "art rock".to_string(),
                count: 17,
            },
        ];
        let tags = vec![
            MbTagOrGenre {
                name: "Progressive Rock".to_string(),
                count: 99,
            }, // dup, case-insensitive
            MbTagOrGenre {
                name: "concept album".to_string(),
                count: 5,
            },
        ];
        let merged = merge_tags(genres, tags, 12);
        assert_eq!(
            merged,
            vec!["progressive rock", "art rock", "concept album"]
        );
    }

    #[test]
    fn test_merge_tags_respects_cap() {
        let genres = vec![
            MbTagOrGenre {
                name: "a".to_string(),
                count: 3,
            },
            MbTagOrGenre {
                name: "b".to_string(),
                count: 2,
            },
            MbTagOrGenre {
                name: "c".to_string(),
                count: 1,
            },
        ];
        let merged = merge_tags(genres, vec![], 2);
        assert_eq!(merged, vec!["a", "b"]);
    }

    #[test]
    fn test_is_cache_fresh() {
        let now = 1_700_000_000_i64;
        assert!(is_cache_fresh(now - 60, now)); // 1 minute old
        assert!(is_cache_fresh(now - 29 * 24 * 3600, now)); // 29 days old
        assert!(!is_cache_fresh(now - 31 * 24 * 3600, now)); // 31 days old, stale
    }

    #[test]
    fn test_reserve_next_slot_serializes_calls() {
        let far_past = Instant::now() - Duration::from_secs(10);
        let mut last = far_past;
        let now = Instant::now();

        // A slot far enough in the past needs no wait.
        let wait1 = reserve_next_slot(&mut last, now, MB_MIN_INTERVAL);
        assert_eq!(wait1, Duration::ZERO);

        // An immediate second call must wait out the remainder of the window.
        let wait2 = reserve_next_slot(&mut last, now, MB_MIN_INTERVAL);
        assert_eq!(wait2, MB_MIN_INTERVAL);

        // A third call right after must wait for two full windows total.
        let wait3 = reserve_next_slot(&mut last, now, MB_MIN_INTERVAL);
        assert_eq!(wait3, MB_MIN_INTERVAL * 2);
    }

    /// Answers each connection with `status`, and returns the URL to ask.
    async fn answering(status: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let _ = socket.read(&mut [0; 1024]).await;
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        url
    }

    async fn lookup_error(url: &str) -> String {
        ContextManager::new()
            .get_requested_lookup::<serde_json::Value>(url, "test")
            .await
            .unwrap_err()
            .to_string()
    }

    #[tokio::test]
    async fn test_requested_lookup_reports_an_outage_as_a_user_error() {
        let outage = String::from(UserError::MusicBrainzUnavailable);
        for status in ["500 Internal Server Error", "503 Service Unavailable"] {
            assert_eq!(lookup_error(&answering(status).await).await, outage);
        }
        // Nothing listens on a port that was just released.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", closed.local_addr().unwrap());
        drop(closed);
        assert_eq!(lookup_error(&url).await, outage);
    }

    #[tokio::test]
    async fn test_requested_lookup_keeps_other_failures_as_they_are() {
        let error = lookup_error(&answering("400 Bad Request").await).await;
        assert_eq!(
            error,
            "MusicBrainz test lookup failed: HTTP 400 Bad Request"
        );
    }

    #[test]
    fn test_musicbrainz_release_group_deserializes_captured_fixture() {
        // Captured from a live `inc=ratings+tags+genres` response shape.
        let json = r#"{
            "rating": {"votes-count": 105, "value": 4.75},
            "genres": [
                {"id": "608b0471-7531-4854-a348-e698c69cb699", "name": "ambient", "count": 3},
                {"id": "ae9b8279-3959-48d8-8a88-741a7f6d4a48", "name": "progressive rock", "count": 42}
            ],
            "tags": [
                {"name": "1973", "count": 1},
                {"name": "progressive rock", "count": 42}
            ]
        }"#;
        let parsed: MbReleaseGroupResponse = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.rating.as_ref().unwrap().value, Some(4.75));
        assert_eq!(parsed.rating.as_ref().unwrap().votes_count, Some(105));
        let merged = merge_tags(parsed.genres, parsed.tags, 12);
        assert_eq!(merged, vec!["progressive rock", "ambient", "1973"]);
    }

    #[test]
    fn test_musicbrainz_artist_relations_deserializes_wikidata_relation() {
        let json = r#"{
            "relations": [
                {
                    "type": "wikidata",
                    "target-type": "url",
                    "url": {"resource": "https://www.wikidata.org/wiki/Q11649", "id": "1221730c-3a48-49fa-8001-beaa6e93c892"}
                }
            ]
        }"#;
        let parsed: MbArtistResponse = serde_json::from_str(json).unwrap();
        let qid = parsed
            .relations
            .into_iter()
            .find(|r| r.rel_type.as_deref() == Some("wikidata"))
            .and_then(|r| r.url)
            .and_then(|u| u.resource)
            .and_then(|resource| extract_wikidata_qid(&resource));
        assert_eq!(qid, Some("Q11649".to_string()));
    }

    #[test]
    fn test_musicbrainz_release_group_relations_deserializes_captured_fixture() {
        let json = r#"{
            "relations": [
                {"type": "discogs", "target-type": "url", "url": {"resource": "https://www.discogs.com/master/12345"}},
                {"type": "allmusic", "target-type": "url", "url": {"resource": "https://www.allmusic.com/album/mw0000123456"}},
                {"type": "wikidata", "target-type": "url", "url": {"resource": "https://www.wikidata.org/wiki/Q11649"}},
                {"type": "lyrics", "target-type": "url", "url": {"resource": "https://genius.com/albums/Nirvana/Nevermind"}},
                {"type": "streaming", "target-type": "url", "url": {"resource": "https://open.spotify.com/album/xyz"}}
            ]
        }"#;
        let parsed: MbReleaseGroupRelationsResponse = serde_json::from_str(json).unwrap();
        let relations: Vec<(String, String)> = parsed
            .relations
            .into_iter()
            .filter_map(|r| Some((r.rel_type?, r.url?.resource?)))
            .collect();
        assert_eq!(
            relations,
            vec![
                (
                    "discogs".to_string(),
                    "https://www.discogs.com/master/12345".to_string()
                ),
                (
                    "allmusic".to_string(),
                    "https://www.allmusic.com/album/mw0000123456".to_string()
                ),
                (
                    "wikidata".to_string(),
                    "https://www.wikidata.org/wiki/Q11649".to_string()
                ),
                (
                    "lyrics".to_string(),
                    "https://genius.com/albums/Nirvana/Nevermind".to_string()
                ),
                (
                    "streaming".to_string(),
                    "https://open.spotify.com/album/xyz".to_string()
                ),
            ]
        );
    }

    #[test]
    fn test_mb_relation_ended_flag_deserializes_and_defaults_to_false() {
        // Reproduces a real case (#1123): an artist's "official homepage"
        // relation pointed at a dead site archived on web.archive.org and
        // was marked `"ended": true` by MusicBrainz editors — that relation
        // must not be surfaced as the artist's current website.
        let json = r#"{
            "relations": [
                {
                    "type": "official homepage",
                    "target-type": "url",
                    "ended": true,
                    "url": {"resource": "https://web.archive.org/web/19970131155102/http://www.vmg.co.uk/massive/index.html"}
                },
                {
                    "type": "discogs",
                    "target-type": "url",
                    "url": {"resource": "https://www.discogs.com/artist/1"}
                }
            ]
        }"#;
        let parsed: MbArtistResponse = serde_json::from_str(json).unwrap();
        assert!(parsed.relations[0].ended);
        assert!(!parsed.relations[1].ended);

        let live: Vec<(String, String)> = parsed
            .relations
            .into_iter()
            .filter(|r| !r.ended)
            .filter_map(|r| Some((r.rel_type?, r.url?.resource?)))
            .collect();
        assert_eq!(
            live,
            vec![(
                "discogs".to_string(),
                "https://www.discogs.com/artist/1".to_string()
            )]
        );
    }

    #[test]
    fn test_wikidata_entity_data_resolves_enwiki_title() {
        let json = r#"{
            "entities": {
                "Q11649": {
                    "sitelinks": {
                        "enwiki": {"title": "Nirvana (band)"},
                        "frwiki": {"title": "Nirvana (groupe)"}
                    }
                }
            }
        }"#;
        let parsed: WikidataEntityData = serde_json::from_str(json).unwrap();
        let title = parsed
            .entities
            .get("Q11649")
            .and_then(|e| e.sitelinks.get("enwiki"))
            .map(|s| s.title.clone());
        assert_eq!(title, Some("Nirvana (band)".to_string()));
    }

    #[test]
    fn test_wikidata_entity_data_resolves_p18_image_filename() {
        // Captured shape of a real P18 (image) claim.
        let json = r#"{
            "entities": {
                "Q11649": {
                    "claims": {
                        "P18": [
                            {
                                "mainsnak": {
                                    "datavalue": {
                                        "value": "Nirvana 1992 crop.jpg",
                                        "type": "string"
                                    }
                                }
                            }
                        ]
                    }
                }
            }
        }"#;
        let parsed: WikidataEntityData = serde_json::from_str(json).unwrap();
        let filename = parsed
            .entities
            .get("Q11649")
            .and_then(|e| e.claims.get("P18"))
            .and_then(|claims| claims.first())
            .and_then(|c| c.mainsnak.as_ref())
            .and_then(|m| m.datavalue.as_ref())
            .and_then(|d| d.value.as_ref())
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        assert_eq!(filename, Some("Nirvana 1992 crop.jpg".to_string()));
    }

    #[test]
    fn test_wikidata_entity_data_no_p18_claim_yields_none() {
        let json = r#"{
            "entities": {
                "Q11649": {
                    "claims": {
                        "P569": [{"mainsnak": {"datavalue": {"value": "1967-02-20", "type": "string"}}}]
                    }
                }
            }
        }"#;
        let parsed: WikidataEntityData = serde_json::from_str(json).unwrap();
        let filename = parsed
            .entities
            .get("Q11649")
            .and_then(|e| e.claims.get("P18"))
            .and_then(|claims| claims.first())
            .and_then(|c| c.mainsnak.as_ref())
            .and_then(|m| m.datavalue.as_ref())
            .and_then(|d| d.value.as_ref())
            .and_then(|v| v.as_str());
        assert_eq!(filename, None);
    }

    #[test]
    fn test_wikipedia_summary_deserializes_captured_fixture() {
        let json = r#"{
            "type": "standard",
            "title": "Nirvana (band)",
            "extract": "Nirvana was an American rock band formed in Aberdeen, Washington, in 1987.",
            "content_urls": {"desktop": {"page": "https://en.wikipedia.org/wiki/Nirvana_(band)"}},
            "thumbnail": {"source": "https://upload.wikimedia.org/thumb.jpg", "width": 330, "height": 311}
        }"#;
        let parsed: WikipediaSummaryResponse = serde_json::from_str(json).unwrap();
        assert_eq!(
            parsed.extract.as_deref(),
            Some("Nirvana was an American rock band formed in Aberdeen, Washington, in 1987.")
        );
        assert_eq!(
            parsed.content_urls.unwrap().desktop.unwrap().page,
            Some("https://en.wikipedia.org/wiki/Nirvana_(band)".to_string())
        );
        assert_eq!(
            parsed.thumbnail.unwrap().source,
            Some("https://upload.wikimedia.org/thumb.jpg".to_string())
        );
    }

    #[test]
    fn test_merge_review_links_puts_preferred_first_and_dedupes() {
        let review = |id: &str| CritiqueBrainzReview {
            id: Some(id.to_string()),
        };
        let preferred = [review("fr1"), review("shared")];
        let others = [review("en1"), review("shared"), review("en2")];
        let links = merge_review_links(&preferred, &others);
        let ids: Vec<&str> = links
            .iter()
            .map(|l| l.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(ids, ["fr1", "shared", "en1", "en2"]);
        assert_eq!(merge_review_links(&[], &others).len(), 3);
    }

    #[test]
    fn test_critiquebrainz_response_deserializes_captured_fixture() {
        let json = r#"{
            "count": 2,
            "limit": 5,
            "offset": 0,
            "average_rating": {"rating": 3.8, "count": 2},
            "reviews": [
                {"id": "11111111-1111-1111-1111-111111111111", "entity_id": "x", "entity_type": "release_group", "rating": 4, "text": "great"},
                {"id": "22222222-2222-2222-2222-222222222222", "entity_id": "x", "entity_type": "release_group", "rating": 3, "text": "good"}
            ]
        }"#;
        let parsed: CritiqueBrainzResponse = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.count, 2);
        assert_eq!(parsed.average_rating.unwrap().rating, Some(3.8));
        let links: Vec<String> = parsed
            .reviews
            .iter()
            .filter_map(|r| r.id.as_ref())
            .map(|id| format!("https://critiquebrainz.org/review/{id}"))
            .collect();
        assert_eq!(
            links,
            vec![
                "https://critiquebrainz.org/review/11111111-1111-1111-1111-111111111111",
                "https://critiquebrainz.org/review/22222222-2222-2222-2222-222222222222",
            ]
        );
    }

    #[tokio::test]
    async fn test_flight_group_deduplicates_concurrent_calls() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let group: FlightGroup<String> = FlightGroup::new();
        let counter = Arc::new(AtomicUsize::new(0));

        let g1 = group.clone();
        let c1 = counter.clone();
        let t1 = tokio::spawn(async move {
            g1.work("key1", move || async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                c1.fetch_add(1, Ordering::SeqCst);
                "result_val".to_string()
            })
            .await
        });

        let g2 = group.clone();
        let c2 = counter.clone();
        let t2 = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            g2.work("key1", move || async move {
                c2.fetch_add(1, Ordering::SeqCst);
                "result_val".to_string()
            })
            .await
        });

        let (r1, r2) = tokio::join!(t1, t2);
        assert_eq!(r1.unwrap(), "result_val");
        assert_eq!(r2.unwrap(), "result_val");
        // Only one worker should have actually executed the inner work future
        assert_eq!(counter.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn test_musicbrainz_artist_country_code_sources() {
        // Top-level `country` wins even when the area is a city (#2095).
        let city: MbArtistResponse = serde_json::from_str(
            r#"{"country": "us", "area": {"id": "x", "name": "Los Angeles"}}"#,
        )
        .unwrap();
        assert_eq!(city.country_code().as_deref(), Some("US"));

        // No top-level country: fall back to an area that is itself a country.
        let area: MbArtistResponse =
            serde_json::from_str(r#"{"area": {"name": "Canada", "iso-3166-1-codes": ["CA"]}}"#)
                .unwrap();
        assert_eq!(area.country_code().as_deref(), Some("CA"));

        // A city or state with no code is never read as a country.
        let state: MbArtistResponse = serde_json::from_str(
            r#"{"area": {"name": "California"}, "begin-area": {"name": "Los Angeles"}}"#,
        )
        .unwrap();
        assert_eq!(state.country_code(), None);

        // Anything that is not a two-letter code is not a country.
        let junk: MbArtistResponse = serde_json::from_str(r#"{"country": "USA"}"#).unwrap();
        assert_eq!(junk.country_code(), None);
    }

    #[test]
    fn test_musicbrainz_artist_details_carry_the_country_not_the_area_name() {
        let res: MbArtistResponse =
            serde_json::from_str(r#"{"country": "US", "area": {"id": "x", "name": "California"}}"#)
                .unwrap();
        let details: MusicBrainzArtistDetails = res.into();
        assert_eq!(details.country.as_deref(), Some("US"));
        assert_eq!(details.area_name.as_deref(), Some("California"));

        let none: MbArtistResponse =
            serde_json::from_str(r#"{"area": {"name": "California"}}"#).unwrap();
        assert_eq!(MusicBrainzArtistDetails::from(none).country, None);
    }

    #[test]
    fn test_musicbrainz_artist_details_person_deserialization() {
        let json = r#"{
            "id": "faabb55d-3c9e-4c23-8779-732ac2ee2c0d",
            "name": "Shania Twain",
            "sort-name": "Twain, Shania",
            "type": "Person",
            "gender": "Female",
            "life-span": {
                "begin": "1965-08-28",
                "end": null,
                "ended": false
            },
            "begin-area": {
                "id": "e4f1e288-92a0-4f36-8f0e-23397e261a99",
                "name": "Windsor"
            },
            "area": {
                "id": "71bbafaa-e825-3e15-8ca9-017dcad1748b",
                "name": "Canada"
            }
        }"#;
        let parsed: MbArtistResponse = serde_json::from_str(json).unwrap();
        let details: MusicBrainzArtistDetails = parsed.into();
        assert_eq!(details.sort_name.as_deref(), Some("Twain, Shania"));
        assert_eq!(details.artist_type.as_deref(), Some("Person"));
        assert_eq!(details.gender.as_deref(), Some("Female"));
        assert_eq!(details.begin_date.as_deref(), Some("1965-08-28"));
        assert_eq!(details.end_date, None);
        assert_eq!(details.ended, Some(false));
        assert_eq!(details.begin_area_name.as_deref(), Some("Windsor"));
        assert_eq!(
            details.begin_area_mbid.as_deref(),
            Some("e4f1e288-92a0-4f36-8f0e-23397e261a99")
        );
        assert_eq!(details.area_name.as_deref(), Some("Canada"));
        assert_eq!(
            details.area_mbid.as_deref(),
            Some("71bbafaa-e825-3e15-8ca9-017dcad1748b")
        );
    }

    #[test]
    fn test_musicbrainz_artist_details_group_deserialization() {
        let json = r#"{
            "id": "5b11f4ce-a62d-471e-81fc-a69a8278c7da",
            "name": "Nirvana",
            "sort-name": "Nirvana",
            "type": "Group",
            "gender": null,
            "life-span": {
                "begin": "1987",
                "end": "1994-04-05",
                "ended": true
            },
            "begin-area": {
                "id": "a640b45c-c173-49b1-8030-973603e895b5",
                "name": "Aberdeen"
            },
            "area": {
                "id": "489ce91b-6658-3307-9877-795b68554c98",
                "name": "United States"
            }
        }"#;
        let parsed: MbArtistResponse = serde_json::from_str(json).unwrap();
        let details: MusicBrainzArtistDetails = parsed.into();
        assert_eq!(details.sort_name.as_deref(), Some("Nirvana"));
        assert_eq!(details.artist_type.as_deref(), Some("Group"));
        assert_eq!(details.gender, None);
        assert_eq!(details.begin_date.as_deref(), Some("1987"));
        assert_eq!(details.end_date.as_deref(), Some("1994-04-05"));
        assert_eq!(details.ended, Some(true));
        assert_eq!(details.begin_area_name.as_deref(), Some("Aberdeen"));
        assert_eq!(details.area_name.as_deref(), Some("United States"));
    }

    #[test]
    fn test_station_name_candidates_and_host_normalization() {
        assert_eq!(
            station_name_candidates("CFOX 99.3 Vancouver, BC"),
            vec![
                "CFOX 99.3 Vancouver, BC".to_string(),
                "CFOX 99.3 Vancouver".to_string(),
                "CFOX".to_string(),
            ]
        );
        assert_eq!(
            station_name_candidates("BBC Radio 1"),
            vec!["BBC Radio 1".to_string()]
        );
        assert_eq!(
            normalize_url_host("https://www.cfox.com/listen/"),
            Some("cfox.com".to_string())
        );
        assert_eq!(
            normalize_url_host("http://somafm.com:8080/groovesalad"),
            Some("somafm.com".to_string())
        );
    }

    #[test]
    fn test_extract_station_social_links_and_radio_p31() {
        let json = r#"{
            "claims": {
                "P31": [{"mainsnak": {"datavalue": {"value": {"id": "Q14350"}}}}],
                "P856": [{"mainsnak": {"datavalue": {"value": "https://www.cfox.com/"}}}],
                "P2003": [{"mainsnak": {"datavalue": {"value": "cfoxvan"}}}],
                "P2013": [{"mainsnak": {"datavalue": {"value": "cfoxvancouver"}}}],
                "P2397": [{"mainsnak": {"datavalue": {"value": "UC12345"}}}]
            }
        }"#;
        let entity: WikidataEntity = serde_json::from_str(json).unwrap();
        assert!(is_radio_wikidata_entity(&entity));
        let links = extract_station_social_links(&entity);
        assert_eq!(links.len(), 4);
        assert_eq!(links[0].platform, "website");
        assert_eq!(links[0].handle_or_url, "https://www.cfox.com/");
        assert_eq!(links[1].platform, "instagram");
        assert_eq!(links[1].handle_or_url, "cfoxvan");
        assert_eq!(links[2].platform, "facebook");
        assert_eq!(links[2].handle_or_url, "cfoxvancouver");
        assert_eq!(links[3].platform, "youtube");
        assert_eq!(
            links[3].handle_or_url,
            "https://www.youtube.com/channel/UC12345"
        );
    }

    #[test]
    fn resolve_primary_official_homepage_prefers_live_and_filters_blacklisted() {
        let rels = vec![
            (
                "official homepage".to_string(),
                "https://web.archive.org/web/2020/https://arianagrande.com".to_string(),
            ),
            (
                "official homepage".to_string(),
                "https://twitter.com/ArianaGrande".to_string(),
            ),
            (
                "Official Homepage".to_string(),
                "https://www.arianagrande.com/".to_string(),
            ),
            (
                "social network".to_string(),
                "https://instagram.com/arianagrande".to_string(),
            ),
        ];
        assert_eq!(
            resolve_primary_official_homepage(&rels).as_deref(),
            Some("https://www.arianagrande.com/")
        );
    }
}
