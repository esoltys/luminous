//! Curation queries identifying concrete library items that benefit from collector attention (#1586).
//!
//! Provides inspection of local library tracks for:
//! - Albums missing front cover artwork across all tracks
//! - Multi-track albums with incomplete or colliding track numbering
//! - Tracks missing core identity metadata (title, artist, or album)
//! - Lossless tracks with suspected lossy transcode or upsampling provenance warnings
//! - Corrupted, truncated, or bit-rotted tracks failing physical audio integrity checks (#1938)

use crate::db::Database;
use crate::models::{local_song_where, playable_local_song_where, Playlist, Song, SongSource};
use anyhow::{bail, Context, Result};
use luminous_analysis::IntegrityVerdict;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// Summary of an album surfaced during curation audit.
///
/// Shaped to be directly consumable by frontend album cards (`AlbumRowCard.svelte`)
/// and album management editors (`AlbumProfileEditor.svelte`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CurationAlbumItem {
    pub album_key: String,
    pub album: String,
    pub artist: Option<String>,
    pub year: Option<i32>,
    #[serde(default)]
    pub originalyear: Option<i32>,
    pub track_count: i32,
    pub disc_count: i32,
    pub art_embedded: bool,
    pub art_automatic: Option<String>,
    pub art_manual: Option<String>,
    pub genre: Option<String>,
    pub rating: f32,
    pub sample_song_id: Option<i64>,
    pub song_ids: Vec<i64>,
}

/// A multi-track album diagnosed with incomplete or conflicting tracklist metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IncompleteAlbumItem {
    #[serde(flatten)]
    pub album: CurationAlbumItem,
    pub unnumbered_count: i32,
    pub duplicate_track_number_count: i32,
}

/// A candidate track representation within a duplicate recording cluster (#1678).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateCandidate {
    pub song: Song,
    pub playlist_count: usize,
    pub tags: Vec<String>,
    pub provenance: Option<String>,
}

/// A cluster of two or more candidate copies representing the same musical recording (#1678).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateTrackGroup {
    pub group_key: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub candidates: Vec<DuplicateCandidate>,
}

/// A local library track identified with structural, container, or checksum corruption (#1938).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CorruptSongItem {
    pub id: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub path: String,
    pub format: String,
    pub error_detail: String,
    pub verified_at: i64,
}

/// Category of an audio health or provenance issue (#2560).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioIssueCategory {
    Integrity,
    Provenance,
}

/// Severity level of an audio issue (#2560).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioIssueSeverity {
    High = 0,
    Medium = 1,
    Low = 2,
}

/// Key identifying a dismissible audio issue on a specific track (#2560).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioIssueKey {
    pub song_id: i64,
    pub issue_code: String,
}

/// Mechanism used to repair an audio issue (#2568).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairKind {
    Native,
    Ffmpeg,
}

/// Unified audio integrity or provenance issue with full track metadata (#2560).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioIssueItem {
    pub song: Song,
    pub category: AudioIssueCategory,
    pub severity: AudioIssueSeverity,
    pub issue_code: String,
    pub error_detail: Option<String>,
    pub cutoff_hz: Option<u32>,
    pub effective_bit_depth: Option<u32>,
    pub effective_sample_rate: Option<u32>,
    pub fixable: bool,
    pub repair_kind: Option<RepairKind>,
    pub checked_at: i64,
}

/// Fresh integrity warning or corruption record for a single local track.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SongIntegrityIssue {
    pub status: String,
    pub error_detail: String,
    pub verified_at: i64,
}

/// Result of trashing flagged local audio files and removing their library records (#2561).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrashAudioIssuesResult {
    pub trashed_count: usize,
    pub failed: Vec<String>,
}

/// Outcome of repairing fixable audio integrity issues in a batch (#2562).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixAudioIssuesReport {
    pub fixed_ids: Vec<i64>,
    pub skipped: usize,
    pub reclassified_count: usize,
    pub errors: Vec<String>,
}

/// Comprehensive overview of collection health and curation candidates across local library tracks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurationOverview {
    pub unillustrated_albums: Vec<CurationAlbumItem>,
    pub incomplete_albums: Vec<IncompleteAlbumItem>,
    /// Ids of songs missing title, artist or album; the shelf shows the count, and the Organize
    /// heading needs the ids to count each song once across sections.
    pub missing_core_tags_song_ids: Vec<i64>,
    pub suspected_provenance_songs: Vec<Song>,
    pub duplicate_groups: Vec<DuplicateTrackGroup>,
    pub corrupt_songs: Vec<CorruptSongItem>,
    pub integrity_warnings: Vec<CorruptSongItem>,
    pub audio_issues: Vec<AudioIssueItem>,
    pub dismissed_audio_issues: Vec<AudioIssueItem>,
    pub audio_health_last_scan_at: Option<i64>,
}

/// Common CTEs computing top genres per album and pre-ordering tracks for album aggregation.
fn base_curation_album_ctes() -> String {
    format!(
        "album_genres AS (
            SELECT album_key, genre, genresort, COUNT(*) AS g_count
            FROM songs
            WHERE {local_where}
              AND album_key IS NOT NULL AND TRIM(album_key) != ''
              AND genre IS NOT NULL AND TRIM(genre) != ''
            GROUP BY album_key, genre
        ),
        top_album_genres AS (
            SELECT album_key, genre
            FROM (
                SELECT album_key, genre,
                       ROW_NUMBER() OVER (PARTITION BY album_key ORDER BY g_count DESC, COALESCE(genresort, genre) ASC) AS rn
                FROM album_genres
            )
            WHERE rn = 1
        ),
        album_tracks_ordered AS (
            SELECT * FROM songs
            WHERE {local_where}
              AND album_key IS NOT NULL AND TRIM(album_key) != ''
            ORDER BY COALESCE(disc, 1) ASC, COALESCE(track, 0) ASC, id ASC
        )",
        local_where = playable_local_song_where("")
    )
}

/// The 13 standard album columns mapped by `row_to_curation_album_item`.
fn curation_album_select_cols() -> String {
    format!(
        "songs.album_key,
        COALESCE({display}, MIN(songs.album), '') AS album,
        CASE
            WHEN songs.album_key LIKE '[va]\u{1f}%' THEN 'Various Artists'
            WHEN COUNT(DISTINCT NULLIF(songs.album_artist, '')) = 1 THEN MAX(NULLIF(songs.album_artist, ''))
            WHEN COUNT(DISTINCT NULLIF(songs.album_artist, '')) = 0 AND COUNT(DISTINCT NULLIF(songs.artist, '')) = 1 THEN MAX(NULLIF(songs.artist, ''))
            ELSE COALESCE(MAX(NULLIF(songs.album_artist, '')), MAX(NULLIF(songs.artist, '')))
        END AS album_artist,
        MIN(songs.year) AS year,
        COUNT(*) AS track_count,
        MAX(COALESCE(songs.disc, 1)) AS disc_count,
        MAX(CAST(songs.art_embedded AS INTEGER)) AS art_embedded,
        MAX(songs.art_automatic) AS art_automatic,
        MAX(songs.art_manual) AS art_manual,
        MAX(tag.genre) AS genre,
        COALESCE(MAX(ar.rating), -1.0) AS rating,
        COALESCE(
            MIN(CASE WHEN songs.art_manual IS NOT NULL OR songs.art_automatic IS NOT NULL OR songs.art_embedded != 0 THEN songs.id END),
            MIN(songs.id)
        ) AS sample_song_id,
        GROUP_CONCAT(songs.id) AS song_ids,
        MIN(songs.originalyear) AS originalyear",
        display = crate::album_key::album_display_sql("songs.album_key"),
    )
}

/// Canonical album ordering: artist sort/display, then album sort/display.
const CURATION_ALBUM_ORDER_BY: &str =
    "ORDER BY COALESCE(MAX(songs.album_artist_sort), MAX(songs.artistsort), MAX(songs.album_artist), MAX(songs.artist)) COLLATE NOCASE, \
     COALESCE(MAX(songs.albumsort), MIN(songs.album)) COLLATE NOCASE";

/// Helper mapping standard album aggregation columns (0..12) into a `CurationAlbumItem`.
fn row_to_curation_album_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<CurationAlbumItem> {
    let song_ids_raw: Option<String> = row.get(12)?;
    let song_ids: Vec<i64> = song_ids_raw
        .map(|s| {
            s.split(',')
                .filter_map(|id| id.trim().parse::<i64>().ok())
                .collect()
        })
        .unwrap_or_default();

    Ok(CurationAlbumItem {
        album_key: row.get(0)?,
        album: row.get(1)?,
        artist: row.get(2)?,
        year: row.get(3)?,
        track_count: row.get(4)?,
        disc_count: row.get(5)?,
        art_embedded: row.get::<_, i64>(6)? != 0,
        art_automatic: row.get(7)?,
        art_manual: row.get(8)?,
        genre: row.get(9)?,
        rating: row.get::<_, f64>(10)? as f32,
        sample_song_id: row.get(11)?,
        song_ids,
        originalyear: row.get(13)?,
    })
}

/// Queries local albums where no track has effective front cover artwork.
///
/// An album is deemed unillustrated if every track either has `art_unset = 1` or lacks
/// embedded, automatic, and manual art.
pub(crate) fn query_unillustrated_albums(conn: &Connection) -> Result<Vec<CurationAlbumItem>> {
    let sql = format!(
        "WITH {base_ctes}
        SELECT
            {select_cols}
        FROM album_tracks_ordered songs
        LEFT JOIN top_album_genres tag ON songs.album_key = tag.album_key
        LEFT JOIN album_ratings ar ON songs.album_key = ar.album_key
        GROUP BY songs.album_key
        HAVING MAX(
            CASE
                WHEN songs.art_unset = 0 AND (
                    songs.art_embedded != 0
                    OR (songs.art_automatic IS NOT NULL AND TRIM(songs.art_automatic) != '')
                    OR (songs.art_manual IS NOT NULL AND TRIM(songs.art_manual) != '')
                ) THEN 1
                ELSE 0
            END
        ) = 0
        {CURATION_ALBUM_ORDER_BY}",
        base_ctes = base_curation_album_ctes(),
        select_cols = curation_album_select_cols(),
    );

    let mut stmt = conn.prepare(&sql)?;
    let albums = stmt
        .query_map([], row_to_curation_album_item)?
        .filter_map(|r| r.ok())
        .collect();
    Ok(albums)
}

/// Queries multi-track local albums (`track_count >= 2`) with missing track numbers or collisions.
///
/// Single-track releases are intentionally excluded from missing track number checks.
/// CUE sheet slices sharing the same file path with distinct `beginning_nanosec` values are
/// recognized as valid sub-tracks and excluded from collision counts.
///
/// `ignored_song_ids` are left out of the evaluation entirely: the overview passes the extra
/// copies from duplicate groups, so an album whose only "problem" is a duplicate copy is
/// reported once, under duplicates, and not again here.
pub(crate) fn query_incomplete_albums(
    conn: &Connection,
    ignored_song_ids: &[i64],
) -> Result<Vec<IncompleteAlbumItem>> {
    let sql = format!(
        "WITH {base_ctes},
        numbered_path_tracks AS (
            SELECT
                album_key,
                COALESCE(disc, 1) AS disc_num,
                track AS track_num,
                path,
                COUNT(DISTINCT beginning_nanosec) AS distinct_cues,
                COUNT(*) AS total_rows
            FROM songs
            WHERE {local_where}
              AND album_key IS NOT NULL AND TRIM(album_key) != ''
              AND track IS NOT NULL AND track > 0
              AND id NOT IN (SELECT value FROM json_each(?1))
            GROUP BY album_key, COALESCE(disc, 1), track, path
        ),
        disc_track_counts AS (
            SELECT
                album_key,
                disc_num,
                track_num,
                SUM(CASE WHEN total_rows > distinct_cues THEN total_rows - distinct_cues + 1 ELSE 1 END) AS logical_tracks
            FROM numbered_path_tracks
            GROUP BY album_key, disc_num, track_num
        ),
        album_duplicate_counts AS (
            SELECT
                album_key,
                SUM(logical_tracks - 1) AS duplicate_track_number_count
            FROM disc_track_counts
            WHERE logical_tracks > 1
            GROUP BY album_key
        )
        SELECT
            {select_cols},
            CAST(SUM(CASE WHEN songs.track IS NULL OR songs.track <= 0 THEN 1 ELSE 0 END) AS INTEGER) AS unnumbered_count,
            CAST(COALESCE(MAX(adc.duplicate_track_number_count), 0) AS INTEGER) AS duplicate_track_number_count
        FROM album_tracks_ordered songs
        LEFT JOIN top_album_genres tag ON songs.album_key = tag.album_key
        LEFT JOIN album_ratings ar ON songs.album_key = ar.album_key
        LEFT JOIN album_duplicate_counts adc ON songs.album_key = adc.album_key
        WHERE songs.id NOT IN (SELECT value FROM json_each(?1))
        GROUP BY songs.album_key
        HAVING COUNT(*) >= 2
           AND (
               SUM(CASE WHEN songs.track IS NULL OR songs.track <= 0 THEN 1 ELSE 0 END) > 0
               OR COALESCE(MAX(adc.duplicate_track_number_count), 0) > 0
           )
        {CURATION_ALBUM_ORDER_BY}",
        base_ctes = base_curation_album_ctes(),
        select_cols = curation_album_select_cols(),
        local_where = playable_local_song_where(""),
    );

    let ignored = serde_json::to_string(ignored_song_ids)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let mut stmt = conn.prepare(&sql)?;
    let albums = stmt
        .query_map([ignored], |row| {
            let album = row_to_curation_album_item(row)?;
            let unnumbered_count: i32 = row.get("unnumbered_count")?;
            let duplicate_track_number_count: i32 = row.get("duplicate_track_number_count")?;
            Ok(IncompleteAlbumItem {
                album,
                unnumbered_count,
                duplicate_track_number_count,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(albums)
}

/// Ids of local included library tracks missing any of the core tags: title, artist, or album.
///
/// Matches the predicate of `CollectionScanner::get_songs_missing_core_tags` to guarantee 1:1
/// parity with the `Missing Metadata` auto-playlist (`missingmeta`, #367).
pub(crate) fn query_missing_core_tags_song_ids(conn: &Connection) -> Result<Vec<i64>> {
    let sql = format!(
        "SELECT id FROM songs
         WHERE {}
           AND {local_where}",
        crate::collection::MISSING_CORE_TAGS_SQL,
        local_where = playable_local_song_where("")
    );
    let mut stmt = conn.prepare(&sql)?;
    let ids = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ids)
}

const SUSPECTED_PROVENANCE_VERDICTS_SQL: &str =
    "'suspected_lossy', 'suspected_upsampled', 'padded_bit_depth'";

/// Returns local lossless tracks flagged with suspected lossy transcode, upsampling,
/// or padded bit-depth warnings from `song_provenance` (#1373, #2560).
pub(crate) fn query_suspected_provenance_songs(conn: &Connection) -> Result<Vec<Song>> {
    let sql = format!(
        "SELECT {cols}
         FROM song_provenance p
         JOIN songs s ON s.id = p.song_id
         WHERE {local_where}
           AND s.filetype IN ({lossless})
           AND {fresh}
           AND p.verdict IN ({verdicts})
         ORDER BY COALESCE(s.album_artist_sort, s.album_artist), COALESCE(s.albumsort, s.album), s.disc, s.track",
        cols = crate::collection::SONG_SELECT_COLS_QUALIFIED,
        local_where = playable_local_song_where("s"),
        lossless = crate::provenance::LOSSLESS_FILETYPES_SQL,
        fresh = crate::db::sql_stamp_fresh("p"),
        verdicts = SUSPECTED_PROVENANCE_VERDICTS_SQL,
    );

    let mut stmt = conn.prepare(&sql)?;
    let songs = stmt
        .query_map([], crate::collection::row_to_song)?
        .filter_map(|r| r.ok())
        .collect();
    Ok(songs)
}

/// Normalizes an identity string token (title, artist, album) for duplicate comparison (#1678).
/// Trims, lowercases, collapses whitespace, underscores, and dashes into a single space,
/// and strips common punctuation brackets.
pub fn normalize_identity_token(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut prev_is_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lower_ch in ch.to_lowercase() {
                result.push(lower_ch);
            }
            prev_is_space = false;
        } else if (ch.is_whitespace() || ch == '_' || ch == '-') && !prev_is_space {
            result.push(' ');
            prev_is_space = true;
        }
    }
    result.trim().to_string()
}

/// Checks whether a given file path resides in a `/Duplicates/` directory segment (#1678).
pub fn is_duplicates_folder(path: Option<&str>) -> bool {
    let Some(p) = path else { return false };
    let normalized = p.replace('\\', "/").to_lowercase();
    normalized.contains("/duplicates/")
        || normalized.starts_with("duplicates/")
        || normalized.ends_with("/duplicates")
}

fn get_filename_stem(path: Option<&str>) -> Option<String> {
    let p = path?;
    let path_obj = std::path::Path::new(p);
    path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
}

fn get_parent_dir_normalized(path: Option<&str>) -> Option<String> {
    let p = path?;
    let path_obj = std::path::Path::new(p);
    path_obj
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/").to_lowercase())
}

fn are_cue_siblings(a: &Song, b: &Song) -> bool {
    match (&a.path, &b.path) {
        (Some(pa), Some(pb)) => pa == pb && a.beginning_nanosec != b.beginning_nanosec,
        _ => false,
    }
}

struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    fn new(size: usize) -> Self {
        Self {
            parent: (0..size).collect(),
        }
    }

    fn find(&mut self, i: usize) -> usize {
        let mut root = i;
        while root != self.parent[root] {
            root = self.parent[root];
        }
        let mut curr = i;
        while curr != root {
            let next = self.parent[curr];
            self.parent[curr] = root;
            curr = next;
        }
        root
    }

    fn union(&mut self, i: usize, j: usize) {
        let root_i = self.find(i);
        let root_j = self.find(j);
        if root_i != root_j {
            self.parent[root_i] = root_j;
        }
    }
}

