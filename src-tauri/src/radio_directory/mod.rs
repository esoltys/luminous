//! Local Radio Browser station directory mirror, FTS5 search, facet aggregation,
//! and incremental/full sync orchestration (#2003).
//!
//! Mirrors the public Radio Browser directory into the `radio_directory` table
//! (never `songs`) so station browse, full-text search, and tag/country/language/codec
//! counts are instant and work offline.
//!
//! Sync policy:
//! - The first sync is an explicit opt-in ("Download station index") that sets
//!   `radio_directory_meta.opted_in = 1`, downloads the full directory in pages,
//!   and schedules daily background refreshes through `remote_scheduler.rs`.
//! - Subsequent syncs run incrementally via `/json/stations/changed` + `/json/stations/byuuid`
//!   when `last_synced_at` is within [`MAX_INCREMENTAL_SYNC_AGE_SECS`] (25 days, safely inside
//!   Radio Browser's 30-day change history retention) and a `last_change_uuid` cursor exists.
//! - When `last_synced_at` is older than 25 days, has no `last_change_uuid`, or the incremental
//!   change stream hits the batch cap ([`DEFAULT_CHANGED_LIMIT`]), sync transparently falls
//!   back to a full paged resync and prunes stations no longer present in the upstream directory.

mod mirror;
mod probe;
mod stations;
#[cfg(test)]
mod tests;

pub use mirror::{
    build_fts_query, compute_filtered_facets, compute_local_facets, get_canonical_radio_tags,
    get_station_by_uuid, get_stations_by_uuids, get_status, is_opted_in, query_stations,
    report_station_click, search_stations, suggest_radio_genres_from_library,
    sync_radio_directory_inner, sync_with_client, MAX_STATION_SEARCH_RESULTS,
};
pub use probe::{
    resolve_station_url, resolve_station_url_with_client, test_station_url,
    test_station_url_with_client, RadioConnectionTestResult, ResolvedStationUrl,
};
pub use stations::{
    add_custom_station, find_station, gc_unreferenced_stations, list_radio_playlist_ids,
    list_recent_stations, list_saved_stations, materialize_station, materialize_station_and_gc,
    note_station_started, parse_station_uuid, record_station_play, reorder_saved_stations,
    resolve_station_stream_url, save_station, station_uri, unsave_station, update_custom_station,
    upsert_stream_station, CUSTOM_STATION_UUID_PREFIX, DEFAULT_RECENT_STATION_TAIL,
};
pub(crate) use stations::{
    apply_synced_saved_station, ensure_synced_station, record_saved_station_sync_best_effort,
    restore_missing_station_songs, station_snapshot, station_tags_to_genre,
};

use luminous_remote::radiobrowser::RadioBrowserFacetEntry;
use serde::{Deserialize, Serialize};

/// Build-derived `Luminous/<version>` User-Agent sent to Radio Browser mirrors (#2003).
/// Requests to a station's own server use `APP_USER_AGENT` instead.
pub const RADIO_BROWSER_USER_AGENT: &str = concat!("Luminous/", env!("CARGO_PKG_VERSION"));

/// Singleton server ID used by [`RemoteKind::RadioBrowser`] in `remote_scheduler.rs`.
pub const RADIO_BROWSER_SCHEDULER_ID: i64 = 0;

/// Daily auto-sync interval in minutes (24 hours) for the Radio Browser mirror.
pub const RADIO_BROWSER_SYNC_INTERVAL_MINUTES: i64 = 24 * 60;

/// Maximum age (25 days in seconds) of `last_synced_at` for which incremental sync
/// (`/json/stations/changed`) is trusted. Upstream retains changes for 30 days;
/// anything older falls back to a full paged resync.
pub const MAX_INCREMENTAL_SYNC_AGE_SECS: i64 = 25 * 24 * 3600;

/// Event emitted to the frontend while a directory sync is running.
pub const EVENT_RADIO_DIRECTORY_SYNC_PROGRESS: &str = "radio-directory-sync-progress";

/// Event emitted to the frontend when the local station directory mirror has changed.
pub const EVENT_RADIO_DIRECTORY_CHANGED: &str = "radio-directory-changed";

/// Current status of the local Radio Browser station directory mirror.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RadioDirectoryStatus {
    /// True once the user has explicitly opted in to downloading the station index.
    pub opted_in: bool,
    /// Total number of working stations currently stored in `radio_directory`.
    pub station_count: usize,
    /// Number of stored stations playable by the audio engine (`can_play_stream`).
    pub playable_station_count: usize,
    /// Unix timestamp (seconds) of the last successful sync (incremental or full).
    pub last_synced_at: Option<i64>,
    /// Unix timestamp (seconds) of the last full paged resync.
    pub last_full_sync_at: Option<i64>,
    /// Unix timestamp (seconds) when the next scheduled daily auto-sync will fire.
    pub next_auto_sync_at: Option<i64>,
    /// True if a sync is currently running in the background.
    pub sync_in_progress: bool,
    /// Error message from the most recent sync attempt, if it failed.
    pub last_error: Option<String>,
    /// Public domain directory attribution URL (`https://www.radio-browser.info`).
    pub attribution_url: String,
}