fn candidate_sort_key(c: &DuplicateCandidate) -> (bool, bool, u32, u32, u32, i32, i64) {
    let is_dup_folder = is_duplicates_folder(c.song.path.as_deref());
    let is_lossless = c.song.filetype.is_lossless();
    let bitdepth = c.song.bitdepth.map(|b| b.max(0) as u32).unwrap_or(0);
    let samplerate = c.song.samplerate.map(|s| s.max(0) as u32).unwrap_or(0);
    let bitrate = c.song.bitrate.map(|b| b.max(0) as u32).unwrap_or(0);
    let playcount = c.song.playcount;
    let id = c.song.id;

    (
        !is_dup_folder,
        is_lossless,
        bitdepth,
        samplerate,
        bitrate,
        playcount,
        -id,
    )
}

/// Queries local library tracks to cluster and detect duplicate recordings (#1678).
///
/// Tracks are clustered using disjoint set union over recording identity matches and
/// duplicates folder path counterparts. CUE sheet tracks sharing a physical file
/// with distinct starting positions are strictly excluded from clustering.
pub fn query_duplicate_track_groups(conn: &Connection) -> Result<Vec<DuplicateTrackGroup>> {
    let sql = format!(
        "SELECT {} FROM songs
         WHERE {local_where}",
        crate::collection::SONG_SELECT_COLS,
        local_where = playable_local_song_where("")
    );

    let mut stmt = conn.prepare(&sql)?;
    let songs: Vec<Song> = stmt
        .query_map([], crate::collection::row_to_song)?
        .filter_map(|r| r.ok())
        .collect();

    if songs.len() < 2 {
        return Ok(Vec::new());
    }

    let n = songs.len();
    let mut uf = DisjointSet::new(n);

    struct SongMeta {
        norm_title: String,
        norm_artist: String,
        norm_album: String,
        is_dup_folder: bool,
        stem: Option<String>,
        parent_dir: Option<String>,
        disc: i32,
        track: i32,
    }

    let metas: Vec<SongMeta> = songs
        .iter()
        .map(|s| {
            let artist = s
                .artist
                .as_deref()
                .or(s.album_artist.as_deref())
                .unwrap_or("");
            let norm_artist = normalize_identity_token(artist);
            let norm_title = normalize_identity_token(s.title.as_deref().unwrap_or(""));
            let norm_album = normalize_identity_token(s.album.as_deref().unwrap_or(""));
            let is_dup_folder = is_duplicates_folder(s.path.as_deref());
            let stem = get_filename_stem(s.path.as_deref()).map(|st| normalize_identity_token(&st));
            let parent_dir = get_parent_dir_normalized(s.path.as_deref());
            let disc = s.disc.unwrap_or(1);
            let track = s.track.unwrap_or(0);

            SongMeta {
                norm_title,
                norm_artist,
                norm_album,
                is_dup_folder,
                stem,
                parent_dir,
                disc,
                track,
            }
        })
        .collect();

    let mut artist_title_buckets: HashMap<(String, String), Vec<usize>> = HashMap::new();
    let mut counterpart_buckets: HashMap<String, Vec<usize>> = HashMap::new();

    for (i, meta) in metas.iter().enumerate() {
        if !meta.norm_artist.is_empty() && !meta.norm_title.is_empty() {
            artist_title_buckets
                .entry((meta.norm_artist.clone(), meta.norm_title.clone()))
                .or_default()
                .push(i);
        }

        if let Some(ref stem) = meta.stem {
            if !stem.is_empty() {
                if meta.is_dup_folder {
                    if let Some(ref pd) = meta.parent_dir {
                        if let Some(grandparent) = std::path::Path::new(pd).parent() {
                            let gp_norm = grandparent
                                .to_string_lossy()
                                .replace('\\', "/")
                                .to_lowercase();
                            counterpart_buckets
                                .entry(format!("{}:{}", gp_norm, stem))
                                .or_default()
                                .push(i);
                        }
                    }
                } else if let Some(ref pd) = meta.parent_dir {
                    counterpart_buckets
                        .entry(format!("{}:{}", pd, stem))
                        .or_default()
                        .push(i);
                }
            }
        }
    }

    let are_duplicates = |i: usize, j: usize| -> bool {
        let s_a = &songs[i];
        let s_b = &songs[j];
        if are_cue_siblings(s_a, s_b) {
            return false;
        }

        let m_a = &metas[i];
        let m_b = &metas[j];

        // 1. Recording Identity Match
        if !m_a.norm_artist.is_empty()
            && !m_b.norm_artist.is_empty()
            && !m_a.norm_title.is_empty()
            && !m_b.norm_title.is_empty()
            && m_a.norm_artist == m_b.norm_artist
            && m_a.norm_title == m_b.norm_title
        {
            let duration_match = match (s_a.length_nanosec, s_b.length_nanosec) {
                (Some(la), Some(lb)) if la > 0 && lb > 0 => (la - lb).abs() <= 5_000_000_000,
                _ => true,
            };

            // Same normalized (artist, title) and one is in Duplicates folder
            if (m_a.is_dup_folder || m_b.is_dup_folder) && duration_match {
                return true;
            }

            // Same normalized (artist, album, track, title) when track > 0 and album is non-empty
            if !m_a.norm_album.is_empty()
                && m_a.norm_album == m_b.norm_album
                && m_a.track > 0
                && m_a.track == m_b.track
                && duration_match
            {
                return true;
            }

            // Same normalized (artist, album, title) and (same (disc, track) or at least one missing track)
            // and duration within ±5s when both have length_nanosec > 0
            if m_a.norm_album == m_b.norm_album {
                let track_match = (m_a.disc == m_b.disc && m_a.track == m_b.track)
                    || m_a.track == 0
                    || m_b.track == 0;

                if track_match && duration_match {
                    return true;
                }
            }
        }

        // 2. Duplicates Folder / Path Counterpart
        if (m_a.is_dup_folder && !m_b.is_dup_folder) || (!m_a.is_dup_folder && m_b.is_dup_folder) {
            if let (Some(ref st_a), Some(ref st_b)) = (&m_a.stem, &m_b.stem) {
                if st_a == st_b {
                    let (dup_meta, orig_meta) = if m_a.is_dup_folder {
                        (m_a, m_b)
                    } else {
                        (m_b, m_a)
                    };
                    if let (Some(ref dp), Some(ref op)) =
                        (&dup_meta.parent_dir, &orig_meta.parent_dir)
                    {
                        if let Some(grandparent) = std::path::Path::new(dp).parent() {
                            let gp_norm = grandparent
                                .to_string_lossy()
                                .replace('\\', "/")
                                .to_lowercase();
                            if &gp_norm == op {
                                return true;
                            }
                        }
                    }
                }
            }
        }

        false
    };

    for indices in artist_title_buckets.values() {
        if indices.len() >= 2 {
            for idx_a in 0..indices.len() {
                for idx_b in (idx_a + 1)..indices.len() {
                    let i = indices[idx_a];
                    let j = indices[idx_b];
                    if are_duplicates(i, j) {
                        uf.union(i, j);
                    }
                }
            }
        }
    }

    for indices in counterpart_buckets.values() {
        if indices.len() >= 2 {
            for idx_a in 0..indices.len() {
                for idx_b in (idx_a + 1)..indices.len() {
                    let i = indices[idx_a];
                    let j = indices[idx_b];
                    if are_duplicates(i, j) {
                        uf.union(i, j);
                    }
                }
            }
        }
    }

    let mut raw_groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let root = uf.find(i);
        raw_groups.entry(root).or_default().push(i);
    }

    let candidate_groups: Vec<Vec<usize>> = raw_groups
        .into_values()
        .filter(|indices| indices.len() >= 2)
        .collect();

    if candidate_groups.is_empty() {
        return Ok(Vec::new());
    }

    let mut playlist_counts: HashMap<i64, usize> = HashMap::new();
    let mut non_queue_playlists: HashSet<i64> = HashSet::new();
    if let Ok(mut stmt) = conn.prepare("SELECT id, name, dynamic_enabled FROM playlists") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
            ))
        }) {
            for (id, name, dynamic_enabled) in rows.flatten() {
                if !Playlist::is_queue_row(&name, dynamic_enabled) {
                    non_queue_playlists.insert(id);
                }
            }
        }
    }

    if !non_queue_playlists.is_empty() {
        let mut song_to_playlists: HashMap<i64, HashSet<i64>> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT song_id, playlist_id FROM playlist_items") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            {
                for (song_id, playlist_id) in rows.flatten() {
                    if non_queue_playlists.contains(&playlist_id) {
                        song_to_playlists
                            .entry(song_id)
                            .or_default()
                            .insert(playlist_id);
                    }
                }
            }
        }
        for (song_id, playlists) in song_to_playlists {
            playlist_counts.insert(song_id, playlists.len());
        }
    }

    let mut provenance_map: HashMap<i64, String> = HashMap::new();
    let has_provenance: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('songs') WHERE name = 'provenance' LIMIT 1")
        .and_then(|mut s| s.exists([]))
        .unwrap_or(false);

    if has_provenance {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, provenance FROM songs WHERE provenance IS NOT NULL AND TRIM(provenance) != ''",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                for row in rows.flatten() {
                    provenance_map.insert(row.0, row.1);
                }
            }
        }
    }

    let mut result_groups = Vec::new();

    for indices in candidate_groups {
        let mut candidates: Vec<DuplicateCandidate> = indices
            .into_iter()
            .map(|i| {
                let song = songs[i].clone();
                let playlist_count = playlist_counts.get(&song.id).copied().unwrap_or(0);
                let tags = crate::models::parse_multi_value(song.genre.as_deref().unwrap_or(""));
                let provenance = provenance_map.get(&song.id).cloned();

                DuplicateCandidate {
                    song,
                    playlist_count,
                    tags,
                    provenance,
                }
            })
            .collect();

        candidates.sort_by_key(|a| std::cmp::Reverse(candidate_sort_key(a)));

        let canonical = &candidates[0].song;
        let title = canonical
            .title
            .clone()
            .unwrap_or_else(|| "Unknown Title".to_string());
        let artist = canonical
            .artist
            .clone()
            .or_else(|| canonical.album_artist.clone())
            .unwrap_or_else(|| "Unknown Artist".to_string());
        let album = canonical.album.clone();
        let group_key = format!(
            "dup-{}-{}-{}",
            normalize_identity_token(&artist),
            normalize_identity_token(&title),
            canonical.id
        );

        result_groups.push(DuplicateTrackGroup {
            group_key,
            title,
            artist,
            album,
            candidates,
        });
    }

    result_groups.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    Ok(result_groups)
}

/// Resolves a duplicate track cluster in the database by folding redundant candidate rows into
/// the preserved song row (#1678).
///
/// Verifies that the preserved track exists and (when `delete_files_from_disk` is requested) that
/// its file is present on disk before deleting any redundant physical files.
pub fn resolve_duplicate_group_in_db(
    conn: &Connection,
    keep_song_id: i64,
    remove_song_ids: &[i64],
    delete_files_from_disk: bool,
) -> Result<Vec<String>> {
    if remove_song_ids.is_empty() {
        return Ok(Vec::new());
    }
    if remove_song_ids.contains(&keep_song_id) {
        anyhow::bail!("Cannot remove preserved song ID {keep_song_id}");
    }

    let keep_path: String = conn
        .query_row(
            "SELECT path FROM songs WHERE id = ?1",
            params![keep_song_id],
            |r| r.get(0),
        )
        .map_err(|_| anyhow::anyhow!("Preserved song ID {keep_song_id} not found in database"))?;

    if delete_files_from_disk {
        let keep_file = std::path::Path::new(&keep_path);
        if !keep_file.exists() {
            anyhow::bail!(
                "Preserved song file does not exist on disk at '{}'; aborting resolution to prevent data loss",
                keep_path
            );
        }
    }

    let mut deleted_paths = Vec::new();

    for &remove_id in remove_song_ids {
        let remove_path: Option<String> = conn
            .query_row(
                "SELECT path FROM songs WHERE id = ?1",
                params![remove_id],
                |r| r.get(0),
            )
            .optional()?;

        crate::collection::reconcile::merge_song_rows(conn, keep_song_id, remove_id)?;

        if delete_files_from_disk {
            if let Some(rem_path) = remove_path {
                if rem_path == keep_path {
                    continue;
                }
                let sharing_count: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM songs WHERE path = ?1",
                    params![rem_path],
                    |r| r.get(0),
                )?;
                if sharing_count == 0 {
                    let p = std::path::Path::new(&rem_path);
                    if p.exists() {
                        if let Err(e) = std::fs::remove_file(p) {
                            log::warn!(
                                "Failed to delete redundant duplicate file at '{rem_path}': {e}"
                            );
                        } else {
                            deleted_paths.push(rem_path);
                        }
                    }
                }
            }
        }
    }

    Ok(deleted_paths)
}

/// Safely queries SQLite for tracks with a specific `song_integrity.status`
/// (`'corrupt'` or `'warning'`) across the local library (#1938, #2197).
fn query_songs_by_integrity_status(
    conn: &Connection,
    status: &str,
) -> Result<Vec<CorruptSongItem>> {
    let has_table: bool = conn
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'song_integrity'")?
        .exists([])?;
    if !has_table {
        return Ok(Vec::new());
    }

    let mut stmt = conn.prepare(&format!(
        "SELECT s.id, s.title, s.artist, s.album, s.path, s.filetype, i.error_detail, i.verified_at
         FROM song_integrity i
         JOIN songs s ON s.id = i.song_id
         WHERE {local_where}
           AND i.status = ?1
           AND {fresh}
         ORDER BY s.added DESC, s.id DESC",
        local_where = local_song_where("s"),
        fresh = crate::db::sql_stamp_fresh("i")
    ))?;

    let rows = stmt.query_map(params![status], |row| {
        let ft_num: i64 = row.get(5).unwrap_or(0);
        let format = crate::models::FileType::from(ft_num)
            .display_name()
            .to_string();
        Ok(CorruptSongItem {
            id: row.get(0)?,
            title: row.get(1)?,
            artist: row.get(2)?,
            album: row.get(3)?,
            path: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            format,
            error_detail: row
                .get::<_, Option<String>>(6)?
                .unwrap_or_else(|| "Corrupted file".to_string()),
            verified_at: row.get(7)?,
        })
    })?;

    let mut items = Vec::new();
    for r in rows {
        items.push(r?);
    }
    Ok(items)
}