/// Progress payload emitted on [`EVENT_RADIO_DIRECTORY_SYNC_PROGRESS`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RadioDirectorySyncProgress {
    /// `"incremental"` or `"full"`.
    pub mode: String,
    /// Number of stations fetched/processed so far in this sync run.
    pub fetched_stations: usize,
    /// 1-based page number currently being processed.
    pub page: usize,
    /// True when the sync has finished.
    pub done: bool,
}

/// Summary returned when a directory sync completes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RadioDirectorySyncStats {
    /// `"incremental"` or `"full"`.
    pub mode: String,
    /// Number of stations upserted during the sync.
    pub upserted: usize,
    /// Number of broken or vanished stations removed from the mirror.
    pub removed: usize,
    /// Total stations in `radio_directory` after the sync.
    pub total_stations: usize,
    /// Unix timestamp (seconds) recorded as `last_synced_at`.
    pub synced_at: i64,
}

/// Station record stored in `radio_directory` with playability pre-evaluated.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RadioDirectoryStation {
    pub stationuuid: String,
    pub name: String,
    pub url_resolved: String,
    pub homepage: String,
    pub favicon: String,
    pub tags: String,
    pub country: String,
    pub countrycode: String,
    pub language: String,
    pub codec: String,
    pub bitrate: i32,
    pub hls: bool,
    pub votes: i32,
    pub clickcount: i32,
    pub lastcheckok: bool,
    pub changeuuid: String,
    pub updated_at: i64,
    /// Evaluated via `luminous_audio::can_play_stream(&codec, hls)`.
    pub playable: bool,
    /// Playable, but only at reduced quality on this platform (HE-AAC without
    /// a full decoder: no high band, HE-AACv2 in mono; #2011). Evaluated via
    /// `luminous_audio::plays_at_reduced_quality(&codec, hls)`.
    pub reduced_quality: bool,
    /// True when the station's last playback attempt failed and flagged its
    /// materialized `songs` row `unavailable = 1` (#2737).
    #[serde(default)]
    pub unavailable: bool,
}

/// Sort order for querying stations from the local directory mirror.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RadioDirectoryOrder {
    #[default]
    Clickcount,
    Votes,
    Name,
    Bitrate,
    /// Stations whose name matches every search token first, then stations matched
    /// only through tags, country or language; each tier by popularity. Without a
    /// search it falls back to [`RadioDirectoryOrder::Clickcount`].
    Relevance,
}

/// Filter parameters for [`query_stations`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioDirectoryQuery {
    /// Free-text search query matched against `radio_directory_fts` (name, tags, country, language).
    pub search: Option<String>,
    /// Exact tag filter (case-insensitive match against comma-separated `tags`).
    pub tag: Option<String>,
    /// Multi-tag filter (OR match across any listed tag, case-insensitive).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Exact ISO 3166-1 alpha-2 country code filter (e.g. `"CA"`, `"DE"`).
    pub countrycode: Option<String>,
    /// Exact language token filter (e.g. `"english"`, `"french"`).
    pub language: Option<String>,
    /// Exact codec filter (e.g. `"MP3"`, `"FLAC"`, `"OGG"`).
    pub codec: Option<String>,
    /// Optional HLS stream filter (`Some(true)` = HLS only, `Some(false)` = exclude HLS).
    #[serde(default)]
    pub hls: Option<bool>,
    /// Minimum bitrate in kbps.
    pub min_bitrate: Option<i32>,
    /// When true (the default in the UI), excludes stations for which
    /// `luminous_audio::can_play_stream(codec, hls)` is false.
    #[serde(default = "default_true")]
    pub hide_unsupported: bool,
    #[serde(default)]
    pub order_by: RadioDirectoryOrder,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "default_query_limit")]
    pub limit: usize,
}

impl Default for RadioDirectoryQuery {
    fn default() -> Self {
        Self {
            search: None,
            tag: None,
            tags: Vec::new(),
            countrycode: None,
            language: None,
            codec: None,
            hls: None,
            min_bitrate: None,
            hide_unsupported: default_true(),
            order_by: RadioDirectoryOrder::default(),
            offset: 0,
            limit: default_query_limit(),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_query_limit() -> usize {
    200
}

/// Locally computed facet counts (tags, countries, languages, codecs) from `radio_directory`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RadioDirectoryFacets {
    pub tags: Vec<RadioBrowserFacetEntry>,
    pub countries: Vec<RadioBrowserFacetEntry>,
    pub languages: Vec<RadioBrowserFacetEntry>,
    pub codecs: Vec<RadioBrowserFacetEntry>,
}