/// Safely queries SQLite for corrupt tracks detected across the local library (#1938).
pub(crate) fn query_corrupt_songs(conn: &Connection) -> Result<Vec<CorruptSongItem>> {
    query_songs_by_integrity_status(conn, "corrupt")
}

/// Safely queries SQLite for playable tracks with non-fatal integrity warnings (#2197).
pub(crate) fn query_integrity_warning_songs(conn: &Connection) -> Result<Vec<CorruptSongItem>> {
    query_songs_by_integrity_status(conn, "warning")
}

/// Returns a fresh `'corrupt'` or `'warning'` integrity record for `song_id`,
/// or `None` when the track is healthy, unverified, stale, or non-local.
pub(crate) fn query_song_integrity(
    conn: &Connection,
    song_id: i64,
) -> Result<Option<SongIntegrityIssue>> {
    let has_table: bool = conn
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'song_integrity'")?
        .exists([])?;
    if !has_table {
        return Ok(None);
    }

    let sql = format!(
        "SELECT i.status, i.error_detail, i.verified_at
         FROM song_integrity i
         JOIN songs s ON s.id = i.song_id
         WHERE s.id = ?1
           AND {local_where}
           AND i.status IN ('corrupt', 'warning')
           AND {fresh}
         LIMIT 1",
        local_where = local_song_where("s"),
        fresh = crate::db::sql_stamp_fresh("i")
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(params![song_id], |row| {
        Ok(SongIntegrityIssue {
            status: row.get(0)?,
            error_detail: row
                .get::<_, Option<String>>(1)?
                .unwrap_or_else(|| "Corrupted file".to_string()),
            verified_at: row.get(2)?,
        })
    })?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

/// Verify a single song's file integrity, saving the result to `song_integrity`.
/// Returns the flagged item when the file is `'corrupt'` or `'warning'`.
///
/// A file that can't be reached (drive asleep or disconnected, permission
/// denied) is an error and stores nothing, so it's checked again later
/// instead of being judged on a failed read (#2162). The background checker
/// skips it for the rest of the session (see `crate::background_reads`).
pub fn verify_song_integrity(db: &Database, song_id: i64) -> Result<Option<CorruptSongItem>> {
    let conn = db.pool.get().context("failed to get db connection")?;

    let row = conn.query_row(
        "SELECT path, source, mtime, filesize, title, artist, album, filetype FROM songs WHERE id = ?1",
        params![song_id],
        |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, i64>(7)?,
            ))
        },
    );

    let (path_str, source_raw, mtime_val, filesize, title, artist, album, filetype) = match row {
        Ok(vals) => vals,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
        Err(e) => return Err(e.into()),
    };

    let source = SongSource::from(source_raw);
    if !source.is_local() {
        return Ok(None);
    }

    let Some(path) = path_str else {
        return Ok(None);
    };

    let mtime = mtime_val.unwrap_or(0);
    let now = crate::clock::unix_now();
    let record = |status: &str, detail: Option<&str>| {
        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, filesize, status, error_detail, verified_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(song_id) DO UPDATE SET
                mtime = excluded.mtime,
                filesize = excluded.filesize,
                status = excluded.status,
                error_detail = excluded.error_detail,
                verified_at = excluded.verified_at",
            params![song_id, mtime, filesize, status, detail, now],
        )
    };

    let verdict = luminous_analysis::verify_audio_file(Path::new(&path));
    let make_item = |path: String, reason: String| CorruptSongItem {
        id: song_id,
        title,
        artist,
        album,
        path,
        format: crate::models::FileType::from(filetype)
            .display_name()
            .to_string(),
        error_detail: reason,
        verified_at: now,
    };

    match verdict {
        IntegrityVerdict::Valid => {
            record("valid", None)?;
            Ok(None)
        }
        IntegrityVerdict::Unverified => bail!("couldn't reach {path} to check it"),
        IntegrityVerdict::Warning { reason } => {
            record("warning", Some(&reason))?;
            Ok(Some(make_item(path, reason)))
        }
        IntegrityVerdict::Corrupt { reason } => {
            record("corrupt", Some(&reason))?;
            Ok(Some(make_item(path, reason)))
        }
    }
}

/// Background integrity checks of unverified local tracks, newest first
/// (#1938, epic #1441), scheduled by `crate::background_reads`.
pub struct IntegrityReader {
    app: AppHandle,
    db: Arc<Database>,
}

impl IntegrityReader {
    pub fn new(app: AppHandle, db: Arc<Database>) -> Self {
        Self { app, db }
    }
}

fn next_song_for_integrity(
    conn: &Connection,
    skipped: &crate::background_reads::Skipped,
) -> rusqlite::Result<Option<(i64, String)>> {
    if !crate::commands::settings::background_verification_enabled(conn) {
        return Ok(None);
    }
    conn.query_row(
        &format!(
            "SELECT s.id, s.path FROM songs s
             LEFT JOIN song_integrity i ON s.id = i.song_id
             WHERE {local_where} AND s.path IS NOT NULL
               AND {stale}
               AND {skip}
             ORDER BY s.added DESC, s.id DESC LIMIT 1",
            local_where = local_song_where("s"),
            stale = crate::db::sql_stamp_stale("i"),
            skip = skipped.sql_excluding("s.id")
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

impl crate::background_reads::BackgroundRead for IntegrityReader {
    fn name(&self) -> &'static str {
        "integrity"
    }

    fn next(
        &mut self,
        conn: &Connection,
        skipped: &crate::background_reads::Skipped,
    ) -> rusqlite::Result<Option<(i64, String)>> {
        next_song_for_integrity(conn, skipped)
    }

    fn read(&mut self, song_id: i64, _path: &Path) -> crate::background_reads::ReadOutcome {
        match verify_song_integrity(&self.db, song_id) {
            Ok(corrupt) => {
                if let Some(item) = corrupt {
                    let _ = self.app.emit("song-integrity-changed", &item);
                }
                crate::background_reads::ReadOutcome::Stored
            }
            Err(e) => {
                log::debug!("Background integrity check skipped song {song_id}: {e}");
                crate::background_reads::ReadOutcome::NothingStored
            }
        }
    }
}

/// Triggers verification of all unverified local songs across the library (#1938).
pub fn verify_library_integrity(app: &AppHandle, db: &Database) -> Result<usize> {
    let conn = db.pool.get().context("failed to get db connection")?;
    let mut stmt = conn.prepare(&format!(
        "SELECT s.id FROM songs s
         LEFT JOIN song_integrity i ON s.id = i.song_id
         WHERE {local_where} AND s.path IS NOT NULL
           AND {stale}
         ORDER BY s.added DESC, s.id DESC",
        local_where = local_song_where("s"),
        stale = crate::db::sql_stamp_stale("i")
    ))?;

    let song_ids: Vec<i64> = stmt
        .query_map([], |row| row.get(0))?
        .filter_map(|r| r.ok())
        .collect();

    let count = song_ids.len();
    for id in song_ids {
        if let Ok(Some(corrupt_item)) = verify_song_integrity(db, id) {
            let _ = app.emit("song-integrity-changed", &corrupt_item);
        }
    }
    Ok(count)
}

/// Computes the overall collection curation overview across local library files.
///
/// Ensures album keys are up to date via `repair_album_keys` before executing groupings.
/// Every candidate except each group's first (the copy a merge keeps by default; candidates
/// are sorted best-first).
fn extra_duplicate_copies(groups: &[DuplicateTrackGroup]) -> Vec<i64> {
    groups
        .iter()
        .flat_map(|g| g.candidates.iter().skip(1).map(|c| c.song.id))
        .collect()
}

/// Maps a `song_integrity` row's status and detail string to `(severity, issue_code, repair_kind)`.
pub(crate) fn classify_integrity_issue(
    status: &str,
    error_detail: Option<&str>,
    is_local_flac: bool,
) -> (AudioIssueSeverity, &'static str, Option<RepairKind>) {
    let detail = error_detail.unwrap_or("");
    if detail.contains("MD5 checksum mismatch") {
        return (
            AudioIssueSeverity::Low,
            "checksum_mismatch",
            is_local_flac.then_some(RepairKind::Native),
        );
    }
    if detail.starts_with("Empty audio file") {
        return (AudioIssueSeverity::High, "empty_file", None);
    }
    if detail.starts_with("Container or format probe failed") {
        return (AudioIssueSeverity::High, "unrecognized_format", None);
    }
    if detail.starts_with("Zero audio frames decoded") {
        return (AudioIssueSeverity::High, "no_playable_audio", None);
    }
    if detail.contains("premature end-of-file") || detail.starts_with("Truncated") {
        return if status == "warning" {
            (
                AudioIssueSeverity::Medium,
                "minor_truncation",
                Some(RepairKind::Ffmpeg),
            )
        } else {
            (
                AudioIssueSeverity::High,
                "incomplete_file",
                Some(RepairKind::Ffmpeg),
            )
        };
    }
    if detail.starts_with("Corrupt ") {
        return (
            AudioIssueSeverity::High,
            "damaged_audio_data",
            Some(RepairKind::Ffmpeg),
        );
    }
    if status == "warning" {
        return (
            AudioIssueSeverity::Medium,
            "minor_truncation",
            Some(RepairKind::Ffmpeg),
        );
    }
    (
        AudioIssueSeverity::High,
        "unreadable_stream",
        Some(RepairKind::Ffmpeg),
    )
}

/// Maps a `song_provenance` verdict string to `(severity, issue_code, repair_kind)`.
pub(crate) fn classify_provenance_verdict(
    verdict: &str,
) -> Option<(AudioIssueSeverity, &'static str, Option<RepairKind>)> {
    match verdict {
        "suspected_lossy" => Some((AudioIssueSeverity::Medium, "suspected_lossy", None)),
        "suspected_upsampled" => Some((
            AudioIssueSeverity::Low,
            "suspected_upsampled",
            Some(RepairKind::Ffmpeg),
        )),
        "padded_bit_depth" => Some((
            AudioIssueSeverity::Low,
            "padded_bit_depth",
            Some(RepairKind::Ffmpeg),
        )),
        _ => None,
    }
}

fn query_dismissed_audio_issue_keys(
    conn: &Connection,
) -> Result<std::collections::HashSet<(i64, String)>> {
    let dismissed_sql = format!(
        "SELECT d.song_id, d.issue_code
         FROM dismissed_audio_issues d
         JOIN songs s ON s.id = d.song_id
         WHERE {fresh}",
        fresh = crate::db::sql_stamp_fresh("d")
    );
    let mut dismissed_stmt = conn.prepare(&dismissed_sql)?;
    let keys = dismissed_stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .filter_map(|r| r.ok())
        .collect();
    Ok(keys)
}

fn append_integrity_audio_issues(
    conn: &Connection,
    dismissed_keys: &std::collections::HashSet<(i64, String)>,
    active: &mut Vec<AudioIssueItem>,
    dismissed: &mut Vec<AudioIssueItem>,
) -> Result<()> {
    let integrity_sql = format!(
        "SELECT i.status, i.error_detail, i.verified_at, {cols}
         FROM song_integrity i
         JOIN songs s ON s.id = i.song_id
         WHERE {local_where}
           AND i.status IN ('corrupt', 'warning')
           AND {fresh}",
        cols = crate::collection::SONG_SELECT_COLS_QUALIFIED,
        local_where = local_song_where("s"),
        fresh = crate::db::sql_stamp_fresh("i"),
    );
    let mut integrity_stmt = conn.prepare(&integrity_sql)?;
    let integrity_rows = integrity_stmt.query_map([], |row| {
        let status: String = row.get(0)?;
        let error_detail: Option<String> = row.get(1)?;
        let verified_at: i64 = row.get(2)?;
        let song = crate::collection::row_to_song_at(row, 3)?;
        Ok((status, error_detail, verified_at, song))
    })?;
    for row in integrity_rows {
        let (status, error_detail, verified_at, song) = row?;
        let is_local_flac =
            song.filetype == crate::models::FileType::Flac && song.source.is_local();
        let (severity, issue_code, repair_kind) =
            classify_integrity_issue(&status, error_detail.as_deref(), is_local_flac);
        let is_dismissed = dismissed_keys.contains(&(song.id, issue_code.to_string()));
        let item = AudioIssueItem {
            song,
            category: AudioIssueCategory::Integrity,
            severity,
            issue_code: issue_code.to_string(),
            error_detail: Some(error_detail.unwrap_or_else(|| "Corrupted file".to_string())),
            cutoff_hz: None,
            effective_bit_depth: None,
            effective_sample_rate: None,
            fixable: repair_kind.is_some(),
            repair_kind,
            checked_at: verified_at,
        };
        if is_dismissed {
            dismissed.push(item);
        } else {
            active.push(item);
        }
    }
    Ok(())
}

fn append_provenance_audio_issues(
    conn: &Connection,
    dismissed_keys: &std::collections::HashSet<(i64, String)>,
    active: &mut Vec<AudioIssueItem>,
    dismissed: &mut Vec<AudioIssueItem>,
) -> Result<()> {
    let provenance_sql = format!(
        "SELECT p.verdict, p.cutoff_hz, p.effective_bit_depth, p.effective_sample_rate, p.details, p.analyzed_at, {cols}
         FROM song_provenance p
         JOIN songs s ON s.id = p.song_id
         WHERE {local_where}
           AND s.filetype IN ({lossless})
           AND {fresh}
           AND p.verdict IN ({verdicts})",
        cols = crate::collection::SONG_SELECT_COLS_QUALIFIED,
        local_where = playable_local_song_where("s"),
        lossless = crate::provenance::LOSSLESS_FILETYPES_SQL,
        fresh = crate::db::sql_stamp_fresh("p"),
        verdicts = SUSPECTED_PROVENANCE_VERDICTS_SQL,
    );
    let mut provenance_stmt = conn.prepare(&provenance_sql)?;
    let provenance_rows = provenance_stmt.query_map([], |row| {
        let verdict: String = row.get(0)?;
        let cutoff_hz: Option<u32> = row.get(1)?;
        let effective_bit_depth: Option<u32> = row.get(2)?;
        let effective_sample_rate: Option<u32> = row.get(3)?;
        let details: Option<String> = row.get(4)?;
        let analyzed_at: i64 = row.get(5)?;
        let song = crate::collection::row_to_song_at(row, 6)?;
        Ok((
            verdict,
            cutoff_hz,
            effective_bit_depth,
            effective_sample_rate,
            details,
            analyzed_at,
            song,
        ))
    })?;
    for row in provenance_rows {
        let (
            verdict,
            cutoff_hz,
            effective_bit_depth,
            effective_sample_rate,
            details,
            analyzed_at,
            song,
        ) = row?;
        let Some((severity, issue_code, base_repair_kind)) = classify_provenance_verdict(&verdict)
        else {
            continue;
        };
        let repair_kind = match (issue_code, base_repair_kind) {
            ("suspected_upsampled", Some(RepairKind::Ffmpeg)) => effective_sample_rate
                .filter(|&r| r > 0)
                .map(|_| RepairKind::Ffmpeg),
            ("padded_bit_depth", Some(RepairKind::Ffmpeg)) => effective_bit_depth
                .filter(|&b| b > 0)
                .map(|_| RepairKind::Ffmpeg),
            (_, kind) => kind,
        };
        let is_dismissed = dismissed_keys.contains(&(song.id, issue_code.to_string()));
        let item = AudioIssueItem {
            song,
            category: AudioIssueCategory::Provenance,
            severity,
            issue_code: issue_code.to_string(),
            error_detail: details,
            cutoff_hz,
            effective_bit_depth,
            effective_sample_rate,
            fixable: repair_kind.is_some(),
            repair_kind,
            checked_at: analyzed_at,
        };
        if is_dismissed {
            dismissed.push(item);
        } else {
            active.push(item);
        }
    }
    Ok(())
}

fn sort_audio_issues(items: &mut [AudioIssueItem]) {
    items.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.issue_code.cmp(&b.issue_code))
            .then_with(|| b.song.added.cmp(&a.song.added))
            .then_with(|| b.song.id.cmp(&a.song.id))
    });
}

/// Queries active and dismissed audio integrity and provenance issues in a single pass (#2560, #2561).
pub(crate) fn query_audio_issues_partitioned(
    conn: &Connection,
) -> Result<(Vec<AudioIssueItem>, Vec<AudioIssueItem>)> {
    let dismissed_keys = query_dismissed_audio_issue_keys(conn)?;
    let mut active = Vec::new();
    let mut dismissed = Vec::new();
    append_integrity_audio_issues(conn, &dismissed_keys, &mut active, &mut dismissed)?;
    append_provenance_audio_issues(conn, &dismissed_keys, &mut active, &mut dismissed)?;

    sort_audio_issues(&mut active);
    sort_audio_issues(&mut dismissed);

    Ok((active, dismissed))
}

/// Queries active (non-dismissed) audio integrity and provenance issues with full `Song` metadata,
/// sorted by severity (`high` -> `medium` -> `low`), `issue_code`, and `added DESC` (#2560).
#[cfg(test)]
pub(crate) fn query_audio_issues(conn: &Connection) -> Result<Vec<AudioIssueItem>> {
    Ok(query_audio_issues_partitioned(conn)?.0)
}

fn query_audio_health_last_scan_at(conn: &Connection) -> Result<Option<i64>> {
    let sql = format!(
        "SELECT MAX(ts) FROM (
            SELECT MAX(i.verified_at) AS ts
            FROM song_integrity i
            JOIN songs s ON s.id = i.song_id
            WHERE {local_where}
            UNION ALL
            SELECT MAX(p.analyzed_at) AS ts
            FROM song_provenance p
            JOIN songs s ON s.id = p.song_id
            WHERE {local_where}
        )",
        local_where = local_song_where("s"),
    );
    Ok(conn.query_row(&sql, [], |row| row.get::<_, Option<i64>>(0))?)
}

/// Persists dismissals for `(song_id, issue_code)` keyed on the track's current `mtime` and
/// `filesize`. Missing song IDs are ignored idempotently (#2560).
pub(crate) fn dismiss_audio_issues(conn: &Connection, items: &[AudioIssueKey]) -> Result<usize> {
    let now = crate::clock::unix_now();
    let tx = conn.unchecked_transaction()?;
    let count = {
        let mut select_stamp = tx.prepare("SELECT mtime, filesize FROM songs WHERE id = ?1")?;
        let mut upsert = tx.prepare(
            "INSERT OR REPLACE INTO dismissed_audio_issues (song_id, issue_code, mtime, filesize, dismissed_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;

        let mut count = 0;
        for item in items {
            let stamp: Option<(Option<i64>, Option<i64>)> = select_stamp
                .query_row(params![item.song_id], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()?;
            let Some((mtime, filesize)) = stamp else {
                continue;
            };
            upsert.execute(params![item.song_id, item.issue_code, mtime, filesize, now])?;
            count += 1;
        }
        count
    };
    tx.commit()?;
    Ok(count)
}

/// Removes persisted dismissals for `(song_id, issue_code)` idempotently (#2560).
pub(crate) fn undismiss_audio_issues(conn: &Connection, items: &[AudioIssueKey]) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let count = {
        let mut del = tx
            .prepare("DELETE FROM dismissed_audio_issues WHERE song_id = ?1 AND issue_code = ?2")?;
        let mut count = 0;
        for item in items {
            count += del.execute(params![item.song_id, item.issue_code])?;
        }
        count
    };
    tx.commit()?;
    Ok(count)
}

fn dedup_song_ids(song_ids: &[i64]) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    song_ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect()
}

fn reverify_single_song(app: &AppHandle, db: &Database, song_id: i64) -> Result<bool> {
    let info: Option<(i64, i64)> = {
        let conn = db.pool.get().context("failed to get db connection")?;
        conn.query_row(
            "SELECT source, filetype FROM songs WHERE id = ?1",
            params![song_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
    };
    let Some((source_raw, filetype_raw)) = info else {
        return Ok(false);
    };
    if !SongSource::from(source_raw).is_local() {
        return Ok(false);
    }

    // Unreachable files (e.g. asleep drive) return Err so one missing track doesn't abort the batch.
    let mut did_verify = false;
    if let Ok(maybe_item) = verify_song_integrity(db, song_id) {
        did_verify = true;
        if let Some(item) = maybe_item {
            let _ = app.emit("song-integrity-changed", &item);
        }
    }

    if crate::models::FileType::from(filetype_raw).is_lossless() {
        if let Ok(prov) = crate::provenance::verify_song_provenance(db, song_id) {
            did_verify = true;
            let _ = app.emit("song-provenance-changed", &prov);
        }
    }

    Ok(did_verify)
}

/// Re-runs integrity verification (and provenance analysis for lossless local tracks) for the
/// given `song_ids`, emitting update events as appropriate (#2560).
pub fn reverify_audio_issues(app: &AppHandle, db: &Database, song_ids: &[i64]) -> Result<usize> {
    let unique_ids = dedup_song_ids(song_ids);
    let total = unique_ids.len();

    let mut verified_count = 0;
    for (idx, song_id) in unique_ids.into_iter().enumerate() {
        if reverify_single_song(app, db, song_id)? {
            verified_count += 1;
        }
        let _ = app.emit(
            "audio-reverify-progress",
            AudioIssueProgress {
                done: idx + 1,
                total,
            },
        );
    }

    if verified_count > 0 {
        let _ = app.emit("library-changed", ());
    }
    Ok(verified_count)
}

/// Safely repairs a FLAC file's `STREAMINFO` MD5 checksum in place without re-encoding or
/// altering audio samples (#2562).
///
/// Decodes every frame of the FLAC stream first; if any frame corruption, stream error, or
/// truncation is detected, aborts without modifying the file on disk.
pub fn fix_flac_checksum(path: &Path) -> Result<()> {
    let md5 =
        luminous_audio::compute_verified_flac_md5(path).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .with_context(|| format!("failed to open '{}' for MD5 repair", path.display()))?;
    luminous_metadata::patch_flac_md5(&mut file, md5)
        .with_context(|| format!("failed to patch STREAMINFO MD5 in '{}'", path.display()))?;
    Ok(())
}

/// Progress payload emitted during batch audio issue operations (#2568).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioIssueProgress {
    pub done: usize,
    pub total: usize,
}

/// Repairs fixable audio integrity and provenance issues for the given `song_ids`, updates file
/// metadata, `song_integrity`, and `song_provenance`, and emits update events (#2562, #2568).
pub fn fix_audio_issues(
    app: &AppHandle,
    db: &Database,
    self_writes: Option<&Arc<crate::collection::SelfWriteTracker>>,
    song_ids: &[i64],
) -> Result<FixAudioIssuesReport> {
    let ffmpeg_path = {
        let conn = db.pool.get().context("failed to get db connection")?;
        crate::ffmpeg::resolve_ffmpeg_path(&conn)
    };
    let mut any_integrity_emitted = false;
    let report = fix_audio_issues_with(
        db,
        song_ids,
        ffmpeg_path.as_deref(),
        self_writes,
        run_ffmpeg_args,
        |path| trash::delete(path).map_err(|e| anyhow::anyhow!("{e}")),
        |item| {
            any_integrity_emitted = true;
            let _ = app.emit("song-integrity-changed", item);
        },
        |done, total| {
            let _ = app.emit("audio-repair-progress", AudioIssueProgress { done, total });
        },
    )?;

    if !report.fixed_ids.is_empty() || any_integrity_emitted {
        let _ = app.emit("library-changed", ());
    }
    Ok(report)
}

#[cfg(test)]
pub(crate) fn fix_audio_issues_in_db(
    db: &Database,
    song_ids: &[i64],
    on_integrity_issue: impl FnMut(&CorruptSongItem),
) -> Result<FixAudioIssuesReport> {
    fix_audio_issues_with(
        db,
        song_ids,
        None,
        None,
        run_ffmpeg_args,
        |path| trash::delete(path).map_err(|e| anyhow::anyhow!("{e}")),
        on_integrity_issue,
        |_, _| {},
    )
}

fn run_ffmpeg_args(ffmpeg_exe: &Path, args: &[std::ffi::OsString]) -> Result<()> {
    let output = crate::ffmpeg::host_command(ffmpeg_exe)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .with_context(|| format!("failed to execute ffmpeg at '{}'", ffmpeg_exe.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("ffmpeg exited with {}: {}", output.status, stderr.trim());
    }
    Ok(())
}

fn ffmpeg_encode_args(
    filetype: crate::models::FileType,
    target_bit_depth: Option<u32>,
    target_sample_rate: Option<u32>,
) -> Result<Vec<std::ffi::OsString>> {
    use crate::models::FileType;
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    match filetype {
        FileType::Flac => {
            args.extend(["-c:a".into(), "flac".into()]);
            if let Some(depth) = target_bit_depth {
                if depth <= 16 {
                    args.extend(["-sample_fmt".into(), "s16".into()]);
                } else {
                    args.extend([
                        "-sample_fmt".into(),
                        "s32".into(),
                        "-bits_per_raw_sample".into(),
                        "24".into(),
                    ]);
                }
            }
        }
        FileType::Wav => {
            let codec = match target_bit_depth {
                Some(d) if d <= 16 => "pcm_s16le",
                Some(_) => "pcm_s24le",
                None => "pcm_s16le",
            };
            args.extend(["-c:a".into(), codec.into()]);
        }
        FileType::Aiff => {
            let codec = match target_bit_depth {
                Some(d) if d <= 16 => "pcm_s16be",
                Some(_) => "pcm_s24be",
                None => "pcm_s16be",
            };
            args.extend(["-c:a".into(), codec.into()]);
        }
        FileType::Alac => {
            args.extend(["-c:a".into(), "alac".into()]);
            if let Some(depth) = target_bit_depth {
                args.extend([
                    "-sample_fmt".into(),
                    if depth <= 16 { "s16p" } else { "s32p" }.into(),
                ]);
            }
        }
        FileType::WavPack => {
            args.extend(["-c:a".into(), "wavpack".into()]);
            if let Some(depth) = target_bit_depth {
                args.extend([
                    "-sample_fmt".into(),
                    if depth <= 16 { "s16p" } else { "s32p" }.into(),
                ]);
            }
        }
        FileType::OggFlac => {
            args.extend(["-c:a".into(), "flac".into()]);
        }
        FileType::Mp3 => {
            args.extend([
                "-c:a".into(),
                "libmp3lame".into(),
                "-q:a".into(),
                "0".into(),
            ]);
        }
        FileType::Aac => {
            args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "256k".into()]);
        }
        FileType::OggVorbis => {
            args.extend(["-c:a".into(), "libvorbis".into(), "-q:a".into(), "8".into()]);
        }
        FileType::OggOpus => {
            args.extend([
                "-c:a".into(),
                "libopus".into(),
                "-b:a".into(),
                "192k".into(),
            ]);
        }
        FileType::Asf => {
            args.extend(["-c:a".into(), "wmav2".into(), "-b:a".into(), "256k".into()]);
        }
        _ => anyhow::bail!(
            "unsupported format for FFmpeg repair: {}",
            filetype.display_name()
        ),
    }
    if let Some(rate) = target_sample_rate {
        args.extend(["-ar".into(), rate.to_string().into()]);
    }
    Ok(args)
}

fn build_ffmpeg_repair_args(
    issue_code: &str,
    filetype: crate::models::FileType,
    source: &Path,
    dest: &Path,
    effective_bit_depth: Option<u32>,
    effective_sample_rate: Option<u32>,
    include_all_streams: bool,
) -> Result<Vec<std::ffi::OsString>> {
    let mut args: Vec<std::ffi::OsString> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
    ];
    if matches!(issue_code, "damaged_audio_data" | "unreadable_stream") {
        args.extend([
            "-err_detect".into(),
            "ignore_err".into(),
            "-fflags".into(),
            "+discardcorrupt".into(),
        ]);
    }
    args.extend(["-i".into(), source.as_os_str().to_os_string()]);
    args.extend([
        "-map".into(),
        if include_all_streams { "0" } else { "0:a" }.into(),
        "-map_metadata".into(),
        "0".into(),
    ]);

    match issue_code {
        "minor_truncation" | "incomplete_file" => {
            if filetype == crate::models::FileType::Flac {
                args.extend(["-c:a".into(), "flac".into()]);
            } else {
                args.extend(["-c".into(), "copy".into()]);
            }
        }
        "damaged_audio_data" | "unreadable_stream" => {
            args.extend(ffmpeg_encode_args(filetype, None, None)?);
        }
        "padded_bit_depth" => {
            let target_depth = match effective_bit_depth {
                Some(d) if d > 0 && d <= 16 => 16,
                Some(d) if d > 16 => 24,
                _ => anyhow::bail!("missing effective bit depth for padded_bit_depth repair"),
            };
            args.extend(ffmpeg_encode_args(filetype, Some(target_depth), None)?);
        }
        "suspected_upsampled" => {
            let target_rate = effective_sample_rate.filter(|&r| r > 0).ok_or_else(|| {
                anyhow::anyhow!("missing effective sample rate for upsampled repair")
            })?;
            args.extend(ffmpeg_encode_args(filetype, None, Some(target_rate))?);
        }
        other => anyhow::bail!("unsupported FFmpeg repair issue code: {other}"),
    }

    args.push(dest.as_os_str().to_os_string());
    Ok(args)
}

fn staged_repair_temp_path(path: &Path, song_id: i64) -> PathBuf {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
        .unwrap_or("tmp");
    let pid = std::process::id();
    std::env::temp_dir().join(format!("luminous-repair-{pid}-{song_id}.{ext}"))
}

fn move_staged_file(src: &Path, dst: &Path) -> Result<()> {
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(src, dst).with_context(|| {
                format!(
                    "failed to copy staged file '{}' to '{}'",
                    src.display(),
                    dst.display()
                )
            })?;
            let _ = std::fs::remove_file(src);
            Ok(())
        }
    }
}

fn refresh_repaired_song_row(conn: &Connection, song_id: i64, path: &Path) -> Result<()> {
    use std::time::UNIX_EPOCH;
    let meta = std::fs::metadata(path)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    let filesize = meta.len() as i64;
    let (samplerate, bitdepth) = luminous_metadata::read_tags(path)
        .map(|m| (m.properties.samplerate, m.properties.bitdepth))
        .unwrap_or((None, None));
    conn.execute(
        "UPDATE songs
         SET mtime = COALESCE(?1, mtime),
             filesize = ?2,
             samplerate = COALESCE(?3, samplerate),
             bitdepth = COALESCE(?4, bitdepth)
         WHERE id = ?5",
        params![mtime, filesize, samplerate, bitdepth, song_id],
    )?;
    Ok(())
}

struct FfmpegRepairTarget<'a> {
    song_id: i64,
    path: &'a Path,
    issue_code: &'a str,
    filetype: crate::models::FileType,
    effective_bit_depth: Option<u32>,
    effective_sample_rate: Option<u32>,
}

fn repair_with_ffmpeg<FRun, FTrash>(
    ffmpeg_exe: &Path,
    target: &FfmpegRepairTarget<'_>,
    run_ffmpeg: &mut FRun,
    trash_fn: &mut FTrash,
) -> Result<()>
where
    FRun: FnMut(&Path, &[std::ffi::OsString]) -> Result<()>,
    FTrash: FnMut(&Path) -> Result<()>,
{
    let temp_path = staged_repair_temp_path(target.path, target.song_id);
    let _ = std::fs::remove_file(&temp_path);

    let args_all = build_ffmpeg_repair_args(
        target.issue_code,
        target.filetype,
        target.path,
        &temp_path,
        target.effective_bit_depth,
        target.effective_sample_rate,
        true,
    )?;
    if let Err(first_err) = run_ffmpeg(ffmpeg_exe, &args_all) {
        let _ = std::fs::remove_file(&temp_path);
        let args_audio = build_ffmpeg_repair_args(
            target.issue_code,
            target.filetype,
            target.path,
            &temp_path,
            target.effective_bit_depth,
            target.effective_sample_rate,
            false,
        )?;
        if let Err(second_err) = run_ffmpeg(ffmpeg_exe, &args_audio) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(anyhow::anyhow!(
                "{first_err}; fallback failed: {second_err}"
            ));
        }
    }

    match luminous_analysis::verify_audio_file(&temp_path) {
        luminous_analysis::IntegrityVerdict::Valid
        | luminous_analysis::IntegrityVerdict::Warning { .. } => {}
        luminous_analysis::IntegrityVerdict::Corrupt { reason } => {
            let _ = std::fs::remove_file(&temp_path);
            anyhow::bail!("repaired output failed verification: {reason}");
        }
        luminous_analysis::IntegrityVerdict::Unverified => {
            let _ = std::fs::remove_file(&temp_path);
            anyhow::bail!("repaired output could not be verified");
        }
    }

    if let Err(err) = trash_fn(target.path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err).context("failed to move original file to Trash");
    }

    move_staged_file(&temp_path, target.path).with_context(|| {
        format!(
            "failed to replace '{}' with repaired file",
            target.path.display()
        )
    })?;
    Ok(())
}

fn finalize_repaired_song(
    db: &Database,
    song_id: i64,
    path: &Path,
    path_str: &str,
    filetype: crate::models::FileType,
    report: &mut FixAudioIssuesReport,
    on_integrity_issue: &mut impl FnMut(&CorruptSongItem),
) {
    if let Ok(conn) = db.pool.get() {
        let _ = refresh_repaired_song_row(&conn, song_id, path);
    }
    match verify_song_integrity(db, song_id) {
        Ok(None) => {
            if filetype.is_lossless() {
                let _ = crate::provenance::verify_song_provenance(db, song_id);
            }
            report.fixed_ids.push(song_id);
        }
        Ok(Some(item)) => {
            on_integrity_issue(&item);
            report
                .errors
                .push(format!("{path_str}: {}", item.error_detail));
        }
        Err(e) => report.errors.push(format!("{path_str}: {e}")),
    }
}

struct FixCandidateRow {
    path: Option<String>,
    source_raw: i64,
    filetype_raw: i64,
    integrity_status: Option<String>,
    integrity_detail: Option<String>,
    provenance_verdict: Option<String>,
    effective_bit_depth: Option<u32>,
    effective_sample_rate: Option<u32>,
}

struct RepairContext<'a, FRun, FTrash, FIntegrity> {
    db: &'a Database,
    ffmpeg_path: Option<&'a Path>,
    self_writes: Option<&'a Arc<crate::collection::SelfWriteTracker>>,
    run_ffmpeg: FRun,
    trash_fn: FTrash,
    on_integrity_issue: FIntegrity,
}

fn process_single_audio_fix<FRun, FTrash, FIntegrity>(
    ctx: &mut RepairContext<'_, FRun, FTrash, FIntegrity>,
    song_id: i64,
    report: &mut FixAudioIssuesReport,
) -> Result<()>
where
    FRun: FnMut(&Path, &[std::ffi::OsString]) -> Result<()>,
    FTrash: FnMut(&Path) -> Result<()>,
    FIntegrity: FnMut(&CorruptSongItem),
{
    let info: Option<FixCandidateRow> = {
        let conn = ctx.db.pool.get().context("failed to get db connection")?;
        conn.query_row(
            "SELECT s.path, s.source, s.filetype,
                    si.status, si.error_detail,
                    sp.verdict, sp.effective_bit_depth, sp.effective_sample_rate
             FROM songs s
             LEFT JOIN song_integrity si ON si.song_id = s.id
             LEFT JOIN song_provenance sp ON sp.song_id = s.id
             WHERE s.id = ?1",
            params![song_id],
            |row| {
                Ok(FixCandidateRow {
                    path: row.get(0)?,
                    source_raw: row.get(1)?,
                    filetype_raw: row.get(2)?,
                    integrity_status: row.get(3)?,
                    integrity_detail: row.get(4)?,
                    provenance_verdict: row.get(5)?,
                    effective_bit_depth: row.get(6)?,
                    effective_sample_rate: row.get(7)?,
                })
            },
        )
        .optional()?
    };

    let Some(row) = info else {
        report.skipped += 1;
        return Ok(());
    };
    let Some(path_str) = row.path else {
        report.skipped += 1;
        return Ok(());
    };
    if !SongSource::from(row.source_raw).is_local() {
        report.skipped += 1;
        return Ok(());
    }
    let filetype = crate::models::FileType::from(row.filetype_raw);
    let is_local_flac = filetype == crate::models::FileType::Flac;

    let integrity_target = row
        .integrity_status
        .as_deref()
        .filter(|st| matches!(*st, "corrupt" | "warning"))
        .and_then(|st| {
            let (_, code, kind) =
                classify_integrity_issue(st, row.integrity_detail.as_deref(), is_local_flac);
            kind.map(|k| (code, k))
        });

    let provenance_target = row.provenance_verdict.as_deref().and_then(|verdict| {
        let (_, code, kind) = classify_provenance_verdict(verdict)?;
        let kind = match (code, kind) {
            ("suspected_upsampled", Some(RepairKind::Ffmpeg)) => row
                .effective_sample_rate
                .filter(|&r| r > 0)
                .map(|_| RepairKind::Ffmpeg),
            ("padded_bit_depth", Some(RepairKind::Ffmpeg)) => row
                .effective_bit_depth
                .filter(|&b| b > 0)
                .map(|_| RepairKind::Ffmpeg),
            (_, k) => k,
        };
        kind.map(|k| (code, k))
    });

    let Some((issue_code, repair_kind)) = integrity_target.or(provenance_target) else {
        report.skipped += 1;
        return Ok(());
    };

    let path = Path::new(&path_str);
    if let Some(tracker) = ctx.self_writes {
        tracker.mark_written(std::iter::once(path.to_path_buf()));
    }
    match repair_kind {
        RepairKind::Native => match fix_flac_checksum(path) {
            Ok(()) => finalize_repaired_song(
                ctx.db,
                song_id,
                path,
                &path_str,
                filetype,
                report,
                &mut ctx.on_integrity_issue,
            ),
            Err(err) => {
                if let Ok(Some(item)) = verify_song_integrity(ctx.db, song_id) {
                    (ctx.on_integrity_issue)(&item);
                    let (_, new_code, _) = classify_integrity_issue(
                        if item.error_detail.contains("MD5 checksum mismatch")
                            || item.error_detail.contains("premature end-of-file")
                        {
                            "warning"
                        } else {
                            "corrupt"
                        },
                        Some(&item.error_detail),
                        true,
                    );
                    if new_code != "checksum_mismatch" {
                        report.reclassified_count += 1;
                    } else {
                        report.errors.push(format!("{path_str}: {err}"));
                    }
                } else {
                    report.errors.push(format!("{path_str}: {err}"));
                }
            }
        },
        RepairKind::Ffmpeg => {
            let Some(ffmpeg_exe) = ctx.ffmpeg_path else {
                report.skipped += 1;
                return Ok(());
            };
            let target = FfmpegRepairTarget {
                song_id,
                path,
                issue_code,
                filetype,
                effective_bit_depth: row.effective_bit_depth,
                effective_sample_rate: row.effective_sample_rate,
            };
            match repair_with_ffmpeg(ffmpeg_exe, &target, &mut ctx.run_ffmpeg, &mut ctx.trash_fn) {
                Ok(()) => finalize_repaired_song(
                    ctx.db,
                    song_id,
                    path,
                    &path_str,
                    filetype,
                    report,
                    &mut ctx.on_integrity_issue,
                ),
                Err(err) => {
                    report.errors.push(format!("{path_str}: {err}"));
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fix_audio_issues_with<FRun, FTrash>(
    db: &Database,
    song_ids: &[i64],
    ffmpeg_path: Option<&Path>,
    self_writes: Option<&Arc<crate::collection::SelfWriteTracker>>,
    run_ffmpeg: FRun,
    trash_fn: FTrash,
    on_integrity_issue: impl FnMut(&CorruptSongItem),
    mut on_progress: impl FnMut(usize, usize),
) -> Result<FixAudioIssuesReport>
where
    FRun: FnMut(&Path, &[std::ffi::OsString]) -> Result<()>,
    FTrash: FnMut(&Path) -> Result<()>,
{
    let unique_ids = dedup_song_ids(song_ids);
    let total = unique_ids.len();
    let mut ctx = RepairContext {
        db,
        ffmpeg_path,
        self_writes,
        run_ffmpeg,
        trash_fn,
        on_integrity_issue,
    };

    let mut report = FixAudioIssuesReport::default();
    for (idx, song_id) in unique_ids.into_iter().enumerate() {
        process_single_audio_fix(&mut ctx, song_id, &mut report)?;
        on_progress(idx + 1, total);
    }

    Ok(report)
}

/// Moves unshared local audio files for `song_ids` to the OS Trash and removes their `songs` rows
/// and orphaned queue entries (#2561).
pub(crate) fn trash_audio_issue_files_in_db(
    conn: &Connection,
    song_ids: &[i64],
) -> Result<TrashAudioIssuesResult> {
    trash_audio_issue_files_with(conn, song_ids, |path| {
        trash::delete(path).map_err(|e| anyhow::anyhow!("{e}"))
    })
}

fn trash_audio_issue_files_with<F>(
    conn: &Connection,
    song_ids: &[i64],
    mut trash_fn: F,
) -> Result<TrashAudioIssuesResult>
where
    F: FnMut(&std::path::Path) -> Result<()>,
{
    let unique_ids = dedup_song_ids(song_ids);

    let mut result = TrashAudioIssuesResult::default();
    if unique_ids.is_empty() {
        return Ok(result);
    }

    let tx = conn.unchecked_transaction()?;
    for song_id in unique_ids {
        let info: Option<(String, i64)> = tx
            .query_row(
                "SELECT path, source FROM songs WHERE id = ?1",
                params![song_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((path_str, source_raw)) = info else {
            continue;
        };
        if !SongSource::from(source_raw).is_local() {
            continue;
        }

        // Only move the physical file to Trash if no other surviving song row shares it (e.g. CUE sheets).
        let sharing_count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM songs WHERE path = ?1 AND id != ?2",
            params![path_str, song_id],
            |row| row.get(0),
        )?;

        if sharing_count == 0 {
            let p = std::path::Path::new(&path_str);
            if p.exists() {
                if let Err(e) = trash_fn(p) {
                    log::warn!("Failed to move flagged audio file to Trash '{path_str}': {e}");
                    result.failed.push(path_str);
                    continue;
                }
            }
        }

        tx.execute("DELETE FROM songs WHERE id = ?1", params![song_id])?;
        result.trashed_count += 1;
    }

    if result.trashed_count > 0 {
        crate::playlist::prune_orphaned_queue_items(&tx)?;
    }
    tx.commit()?;

    Ok(result)
}

pub fn compute_curation_overview(conn: &Connection) -> Result<CurationOverview> {
    crate::album_key::repair_album_keys(conn)?;

    let unillustrated_albums = query_unillustrated_albums(conn)?;
    let duplicate_groups = query_duplicate_track_groups(conn)?;
    let incomplete_albums =
        query_incomplete_albums(conn, &extra_duplicate_copies(&duplicate_groups))?;
    let missing_core_tags_song_ids = query_missing_core_tags_song_ids(conn)?;
    let suspected_provenance_songs = query_suspected_provenance_songs(conn)?;
    let corrupt_songs = query_corrupt_songs(conn)?;
    let integrity_warnings = query_integrity_warning_songs(conn)?;
    let (audio_issues, dismissed_audio_issues) = query_audio_issues_partitioned(conn)?;
    let audio_health_last_scan_at = query_audio_health_last_scan_at(conn)?;

    Ok(CurationOverview {
        unillustrated_albums,
        incomplete_albums,
        missing_core_tags_song_ids,
        suspected_provenance_songs,
        duplicate_groups,
        corrupt_songs,
        integrity_warnings,
        audio_issues,
        dismissed_audio_issues,
        audio_health_last_scan_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::{upsert_song, CollectionScanner};
    use crate::db::Database;
    use crate::models::{FileType, QueuePopulationMode, Song, SongSource};
    use std::sync::Arc;

    fn setup_test_db() -> (tempfile::TempDir, Arc<Database>) {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_curation_test_")
            .tempdir()
            .unwrap();
        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        (temp_dir, db)
    }

    #[test]
    fn test_empty_database_returns_zero_counts_and_empty_vectors() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let overview = compute_curation_overview(&conn).unwrap();
        assert!(overview.unillustrated_albums.is_empty());
        assert!(overview.incomplete_albums.is_empty());
        assert!(overview.missing_core_tags_song_ids.is_empty());
        assert!(overview.suspected_provenance_songs.is_empty());
        assert!(overview.duplicate_groups.is_empty());
        assert!(overview.corrupt_songs.is_empty());
    }

    #[test]
    fn test_unillustrated_albums_detection() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // 1. Album with no art anywhere (should be flagged)
        let song_no_art = Song {
            path: Some("path/no_art.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist A".to_string()),
            album: Some("Album No Art".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: false,
            art_automatic: None,
            art_manual: None,
            art_unset: false,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_no_art).unwrap();

        // 2. Album with embedded art (should NOT be flagged)
        let song_embedded = Song {
            path: Some("path/embedded.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist B".to_string()),
            album: Some("Album Embedded".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: true,
            art_automatic: None,
            art_manual: None,
            art_unset: false,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_embedded).unwrap();

        // 3. Album with automatic art on track 2 only (should NOT be flagged)
        let song_auto_1 = Song {
            path: Some("path/auto_1.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist C".to_string()),
            album: Some("Album Auto".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: false,
            art_automatic: None,
            art_manual: None,
            art_unset: false,
            unavailable: false,
            ..Default::default()
        };
        let song_auto_2 = Song {
            path: Some("path/auto_2.flac".to_string()),
            title: Some("Track 2".to_string()),
            artist: Some("Artist C".to_string()),
            album: Some("Album Auto".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: false,
            art_automatic: Some("cover.jpg".to_string()),
            art_manual: None,
            art_unset: false,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_auto_1).unwrap();
        upsert_song(&conn, &song_auto_2).unwrap();

        // 4. Album with manual art (should NOT be flagged)
        let song_manual = Song {
            path: Some("path/manual.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist D".to_string()),
            album: Some("Album Manual".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: false,
            art_automatic: None,
            art_manual: None,
            art_unset: false,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_manual).unwrap();
        conn.execute(
            "UPDATE songs SET art_manual = 'custom_cover.png' WHERE path = 'path/manual.flac'",
            [],
        )
        .unwrap();

        // 5. Album with art set but art_unset = true on every track (should be flagged)
        let song_unset = Song {
            path: Some("path/unset.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist E".to_string()),
            album: Some("Album Unset".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: true,
            art_automatic: Some("cover.jpg".to_string()),
            art_manual: None,
            art_unset: true,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_unset).unwrap();

        // 6. Album where track 1 has art_unset = true, but track 2 has valid art (should NOT be flagged)
        let song_mixed_1 = Song {
            path: Some("path/mixed_1.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Artist F".to_string()),
            album: Some("Album Mixed Unset".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: false,
            art_automatic: None,
            art_manual: None,
            art_unset: true,
            unavailable: false,
            ..Default::default()
        };
        let song_mixed_2 = Song {
            path: Some("path/mixed_2.flac".to_string()),
            title: Some("Track 2".to_string()),
            artist: Some("Artist F".to_string()),
            album: Some("Album Mixed Unset".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            art_embedded: true,
            art_automatic: None,
            art_manual: None,
            art_unset: false,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_mixed_1).unwrap();
        upsert_song(&conn, &song_mixed_2).unwrap();

        let unillustrated = query_unillustrated_albums(&conn).unwrap();
        let unillustrated_titles: Vec<&str> =
            unillustrated.iter().map(|a| a.album.as_str()).collect();

        assert_eq!(unillustrated.len(), 2);
        assert!(unillustrated_titles.contains(&"Album No Art"));
        assert!(unillustrated_titles.contains(&"Album Unset"));
        assert!(!unillustrated_titles.contains(&"Album Embedded"));
        assert!(!unillustrated_titles.contains(&"Album Auto"));
        assert!(!unillustrated_titles.contains(&"Album Manual"));
        assert!(!unillustrated_titles.contains(&"Album Mixed Unset"));
    }

    #[test]
    fn test_incomplete_albums_detection() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // Single-track release with no track number is NOT flagged as incomplete
        let single_track = Song {
            path: Some("path/single.flac".to_string()),
            title: Some("Single".to_string()),
            artist: Some("Solo Artist".to_string()),
            album: Some("Single Release".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: None,
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &single_track).unwrap();

        // Multi-track album with missing track numbers IS flagged with exact unnumbered_count
        let album_unnum_1 = Song {
            path: Some("path/unnum_1.flac".to_string()),
            title: Some("Track 1".to_string()),
            artist: Some("Band A".to_string()),
            album: Some("Unnumbered Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1),
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        let album_unnum_2 = Song {
            path: Some("path/unnum_2.flac".to_string()),
            title: Some("Track 2".to_string()),
            artist: Some("Band A".to_string()),
            album: Some("Unnumbered Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: None, // unnumbered
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        let album_unnum_3 = Song {
            path: Some("path/unnum_3.flac".to_string()),
            title: Some("Track 3".to_string()),
            artist: Some("Band A".to_string()),
            album: Some("Unnumbered Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(0), // <= 0 also considered unnumbered
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &album_unnum_1).unwrap();
        upsert_song(&conn, &album_unnum_2).unwrap();
        upsert_song(&conn, &album_unnum_3).unwrap();

        // Multi-disc album with Track 1 on Disc 1 and Track 1 on Disc 2 is NOT flagged
        let multidisc_d1 = Song {
            path: Some("path/md_d1.flac".to_string()),
            title: Some("Disc 1 Track 1".to_string()),
            artist: Some("Band B".to_string()),
            album: Some("Multi-Disc Complete".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1),
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        let multidisc_d2 = Song {
            path: Some("path/md_d2.flac".to_string()),
            title: Some("Disc 2 Track 1".to_string()),
            artist: Some("Band B".to_string()),
            album: Some("Multi-Disc Complete".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1),
            disc: Some(2),
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &multidisc_d1).unwrap();
        upsert_song(&conn, &multidisc_d2).unwrap();

        // Two tracks on Disc 1 sharing Track 1 IS flagged with duplicate_track_number_count
        let dup_1 = Song {
            path: Some("path/dup_1.flac".to_string()),
            title: Some("First Track 1".to_string()),
            artist: Some("Band C".to_string()),
            album: Some("Duplicate Track Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1),
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        let dup_2 = Song {
            path: Some("path/dup_2.flac".to_string()),
            title: Some("Second Track 1".to_string()),
            artist: Some("Band C".to_string()),
            album: Some("Duplicate Track Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1),
            disc: Some(1),
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &dup_1).unwrap();
        upsert_song(&conn, &dup_2).unwrap();

        // CUE sheet tracks sharing the same path with distinct beginning_nanosec are NOT flagged
        let cue_slice_1 = Song {
            path: Some("path/cue_album.flac".to_string()),
            title: Some("Part 1".to_string()),
            artist: Some("Orchestra".to_string()),
            album: Some("Symphony CUE".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1),
            disc: Some(1),
            beginning_nanosec: 0,
            end_nanosec: 300_000_000_000,
            unavailable: false,
            ..Default::default()
        };
        let cue_slice_2 = Song {
            path: Some("path/cue_album.flac".to_string()),
            title: Some("Part 2".to_string()),
            artist: Some("Orchestra".to_string()),
            album: Some("Symphony CUE".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            track: Some(1), // same track number but distinct cue slice
            disc: Some(1),
            beginning_nanosec: 300_000_000_000,
            end_nanosec: 600_000_000_000,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &cue_slice_1).unwrap();
        upsert_song(&conn, &cue_slice_2).unwrap();

        let incomplete = query_incomplete_albums(&conn, &[]).unwrap();
        assert_eq!(incomplete.len(), 2);

        let unnum_item = incomplete
            .iter()
            .find(|i| i.album.album == "Unnumbered Album")
            .expect("Unnumbered Album should be present");
        assert_eq!(unnum_item.unnumbered_count, 2);
        assert_eq!(unnum_item.duplicate_track_number_count, 0);

        let dup_item = incomplete
            .iter()
            .find(|i| i.album.album == "Duplicate Track Album")
            .expect("Duplicate Track Album should be present");
        assert_eq!(dup_item.unnumbered_count, 0);
        assert_eq!(dup_item.duplicate_track_number_count, 1);

        assert!(!incomplete.iter().any(|i| i.album.album == "Single Release"));
        assert!(!incomplete
            .iter()
            .any(|i| i.album.album == "Multi-Disc Complete"));
        assert!(!incomplete.iter().any(|i| i.album.album == "Symphony CUE"));
    }

    #[test]
    fn test_missing_core_tags_parity_with_collection_scanner() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();
        let scanner = CollectionScanner::new(db.clone());

        // Song 1: Full valid tags
        let song_valid = Song {
            path: Some("path/valid.flac".to_string()),
            title: Some("Title".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            unavailable: false,
            not_included: false,
            loved: 0,
            ..Default::default()
        };
        upsert_song(&conn, &song_valid).unwrap();

        // Song 2: Missing title
        let song_no_title = Song {
            path: Some("path/no_title.flac".to_string()),
            title: None,
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            unavailable: false,
            not_included: false,
            loved: 0,
            ..Default::default()
        };
        upsert_song(&conn, &song_no_title).unwrap();

        // Song 3: Empty whitespace artist
        let song_blank_artist = Song {
            path: Some("path/blank_artist.flac".to_string()),
            title: Some("Title".to_string()),
            artist: Some("   ".to_string()),
            album: Some("Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            unavailable: false,
            not_included: false,
            loved: 0,
            ..Default::default()
        };
        upsert_song(&conn, &song_blank_artist).unwrap();

        // Song 4: Missing album
        let song_no_album = Song {
            path: Some("path/no_album.flac".to_string()),
            title: Some("Title".to_string()),
            artist: Some("Artist".to_string()),
            album: None,
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            unavailable: false,
            not_included: false,
            loved: 0,
            ..Default::default()
        };
        upsert_song(&conn, &song_no_album).unwrap();

        // Song 5: Missing title BUT marked not_included (should be excluded)
        let song_not_included = Song {
            path: Some("path/not_included.flac".to_string()),
            title: None,
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_not_included).unwrap();
        conn.execute(
            "UPDATE songs SET not_included = 1 WHERE path = 'path/not_included.flac'",
            [],
        )
        .unwrap();

        // Song 6: Missing title BUT marked loved = -1 (hated / hidden, should be excluded)
        let song_hated = Song {
            path: Some("path/hated.flac".to_string()),
            title: None,
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Flac,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &song_hated).unwrap();
        conn.execute(
            "UPDATE songs SET loved = -1 WHERE path = 'path/hated.flac'",
            [],
        )
        .unwrap();

        // Compare parity
        let count = query_missing_core_tags_song_ids(&conn).unwrap().len();
        let scanner_songs = scanner
            .get_songs_missing_core_tags(100, QueuePopulationMode::All)
            .unwrap();

        assert_eq!(count, 3);
        assert_eq!(scanner_songs.len(), count);
    }

    #[test]
    fn test_suspected_provenance_query_joins_song_provenance() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // 1. Empty song_provenance returns empty list
        let songs = query_suspected_provenance_songs(&conn).unwrap();
        assert!(songs.is_empty());

        let insert_track = |path: &str, title: &str, filetype: FileType, mtime: i64| -> i64 {
            let song = Song {
                path: Some(path.to_string()),
                title: Some(title.to_string()),
                artist: Some("Artist".to_string()),
                album: Some("Album".to_string()),
                source: SongSource::LocalFile,
                filetype,
                mtime: Some(mtime),
                filesize: Some(4096),
                unavailable: false,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
            conn.query_row("SELECT id FROM songs WHERE path = ?1", params![path], |r| {
                r.get(0)
            })
            .unwrap()
        };

        let authentic_id =
            insert_track("path/authentic.flac", "Authentic FLAC", FileType::Flac, 100);
        let lossy_id = insert_track("path/lossy.flac", "Suspected Lossy", FileType::Flac, 100);
        let upsampled_id = insert_track(
            "path/upsampled.alac",
            "Suspected Upsampled",
            FileType::Alac,
            100,
        );
        let padded_id = insert_track("path/padded.wav", "Padded Bit Depth", FileType::Wav, 100);
        let stale_id = insert_track("path/stale.flac", "Stale Provenance", FileType::Flac, 200);
        let mp3_id = insert_track("path/mp3.mp3", "MP3 Ignored", FileType::Mp3, 100);

        for (id, mtime, verdict) in [
            (authentic_id, 100, "authentic"),
            (lossy_id, 100, "suspected_lossy"),
            (upsampled_id, 100, "suspected_upsampled"),
            (padded_id, 100, "padded_bit_depth"),
            (stale_id, 100, "suspected_lossy"), // mtime 100 != song mtime 200 -> stale
            (mp3_id, 100, "suspected_lossy"),   // non-lossless filetype -> excluded
        ] {
            conn.execute(
                "INSERT INTO song_provenance (song_id, mtime, filesize, verdict)
                 VALUES (?1, ?2, 4096, ?3)",
                params![id, mtime, verdict],
            )
            .unwrap();
        }

        let suspected_songs = query_suspected_provenance_songs(&conn).unwrap();
        let titles: Vec<&str> = suspected_songs
            .iter()
            .map(|s| s.title.as_deref().unwrap())
            .collect();
        assert_eq!(titles.len(), 3);
        assert!(titles.contains(&"Suspected Lossy"));
        assert!(titles.contains(&"Suspected Upsampled"));
        assert!(titles.contains(&"Padded Bit Depth"));
        assert!(!titles.contains(&"Authentic FLAC"));
        assert!(!titles.contains(&"Stale Provenance"));
        assert!(!titles.contains(&"MP3 Ignored"));
    }

    #[test]
    fn test_duplicate_track_groups_clustering_and_cue_exclusion() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // 1. Two duplicate tracks (one FLAC, one MP3 in Duplicates/)
        let track_canonical = Song {
            path: Some("C:/Music/Radiohead/OK Computer/01 - Airbag.flac".to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            track: Some(1),
            disc: Some(1),
            length_nanosec: Some(284_000_000_000), // 4m 44s
            filetype: FileType::Flac,
            bitdepth: Some(16),
            samplerate: Some(44100),
            source: SongSource::LocalFile,
            genre: Some("Alternative Rock".to_string()),
            rating: 0.8,
            playcount: 15,
            ..Default::default()
        };
        let track_duplicate = Song {
            path: Some("C:/Music/Radiohead/OK Computer/Duplicates/01 - Airbag.mp3".to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            track: Some(1),
            disc: Some(1),
            length_nanosec: Some(284_000_000_000),
            filetype: FileType::Mp3,
            bitrate: Some(320),
            source: SongSource::LocalFile,
            genre: Some("Rock; 90s".to_string()),
            rating: 1.0,
            playcount: 40,
            ..Default::default()
        };

        // 2. CUE sheet tracks sharing physical file with distinct beginning_nanosec (#78)
        let cue_track_1 = Song {
            path: Some("C:/Music/Pink Floyd/The Dark Side of the Moon/album.flac".to_string()),
            title: Some("Speak to Me".to_string()),
            artist: Some("Pink Floyd".to_string()),
            album: Some("The Dark Side of the Moon".to_string()),
            track: Some(1),
            disc: Some(1),
            beginning_nanosec: 0,
            length_nanosec: Some(65_000_000_000),
            filetype: FileType::Flac,
            source: SongSource::LocalFile,
            ..Default::default()
        };
        let cue_track_2 = Song {
            path: Some("C:/Music/Pink Floyd/The Dark Side of the Moon/album.flac".to_string()),
            title: Some("Breathe".to_string()),
            artist: Some("Pink Floyd".to_string()),
            album: Some("The Dark Side of the Moon".to_string()),
            track: Some(2),
            disc: Some(1),
            beginning_nanosec: 65_000_000_000,
            length_nanosec: Some(169_000_000_000),
            filetype: FileType::Flac,
            source: SongSource::LocalFile,
            ..Default::default()
        };

        upsert_song(&conn, &track_canonical).unwrap();
        upsert_song(&conn, &track_duplicate).unwrap();
        upsert_song(&conn, &cue_track_1).unwrap();
        upsert_song(&conn, &cue_track_2).unwrap();

        let groups = query_duplicate_track_groups(&conn).unwrap();
        assert_eq!(groups.len(), 1, "Expected exactly 1 duplicate group");

        let group = &groups[0];
        assert_eq!(group.title, "Airbag");
        assert_eq!(group.artist, "Radiohead");
        assert_eq!(group.album.as_deref(), Some("OK Computer"));
        assert_eq!(group.candidates.len(), 2);

        // Canonical/best quality copy must be sorted first (non-Duplicates folder + FLAC before MP3 in Duplicates)
        assert_eq!(group.candidates[0].song.filetype, FileType::Flac);
        assert!(!is_duplicates_folder(
            group.candidates[0].song.path.as_deref()
        ));
        assert_eq!(group.candidates[1].song.filetype, FileType::Mp3);
        assert!(is_duplicates_folder(
            group.candidates[1].song.path.as_deref()
        ));
    }

    fn unnumbered_copy(path: &str, title: &str, album: &str) -> Song {
        Song {
            path: Some(path.to_string()),
            title: Some(title.to_string()),
            artist: Some("Balcony Sunrise".to_string()),
            album: Some(album.to_string()),
            length_nanosec: Some(180_000_000_000),
            filetype: FileType::Mp3,
            source: SongSource::LocalFile,
            ..Default::default()
        }
    }

    #[test]
    fn test_overview_reports_a_duplicate_copy_once_not_also_as_an_incomplete_album() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // One unnumbered single plus a copy of it in a sibling folder: the album only looks
        // like an unnumbered two-track album because of the copy.
        upsert_song(
            &conn,
            &unnumbered_copy("C:/Music/Back Home/Back Home.mp3", "Back Home", "Back Home"),
        )
        .unwrap();
        upsert_song(
            &conn,
            &unnumbered_copy(
                "C:/Music/Back Home - Copy/Back Home.mp3",
                "Back Home",
                "Back Home",
            ),
        )
        .unwrap();

        let overview = compute_curation_overview(&conn).unwrap();
        assert_eq!(overview.duplicate_groups.len(), 1);
        assert!(
            overview.incomplete_albums.is_empty(),
            "the copy is already reported under duplicates"
        );
    }

    #[test]
    fn test_overview_still_reports_an_incomplete_album_that_also_holds_a_duplicate() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        for (path, title) in [
            ("C:/Music/Mixed/One.mp3", "One"),
            ("C:/Music/Mixed/Two.mp3", "Two"),
            ("C:/Music/Mixed/Three.mp3", "Three"),
            ("C:/Music/Mixed - Copy/Three.mp3", "Three"),
        ] {
            upsert_song(&conn, &unnumbered_copy(path, title, "Mixed")).unwrap();
        }

        let overview = compute_curation_overview(&conn).unwrap();
        assert_eq!(overview.duplicate_groups.len(), 1);
        let album = overview
            .incomplete_albums
            .iter()
            .find(|a| a.album.album == "Mixed")
            .expect("three genuinely unnumbered tracks are still incomplete");
        assert_eq!(album.unnumbered_count, 3, "the extra copy isn't counted");
    }

    #[test]
    fn test_duplicate_track_groups_duration_tolerance() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // Track with length 200s
        let track_a = Song {
            path: Some("C:/Music/Artist/Album/01 Track.flac".to_string()),
            title: Some("Tolerance Track".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            track: Some(1),
            disc: Some(1),
            length_nanosec: Some(200_000_000_000),
            filetype: FileType::Flac,
            source: SongSource::LocalFile,
            ..Default::default()
        };
        // Track with length 204s (within 5s tolerance)
        let track_b = Song {
            path: Some("C:/Music/Artist/Album 2/01 Track.flac".to_string()),
            title: Some("tolerance track".to_string()),
            artist: Some("artist".to_string()),
            album: Some("album".to_string()),
            track: Some(1),
            disc: Some(1),
            length_nanosec: Some(204_000_000_000),
            filetype: FileType::Flac,
            source: SongSource::LocalFile,
            ..Default::default()
        };
        // Track with length 210s (outside 5s tolerance: 10s difference)
        let track_c = Song {
            path: Some("C:/Music/Artist/Album 3/01 Track.flac".to_string()),
            title: Some("Tolerance Track".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            track: Some(1),
            disc: Some(1),
            length_nanosec: Some(210_000_000_000),
            filetype: FileType::Flac,
            source: SongSource::LocalFile,
            ..Default::default()
        };

        upsert_song(&conn, &track_a).unwrap();
        upsert_song(&conn, &track_b).unwrap();
        upsert_song(&conn, &track_c).unwrap();

        let groups = query_duplicate_track_groups(&conn).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].candidates.len(),
            2,
            "Only tracks within 5s tolerance should group"
        );
        let candidate_lengths: Vec<i64> = groups[0]
            .candidates
            .iter()
            .map(|c| c.song.length_nanosec.unwrap())
            .collect();
        assert!(candidate_lengths.contains(&200_000_000_000));
        assert!(candidate_lengths.contains(&204_000_000_000));
        assert!(!candidate_lengths.contains(&210_000_000_000));
    }

    #[test]
    fn test_resolve_duplicate_group_in_db() {
        let (temp_dir_guard, db) = setup_test_db();
        let conn = db.pool.get().unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();

        let file_keep = temp_dir.join("keep.flac");
        let file_dup = temp_dir.join("dup.mp3");
        std::fs::write(&file_keep, b"flac data").unwrap();
        std::fs::write(&file_dup, b"mp3 data").unwrap();

        let song_keep = Song {
            path: Some(file_keep.to_string_lossy().to_string()),
            title: Some("Resolution Song".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            filetype: FileType::Flac,
            source: SongSource::LocalFile,
            playcount: 5,
            ..Default::default()
        };
        let song_dup = Song {
            path: Some(file_dup.to_string_lossy().to_string()),
            title: Some("Resolution Song".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            filetype: FileType::Mp3,
            source: SongSource::LocalFile,
            playcount: 20,
            ..Default::default()
        };

        upsert_song(&conn, &song_keep).unwrap();
        upsert_song(&conn, &song_dup).unwrap();

        let keep_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![file_keep.to_string_lossy().to_string()],
                |r| r.get(0),
            )
            .unwrap();
        let dup_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![file_dup.to_string_lossy().to_string()],
                |r| r.get(0),
            )
            .unwrap();

        conn.execute(
            "UPDATE songs SET playcount = 5 WHERE id = ?1",
            params![keep_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE songs SET playcount = 20 WHERE id = ?1",
            params![dup_id],
        )
        .unwrap();

        // 1. Trying to remove the keep_id should bail
        assert!(resolve_duplicate_group_in_db(&conn, keep_id, &[keep_id], false).is_err());

        // 2. Successful resolution with delete_files_from_disk = true
        let deleted = resolve_duplicate_group_in_db(&conn, keep_id, &[dup_id], true).unwrap();
        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0], file_dup.to_string_lossy().to_string());

        // Dup physical file should be deleted on disk
        assert!(!file_dup.exists());
        // Kept file must remain intact
        assert!(file_keep.exists());

        // Kept song should have inherited playcount
        let playcount: i32 = conn
            .query_row(
                "SELECT playcount FROM songs WHERE id = ?1",
                params![keep_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(playcount, 25);
    }

    #[test]
    fn test_corrupt_songs_query_and_mtime_invalidation() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        // Initially no corrupt songs
        let initial = query_corrupt_songs(&conn).unwrap();
        assert!(initial.is_empty());

        // Insert local song
        conn.execute(
            "INSERT INTO songs (path, title, artist, album, filetype, source, mtime)
             VALUES ('/music/corrupt.mp3', 'Broken', 'Artist', 'Album', 1, 2, 1000)",
            [],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();

        // Mark as corrupt in song_integrity
        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, status, error_detail, verified_at)
             VALUES (?1, 1000, 'corrupt', 'Truncated audio stream', 123456)",
            params![song_id],
        )
        .unwrap();

        let corrupt_list = query_corrupt_songs(&conn).unwrap();
        assert_eq!(corrupt_list.len(), 1);
        assert_eq!(corrupt_list[0].id, song_id);
        assert_eq!(corrupt_list[0].title.as_deref(), Some("Broken"));
        assert_eq!(corrupt_list[0].error_detail, "Truncated audio stream");

        // Verify overview includes the corrupt song
        let overview = compute_curation_overview(&conn).unwrap();
        assert_eq!(overview.corrupt_songs.len(), 1);
        assert_eq!(overview.corrupt_songs[0].id, song_id);

        // When the file is updated on disk (mtime changes in songs table), the cached corrupt status becomes stale and is omitted
        conn.execute(
            "UPDATE songs SET mtime = 2000 WHERE id = ?1",
            params![song_id],
        )
        .unwrap();

        let after_update = query_corrupt_songs(&conn).unwrap();
        assert!(
            after_update.is_empty(),
            "stale corrupt record with mismatched mtime must be excluded"
        );
    }

    fn insert_local_flac(conn: &Connection, path: &Path) -> i64 {
        conn.execute(
            "INSERT INTO songs (path, title, filetype, source, mtime) VALUES (?1, 'T', ?2, ?3, 1000)",
            params![
                path.to_string_lossy(),
                FileType::Flac as i32,
                SongSource::LocalFile as i32
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn stored_status(conn: &Connection, song_id: i64) -> Option<String> {
        conn.query_row(
            "SELECT status FROM song_integrity WHERE song_id = ?1",
            [song_id],
            |row| row.get(0),
        )
        .optional()
        .unwrap()
    }

    /// The query once selected a `format` column `songs` doesn't have, so
    /// every check failed and nothing was ever stored (#2160).
    #[test]
    fn verify_song_integrity_stores_valid_and_corrupt_results() {
        let (temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let healthy =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio/song_gamma.flac");
        let healthy_id = insert_local_flac(&conn, &healthy);
        assert!(verify_song_integrity(&db, healthy_id).unwrap().is_none());
        assert_eq!(stored_status(&conn, healthy_id).as_deref(), Some("valid"));

        let empty = temp.path().join("empty.flac");
        std::fs::write(&empty, b"").unwrap();
        let empty_id = insert_local_flac(&conn, &empty);
        let item = verify_song_integrity(&db, empty_id)
            .unwrap()
            .expect("an empty file is corrupt");
        assert_eq!(item.format, "FLAC");
        assert_eq!(stored_status(&conn, empty_id).as_deref(), Some("corrupt"));

        let mut md5_bad_bytes = std::fs::read(&healthy).unwrap();
        md5_bad_bytes[26] ^= 0xff;
        let md5_bad = temp.path().join("md5_mismatch.flac");
        std::fs::write(&md5_bad, &md5_bad_bytes).unwrap();
        let md5_bad_id = insert_local_flac(&conn, &md5_bad);
        let warning_item = verify_song_integrity(&db, md5_bad_id)
            .unwrap()
            .expect("MD5 mismatch should return a warning item");
        assert_eq!(warning_item.error_detail, "FLAC MD5 checksum mismatch");
        assert_eq!(stored_status(&conn, md5_bad_id).as_deref(), Some("warning"));

        let overview = compute_curation_overview(&conn).unwrap();
        assert_eq!(overview.corrupt_songs.len(), 1);
        assert_eq!(overview.corrupt_songs[0].id, empty_id);
        assert_eq!(overview.integrity_warnings.len(), 1);
        assert_eq!(overview.integrity_warnings[0].id, md5_bad_id);

        assert_eq!(query_song_integrity(&conn, healthy_id).unwrap(), None);
        assert_eq!(
            query_song_integrity(&conn, empty_id)
                .unwrap()
                .map(|i| i.status),
            Some("corrupt".to_string())
        );
        assert_eq!(
            query_song_integrity(&conn, md5_bad_id)
                .unwrap()
                .map(|i| (i.status, i.error_detail)),
            Some((
                "warning".to_string(),
                "FLAC MD5 checksum mismatch".to_string()
            ))
        );
    }

    /// A drive that's asleep or unplugged must not get healthy files listed
    /// as corrupt (#2162).
    #[test]
    fn verify_song_integrity_stores_nothing_for_an_unreachable_file() {
        let (temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let missing_id = insert_local_flac(&conn, &temp.path().join("unplugged.flac"));
        assert!(verify_song_integrity(&db, missing_id).is_err());
        assert_eq!(stored_status(&conn, missing_id), None);
        assert!(query_corrupt_songs(&conn).unwrap().is_empty());
    }

    #[test]
    fn background_integrity_skips_when_toggle_is_off() {
        let (temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let track = temp.path().join("track.flac");
        let song_id = insert_local_flac(&conn, &track);
        let skipped = crate::background_reads::Skipped::default();

        // Off by default: background reader offers nothing.
        assert_eq!(next_song_for_integrity(&conn, &skipped).unwrap(), None);

        // Opting in lets the background reader pick the unverified song.
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('verify_audio_integrity_and_provenance', 'true')",
            [],
        )
        .unwrap();
        assert_eq!(
            next_song_for_integrity(&conn, &skipped).unwrap(),
            Some((song_id, track.to_string_lossy().into_owned()))
        );
    }

    #[test]
    fn integrity_staleness_on_filesize_change() {
        let (temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let track = temp.path().join("track.flac");
        let song_id = insert_local_flac(&conn, &track);
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('verify_audio_integrity_and_provenance', 'true')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE songs SET mtime = 1000, filesize = 5000 WHERE id = ?1",
            params![song_id],
        )
        .unwrap();

        // Legacy row with NULL filesize: not stale when mtime matches.
        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, filesize, status, error_detail)
             VALUES (?1, 1000, NULL, 'corrupt', 'Bad frame')",
            params![song_id],
        )
        .unwrap();
        let skipped = crate::background_reads::Skipped::default();
        assert_eq!(next_song_for_integrity(&conn, &skipped).unwrap(), None);
        assert_eq!(query_corrupt_songs(&conn).unwrap().len(), 1);

        // Matching filesize is fresh; changed filesize marks it stale and hides old report.
        conn.execute(
            "UPDATE song_integrity SET filesize = 5000 WHERE song_id = ?1",
            params![song_id],
        )
        .unwrap();
        assert_eq!(next_song_for_integrity(&conn, &skipped).unwrap(), None);
        assert_eq!(query_corrupt_songs(&conn).unwrap().len(), 1);

        conn.execute(
            "UPDATE songs SET filesize = 6000 WHERE id = ?1",
            params![song_id],
        )
        .unwrap();
        assert_eq!(
            next_song_for_integrity(&conn, &skipped).unwrap(),
            Some((song_id, track.to_string_lossy().into_owned()))
        );
        assert!(query_corrupt_songs(&conn).unwrap().is_empty());
    }

    #[test]
    fn audio_issue_classification_covers_all_variants() {
        assert_eq!(
            classify_integrity_issue("corrupt", Some("Empty audio file (0 bytes)"), true),
            (AudioIssueSeverity::High, "empty_file", None)
        );
        assert_eq!(
            classify_integrity_issue(
                "corrupt",
                Some("Container or format probe failed: bad"),
                false
            ),
            (AudioIssueSeverity::High, "unrecognized_format", None)
        );
        assert_eq!(
            classify_integrity_issue(
                "corrupt",
                Some("Zero audio frames decoded from FLAC stream"),
                true
            ),
            (AudioIssueSeverity::High, "no_playable_audio", None)
        );
        assert_eq!(
            classify_integrity_issue(
                "corrupt",
                Some("Truncated FLAC audio stream: premature end-of-file"),
                true
            ),
            (
                AudioIssueSeverity::High,
                "incomplete_file",
                Some(RepairKind::Ffmpeg)
            )
        );
        assert_eq!(
            classify_integrity_issue(
                "warning",
                Some("Truncated FLAC audio stream: premature end-of-file"),
                true
            ),
            (
                AudioIssueSeverity::Medium,
                "minor_truncation",
                Some(RepairKind::Ffmpeg)
            )
        );
        assert_eq!(
            classify_integrity_issue("corrupt", Some("Corrupt FLAC audio frame: crc"), true),
            (
                AudioIssueSeverity::High,
                "damaged_audio_data",
                Some(RepairKind::Ffmpeg)
            )
        );
        assert_eq!(
            classify_integrity_issue("corrupt", Some("Audio decode error: invalid"), false),
            (
                AudioIssueSeverity::High,
                "unreadable_stream",
                Some(RepairKind::Ffmpeg)
            )
        );
        assert_eq!(
            classify_integrity_issue("warning", Some("FLAC MD5 checksum mismatch"), true),
            (
                AudioIssueSeverity::Low,
                "checksum_mismatch",
                Some(RepairKind::Native)
            )
        );
        assert_eq!(
            classify_integrity_issue("warning", Some("FLAC MD5 checksum mismatch"), false),
            (AudioIssueSeverity::Low, "checksum_mismatch", None)
        );
        assert_eq!(
            classify_provenance_verdict("suspected_lossy"),
            Some((AudioIssueSeverity::Medium, "suspected_lossy", None))
        );
        assert_eq!(
            classify_provenance_verdict("suspected_upsampled"),
            Some((
                AudioIssueSeverity::Low,
                "suspected_upsampled",
                Some(RepairKind::Ffmpeg)
            ))
        );
        assert_eq!(
            classify_provenance_verdict("padded_bit_depth"),
            Some((
                AudioIssueSeverity::Low,
                "padded_bit_depth",
                Some(RepairKind::Ffmpeg)
            ))
        );
        assert_eq!(classify_provenance_verdict("authentic"), None);
    }

    #[test]
    fn audio_issues_unified_query_sorting_and_dismissal() {
        let (_temp, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let insert_track = |path: &str,
                            title: &str,
                            filetype: FileType,
                            mtime: i64,
                            filesize: i64,
                            added: i64|
         -> i64 {
            let song = Song {
                path: Some(path.to_string()),
                title: Some(title.to_string()),
                artist: Some("Artist".to_string()),
                album: Some("Album".to_string()),
                source: SongSource::LocalFile,
                filetype,
                bitrate: Some(950),
                samplerate: Some(44100),
                bitdepth: Some(16),
                mtime: Some(mtime),
                filesize: Some(filesize),
                added: Some(added),
                unavailable: false,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
            conn.query_row("SELECT id FROM songs WHERE path = ?1", params![path], |r| {
                r.get(0)
            })
            .unwrap()
        };

        let corrupt_id = insert_track(
            "path/corrupt.mp3",
            "Corrupt Track",
            FileType::Mp3,
            100,
            1024,
            10,
        );
        let md5_id = insert_track(
            "path/md5.flac",
            "MD5 Warning",
            FileType::Flac,
            100,
            2048,
            20,
        );
        let lossy_id = insert_track(
            "path/lossy.flac",
            "Lossy Transcode",
            FileType::Flac,
            100,
            3072,
            30,
        );

        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, filesize, status, error_detail, verified_at)
             VALUES (?1, 100, 1024, 'corrupt', 'Empty audio file (0 bytes)', 1000)",
            params![corrupt_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO song_integrity (song_id, mtime, filesize, status, error_detail, verified_at)
             VALUES (?1, 100, 2048, 'warning', 'FLAC MD5 checksum mismatch', 1001)",
            params![md5_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO song_provenance (song_id, mtime, filesize, verdict, cutoff_hz, details, analyzed_at)
             VALUES (?1, 100, 3072, 'suspected_lossy', 16000, 'Cutoff at 16 kHz', 1002)",
            params![lossy_id],
        )
        .unwrap();

        let overview = compute_curation_overview(&conn).unwrap();
        assert_eq!(overview.audio_health_last_scan_at, Some(1002));
        assert_eq!(overview.audio_issues.len(), 3);
        // Sorted high -> medium -> low
        assert_eq!(overview.audio_issues[0].issue_code, "empty_file");
        assert_eq!(overview.audio_issues[0].severity, AudioIssueSeverity::High);
        assert_eq!(overview.audio_issues[0].song.bitrate, Some(950));
        assert_eq!(overview.audio_issues[1].issue_code, "suspected_lossy");
        assert_eq!(
            overview.audio_issues[1].severity,
            AudioIssueSeverity::Medium
        );
        assert_eq!(overview.audio_issues[1].cutoff_hz, Some(16000));
        assert_eq!(overview.audio_issues[2].issue_code, "checksum_mismatch");
        assert_eq!(overview.audio_issues[2].severity, AudioIssueSeverity::Low);
        assert!(overview.audio_issues[2].fixable);

        // Dismiss checksum_mismatch -> hidden while mtime/filesize match
        let key = AudioIssueKey {
            song_id: md5_id,
            issue_code: "checksum_mismatch".to_string(),
        };
        assert_eq!(
            dismiss_audio_issues(&conn, std::slice::from_ref(&key)).unwrap(),
            1
        );
        let after_dismiss = query_audio_issues(&conn).unwrap();
        assert_eq!(after_dismiss.len(), 2);
        assert!(!after_dismiss.iter().any(|i| i.song.id == md5_id));

        // File modified on disk (mtime changes) -> re-surfaces automatically once integrity is re-stamped
        conn.execute(
            "UPDATE songs SET mtime = 200 WHERE id = ?1",
            params![md5_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE song_integrity SET mtime = 200 WHERE song_id = ?1",
            params![md5_id],
        )
        .unwrap();
        let after_mtime = query_audio_issues(&conn).unwrap();
        assert_eq!(after_mtime.len(), 3);
        assert!(after_mtime.iter().any(|i| i.song.id == md5_id));

        // Re-dismiss, then explicitly undismiss
        dismiss_audio_issues(&conn, std::slice::from_ref(&key)).unwrap();
        assert_eq!(query_audio_issues(&conn).unwrap().len(), 2);
        let dismissed_overview = compute_curation_overview(&conn).unwrap();
        assert_eq!(dismissed_overview.audio_issues.len(), 2);
        assert_eq!(dismissed_overview.dismissed_audio_issues.len(), 1);
        assert_eq!(dismissed_overview.dismissed_audio_issues[0].song.id, md5_id);
        assert_eq!(undismiss_audio_issues(&conn, &[key]).unwrap(), 1);
        assert_eq!(query_audio_issues(&conn).unwrap().len(), 3);
        assert!(compute_curation_overview(&conn)
            .unwrap()
            .dismissed_audio_issues
            .is_empty());
    }

    #[test]
    fn test_trash_audio_issue_files_with_handles_unshared_shared_missing_and_errors() {
        let (temp_dir, db) = setup_test_db();
        let conn = db.pool.get().unwrap();

        let single_path = temp_dir.path().join("single_broken.flac");
        std::fs::write(&single_path, b"bad").unwrap();
        let shared_path = temp_dir.path().join("cue_album.flac");
        std::fs::write(&shared_path, b"cue").unwrap();
        let locked_path = temp_dir.path().join("locked.flac");
        std::fs::write(&locked_path, b"locked").unwrap();
        let missing_path = temp_dir.path().join("already_gone.flac");

        let insert_song = |path: &std::path::Path,
                           title: &str,
                           track: i32,
                           cue_path: Option<&str>,
                           beginning_nanosec: i64|
         -> i64 {
            let song = Song {
                path: Some(path.to_string_lossy().into_owned()),
                title: Some(title.to_string()),
                artist: Some("Artist".to_string()),
                album: Some("Album".to_string()),
                track: Some(track),
                source: SongSource::LocalFile,
                filetype: FileType::Flac,
                cue_path: cue_path.map(str::to_string),
                beginning_nanosec,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
            conn.query_row(
                "SELECT id FROM songs WHERE path = ?1 AND COALESCE(beginning_nanosec, 0) = ?2",
                params![path.to_string_lossy().as_ref(), beginning_nanosec],
                |r| r.get(0),
            )
            .unwrap()
        };

        let single_id = insert_song(&single_path, "Broken", 1, None, 0);
        let cue1_id = insert_song(&shared_path, "Cue 1", 1, Some("/cue_album.cue"), 0);
        let cue2_id = insert_song(
            &shared_path,
            "Cue 2",
            2,
            Some("/cue_album.cue"),
            1_000_000_000,
        );
        let locked_id = insert_song(&locked_path, "Locked", 2, None, 0);
        let missing_id = insert_song(&missing_path, "Missing", 3, None, 0);

        let mut trashed_paths: Vec<std::path::PathBuf> = Vec::new();
        let res = trash_audio_issue_files_with(
            &conn,
            &[single_id, single_id, cue1_id, locked_id, missing_id, 999999],
            |p| {
                if p == locked_path {
                    anyhow::bail!("file in use");
                }
                trashed_paths.push(p.to_path_buf());
                Ok(())
            },
        )
        .unwrap();

        // single_id (trashed), cue1_id (shared so file kept), missing_id (missing on disk) => 3
        assert_eq!(res.trashed_count, 3);
        assert_eq!(res.failed, vec![locked_path.to_string_lossy().to_string()]);
        assert_eq!(trashed_paths, vec![single_path.clone()]);

        // locked_id and cue2_id remain in songs; single_id, cue1_id, missing_id are gone
        let remaining_ids: Vec<i64> = conn
            .prepare("SELECT id FROM songs ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(remaining_ids, vec![cue2_id, locked_id]);

        // Now trashing cue2_id trashes the shared file since no other row references it
        trashed_paths.clear();
        let res2 = trash_audio_issue_files_with(&conn, &[cue2_id], |p| {
            trashed_paths.push(p.to_path_buf());
            Ok(())
        })
        .unwrap();
        assert_eq!(res2.trashed_count, 1);
        assert!(res2.failed.is_empty());
        assert_eq!(trashed_paths, vec![shared_path]);
    }

    #[test]
    fn fix_flac_checksum_repairs_md5_mismatch_and_preserves_id3v2_prefix() {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_fix_flac_test_")
            .tempdir()
            .unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/audio/song_gamma.flac");
        let orig_bytes = std::fs::read(&fixture).unwrap();
        assert_eq!(&orig_bytes[0..4], b"fLaC");

        // Prepend a minimal 20-byte ID3v2.3 tag (10-byte header + 10-byte body) and corrupt MD5.
        let mut flac_bytes = orig_bytes.clone();
        flac_bytes[4 + 4 + 18] ^= 0xff;
        let mut id3_prefixed = vec![b'I', b'D', b'3', 3, 0, 0, 0, 0, 0, 10];
        id3_prefixed.extend_from_slice(&[0u8; 10]);
        id3_prefixed.extend_from_slice(&flac_bytes);

        let target = temp_dir.path().join("id3_bad_md5.flac");
        std::fs::write(&target, &id3_prefixed).unwrap();

        // Confirm Symphonia/integrity check sees the mismatch before repair.
        let before = luminous_analysis::verify_audio_file(&target);
        assert!(before.is_warning(), "expected Warning, got {before:?}");

        fix_flac_checksum(&target).unwrap();

        // After repair: ID3v2 prefix is untouched, STREAMINFO MD5 matches original, and integrity is Valid.
        let after_bytes = std::fs::read(&target).unwrap();
        assert_eq!(&after_bytes[..20], &id3_prefixed[..20]);
        assert_eq!(&after_bytes[20..], &orig_bytes[..]);
        assert_eq!(
            luminous_analysis::verify_audio_file(&target),
            luminous_analysis::IntegrityVerdict::Valid
        );
    }

    #[test]
    fn fix_flac_checksum_refuses_corrupt_frames_without_modifying_file() {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_fix_flac_corrupt_")
            .tempdir()
            .unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/audio/song_gamma.flac");
        let mut bytes = std::fs::read(&fixture).unwrap();
        let mid = bytes.len() / 2;
        for b in &mut bytes[mid..mid + 64] {
            *b ^= 0xA5;
        }
        let target = temp_dir.path().join("corrupt.flac");
        std::fs::write(&target, &bytes).unwrap();

        let err = fix_flac_checksum(&target).unwrap_err();
        assert!(
            err.to_string().contains("Corrupt") || err.to_string().contains("FLAC"),
            "unexpected error: {err}"
        );
        // File bytes on disk must remain completely untouched.
        assert_eq!(std::fs::read(&target).unwrap(), bytes);
    }

    #[test]
    fn fix_audio_issues_in_db_repairs_fixable_skips_others_and_records_corrupt_refusal() {
        let (temp_dir, db) = setup_test_db();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/audio/song_gamma.flac");
        let orig_bytes = std::fs::read(&fixture).unwrap();

        let mut bad_md5_bytes = orig_bytes.clone();
        bad_md5_bytes[4 + 4 + 18] ^= 0x55;
        let fixable_path = temp_dir.path().join("fixable.flac");
        std::fs::write(&fixable_path, &bad_md5_bytes).unwrap();

        let mut corrupt_bytes = orig_bytes.clone();
        let mid = corrupt_bytes.len() / 2;
        for b in &mut corrupt_bytes[mid..mid + 64] {
            *b ^= 0xA5;
        }
        let corrupt_path = temp_dir.path().join("actually_corrupt.flac");
        std::fs::write(&corrupt_path, &corrupt_bytes).unwrap();

        let mp3_path = temp_dir.path().join("not_flac.mp3");
        std::fs::write(&mp3_path, b"not-a-flac").unwrap();

        let conn = db.pool.get().unwrap();
        let insert_song = |path: &std::path::Path,
                           filetype: FileType,
                           status: &str,
                           detail: &str|
         -> i64 {
            let path_str = path.to_string_lossy().into_owned();
            let filesize = Some(std::fs::metadata(path).unwrap().len() as i64);
            let s = Song {
                title: Some(path.file_name().unwrap().to_string_lossy().into_owned()),
                path: Some(path_str.clone()),
                source: SongSource::LocalFile,
                filetype,
                filesize,
                ..Default::default()
            };
            upsert_song(&conn, &s).unwrap();
            let id: i64 = conn
                .query_row(
                    "SELECT id FROM songs WHERE path = ?1",
                    params![path_str],
                    |r| r.get(0),
                )
                .unwrap();
            conn.execute(
                "INSERT INTO song_integrity (song_id, mtime, filesize, status, error_detail, verified_at)
                 VALUES (?1, 0, ?2, ?3, ?4, 1000)",
                params![id, s.filesize, status, detail],
            )
            .unwrap();
            id
        };

        let fixable_id = insert_song(
            &fixable_path,
            FileType::Flac,
            "warning",
            "FLAC MD5 checksum mismatch",
        );
        let corrupt_id = insert_song(
            &corrupt_path,
            FileType::Flac,
            "warning",
            "FLAC MD5 checksum mismatch",
        );
        let mp3_id = insert_song(&mp3_path, FileType::Mp3, "corrupt", "Corrupt audio frame");
        drop(conn);

        let mut emitted = Vec::new();
        let report = fix_audio_issues_in_db(
            &db,
            &[fixable_id, fixable_id, corrupt_id, mp3_id, 999_999],
            |item| emitted.push(item.clone()),
        )
        .unwrap();

        assert_eq!(report.fixed_ids, vec![fixable_id]);
        // mp3_id + missing 999_999 = 2 skipped (duplicate fixable_id was deduplicated)
        assert_eq!(report.skipped, 2);
        assert_eq!(report.reclassified_count, 1);
        assert!(report.errors.is_empty());

        // fixable_id is now 'valid' in song_integrity, corrupt_id updated to 'corrupt'
        let conn = db.pool.get().unwrap();
        let fixable_status: String = conn
            .query_row(
                "SELECT status FROM song_integrity WHERE song_id = ?1",
                params![fixable_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fixable_status, "valid");

        let corrupt_status: String = conn
            .query_row(
                "SELECT status FROM song_integrity WHERE song_id = ?1",
                params![corrupt_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(corrupt_status, "corrupt");
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].id, corrupt_id);
    }

    #[test]
    fn build_ffmpeg_repair_args_covers_all_repair_strategies() {
        let src = Path::new("/music/track.flac");
        let dst = Path::new("/music/.luminous-repair-1-1.flac");
        let to_strings = |args: Vec<std::ffi::OsString>| -> Vec<String> {
            args.into_iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };

        let remux_mp3 = to_strings(
            build_ffmpeg_repair_args(
                "minor_truncation",
                FileType::Mp3,
                Path::new("/music/track.mp3"),
                Path::new("/music/.luminous-repair-1-1.mp3"),
                None,
                None,
                true,
            )
            .unwrap(),
        );
        assert!(remux_mp3.windows(2).any(|w| w == ["-c", "copy"]));
        assert!(remux_mp3.windows(2).any(|w| w == ["-map", "0"]));

        let damaged = to_strings(
            build_ffmpeg_repair_args(
                "damaged_audio_data",
                FileType::Flac,
                src,
                dst,
                None,
                None,
                true,
            )
            .unwrap(),
        );
        assert!(damaged
            .windows(2)
            .any(|w| w == ["-err_detect", "ignore_err"]));
        assert!(damaged.windows(2).any(|w| w == ["-c:a", "flac"]));

        let padded = to_strings(
            build_ffmpeg_repair_args(
                "padded_bit_depth",
                FileType::Flac,
                src,
                dst,
                Some(16),
                None,
                true,
            )
            .unwrap(),
        );
        assert!(padded.windows(2).any(|w| w == ["-sample_fmt", "s16"]));

        let upsampled = to_strings(
            build_ffmpeg_repair_args(
                "suspected_upsampled",
                FileType::Flac,
                src,
                dst,
                None,
                Some(44100),
                true,
            )
            .unwrap(),
        );
        assert!(upsampled.windows(2).any(|w| w == ["-ar", "44100"]));
    }

    #[test]
    fn fix_audio_issues_with_stages_verifies_trashes_and_replaces_or_aborts_on_corrupt() {
        let (temp_dir, db) = setup_test_db();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/audio/song_gamma.flac");
        let valid_bytes = std::fs::read(&fixture).unwrap();

        let good_target = temp_dir.path().join("damaged.flac");
        std::fs::write(&good_target, b"corrupt-placeholder").unwrap();

        let bad_target = temp_dir.path().join("unrepairable.flac");
        std::fs::write(&bad_target, b"original-bytes").unwrap();

        let conn = db.pool.get().unwrap();
        let insert_issue = |path: &Path, status: &str, detail: &str| -> i64 {
            let path_str = path.to_string_lossy().into_owned();
            let s = Song {
                title: Some("Track".to_string()),
                path: Some(path_str.clone()),
                source: SongSource::LocalFile,
                filetype: FileType::Flac,
                filesize: Some(std::fs::metadata(path).unwrap().len() as i64),
                ..Default::default()
            };
            upsert_song(&conn, &s).unwrap();
            let id: i64 = conn
                .query_row(
                    "SELECT id FROM songs WHERE path = ?1",
                    params![path_str],
                    |r| r.get(0),
                )
                .unwrap();
            conn.execute(
                "INSERT INTO song_integrity (song_id, mtime, filesize, status, error_detail, verified_at)
                 VALUES (?1, 0, ?2, ?3, ?4, 1000)",
                params![id, s.filesize, status, detail],
            )
            .unwrap();
            id
        };

        let good_id = insert_issue(&good_target, "corrupt", "Corrupt FLAC audio frame: crc");
        let bad_id = insert_issue(&bad_target, "corrupt", "Audio decode error: bad");
        drop(conn);

        let mut trashed: Vec<PathBuf> = Vec::new();
        let report = fix_audio_issues_with(
            &db,
            &[good_id, bad_id],
            Some(Path::new("/fake/ffmpeg")),
            None,
            |_exe, args| {
                let dest = Path::new(args.last().unwrap());
                let src = args
                    .windows(2)
                    .find(|w| w[0] == "-i")
                    .map(|w| Path::new(&w[1]))
                    .unwrap();
                if src == good_target {
                    std::fs::write(dest, &valid_bytes)?;
                } else {
                    std::fs::write(dest, b"still-corrupt-output")?;
                }
                Ok(())
            },
            |p| {
                trashed.push(p.to_path_buf());
                std::fs::remove_file(p)?;
                Ok(())
            },
            |_| {},
            |_, _| {},
        )
        .unwrap();

        assert_eq!(report.fixed_ids, vec![good_id]);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(trashed, vec![good_target.clone()]);
        assert_eq!(std::fs::read(&good_target).unwrap(), valid_bytes);
        // Corrupt output was rejected before trashing bad_target; original bytes remain intact.
        assert_eq!(std::fs::read(&bad_target).unwrap(), b"original-bytes");
        assert!(!staged_repair_temp_path(&bad_target, bad_id).exists());
    }
}
