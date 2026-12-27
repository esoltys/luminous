//! Core data models — Rust structs mirroring the SQLite schema.
//!
//! These types are serialized via serde_json across the Tauri IPC boundary
//! and also used internally by all backend modules.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::LazyLock;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Song source enum
// ---------------------------------------------------------------------------

/// Where a Song originates. Determines URL resolution, scrobbling eligibility,
/// and display appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum SongSource {
    #[default]
    Unknown = 0,
    LocalFile = 1,
    Collection = 2,
    Stream = 3,
    Tidal = 4,
    Subsonic = 5,
    Qobuz = 6,
    SomaFm = 7,
    RadioParadise = 8,
    Spotify = 9,
    RadioBrowser = 10,
    WebDav = 11,
    /// A local file the user opened ("Open with", file association, CLI,
    /// drag-and-drop) from outside every watched folder (#1842). Playable,
    /// queueable and scrobbled like any local file, and counted in listening
    /// history, but never part of the library: it's left out of
    /// `LIBRARY_SOURCES_SQL` and `LOCAL_SOURCES_SQL`. A scan that later finds
    /// the same path in a watched folder upgrades the row to `LocalFile`.
    OpenedFile = 12,
    /// A file in a OneDrive folder the user picked as a music source (#2824).
    /// Streamed, never stored on the PC; `path` is `onedrive://<driveId>/<itemId>`.
    OneDrive = 13,
}

impl SongSource {
    pub const LOCAL_FILE_ID: i32 = Self::LocalFile as i32;
    pub const OPENED_FILE_ID: i32 = Self::OpenedFile as i32;
    pub const COLLECTION_ID: i32 = Self::Collection as i32;
    pub const WEBDAV_ID: i32 = Self::WebDav as i32;
    pub const SUBSONIC_ID: i32 = Self::Subsonic as i32;
    pub const ONEDRIVE_ID: i32 = Self::OneDrive as i32;
    pub const STREAM_ID: i32 = Self::Stream as i32;
    pub const SOMAFM_ID: i32 = Self::SomaFm as i32;
    pub const RADIO_PARADISE_ID: i32 = Self::RadioParadise as i32;
    pub const RADIO_BROWSER_ID: i32 = Self::RadioBrowser as i32;

    /// True if this source is a library file on disk (LocalFile or
    /// Collection). Opened files outside the library (`OpenedFile`) are on
    /// disk too but deliberately excluded: they aren't subject to the
    /// watched-folder rules library files are.
    pub fn is_local(&self) -> bool {
        matches!(self, Self::LocalFile | Self::Collection)
    }

    /// True if this source represents a remote WebDAV item.
    pub fn is_webdav(&self) -> bool {
        matches!(self, Self::WebDav)
    }

    /// True if this source represents a remote OpenSubsonic server track (#916).
    pub fn is_subsonic(&self) -> bool {
        matches!(self, Self::Subsonic)
    }

    /// True for synced remote library sources (WebDAV, OpenSubsonic, OneDrive).
    /// Their `path` is a URL/URI, not a filesystem path: there's no local file
    /// to `Path::exists()`, write tags to, clear embedded art from, or hand to
    /// Picard, and their availability is owned by the server sync instead.
    pub fn is_remote(&self) -> bool {
        matches!(self, Self::WebDav | Self::Subsonic | Self::OneDrive)
    }

    /// True for live internet radio streams (#2002, #2004, #2009).
    /// Derived from `LIVE_STREAM_SOURCES` so Rust and SQL predicates stay aligned.
    pub fn is_live_stream(&self) -> bool {
        LIVE_STREAM_SOURCES.contains(self)
    }
}

/// Canonical list of `SongSource` variants treated as live internet-radio
/// streams (#2002, #2004, #2009, #2320). `SongSource::is_live_stream()`,
/// `LIVE_STREAM_SOURCES_SQL`, and `media_source::resolve_live_stream_url`
/// all derive from this list.
pub const LIVE_STREAM_SOURCES: &[SongSource] = &[SongSource::RadioBrowser, SongSource::Stream];

impl fmt::Display for SongSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl From<i64> for SongSource {
    fn from(n: i64) -> Self {
        match n {
            1 => Self::LocalFile,
            2 => Self::Collection,
            3 => Self::Stream,
            4 => Self::Tidal,
            5 => Self::Subsonic,
            6 => Self::Qobuz,
            7 => Self::SomaFm,
            8 => Self::RadioParadise,
            9 => Self::Spotify,
            10 => Self::RadioBrowser,
            11 => Self::WebDav,
            12 => Self::OpenedFile,
            13 => Self::OneDrive,
            _ => Self::Unknown,
        }
    }
}

/// SQL `IN (...)` fragment listing the source IDs that make up the browsable
/// library (local files, managed collection folders, WebDAV mounts,
/// OpenSubsonic servers and OneDrive folders). Derived from `SongSource` discriminants so it can't
/// silently drift from the enum. Kept private so callers go through
/// [`library_song_where`] and its variants instead of assembling predicates by hand.
static LIBRARY_SOURCES_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}, {}, {}, {}, {}",
        SongSource::LocalFile as i32,
        SongSource::Collection as i32,
        SongSource::WebDav as i32,
        SongSource::Subsonic as i32,
        SongSource::OneDrive as i32,
    )
});

/// SQL `IN (...)` fragment for listening-history views (Home Recently Played,
/// the Recently Played auto-playlist, Stats): the library plus files the user
/// opened from outside it (`OpenedFile`, #1842). What was played counts even
/// when it was never added to the library; browsing views use
/// `LIBRARY_SOURCES_SQL` instead.
pub(crate) static LISTENED_SOURCES_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}, {}",
        *LIBRARY_SOURCES_SQL,
        SongSource::OpenedFile as i32,
    )
});

/// SQL `IN (...)` fragment for every source whose `path` is a file on this
/// machine — library local files plus opened files (`OpenedFile`, #1842). For
/// questions about the file itself (its embedded or folder art), not about
/// library membership: library-wide operations use `LOCAL_SOURCES_SQL`.
pub(crate) static FILE_SOURCES_SQL: LazyLock<String> =
    LazyLock::new(|| format!("{}, {}", *LOCAL_SOURCES_SQL, SongSource::OpenedFile as i32,));

/// SQL `IN (...)` fragment listing the library source IDs backed by a local
/// filesystem path (local files and managed collection folders). Excludes
/// remote sources — remote files can't be moved/renamed by filesystem operations
/// like the Organize feature — and opened files outside the library
/// (`OpenedFile`), which library-wide operations (organize, device sync,
/// relocate, analysis sweeps) must not touch. Derived from `SongSource`
/// discriminants so it can't silently drift from the enum. Kept private so
/// callers go through [`local_song_where`] and its variants.
static LOCAL_SOURCES_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "{}, {}",
        SongSource::LocalFile as i32,
        SongSource::Collection as i32,
    )
});

fn song_where_impl(
    alias: &str,
    sources_sql: &str,
    suppress_source_index: bool,
    exclude_unavailable: bool,
    exclude_not_included: bool,
    exclude_disliked: bool,
) -> String {
    let prefix = if alias.is_empty() {
        String::new()
    } else {
        format!("{alias}.")
    };
    let source_col = if suppress_source_index {
        format!("+{prefix}source")
    } else {
        format!("{prefix}source")
    };
    let mut parts = vec![format!("{source_col} IN ({sources_sql})")];
    if exclude_unavailable {
        parts.push(format!("{prefix}unavailable = 0"));
    }
    if exclude_not_included {
        parts.push(format!("{prefix}not_included = 0"));
    }
    if exclude_disliked {
        parts.push(format!("{prefix}loved != -1"));
    }
    parts.join(" AND ")
}

/// SQL `WHERE` predicate for available browsable library songs:
/// `source IN ({LIBRARY_SOURCES_SQL}) AND unavailable = 0`.
/// Pass `""` for unqualified `songs` queries or a table alias (e.g. `"s"`).
pub(crate) fn library_song_where(alias: &str) -> String {
    song_where_impl(alias, &LIBRARY_SOURCES_SQL, false, true, false, false)
}

/// Variant of [`library_song_where`] that prefixes `source` with `+` to
/// suppress `idx_songs_source`, allowing SQLite to use `idx_songs_library_sort`
/// directly on `ORDER BY COALESCE(album_artist_sort, album_artist), ...` (#1806).
pub(crate) fn library_song_where_for_sort(alias: &str) -> String {
    song_where_impl(alias, &LIBRARY_SOURCES_SQL, true, true, false, false)
}

/// SQL `WHERE` predicate for available, included (`not_included = 0`) library
/// songs. Use when `loved` is filtered separately or intentionally ignored
/// (e.g. Favourites, artist tag counts, rating sync).
pub(crate) fn included_library_song_where(alias: &str) -> String {
    song_where_impl(alias, &LIBRARY_SOURCES_SQL, false, true, true, false)
}

/// SQL `WHERE` predicate for playable/recommendation-eligible library songs:
/// available, `not_included = 0`, and `loved != -1`.
pub(crate) fn playable_library_song_where(alias: &str) -> String {
    song_where_impl(alias, &LIBRARY_SOURCES_SQL, false, true, true, true)
}

/// SQL `WHERE` predicate for available local library songs:
/// `source IN ({LOCAL_SOURCES_SQL}) AND unavailable = 0`.
pub(crate) fn local_song_where(alias: &str) -> String {
    song_where_impl(alias, &LOCAL_SOURCES_SQL, false, true, false, false)
}

/// SQL `WHERE` predicate for available, included (`not_included = 0`) local
/// library songs.
pub(crate) fn included_local_song_where(alias: &str) -> String {
    song_where_impl(alias, &LOCAL_SOURCES_SQL, false, true, true, false)
}

/// SQL `WHERE` predicate for playable/curation-eligible local library songs:
/// available, `not_included = 0`, and `loved != -1`.
pub(crate) fn playable_local_song_where(alias: &str) -> String {
    song_where_impl(alias, &LOCAL_SOURCES_SQL, false, true, true, true)
}

/// SQL `WHERE` predicate for local library songs *including* unavailable rows
/// (e.g. file relocation and missing-file tools).
pub(crate) fn local_song_where_including_unavailable(alias: &str) -> String {
    song_where_impl(alias, &LOCAL_SOURCES_SQL, false, false, false, false)
}

/// SQL `IN (...)` fragment listing the live internet-radio source IDs (#2002, #2004, #2009).
/// Derived from `LIVE_STREAM_SOURCES` so it cannot drift from `SongSource::is_live_stream()`.
pub(crate) static LIVE_STREAM_SOURCES_SQL: LazyLock<String> = LazyLock::new(|| {
    LIVE_STREAM_SOURCES
        .iter()
        .map(|s| (*s as i32).to_string())
        .collect::<Vec<_>>()
        .join(", ")
});

// ---------------------------------------------------------------------------
// File type enum
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FileType {
    #[default]
    Unknown = 0,
    Mp3 = 1,
    Flac = 2,
    OggFlac = 3,
    OggVorbis = 4,
    OggOpus = 5,
    OggSpeex = 6,
    Aac = 7,
    Alac = 8,
    Aiff = 9,
    Wav = 10,
    WavPack = 11,
    Mpc = 12,
    TrueAudio = 13,
    Ape = 14,
    Dsf = 15,
    Dsdiff = 16,
    Asf = 17,
    Stream = 18,
}

impl From<i64> for FileType {
    fn from(n: i64) -> Self {
        match n {
            1 => Self::Mp3,
            2 => Self::Flac,
            3 => Self::OggFlac,
            4 => Self::OggVorbis,
            5 => Self::OggOpus,
            6 => Self::OggSpeex,
            7 => Self::Aac,
            8 => Self::Alac,
            9 => Self::Aiff,
            10 => Self::Wav,
            11 => Self::WavPack,
            12 => Self::Mpc,
            13 => Self::TrueAudio,
            14 => Self::Ape,
            15 => Self::Dsf,
            16 => Self::Dsdiff,
            17 => Self::Asf,
            18 => Self::Stream,
            _ => Self::Unknown,
        }
    }
}

impl FileType {
    /// Every container family `format:` can name, as the file extensions and
    /// codec names a person would type, in lowercase. One token can select
    /// several types (`m4a` is AAC and ALAC, `flac` includes Ogg FLAC).
    const TOKENS: &'static [(&'static str, &'static [FileType])] = &[
        ("mp3", &[FileType::Mp3]),
        ("flac", &[FileType::Flac, FileType::OggFlac]),
        (
            "ogg",
            &[
                FileType::OggVorbis,
                FileType::OggOpus,
                FileType::OggFlac,
                FileType::OggSpeex,
            ],
        ),
        ("vorbis", &[FileType::OggVorbis]),
        ("opus", &[FileType::OggOpus]),
        ("speex", &[FileType::OggSpeex]),
        ("aac", &[FileType::Aac]),
        ("m4a", &[FileType::Aac, FileType::Alac]),
        ("alac", &[FileType::Alac]),
        ("aiff", &[FileType::Aiff]),
        ("aif", &[FileType::Aiff]),
        ("wav", &[FileType::Wav]),
        ("wavpack", &[FileType::WavPack]),
        ("wv", &[FileType::WavPack]),
        ("mpc", &[FileType::Mpc]),
        ("musepack", &[FileType::Mpc]),
        ("tta", &[FileType::TrueAudio]),
        ("ape", &[FileType::Ape]),
        ("dsf", &[FileType::Dsf]),
        ("dff", &[FileType::Dsdiff]),
        ("dsdiff", &[FileType::Dsdiff]),
        ("dsd", &[FileType::Dsf, FileType::Dsdiff]),
        ("wma", &[FileType::Asf]),
        ("asf", &[FileType::Asf]),
    ];

    /// The file types a `format:` token selects (case-insensitive); empty
    /// when the token names nothing.
    pub fn from_token(token: &str) -> Vec<FileType> {
        let token = token.trim().to_lowercase();
        Self::TOKENS
            .iter()
            .find(|(name, _)| *name == token)
            .map(|(_, types)| types.to_vec())
            .unwrap_or_default()
    }

    /// Every type nameable by a `format:` token for which
    /// [`FileType::is_lossless`] holds. Derived from the token table so the
    /// two cannot drift; a type with no token can't be searched by format
    /// anyway.
    pub fn lossless_types() -> Vec<FileType> {
        let mut types: Vec<FileType> = Vec::new();
        for &t in Self::TOKENS.iter().flat_map(|(_, types)| types.iter()) {
            if t.is_lossless() && !types.contains(&t) {
                types.push(t);
            }
        }
        types
    }

    pub fn is_lossless(&self) -> bool {
        matches!(
            self,
            FileType::Flac
                | FileType::OggFlac
                | FileType::Alac
                | FileType::Aiff
                | FileType::Wav
                | FileType::WavPack
                | FileType::TrueAudio
                | FileType::Ape
                | FileType::Dsf
                | FileType::Dsdiff
        )
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            FileType::Mp3 => "MP3",
            FileType::Flac => "FLAC",
            FileType::OggFlac => "Ogg FLAC",
            FileType::OggVorbis => "Vorbis",
            FileType::OggOpus => "Opus",
            FileType::OggSpeex => "Speex",
            FileType::Aac => "AAC",
            FileType::Alac => "ALAC",
            FileType::Aiff => "AIFF",
            FileType::Wav => "WAV",
            FileType::WavPack => "WavPack",
            FileType::Mpc => "Musepack",
            FileType::TrueAudio => "TrueAudio",
            FileType::Ape => "Monkey's Audio",
            FileType::Dsf => "DSF (DSD)",
            FileType::Dsdiff => "DSDIFF (DSD)",
            FileType::Asf => "WMA/ASF",
            FileType::Stream => "Stream",
            FileType::Unknown => "Unknown",
        }
    }
}

// ---------------------------------------------------------------------------
// Multi-value field helpers (genre, artist, album artist, composer)
// ---------------------------------------------------------------------------

/// Delimiter used to pack multiple values into `songs.genre`/`artist`/
pub use luminous_metadata::values::{join_multi_value, parse_multi_value, MULTI_VALUE_DELIMITER};

/// The artist a track is counted under wherever music is ranked, seeded or
/// excluded by artist: `album_artist` (trimmed) when non-empty, else the first
/// value of `artist` (parsed via [`parse_multi_value`]). One rule for Stats'
/// Top Artists, stats exclusions, the mixes, Radio, Auto Continue, Discover
/// and `DeepCuts`; SQL reaches it through [`register_sql_functions`], and the
/// frontend mirrors it in `src/lib/utils/multiValue.ts` (`effectiveArtist`).
pub(crate) fn effective_artist_name(
    album_artist: Option<&str>,
    artist: Option<&str>,
) -> Option<String> {
    album_artist
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| artist.and_then(|a| parse_multi_value(a).into_iter().next()))
}

/// [`effective_artist_name`], lowercased: the key to compare and group by.
pub(crate) fn effective_artist_key(
    album_artist: Option<&str>,
    artist: Option<&str>,
) -> Option<String> {
    effective_artist_name(album_artist, artist).map(|a| a.to_lowercase())
}

/// Registers `effective_artist_name(album_artist, artist)` and
/// `effective_artist_key(album_artist, artist)` on `conn`, so SQL applies the
/// same rule as Rust instead of a `COALESCE` copy of it. Both return NULL
/// when the track has no artist. Every pooled connection gets them
/// (`db::build_pool`); queries using them need a pooled connection.
pub(crate) fn register_sql_functions(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    fn args(
        ctx: &rusqlite::functions::Context,
    ) -> rusqlite::Result<(Option<String>, Option<String>)> {
        Ok((ctx.get(0)?, ctx.get(1)?))
    }
    conn.create_scalar_function("effective_artist_name", 2, flags, |ctx| {
        let (album_artist, artist) = args(ctx)?;
        Ok(effective_artist_name(
            album_artist.as_deref(),
            artist.as_deref(),
        ))
    })?;
    conn.create_scalar_function("effective_artist_key", 2, flags, |ctx| {
        let (album_artist, artist) = args(ctx)?;
        Ok(effective_artist_key(
            album_artist.as_deref(),
            artist.as_deref(),
        ))
    })
}

// ---------------------------------------------------------------------------
// Song — central data model
// ---------------------------------------------------------------------------

/// Represents a single audio track. Mirrors the `songs` table in SQLite.
/// Durations are in nanoseconds for precision (CUE sheet support).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(optional_fields = nullable))]
pub struct Song {
    #[cfg_attr(test, ts(type = "number"))]
    pub id: i64,
    pub source: SongSource,
    pub filetype: FileType,

    // Paths & URLs
    pub path: Option<String>,
    pub url: Option<String>,        // for streams
    pub stream_url: Option<String>, // resolved at playback time

    // Core metadata
    pub title: Option<String>,
    pub titlesort: Option<String>,
    pub artist: Option<String>,
    pub artistsort: Option<String>,
    pub album: Option<String>,
    pub albumsort: Option<String>,
    pub album_artist: Option<String>,
    pub album_artist_sort: Option<String>,
    pub composer: Option<String>,
    pub composersort: Option<String>,
    pub performer: Option<String>,
    pub performersort: Option<String>,
    pub grouping: Option<String>,
    pub comment: Option<String>,
    pub lyrics: Option<String>,
    pub lyrics_source: Option<String>,

    // Track info
    pub track: Option<i32>,
    pub disc: Option<i32>,
    /// Title of this track's disc within a multi-disc release, e.g.
    /// "Live at the Marquee" (DISCSUBTITLE / TSST tags, #1940).
    pub disc_subtitle: Option<String>,
    pub year: Option<i32>,
    pub originalyear: Option<i32>,
    pub genre: Option<String>,
    pub genresort: Option<String>,
    pub language: Option<String>,
    pub compilation: bool,

    // Extended tags
    pub bpm: Option<f32>,
    pub initial_key: Option<String>,

    // Audio properties (durations in nanoseconds)
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub length_nanosec: Option<i64>,
    #[cfg_attr(test, ts(type = "number"))]
    pub beginning_nanosec: i64, // CUE sheet start (0 for normal files)
    #[cfg_attr(test, ts(type = "number"))]
    pub end_nanosec: i64, // CUE sheet end (0 for normal files)
    pub bitrate: Option<i32>,
    pub is_vbr: Option<bool>,
    pub samplerate: Option<i32>,
    pub bitdepth: Option<i32>,
    pub channels: Option<i32>,
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub filesize: Option<i64>,
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub mtime: Option<i64>,

    // Play statistics
    pub rating: f32, // 0.0–1.0, -1.0 = unset
    pub loved: i32,  // 1 = loved, 0 = neutral, -1 = hated
    pub playcount: i32,
    pub skipcount: i32,
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub lastplayed: Option<i64>,
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub lastseen: Option<i64>,
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub added: Option<i64>,

    // Album art
    pub art_embedded: bool,
    pub art_automatic: Option<String>, // auto-detected path/URL
    pub art_manual: Option<String>,    // user-set path/URL
    pub art_unset: bool,

    // CUE support
    pub cue_path: Option<String>,

    // MusicBrainz IDs
    pub musicbrainz_album_artist_id: Option<String>,
    pub musicbrainz_artist_id: Option<String>,
    pub musicbrainz_original_artist_id: Option<String>,
    pub musicbrainz_album_id: Option<String>,
    pub musicbrainz_original_album_id: Option<String>,
    pub musicbrainz_recording_id: Option<String>,
    pub musicbrainz_track_id: Option<String>,
    pub musicbrainz_disc_id: Option<String>,
    pub musicbrainz_release_group_id: Option<String>,
    pub musicbrainz_work_id: Option<String>,

    // Release metadata adjacent to the MusicBrainz IDs, but not IDs
    // themselves — descriptive fields Picard writes alongside them (#752).
    pub musicbrainz_release_type: Option<String>,
    pub musicbrainz_release_country: Option<String>,
    pub barcode: Option<String>,
    pub catalog_number: Option<String>,

    // EBU R128 loudness
    pub ebur128_integrated_loudness_lufs: Option<f64>,
    pub ebur128_loudness_range_lu: Option<f64>,

    // ReplayGain 2.0 tag fallback (#77) — dB gain normalized to the -18 LUFS
    // ReplayGain reference level, used when no R128 analysis is available yet.
    pub replaygain_track_gain: Option<f64>,
    pub replaygain_album_gain: Option<f64>,

    // Dynamic Range Meter log fallback (#57) — per-track DR rating, Peak,
    // and RMS parsed from a foobar2000 `foo_dr.txt` sidecar. Peak/RMS serve
    // as a last-resort loudness gain source when neither R128 analysis nor
    // a ReplayGain tag is available. `dynamic_range_album` is the log's
    // album-wide DR rating, duplicated onto every song in the folder.
    pub dynamic_range: Option<i32>,
    pub dynamic_range_peak: Option<f64>,
    pub dynamic_range_rms: Option<f64>,
    pub dynamic_range_album: Option<i32>,

    // Streaming service IDs
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    pub song_id: Option<String>,

    /// Set to `true` when the file is missing from disk (soft-delete).
    /// Song metadata is retained so playlists can display last-known info.
    pub unavailable: bool,

    /// Set to `true` when marked as an instrumental track (suppresses online lyrics fetching).
    pub is_instrumental: bool,

    /// Set to `true` when the user has marked this song "Not included" (#104) — it stays fully
    /// visible and playable in Album/Artist views but is excluded from auto/smart-playlist
    /// generation and Auto-Play refill.
    pub not_included: bool,

    /// Computed live-stream flag serialized to the frontend (#2320). Not stored in SQLite;
    /// populated by `Song::with_derived_fields()` from `Song::compute_is_live()`.
    #[serde(rename = "isLive", default)]
    pub is_live: bool,

    /// Whether `bpm` was estimated from audio (`song_musical_analysis.bpm_detected`) rather
    /// than read from file tags or a user edit (#2810). Projected by `SONG_SELECT_COLS`.
    #[serde(default)]
    pub bpm_detected: bool,

    /// Whether `initial_key` was estimated from audio (`song_musical_analysis.key_detected`)
    /// rather than read from file tags or a user edit (#2810). Projected by `SONG_SELECT_COLS`.
    #[serde(default)]
    pub key_detected: bool,
}

impl Song {
    /// Single source of truth for whether `self` is an unbounded live stream
    /// (internet radio, #2002, #2320): a source in `LIVE_STREAM_SOURCES`,
    /// `FileType::Stream`, or a `radio://` URI path.
    pub fn compute_is_live(&self) -> bool {
        self.source.is_live_stream()
            || self.filetype == FileType::Stream
            || self
                .path
                .as_deref()
                .is_some_and(|p| p.starts_with(crate::media_source::RADIO_URI_SCHEME))
    }

    /// Populates derived, non-persisted fields (currently `is_live`) on this `Song`.
    pub fn with_derived_fields(mut self) -> Self {
        self.is_live = self.compute_is_live();
        self
    }

    /// The title tag, or for an untitled file on disk its filename without the
    /// extension. A `path` with a URI scheme (a stream or a remote item) has no
    /// filename worth showing. The frontend's `songTitleOrFileName` follows the
    /// same rule.
    pub fn title_or_file_name(&self) -> Option<&str> {
        let tag = self
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        tag.or_else(|| {
            let path = self.path.as_deref().filter(|p| !p.contains("://"))?;
            std::path::Path::new(path).file_stem()?.to_str()
        })
    }

    /// Returns [`Self::title_or_file_name`], or "Unknown Title".
    pub fn display_title(&self) -> &str {
        self.title_or_file_name().unwrap_or("Unknown Title")
    }

    /// Returns the effective album artist (album_artist falling back to artist).
    pub fn effective_album_artist(&self) -> &str {
        self.album_artist
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(self.artist.as_deref())
            .unwrap_or("Unknown Artist")
    }

    /// Duration in seconds (f64 for UI display).
    pub fn duration_secs(&self) -> f64 {
        self.length_nanosec
            .map(|ns| ns as f64 / 1_000_000_000.0)
            .unwrap_or(0.0)
    }

    /// Returns true if this song and `other` belong to the same album or are CUE sheet siblings (#79).
    pub fn is_same_album_or_cue_sibling(&self, other: &Song) -> bool {
        if let (Some(c1), Some(c2)) = (&self.cue_path, &other.cue_path) {
            if !c1.is_empty() && c1 == c2 {
                return true;
            }
        }
        if let (Some(a1), Some(a2)) = (&self.album, &other.album) {
            if !a1.is_empty() && a1.eq_ignore_ascii_case(a2) {
                let artist1 = self.effective_album_artist();
                let artist2 = other.effective_album_artist();
                if !artist1.is_empty() && artist1.eq_ignore_ascii_case(artist2) {
                    return true;
                }
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Playlist models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlaylistItemType {
    #[default]
    Song = 0,
    Stream = 1,
    StreamingService = 2,
}

/// A single item in a playlist. UUID-keyed for stable undo/redo tracking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistItem {
    pub id: i64,
    pub playlist_id: i64,
    pub position: i32,
    /// Stable UUID — survives reorders. Used by undo/redo stack.
    pub uuid: String,
    pub item_type: PlaylistItemType,
    /// For Song items: the full Song data joined in.
    pub song: Option<Song>,
    /// For stream/service items without a local song_id.
    pub url: Option<String>,
    pub stream_url: Option<String>,
    /// JSON blob for service-specific metadata (streaming services).
    pub additional_metadata: Option<String>,
}

impl PlaylistItem {
    pub fn new_song(playlist_id: i64, position: i32, song: Song) -> Self {
        Self {
            id: 0,
            playlist_id,
            position,
            uuid: Uuid::new_v4().to_string(),
            item_type: PlaylistItemType::Song,
            song: Some(song),
            url: None,
            stream_url: None,
            additional_metadata: None,
        }
    }

    pub fn new_stream(playlist_id: i64, position: i32, url: String) -> Self {
        Self {
            id: 0,
            playlist_id,
            position,
            uuid: Uuid::new_v4().to_string(),
            item_type: PlaylistItemType::Stream,
            song: None,
            url: Some(url),
            stream_url: None,
            additional_metadata: None,
        }
    }
}

/// Where a play was initiated from, recorded alongside each scrobble so
/// "Recently Played" can reflect what the user actually clicked into
/// (an album, a playlist, or an individual song) rather than a heuristic.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PlayContext {
    Song,
    Album {
        album: String,
        album_artist: Option<String>,
    },
    Playlist {
        playlist_id: i64,
    },
}

/// The bias used to select tracks when (re)populating a genre/decade
/// auto-playlist or a dynamic Smart Playlist's tracks — see #120. Tab order
/// in the UI, left to right: All, Favourites, Familiar, Discover, Deep Cuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum QueuePopulationMode {
    /// Full scope, uniformly randomized (not a deterministic top-N block).
    #[default]
    All,
    /// Biased toward the user's loved tracks (`loved = 1`).
    Favourites,
    /// Biased toward higher playcount / more recent lastplayed.
    Familiar,
    /// Biased toward lesser-played (but not never-played) tracks.
    Discover,
    /// Never or almost never played tracks (`playcount = 0 OR lastplayed IS NULL`).
    DeepCuts,
}

impl QueuePopulationMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            QueuePopulationMode::All => "all",
            QueuePopulationMode::Favourites => "favourites",
            QueuePopulationMode::Familiar => "familiar",
            QueuePopulationMode::Discover => "discover",
            QueuePopulationMode::DeepCuts => "deep_cuts",
        }
    }
}

impl From<&str> for QueuePopulationMode {
    fn from(s: &str) -> Self {
        match s {
            "favourites" => QueuePopulationMode::Favourites,
            "familiar" => QueuePopulationMode::Familiar,
            "discover" => QueuePopulationMode::Discover,
            "deep_cuts" => QueuePopulationMode::DeepCuts,
            _ => QueuePopulationMode::All,
        }
    }
}

/// Semantic kind of a `Playlist` row, computed by the backend so the
/// frontend never has to reverse-engineer it from `dynamic_spec` or `name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlaylistKind {
    Queue,
    #[default]
    Custom,
    Smart,
    SystemAuto,
    StationList,
}

impl PlaylistKind {
    /// Whether playlists of this kind can go on a device: be picked for
    /// device sync and carry a size limit (which only exists to fit a
    /// device). Not the Queue, and not station lists, whose streams can't be
    /// copied. The frontend mirrors this as `syncsToDevices`.
    pub fn syncs_to_devices(self) -> bool {
        !matches!(self, PlaylistKind::Queue | PlaylistKind::StationList)
    }
}

/// A named playlist.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub dynamic_enabled: bool,
    pub dynamic_spec: Option<String>, // JSON-serialized smart playlist spec
    #[serde(default)]
    pub population_mode: QueuePopulationMode, // Queue population bias (#120)
    pub last_played_row: Option<i32>,
    pub created: i64,
    pub updated: i64,
    pub track_count: i32, // joined field, not stored directly
    /// Whether this row is the app's single built-in Queue playlist. Computed
    /// from the row (not stored) so the "playlist named Queue" convention
    /// lives only in `Playlist::is_queue_row`; everything else — frontend
    /// included — branches on this flag instead of matching the name.
    #[serde(default)]
    pub is_queue: bool,
    /// Size budget for the songs at the top of the playlist's order (e.g. a
    /// USB stick's capacity), in bytes; `None` means no limit. See
    /// `playlist::size_limit` for which songs fit.
    #[serde(default)]
    pub size_limit_bytes: Option<u64>,
    /// The device (a `device_profiles` id) whose converted file sizes the
    /// limit is measured in; `None` measures library files as they are.
    #[serde(default)]
    pub size_limit_device: Option<String>,
    /// The `Song` field the playlist is sorted by, or `None` for manual
    /// (position) order. Every reader of the playlist's tracks gets this
    /// order — see `playlist::sort`.
    #[serde(default)]
    pub sort_field: Option<String>,
    #[serde(default = "default_true")]
    pub sort_asc: bool,
    /// True for system-managed auto-playlists (genre, decade, BPM, language,
    /// country, artist tag, missing metadata/MBID, daypart); false for user
    /// custom and Smart Playlists (#2136).
    #[serde(default)]
    pub is_system: bool,
    /// The playlist file in a library folder this playlist is kept in sync
    /// with, or `None` for a playlist that lives only in Luminous (#2280).
    #[serde(default)]
    pub source_path: Option<String>,
    /// Both this playlist and its file changed since they last agreed, and
    /// the user hasn't chosen which to keep; neither is written meanwhile.
    #[serde(default)]
    pub source_conflict: bool,
    /// Semantic kind of this playlist, computed from the row by
    /// `Playlist::classify_row`.
    #[serde(default)]
    pub kind: PlaylistKind,
    /// Parsed `radio:...` spec when `kind == PlaylistKind::StationList`,
    /// avoiding a duplicate parser in the frontend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station_list_spec: Option<crate::playlist::RadioStationListSpec>,
}

fn default_true() -> bool {
    true
}

/// Columns of `playlists p` that `Playlist::from_row` maps, in order. A
/// query selects these followed by one `track_count` column.
pub static PLAYLIST_SELECT_COLS: LazyLock<String> = LazyLock::new(|| {
    let sources_sql = &*LIVE_STREAM_SOURCES_SQL;
    format!(
        "p.id, p.name, p.dynamic_enabled, p.dynamic_spec, \
         p.population_mode, p.last_played_row, p.created, p.updated, \
         p.size_limit_bytes, p.sort_field, p.sort_asc, p.size_limit_device, \
         p.is_system, \
         (SELECT pf.path FROM playlist_files pf WHERE pf.playlist_id = p.id), \
         (SELECT pf.conflict FROM playlist_files pf WHERE pf.playlist_id = p.id), \
         EXISTS(SELECT 1 FROM playlist_items pi JOIN songs s ON s.id = pi.song_id WHERE pi.playlist_id = p.id AND s.source IN ({sources_sql}))"
    )
});

pub const RADIO_SPEC_PREFIX: &str = "radio:";
pub const MANUAL_RADIO_SPEC: &str = "radio:manual";

/// SQL `WHERE` predicate matching syncable `playlists` rows (alias-free,
/// matching [`Playlist::is_syncable_row`]: non-system and not the built-in Queue).
pub(crate) const SYNCABLE_PLAYLIST_WHERE_SQL: &str =
    "COALESCE(is_system, 0) = 0 AND NOT (dynamic_enabled = 0 AND LOWER(TRIM(name)) = 'queue')";

impl Playlist {
    /// The single definition of what makes a row "the Queue".
    pub fn is_queue_row(name: &str, dynamic_enabled: bool) -> bool {
        !dynamic_enabled && name.trim().eq_ignore_ascii_case("queue")
    }

    /// Returns true if a `playlists` row participates in cross-device sync
    /// (neither the built-in Queue nor a library-derived system auto-playlist).
    pub fn is_syncable_row(name: &str, dynamic_enabled: bool, is_system: bool) -> bool {
        !is_system && !Self::is_queue_row(name, dynamic_enabled)
    }

    /// Returns true if `spec` matches the shape of a system-generated
    /// auto-playlist's `dynamic_spec` (as opposed to a multi-clause or quoted
    /// user Smart Playlist). Mirrors the SQL predicate in database migrations
    /// 87 and 118.
    pub fn is_system_auto_spec(spec: &str) -> bool {
        let s = spec.trim();
        matches!(s, "missingmeta" | "missingmbid")
            || s.starts_with("daypart:")
            || s.starts_with("bpmrange:")
            || s.starts_with("artisttag:")
            || s.starts_with("artistcountry:")
            || ((s.starts_with("decade:") || s.starts_with("language:") || s.starts_with("tag:"))
                && !s.contains(';')
                && !s.contains('"')
                && s.matches(':').count() == 1)
    }

    /// Classifies a playlist row into its semantic [`PlaylistKind`].
    ///
    /// Both dynamic `radio:...` lists and static/file-backed playlists whose
    /// items include live radio stations classify as [`PlaylistKind::StationList`];
    /// callers that need to distinguish dynamic lists check `station_list_spec`
    /// or `dynamic_enabled`.
    pub fn classify_row(
        name: &str,
        dynamic_enabled: bool,
        is_system: bool,
        dynamic_spec: Option<&str>,
        has_radio_stations: bool,
    ) -> PlaylistKind {
        if Self::is_queue_row(name, dynamic_enabled) {
            PlaylistKind::Queue
        } else if !dynamic_enabled {
            if has_radio_stations
                || dynamic_spec.is_some_and(|s| s.trim().starts_with(RADIO_SPEC_PREFIX))
            {
                PlaylistKind::StationList
            } else {
                PlaylistKind::Custom
            }
        } else if is_system {
            PlaylistKind::SystemAuto
        } else if dynamic_spec.is_some_and(|s| s.trim().starts_with(RADIO_SPEC_PREFIX)) {
            PlaylistKind::StationList
        } else {
            PlaylistKind::Smart
        }
    }

    /// Maps a row of [`PLAYLIST_SELECT_COLS`] followed by `track_count`.
    pub fn from_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
        let name: String = row.get(1)?;
        let dynamic_enabled: bool = row.get(2)?;
        let dynamic_spec: Option<String> = row.get(3)?;
        let is_system = row.get::<_, Option<bool>>(12)?.unwrap_or(false);
        let has_radio_stations = row.get::<_, Option<bool>>(15)?.unwrap_or(false);
        let kind = Self::classify_row(
            &name,
            dynamic_enabled,
            is_system,
            dynamic_spec.as_deref(),
            has_radio_stations,
        );
        let is_queue = kind == PlaylistKind::Queue;
        let station_list_spec = if kind == PlaylistKind::StationList && dynamic_enabled {
            dynamic_spec
                .as_deref()
                .and_then(crate::playlist::RadioStationListSpec::parse)
        } else {
            None
        };
        Ok(Playlist {
            id: row.get(0)?,
            name,
            dynamic_enabled,
            dynamic_spec,
            population_mode: QueuePopulationMode::from(
                row.get::<_, Option<String>>(4)?
                    .unwrap_or_default()
                    .as_str(),
            ),
            last_played_row: row.get(5)?,
            created: row.get(6)?,
            updated: row.get::<_, Option<i64>>(7)?.unwrap_or(0),
            size_limit_bytes: row
                .get::<_, Option<i64>>(8)?
                .and_then(|b| u64::try_from(b).ok())
                .filter(|&b| b > 0),
            sort_field: row.get(9)?,
            sort_asc: row.get::<_, Option<bool>>(10)?.unwrap_or(true),
            size_limit_device: row.get(11)?,
            is_system,
            source_path: row.get(13)?,
            source_conflict: row.get::<_, Option<bool>>(14)?.unwrap_or(false),
            track_count: row.get(16)?,
            is_queue,
            kind,
            station_list_spec,
        })
    }
}

// ---------------------------------------------------------------------------
// Playback state models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShuffleMode {
    #[default]
    Off,
    All,
    InsideAlbum,
    Albums,
    Artists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    #[default]
    Off,
    Track,
    Album,
    Playlist,
    Intro,
}

/// Current playback state snapshot, sent to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(optional_fields = nullable))]
pub struct PlaybackState {
    pub state: PlayState,
    pub current_song: Option<Song>,
    #[cfg_attr(test, ts(as = "Option<f64>"))]
    pub playlist_id: Option<i64>,
    pub playlist_item_uuid: Option<String>,
    #[cfg_attr(test, ts(type = "number"))]
    pub position_nanosec: i64,
    pub volume: f32, // 0.0–1.0
    #[cfg_attr(test, ts(type = "ShuffleMode"))]
    pub shuffle_mode: ShuffleMode,
    #[cfg_attr(test, ts(type = "RepeatMode"))]
    pub repeat_mode: RepeatMode,
    pub stop_after_current: bool,
    /// Where the currently applied loudness-normalization gain came from
    /// (#77), for a player-bar indicator.
    #[cfg_attr(test, ts(type = "LoudnessGainSource"))]
    pub loudness_source: LoudnessGainSource,
    /// The applied gain in dB, when normalization is active for this track.
    pub loudness_gain_db: Option<f32>,
    /// How many playlist items remain after the current track.
    #[serde(default)]
    pub remaining_playlist_items: usize,
    /// Auto Continue (#1235) is on: the Queue tops itself up instead of
    /// ending. Drives the Queue view's Auto Continue toggle.
    #[serde(default)]
    pub auto_continue: bool,
    /// 1-based index of the currently playing track within the active play order (#1605).
    #[serde(default)]
    pub playlist_index: Option<usize>,
    /// Total number of tracks in the active play order (#1605).
    #[serde(default)]
    pub playlist_total: usize,
    /// The volume safety ceiling (#1890); `volume` never exceeds it while on.
    #[serde(default)]
    #[cfg_attr(test, ts(type = "VolumeSafety"))]
    pub volume_safety: VolumeSafety,
    /// Playback speed (#2142), 1.0 = normal. Pitch is preserved.
    #[serde(default = "default_playback_speed")]
    pub playback_speed: f32,
    /// The track the playing station announces (#2008). `None` for library
    /// songs, stations that send no metadata, and while stopped.
    #[serde(default)]
    #[cfg_attr(test, ts(optional = nullable, type = "StationNowPlaying | null"))]
    pub station_now_playing: Option<crate::now_playing::StationNowPlaying>,
    /// Whether the current track supports seeking (`current_song` present and not live, #2320).
    #[serde(default)]
    pub can_seek: bool,
}

fn default_playback_speed() -> f32 {
    1.0
}

/// The volume safety ceiling (#1890), in volume-slider units. While
/// `enabled`, the audio engine keeps the volume at or below `ceiling` on
/// every output backend. `ceiling` is remembered while off so re-enabling
/// restores it. `min`/`max` are the bounds `ceiling` is kept within, sent
/// along so the settings slider doesn't retype them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VolumeSafety {
    pub enabled: bool,
    pub ceiling: f32,
    pub min: f32,
    pub max: f32,
}

impl VolumeSafety {
    pub const MIN_CEILING: f32 = 0.20;
    pub const MAX_CEILING: f32 = 0.95;
    pub const DEFAULT_CEILING: f32 = 0.70;

    /// A ceiling clamped to `MIN_CEILING..=MAX_CEILING`; a non-finite one
    /// falls back to `DEFAULT_CEILING`.
    pub fn new(enabled: bool, ceiling: f32) -> Self {
        let ceiling = if ceiling.is_finite() {
            ceiling.clamp(Self::MIN_CEILING, Self::MAX_CEILING)
        } else {
            Self::DEFAULT_CEILING
        };
        Self {
            enabled,
            ceiling,
            min: Self::MIN_CEILING,
            max: Self::MAX_CEILING,
        }
    }

    /// The cap for the audio engine: `Some(ceiling)` while enabled.
    pub fn active_ceiling(&self) -> Option<f32> {
        self.enabled.then_some(self.ceiling)
    }
}

impl Default for VolumeSafety {
    fn default() -> Self {
        Self::new(false, Self::DEFAULT_CEILING)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PlayState {
    #[default]
    Stopped,
    Playing,
    Paused,
}

// ---------------------------------------------------------------------------
// Loudness normalization (#77) — EBU R128 analysis with ReplayGain fallback
// ---------------------------------------------------------------------------

pub use luminous_analysis::{
    LoudnessGainSource, LoudnessMode, LoudnessSettings, SettingRange, FALLBACK_GAIN_DB_RANGE,
    TARGET_LUFS_RANGE,
};

pub const FADE_PAUSE_DURATION_MS_RANGE: SettingRange = SettingRange {
    min: 0.0,
    max: 1000.0,
};
/// The upper bound is the engine's: its preload lead is sized to fit this
/// much overlap.
pub const CROSSFADE_AUTO_DURATION_SECS_RANGE: SettingRange = SettingRange {
    min: 0.0,
    max: luminous_audio::MAX_AUTO_CROSSFADE_SECS,
};

/// Every range above, in one payload for the settings UI.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct AudioSettingRanges {
    pub target_lufs: SettingRange,
    pub fallback_gain_db: SettingRange,
    pub fade_pause_duration_ms: SettingRange,
    pub crossfade_auto_duration_secs: SettingRange,
    pub eq: luminous_equalizer::EqualizerRanges,
}

pub const AUDIO_SETTING_RANGES: AudioSettingRanges = AudioSettingRanges {
    target_lufs: TARGET_LUFS_RANGE,
    fallback_gain_db: FALLBACK_GAIN_DB_RANGE,
    fade_pause_duration_ms: FADE_PAUSE_DURATION_MS_RANGE,
    crossfade_auto_duration_secs: CROSSFADE_AUTO_DURATION_SECS_RANGE,
    eq: luminous_equalizer::EQUALIZER_RANGES,
};

/// Progress snapshot for a background file-reading task (`remaining` pending out of `total` eligible).
///
/// `unreadable` counts eligible songs the task tried and could not read. They
/// are not in `remaining`, so a task with nothing left to do reports 0
/// remaining; tasks that record no such failures leave it at 0.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackgroundTaskProgress {
    pub remaining: u64,
    pub total: u64,
    #[serde(default)]
    pub unreadable: u64,
}

/// Background R128 analysis progress, emitted as `loudness-analysis-progress`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoudnessAnalysisProgress {
    pub analyzed: u64,
    pub remaining: u64,
    pub total: u64,
}

// ---------------------------------------------------------------------------
// Audio Pipeline & Quality Tier (#1041)
// ---------------------------------------------------------------------------

/// Quality tier classification for playback quality indicator badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum QualityTier {
    /// Lossy codec below 256 kbps.
    #[default]
    Lq,
    /// Lossy codec at 256 kbps or higher.
    Sq,
    /// Lossless codec (standard resolution: <= 48 kHz and <= 16-bit).
    Hq,
    /// Lossless codec with high resolution (sample rate > 48 kHz or bit depth > 16-bit).
    HiRes,
}

impl QualityTier {
    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::Lq => "LQ",
            Self::Sq => "SQ",
            Self::Hq => "HQ",
            Self::HiRes => "Hi-Res",
        }
    }
}

/// How the next track will meet the current one, once the player has planned it (#2765).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpcomingTransitionStyle {
    /// Beat-matched blend.
    Blend,
    /// Beat-aligned fade with a closing filter.
    FilterFade,
    /// Plain equal-power crossfade.
    Crossfade,
}

/// The transition planned into the next track, for the audio pipeline popover.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpcomingTransition {
    pub style: UpcomingTransitionStyle,
    /// The two tempos, when the incoming track is being matched to the outgoing one.
    pub outgoing_bpm: Option<f32>,
    pub incoming_bpm: Option<f32>,
}

/// Comprehensive snapshot of the audio pipeline from source file to output device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioPipelineInfo {
    pub quality_tier: QualityTier,

    // Stage 1: Input
    pub input_source: SongSource,
    pub input_format: String,
    pub input_codec: String,
    pub input_bitrate_kbps: Option<i32>,
    pub input_sample_rate: Option<u32>,
    pub input_bit_depth: Option<i32>,
    pub input_channels: Option<u16>,
    pub input_path: Option<String>,
    /// True when an HE-AAC stream is playing only its half-rate AAC core (no SBR/PS).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub input_aac_core_only: bool,

    // Stage 2: Processing
    pub decoder_name: String,
    pub headroom: String,
    pub resample_rate: Option<u32>,
    pub loudness_source: LoudnessGainSource,
    pub loudness_gain_db: Option<f32>,
    pub eq_enabled: bool,
    pub eq_mode: Option<String>,
    pub eq_preamp_db: Option<f32>,
    pub eq_active_bands_count: usize,

    // Stage 3: Output
    pub limiter: String,
    pub output_sample_rate: u32,
    pub output_channels: u16,
    pub output_format: String,
    pub output_device_name: String,
    pub output_backend: String,
    /// The output bypasses the system mixer, so samples reach the device as
    /// sent: what lets the panel call playback bit-perfect.
    pub output_bypasses_mixer: bool,
    /// The configured bit-perfect output couldn't open; this is shared
    /// output standing in for it.
    pub output_fell_back: bool,
    /// Whether volume control occurs in device hardware (keeping software gain at unity).
    pub output_hardware_volume: bool,
    /// The transition into the next track, while one is planned (#2765).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upcoming_transition: Option<UpcomingTransition>,
}

// ---------------------------------------------------------------------------
// Playback Fades & Crossfade models (#79)
// ---------------------------------------------------------------------------

/// How tracks meet when one ends and the next begins on its own (#79, #2765).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrossfadeMode {
    /// Gapless handover, no overlap.
    #[default]
    Off,
    /// A plain equal-power crossfade of the configured length.
    Crossfade,
    /// Hand over on a beat, matching tempo when it can, and fall back to a plain crossfade.
    Automix,
}

impl CrossfadeMode {
    /// The value stored in `app_state` under `crossfade_auto_mode`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Crossfade => "crossfade",
            Self::Automix => "automix",
        }
    }

    /// The stored value, or `None` for anything this build does not know.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "crossfade" => Some(Self::Crossfade),
            "automix" => Some(Self::Automix),
            _ => None,
        }
    }

    /// What the older on/off `crossfade_auto_enabled` setting meant, so nobody is moved to Automix.
    pub fn from_legacy_enabled(enabled: bool) -> Self {
        if enabled {
            Self::Crossfade
        } else {
            Self::Off
        }
    }

    /// Whether tracks overlap at all.
    pub fn overlaps(self) -> bool {
        self != Self::Off
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FadeSettings {
    pub fade_pause_enabled: bool,
    pub fade_pause_duration_ms: u32,
    pub crossfade_auto_mode: CrossfadeMode,
    pub crossfade_auto_duration_secs: f32,
    pub crossfade_suppress_same_album: bool,
}

impl FadeSettings {
    /// This settings value with every numeric field inside its range.
    pub fn clamped(mut self) -> Self {
        self.fade_pause_duration_ms =
            FADE_PAUSE_DURATION_MS_RANGE.clamp(self.fade_pause_duration_ms as f32) as u32;
        self.crossfade_auto_duration_secs =
            CROSSFADE_AUTO_DURATION_SECS_RANGE.clamp(self.crossfade_auto_duration_secs);
        self
    }
}

impl Default for FadeSettings {
    fn default() -> Self {
        Self {
            fade_pause_enabled: true,
            fade_pause_duration_ms: 300,
            crossfade_auto_mode: CrossfadeMode::Off,
            crossfade_auto_duration_secs: 3.0,
            crossfade_suppress_same_album: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Collection / library models
// ---------------------------------------------------------------------------

/// A watched music directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicDirectory {
    pub id: i64,
    pub path: String,
    #[serde(default)]
    pub is_available: bool,
    pub nickname: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
}

/// A configured remote WebDAV server (#682).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WebDavServer {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub username: Option<String>,
    #[serde(skip_serializing)]
    pub password: Option<String>,
    pub remote_path: String,
    pub enabled: bool,
    pub sync_status: String,
    pub last_synced_at: Option<i64>,
    pub created_at: i64,
    pub nickname: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_minutes: i64,
    /// Unix timestamp (seconds) of this server's next scheduled auto-sync —
    /// runtime-only (from `remote_scheduler::AutoSyncScheduler`), not a DB
    /// column, so it's `None` unless the command handler populates it.
    pub next_auto_sync_at: Option<i64>,
    /// True when the server has a username configured but no password stored
    /// locally (e.g. synced from another PC).
    #[serde(default)]
    pub needs_password: bool,
}

/// A configured OpenSubsonic-compatible server — Navidrome, Nextcloud Music,
/// Gonic, Airsonic, LMS, etc. (#916).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubsonicServer {
    pub id: i64,
    pub name: String,
    pub url: String,
    pub username: String,
    /// Needed on every request to derive the salted auth token, so it has to
    /// be stored (same as `WebDavServer::password`) — but never sent to the
    /// frontend.
    #[serde(skip_serializing)]
    pub password: Option<String>,
    /// How requests are signed (#1167). In API-key mode `password` holds the
    /// key and `username` is empty.
    pub auth_mode: crate::subsonic::AuthMode,
    pub enabled: bool,
    pub sync_status: String,
    pub last_synced_at: Option<i64>,
    pub created_at: i64,
    pub nickname: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_minutes: i64,
    /// Whether to report now-playing/scrobbles back to this server.
    pub report_plays: bool,
    /// Server software as reported by `ping` (`type`/`serverVersion` are
    /// OpenSubsonic additions, so `None` for a legacy Subsonic server).
    pub server_type: Option<String>,
    pub server_version: Option<String>,
    /// Names of the OpenSubsonic extensions last discovered on this server.
    pub extensions: Vec<String>,
    /// Runtime-only, like `WebDavServer::next_auto_sync_at`.
    pub next_auto_sync_at: Option<i64>,
    /// True when the server has no password/API key stored locally (e.g. synced
    /// from another PC).
    #[serde(default)]
    pub needs_password: bool,
}

/// Statistics returned after syncing an OpenSubsonic server (#1162).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubsonicSyncStats {
    /// Tracks imported for the first time.
    pub added: usize,
    /// Tracks whose metadata changed on the server, or that reappeared.
    pub updated: usize,
    /// Tracks no longer on the server, now marked unavailable.
    pub removed: usize,
    /// Albums whose artwork couldn't be downloaded (the sync still completes).
    pub errors: usize,
}

/// Statistics returned after syncing a WebDAV server.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WebDavSyncStats {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub errors: usize,
}

/// Metadata describing a quarantined mass-removal event (#1582).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MassRemovalIncident {
    /// Unique identifier for this incident.
    pub id: String,
    /// Database ID of the watched directory root, if known.
    pub directory_id: Option<i64>,
    /// Path of the watched directory root, or label if orphan.
    pub directory_path: String,
    /// Number of tracks detected missing under this directory.
    pub missing_count: usize,
    /// Total number of tracks tracked in the database under this directory.
    pub total_count: usize,
    /// Sample missing file paths for display in confirmation UI.
    pub sample_missing_paths: Vec<String>,
}

/// Result of pruning missing/unavailable songs from the library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneResult {
    pub deleted_songs: usize,
    pub removed_folders: usize,
    pub merged_duplicates: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_incident: Option<MassRemovalIncident>,
    /// Quarantined incidents with their protected song IDs for backend registration.
    #[serde(skip)]
    pub quarantined_incidents: Vec<crate::collection::safeguard::MassRemovalIncidentContext>,
}

/// Scan progress event payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgress {
    pub phase: ScanPhase,
    pub scanned: u64,
    pub total: u64,
    pub current_path: Option<String>,
    /// True when this scan was triggered internally by the file watcher as a
    /// catch-up/safety-net rescan (recovering from an overflow, or picking up
    /// a newly-appeared directory) rather than an explicit user action. The
    /// frontend skips the "songs added" completion toast in that case, since
    /// the watcher's own batch-processing events already cover the same
    /// filesystem activity with a per-file-accurate count (#233).
    pub silent: bool,
    #[serde(default)]
    pub directory_name: Option<String>,
    #[serde(default)]
    pub directory_id: Option<i64>,
    #[serde(default)]
    pub external_changes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanPhase {
    Discovering,
    ReadingTags,
    CheckingMissing,
    ResolvingArtwork,
    Updating,
    Done,
}

/// File-watcher batch lifecycle event payload (#233). The watcher debounces
/// rapid-fire filesystem events into a single batch (see `start_watcher` in
/// `collection.rs`); these events let the frontend collapse that batch into
/// one progress toast instead of one per file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchProgress {
    pub batch_id: u64,
    pub current_count: usize,
    pub total_count: usize,
    pub phase: BatchPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchPhase {
    Removing,
    Adding,
    Done,
}

/// Summary stats for the library.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LibraryStats {
    pub total_songs: i64,
    pub total_artists: i64,
    pub total_albums: i64,
    pub total_duration_nanosec: i64,
    /// Music files only — the covers cache is reported separately below.
    pub total_filesize_bytes: i64,
    /// Covers-cache bytes for album art (`album-*` files).
    #[serde(default)]
    pub album_art_bytes: i64,
    /// Covers-cache bytes for artist photos, logos and banners.
    #[serde(default)]
    pub artist_art_bytes: i64,
    /// Covers-cache bytes for folder-art thumbnails (`thumbs/`).
    #[serde(default)]
    pub thumbnail_bytes: i64,
}

/// Represents an album summary across the library grid, compilations, and Home page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlbumItem {
    pub artist: Option<String>,
    pub album: Option<String>,
    #[serde(default)]
    pub album_key: Option<String>,
    pub year: Option<i32>,
    #[serde(default)]
    pub originalyear: Option<i32>,
    pub track_count: i32,
    pub disc_count: i32,
    pub art_embedded: bool,
    pub art_automatic: Option<String>,
    pub art_manual: Option<String>,
    pub genre: Option<String>,
    pub sample_song_id: Option<i64>,
    /// Independent album rating (-1 = unrated, else 0.5–5.0). Populated by callers
    /// that have a DB connection handy (see `attach_album_ratings`); defaults to
    /// unrated at construction time.
    pub rating: f32,
    #[serde(default)]
    pub added: Option<i64>,
    /// Sum of every track's `length_nanosec`, used to classify a release as an
    /// EP (under 30 minutes) vs. an Album — the Home-carousel construction sites
    /// don't have this aggregate handy and default it to 0, which is harmless
    /// since those `AlbumItem`s aren't run through release-category logic.
    pub total_duration_nanosec: i64,
    #[serde(default)]
    pub artist_sort: Option<String>,
    #[serde(default)]
    pub albumsort: Option<String>,
}

impl AlbumItem {
    /// Maps a row from `CollectionScanner::get_albums()` (17 columns).
    pub fn from_album_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Self {
            artist: row.get(0)?,
            album: row.get(1)?,
            year: row.get(2)?,
            track_count: row.get(3)?,
            disc_count: row.get(4)?,
            art_embedded: row.get(5)?,
            art_automatic: row.get(6)?,
            art_manual: row.get(7)?,
            genre: row.get(8)?,
            rating: row.get(9)?,
            added: row.get(10)?,
            total_duration_nanosec: row.get(11)?,
            artist_sort: row.get(12)?,
            albumsort: row.get(13)?,
            sample_song_id: row.get(14)?,
            album_key: row.get(15)?,
            originalyear: row.get(16)?,
        })
    }

    /// Maps a row from `CollectionScanner::get_compilations_by_artist()` (13 columns).
    pub fn from_compilation_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Self {
            artist: Some("Various Artists".to_string()),
            album: row.get(0)?,
            year: row.get(1)?,
            track_count: row.get(2)?,
            disc_count: row.get(3)?,
            art_embedded: row.get(4)?,
            art_automatic: row.get(5)?,
            art_manual: row.get(6)?,
            genre: row.get(7)?,
            rating: row.get(8)?,
            added: row.get(9)?,
            total_duration_nanosec: row.get(10)?,
            sample_song_id: row.get(11)?,
            album_key: None,
            artist_sort: None,
            albumsort: None,
            originalyear: row.get(12)?,
        })
    }
}

/// One album's entry in the Home "Top Albums" weekly chart (#662) — an
/// `AlbumItem` plus its position and trend within the current UTC calendar
/// week, derived from `album_chart_history` snapshots (see
/// `CollectionScanner::get_top_albums`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopAlbumItem {
    pub album: AlbumItem,
    pub rank: i32,
    /// Rank in the prior local calendar week, or `None` if the album wasn't in
    /// last week's top chart (shown as "new" rather than a numeric jump).
    pub previous_rank: Option<i32>,
    /// Best (lowest) rank this album has ever held across all recorded weeks,
    /// including the current one.
    pub peak_rank: i32,
    /// Number of distinct weeks this album has appeared in the chart,
    /// including the current one.
    pub weeks_on_chart: i32,
    /// "new" | "reentry" | "rising" | "falling" | "steady" — "reentry" is off
    /// last week's chart but on an earlier week's.
    pub movement: String,
    /// Unix timestamp (UTC midnight) of this chart week's first day, per the
    /// `week_start` setting — lets the UI show the week's actual date range
    /// (e.g. "Sep 14 - Sep 20") next to a "This Week" label.
    pub period_start: i64,
}

/// One ranked entry in a Personal Stats Top 10 list (#130, #951) — a song, album,
/// artist, or genre, its total minutes listened, and its play count within the selected range.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsTopItem {
    /// Identity used for exclusion lookups/toggles: song id as a string,
    /// or the raw album/artist/genre text, matching `stats_exclusions.entity_key`.
    pub key: String,
    pub label: String,
    /// Secondary line, e.g. the artist for a song or album row. `None` for
    /// artist/genre rows, which have no secondary line of their own.
    pub secondary: Option<String>,
    pub play_count: i64,
    pub minutes: i64,
    pub excluded: bool,
    /// The song's album title, set only on `top_songs` rows — songs have no
    /// detail page of their own, so clicking one navigates to this album
    /// instead. `None` for every other row kind.
    pub album: Option<String>,
    #[serde(default)]
    pub song_id: Option<i64>,
    #[serde(default)]
    pub sample_song_id: Option<i64>,
    #[serde(default)]
    pub art_embedded: bool,
    #[serde(default)]
    pub art_automatic: Option<String>,
    #[serde(default)]
    pub art_manual: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub originalyear: Option<i32>,
    #[serde(default = "default_rating")]
    pub rating: f32,
    #[serde(default)]
    pub loved: Option<i32>,
}

impl StatsTopItem {
    pub fn new(
        key: String,
        label: String,
        secondary: Option<String>,
        play_count: i64,
        minutes: i64,
        album: Option<String>,
    ) -> Self {
        Self {
            key,
            label,
            secondary,
            play_count,
            minutes,
            excluded: false,
            album,
            song_id: None,
            sample_song_id: None,
            art_embedded: false,
            art_automatic: None,
            art_manual: None,
            year: None,
            originalyear: None,
            rating: crate::stats::RATING_UNRATED,
            loved: None,
        }
    }
}

fn default_rating() -> f32 {
    crate::stats::RATING_UNRATED
}

/// Personal Stats summary for one range (#130) — top 10 songs/albums/artists/
/// genres by play count, plus every play's raw timestamp in range so the
/// frontend can bucket the "listening clock" histogram in local time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsSummary {
    /// "7d" | "28d" | "1y", echoing the requested range back to the caller.
    pub range: String,
    pub top_songs: Vec<StatsTopItem>,
    /// Album play count is `MIN` of plays across an album's tracks (a
    /// completionist metric — full listens front-to-back), not `SUM` like the
    /// Home "Top Albums" chart's engagement metric — the two numbers are
    /// deliberately different and will disagree for the same album/range.
    pub top_albums: Vec<StatsTopItem>,
    pub top_artists: Vec<StatsTopItem>,
    pub top_genres: Vec<StatsTopItem>,
    /// Unix-second timestamps of every in-range, non-excluded play, for
    /// client-side local-time listening-clock bucketing.
    pub play_timestamps: Vec<i64>,
    /// Total minutes listened across every in-range, non-excluded play
    /// (`SUM(play_history.duration_secs) / 60`), for the range header.
    pub total_minutes: i64,
}

/// One completed listen's timing, for the daily listening heatmap (#890) to
/// bucket into local calendar days and sum minutes played. Raw and
/// unaggregated, same rationale as `StatsSummary::play_timestamps` — bucketing
/// by calendar day must happen client-side in the viewer's local timezone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListenEvent {
    pub played_at: i64,
    pub duration_secs: i64,
}

/// Represents a dynamic item in the Home curation carousels (a Song, an Album, or a Playlist).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HomeItem {
    Song { song: Box<Song> },
    Album { album: AlbumItem },
    Playlist { playlist: Playlist },
}

/// Represents an artist summary returned by `CollectionScanner::get_artists`,
/// `CollectionScanner::get_top_artists`, and `PinnedItem::Artist`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistItem {
    pub name: Option<String>,
    pub sort_artist: Option<String>,
    pub album_count: i32,
    pub song_count: i32,
    pub total_playcount: Option<i32>,
    pub genre: Option<String>,
}

impl ArtistItem {
    /// Maps a row from `CollectionScanner::get_artists()` (6 columns).
    pub fn from_artist_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Self {
            name: row.get(0)?,
            album_count: row.get(1)?,
            song_count: row.get(2)?,
            genre: row.get(3)?,
            sort_artist: row.get(4)?,
            total_playcount: row.get(5)?,
        })
    }

    /// Maps a row from `CollectionScanner::get_top_artists()` (5 columns).
    pub fn from_top_artist_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Self {
            name: row.get(0)?,
            album_count: row.get(1)?,
            song_count: row.get(2)?,
            total_playcount: row.get(3)?,
            genre: row.get(4)?,
            sort_artist: None,
        })
    }
}

/// A materialized or virtual auto-playlist referenced by a Home pin — mirrors
/// the frontend's `AutoPlaylistRef` shape so `AutoPlaylistCard` can render a
/// pinned auto-playlist without a second code path. Favourites/Recently
/// Added/Most Played/History have no backing playlist row (`playlist_id`/
/// `updated` are `None`); genre/decade/bpm/artist_tag are materialized rows,
/// so those are populated from the matching `Playlist`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoPlaylistItem {
    pub kind: String,
    /// Kind-specific selector (genre name, decade, bpm spec, artist tag,
    /// canonical language code, or uppercase ISO 3166-1 alpha-2 country code),
    /// or `None` for singleton/virtual kinds (#2138).
    pub selector: Option<String>,
    pub playlist_id: Option<i64>,
    pub updated: Option<i64>,
    pub track_count: i32,
}

/// A user-pinned Home-shelf entry (#222) — a superset of `HomeItem` that also
/// allows Artist, since pins (unlike the system-curated rank/added rows) are
/// explicitly user-curated across all four browsable entity types.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PinnedItem {
    Song {
        song: Box<Song>,
    },
    Album {
        album: AlbumItem,
    },
    Artist {
        artist: ArtistItem,
    },
    Playlist {
        playlist: Playlist,
    },
    #[serde(rename = "auto_playlist")]
    AutoPlaylist {
        #[serde(rename = "autoPlaylist")]
        auto_playlist: AutoPlaylistItem,
    },
}

/// A social media or external platform link associated with an artist (#473).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ArtistSocialLink {
    pub platform: String,
    pub handle_or_url: String,
}

/// Full customizable profile for an artist (#473).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ArtistProfile {
    pub artist_key: String,
    pub website: Option<String>,
    pub tags: Vec<String>,
    pub social_links: Vec<ArtistSocialLink>,
    pub bio: Option<String>,
    /// The artist's MusicBrainz ID, distinct from whatever
    /// `songs.musicbrainz_artist_id`/`musicbrainz_album_artist_id` happens to
    /// be embedded in an individual song's own tags — captured from a
    /// release-group's `artist-credit` during "Retrieve Album Details"
    /// (#1122), or from a song's tagged MBID as a fallback, and used to
    /// drive "Retrieve Artist Details" (#1123) without depending on a song
    /// having a usable tagged MBID.
    pub musicbrainz_artist_id: Option<String>,
    /// Cache filename (under `CoverManager`'s `covers_dir`, same convention as
    /// `songs.art_automatic`) of an artist portrait fetched via "Fetch Artist
    /// Image" (#1127) — from fanart.tv or, lacking an API key/match, Wikidata's
    /// P18 property. Distinct from `get_extended_artwork_for_artist`'s
    /// locally-discovered `artist_portrait_uri`: that's scanned from files
    /// already sitting next to the artist's music, this is fetched on demand.
    pub fetched_image_filename: Option<String>,
    /// Which source `fetched_image_filename` came from (`"fanart"` or
    /// `"wikidata"`) — surfaced in the UI so a Wikidata fallback image (often
    /// lower quality/relevance than a curated fanart.tv pick) can be labeled
    /// as such.
    pub fetched_image_source: Option<String>,
    /// Whether artist details/links have already been automatically fetched (#1143).
    #[serde(default)]
    pub details_fetched: bool,
    /// Whether artist image has already been automatically fetched or attempted (#1143).
    #[serde(default)]
    pub image_fetched: bool,
    /// Cache filename of a band logo fetched from fanart.tv (#1276) — shown
    /// only when no local `logo.png`/`clearlogo.png` exists.
    #[serde(default)]
    pub fetched_logo_filename: Option<String>,
    /// Cache filename of a header background fetched from fanart.tv (#1276) —
    /// shown only when no local `fanart.jpg`/`backdrop.jpg` exists.
    #[serde(default)]
    pub fetched_background_filename: Option<String>,
    /// Whether the fanart.tv logo has been fetched or attempted (#1276).
    #[serde(default)]
    pub logo_fetched: bool,
    /// Whether the fanart.tv background has been fetched or attempted (#1276).
    #[serde(default)]
    pub background_fetched: bool,
    /// The artist's country as an uppercase ISO 3166-1 alpha-2 code (`"CA"`),
    /// `None` when unknown (#2095). Filled from MusicBrainz's artist
    /// `country` only while empty; a hand-entered value is never overwritten.
    /// External readers (luminous-mcp) read this column directly.
    #[serde(default)]
    pub country: Option<String>,
}

/// An external platform or web link associated with an album release (#950).
///
/// `handle_or_url` accepts the JSON key `url` as an alias (#990): external
/// writers of `album_profiles.links` (e.g. the luminous-mcp integration) use
/// a richer shape with a `url` field plus extra `title`/`category` fields
/// that aren't part of this struct - the alias keeps that data readable
/// without a migration, and unrecognized extra fields are simply ignored by
/// serde's default (non-`deny_unknown_fields`) behavior.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AlbumLink {
    pub platform: String,
    #[serde(alias = "url")]
    pub handle_or_url: String,
}

/// Full customizable profile and liner notes for an album (#950). Tags are
/// deliberately not part of this profile — the album's only tag list is the
/// embedded `songs.genre` ID3 tag, edited via `save_album_tags` (#962).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AlbumProfile {
    pub album_key: String,
    pub artist_key: Option<String>,
    pub description: Option<String>,
    pub website: Option<String>,
    pub links: Vec<AlbumLink>,
    /// Whether album details/links have already been automatically fetched (#1143).
    #[serde(default)]
    pub details_fetched: bool,
    /// Cached fanart.tv album cover filename in the covers dir (#1277). Shown
    /// only when the album has no embedded, local or iTunes cover.
    #[serde(default)]
    pub fetched_cover_filename: Option<String>,
    /// Cached fanart.tv disc art filename in the covers dir (#1277).
    #[serde(default)]
    pub fetched_disc_filename: Option<String>,
    /// Whether fanart.tv has been asked for this album's cover (#1277).
    #[serde(default)]
    pub cover_fetched: bool,
    /// Whether fanart.tv has been asked for this album's disc art (#1277).
    #[serde(default)]
    pub disc_fetched: bool,
}

/// Summary of a distinct language across library songs, with song and album counts.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct LanguageSummary {
    pub code: String,
    pub song_count: i64,
    pub album_count: i64,
}

/// A country with library songs by artists from it (#2135). `code` is the
/// uppercase ISO 3166-1 alpha-2 code stored on the artist profile.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CountrySummary {
    pub code: String,
    pub song_count: i64,
}

/// A Luminous-native song tag (#224), independent of the embedded
/// `songs.genre` column. `song_count` is the number of songs currently
/// carrying this tag, at any position.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub song_count: i64,
}

/// One spelling of an artist tag and how many artist profiles carry it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TagSpelling {
    pub name: String,
    pub artist_count: i64,
}

/// Artist-tag spellings that differ only in case, accents, spacing or
/// punctuation (#2096) — "Award-Winning" and "Award Winning". `spellings` is
/// ordered most-used first (ties alphabetical) and always has at least two
/// entries; `suggested` is the first, the spelling to merge the others into.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TagDuplicateGroup {
    pub suggested: String,
    pub spellings: Vec<TagSpelling>,
}

/// One child entry under a [`GenreGroup`]'s main tag.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TagCount {
    pub name: String,
    pub song_count: i64,
}

/// One node of the emergent tag-hierarchy graph: a tag that has appeared as a
/// song's *first* (position 0, "main category") tag on at least one song,
/// together with every tag seen as a subgenre of it across the library. A tag
/// can appear as a child under more than one `GenreGroup` if different songs
/// disagree about its main category — that disagreement is preserved rather
/// than resolved (see `tags::get_genre_graph`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct GenreGroup {
    pub main_tag: String,
    pub song_count: i64,
    pub children: Vec<TagCount>,
}

/// One sub-genre chip assigned under a [`TagGroup`] (#545) — persisted in
/// `tag_assignments`, independent of any single song's own genre-list order.
/// A tag that's also the name of some `tag_groups` row (i.e. used as a
/// top-level genre elsewhere in the library) can never appear here —
/// `TagManager::reconcile_hierarchy` strips that link on sight, since a
/// top-level genre can't meaningfully nest inside another one (or itself).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TagGroupChild {
    pub name: String,
    pub song_count: i64,
}

/// One primary-genre "card" in the persisted Genres curation hierarchy
/// (#545) — backed by `tag_groups`, distinct from the emergent, per-song-order
/// [`GenreGroup`] the Genre browse view derives on the fly.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TagGroup {
    pub name: String,
    pub color_index: i32,
    pub song_count: i64,
    pub children: Vec<TagGroupChild>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_artist_prefers_album_artist_then_first_artist() {
        assert_eq!(
            effective_artist_name(Some("  Various Artists "), Some("A; B")).as_deref(),
            Some("Various Artists")
        );
        assert_eq!(
            effective_artist_name(Some(" "), Some(" ; AC/DC; B")).as_deref(),
            Some("AC/DC")
        );
        assert_eq!(
            effective_artist_key(None, Some("Ólafur; B")).as_deref(),
            Some("ólafur")
        );
        assert_eq!(effective_artist_key(None, Some(" ; ")), None);
        assert_eq!(effective_artist_key(None, None), None);
    }

    #[test]
    fn sql_functions_apply_the_same_rule() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        register_sql_functions(&conn).unwrap();
        let (name, key, none): (String, String, Option<String>) = conn
            .query_row(
                "SELECT effective_artist_name(NULL, 'Ólafur; B'),
                        effective_artist_key('', 'Ólafur; B'),
                        effective_artist_key(NULL, NULL)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (name.as_str(), key.as_str(), none),
            ("Ólafur", "ólafur", None)
        );
    }

    #[test]
    fn loudness_settings_clamp_into_their_ranges() {
        let s = LoudnessSettings {
            enabled: true,
            target_lufs: -40.0,
            mode: LoudnessMode::Track,
            fallback_gain_db: -20.0,
        }
        .clamped();
        assert_eq!(s.target_lufs, TARGET_LUFS_RANGE.min);
        assert_eq!(s.fallback_gain_db, FALLBACK_GAIN_DB_RANGE.min);

        let s = LoudnessSettings {
            target_lufs: 3.0,
            fallback_gain_db: 6.0,
            ..s
        }
        .clamped();
        assert_eq!(s.target_lufs, TARGET_LUFS_RANGE.max);
        assert_eq!(s.fallback_gain_db, FALLBACK_GAIN_DB_RANGE.max);
    }

    #[test]
    fn fade_settings_clamp_into_their_ranges() {
        let s = FadeSettings {
            fade_pause_duration_ms: 60_000,
            crossfade_auto_duration_secs: 30.0,
            ..FadeSettings::default()
        }
        .clamped();
        assert_eq!(s.fade_pause_duration_ms, 1000);
        assert_eq!(s.crossfade_auto_duration_secs, 16.0);

        let s = FadeSettings {
            crossfade_auto_duration_secs: -2.0,
            ..s
        }
        .clamped();
        assert_eq!(s.crossfade_auto_duration_secs, 0.0);
    }

    #[test]
    fn in_range_settings_are_unchanged_by_clamping() {
        let fade = FadeSettings::default();
        assert_eq!(
            fade.clone().clamped().fade_pause_duration_ms,
            fade.fade_pause_duration_ms
        );
        let loudness = LoudnessSettings::default();
        assert_eq!(
            loudness.clamped().fallback_gain_db,
            loudness.fallback_gain_db
        );
    }

    #[test]
    fn nan_setting_falls_to_the_range_minimum() {
        assert_eq!(CROSSFADE_AUTO_DURATION_SECS_RANGE.clamp(f32::NAN), 0.0);
    }

    /// Defaults must sit inside the ranges the UI draws, or a fresh install
    /// would show a knob pinned past its end.
    #[test]
    fn defaults_are_inside_their_ranges() {
        let l = LoudnessSettings::default();
        let f = FadeSettings::default();
        for (v, r) in [
            (l.target_lufs, TARGET_LUFS_RANGE),
            (l.fallback_gain_db, FALLBACK_GAIN_DB_RANGE),
            (
                f.fade_pause_duration_ms as f32,
                FADE_PAUSE_DURATION_MS_RANGE,
            ),
            (
                f.crossfade_auto_duration_secs,
                CROSSFADE_AUTO_DURATION_SECS_RANGE,
            ),
        ] {
            assert!(r.min <= v && v <= r.max, "{v} outside {r:?}");
        }
    }

    /// Guards the wire format the frontend's `SongSource` TS union depends
    /// on (`src/lib/types/index.ts`) — `#[serde(rename_all = "snake_case")]`
    /// turns `WebDav` into `"web_dav"`, not `"webdav"` (#1131 follow-up: a
    /// frontend/backend literal mismatch here silently broke every
    /// `source === "webdav"` check).
    #[test]
    fn test_song_source_serializes_to_snake_case() {
        assert_eq!(
            serde_json::to_string(&SongSource::WebDav).unwrap(),
            "\"web_dav\""
        );
        assert_eq!(
            serde_json::to_string(&SongSource::LocalFile).unwrap(),
            "\"local_file\""
        );
        assert_eq!(
            serde_json::to_string(&SongSource::SomaFm).unwrap(),
            "\"soma_fm\""
        );
        assert_eq!(
            serde_json::to_string(&SongSource::Subsonic).unwrap(),
            "\"subsonic\""
        );
    }

    #[test]
    fn test_is_remote_covers_webdav_and_subsonic_only() {
        assert!(SongSource::WebDav.is_remote());
        assert!(SongSource::Subsonic.is_remote());
        for local in [SongSource::LocalFile, SongSource::Collection] {
            assert!(!local.is_remote());
        }
        // Radio/stream sources aren't synced library sources.
        assert!(!SongSource::Stream.is_remote());
        assert!(!SongSource::RadioBrowser.is_remote());
    }

    #[test]
    fn test_library_sources_include_subsonic_but_local_sources_do_not() {
        let lib: Vec<&str> = LIBRARY_SOURCES_SQL.split(", ").collect();
        let local: Vec<&str> = LOCAL_SOURCES_SQL.split(", ").collect();
        let subsonic = SongSource::SUBSONIC_ID.to_string();
        assert!(lib.contains(&subsonic.as_str()));
        assert!(!local.contains(&subsonic.as_str()));
    }

    #[test]
    fn test_opened_files_count_as_listened_but_not_library() {
        let opened = SongSource::OPENED_FILE_ID.to_string();
        let lib: Vec<&str> = LIBRARY_SOURCES_SQL.split(", ").collect();
        let local: Vec<&str> = LOCAL_SOURCES_SQL.split(", ").collect();
        let listened: Vec<&str> = LISTENED_SOURCES_SQL.split(", ").collect();
        let files: Vec<&str> = FILE_SOURCES_SQL.split(", ").collect();
        assert!(!lib.contains(&opened.as_str()));
        assert!(!local.contains(&opened.as_str()));
        assert!(listened.contains(&opened.as_str()));
        assert!(files.contains(&opened.as_str()));
        for id in &local {
            assert!(
                files.contains(id),
                "file sources must include local source {id}"
            );
        }
        for id in &lib {
            assert!(
                listened.contains(id),
                "listened sources must include library source {id}"
            );
        }
        assert_eq!(SongSource::from(12), SongSource::OpenedFile);
        assert!(!SongSource::OpenedFile.is_remote());
        assert_eq!(
            serde_json::to_string(&SongSource::OpenedFile).unwrap(),
            "\"opened_file\""
        );
    }

    #[test]
    fn test_song_where_helpers_format_variants_and_aliases() {
        let lib = &*LIBRARY_SOURCES_SQL;
        let local = &*LOCAL_SOURCES_SQL;

        assert_eq!(
            library_song_where(""),
            format!("source IN ({lib}) AND unavailable = 0")
        );
        assert_eq!(
            library_song_where("s"),
            format!("s.source IN ({lib}) AND s.unavailable = 0")
        );
        assert_eq!(
            library_song_where_for_sort(""),
            format!("+source IN ({lib}) AND unavailable = 0")
        );
        assert_eq!(
            library_song_where_for_sort("s"),
            format!("+s.source IN ({lib}) AND s.unavailable = 0")
        );
        assert_eq!(
            included_library_song_where("s"),
            format!("s.source IN ({lib}) AND s.unavailable = 0 AND s.not_included = 0")
        );
        assert_eq!(
            playable_library_song_where(""),
            format!("source IN ({lib}) AND unavailable = 0 AND not_included = 0 AND loved != -1")
        );
        assert_eq!(
            local_song_where(""),
            format!("source IN ({local}) AND unavailable = 0")
        );
        assert_eq!(
            included_local_song_where("s"),
            format!("s.source IN ({local}) AND s.unavailable = 0 AND s.not_included = 0")
        );
        assert_eq!(
            playable_local_song_where("s"),
            format!(
                "s.source IN ({local}) AND s.unavailable = 0 AND s.not_included = 0 AND s.loved != -1"
            )
        );
        assert_eq!(
            local_song_where_including_unavailable("s"),
            format!("s.source IN ({local})")
        );
    }

    #[test]
    fn test_parse_multi_value_splits_trims_and_dedupes() {
        assert_eq!(
            parse_multi_value("Rock; Jazz Fusion; Live"),
            vec!["Rock", "Jazz Fusion", "Live"]
        );
        // Whitespace-only separators still split; empties dropped.
        assert_eq!(parse_multi_value("Rock;;  Jazz "), vec!["Rock", "Jazz"]);
        // Case-insensitive dedup, first-seen casing wins.
        assert_eq!(parse_multi_value("Rock; rock; ROCK"), vec!["Rock"]);
        // A single value with no delimiter round-trips unchanged.
        assert_eq!(parse_multi_value("Metal"), vec!["Metal"]);
        assert_eq!(parse_multi_value(""), Vec::<String>::new());
        assert_eq!(parse_multi_value("   "), Vec::<String>::new());
    }

    #[test]
    fn test_parse_multi_value_does_not_split_on_slash() {
        // '/' is a real-world legacy multi-value join convention (TPE1,
        // Picard's ID3v2.3 fallback) but is deliberately *not* treated as a
        // splitting delimiter here, since it collides with band names that
        // legitimately contain a slash — "AC/DC" must survive intact rather
        // than becoming two artists, "AC" and "DC".
        assert_eq!(parse_multi_value("AC/DC"), vec!["AC/DC"]);
        // A real multi-value string still splits correctly on ';', with the
        // slash-containing value passing through as one of the items.
        assert_eq!(
            parse_multi_value("David Guetta; AC/DC"),
            vec!["David Guetta", "AC/DC"]
        );
    }

    #[test]
    fn test_join_multi_value() {
        assert_eq!(
            join_multi_value(&["Rock".to_string(), "Jazz Fusion".to_string()]),
            "Rock; Jazz Fusion"
        );
        assert_eq!(join_multi_value(&[]), "");
        assert_eq!(join_multi_value(&["Metal".to_string()]), "Metal");
    }

    #[test]
    fn test_multi_value_round_trips_through_join_and_parse() {
        let values = vec!["Rock".to_string(), "Jazz Fusion".to_string()];
        assert_eq!(parse_multi_value(&join_multi_value(&values)), values);
    }

    #[test]
    fn test_is_same_album_or_cue_sibling() {
        let s1 = Song {
            album: Some("The Dark Side of the Moon".to_string()),
            artist: Some("Pink Floyd".to_string()),
            ..Default::default()
        };

        let s2 = Song {
            album: Some("The Dark Side of the Moon".to_string()),
            artist: Some("Pink Floyd".to_string()),
            ..Default::default()
        };

        assert!(s1.is_same_album_or_cue_sibling(&s2));

        let s3 = Song {
            album: Some("Abbey Road".to_string()),
            artist: Some("The Beatles".to_string()),
            ..Default::default()
        };

        assert!(!s1.is_same_album_or_cue_sibling(&s3));
    }

    #[test]
    fn test_cue_sibling_match() {
        let s1 = Song {
            cue_path: Some("/music/album.cue".to_string()),
            ..Default::default()
        };

        let s2 = Song {
            cue_path: Some("/music/album.cue".to_string()),
            ..Default::default()
        };

        assert!(s1.is_same_album_or_cue_sibling(&s2));
    }

    // Regression test for a real bug: `#[serde(rename_all = "camelCase")]` on
    // the `PinnedItem` enum only renames the variant tag, not the fields
    // *inside* a struct variant — so `auto_playlist: AutoPlaylistItem` would
    // silently serialize its key as `"auto_playlist"` while the frontend
    // (types/index.ts) reads `item.autoPlaylist`, leaving it `undefined` and
    // crashing `PinnedRow.svelte` on the very first render.
    #[test]
    fn pinned_item_auto_playlist_serializes_with_camel_case_type_and_field() {
        let item = PinnedItem::AutoPlaylist {
            auto_playlist: AutoPlaylistItem {
                kind: "favourites".to_string(),
                selector: None,
                playlist_id: None,
                updated: None,
                track_count: 3,
            },
        };
        let value = serde_json::to_value(&item).unwrap();
        assert_eq!(value["type"], "auto_playlist");
        assert!(
            value.get("autoPlaylist").is_some(),
            "expected a camelCase \"autoPlaylist\" key, got: {value}"
        );
        assert_eq!(value["autoPlaylist"]["trackCount"], 3);
    }

    /// The settings UI reads these bounds over IPC; their JSON shape is a
    /// frontend contract, pinned here so moving the EQ's ranges into their own
    /// crate (#1554) can't change it.
    #[test]
    fn audio_setting_ranges_json_shape_is_pinned() {
        assert_eq!(
            serde_json::to_string(&AUDIO_SETTING_RANGES).unwrap(),
            concat!(
                r#"{"target_lufs":{"min":-23.0,"max":-9.0},"#,
                r#""fallback_gain_db":{"min":-12.0,"max":0.0},"#,
                r#""fade_pause_duration_ms":{"min":0.0,"max":1000.0},"#,
                r#""crossfade_auto_duration_secs":{"min":0.0,"max":16.0},"#,
                r#""eq":{"freq":{"min":20.0,"max":20000.0},"gain_db":{"min":-20.0,"max":20.0},"#,
                r#""q":{"min":0.1,"max":10.0},"preamp":{"min":-24.0,"max":12.0},"#,
                r#""max_bands":20,"min_bands":1}}"#,
            )
        );
    }

    #[test]
    fn playlist_classify_row_covers_all_kinds() {
        assert_eq!(
            Playlist::classify_row("Queue", false, false, None, false),
            PlaylistKind::Queue
        );
        assert_eq!(
            Playlist::classify_row("  queue ", false, true, None, false),
            PlaylistKind::Queue
        );
        assert_eq!(
            Playlist::classify_row("Queue", true, false, Some("genre:rock"), false),
            PlaylistKind::Smart
        );
        assert_eq!(
            Playlist::classify_row("Road Trip", false, false, None, false),
            PlaylistKind::Custom
        );
        assert_eq!(
            Playlist::classify_row("SomaFM", false, false, None, true),
            PlaylistKind::StationList
        );
        assert_eq!(
            Playlist::classify_row(
                "90s Rock",
                true,
                false,
                Some("genre:rock; year:1990..1999"),
                false
            ),
            PlaylistKind::Smart
        );
        assert_eq!(
            Playlist::classify_row("1980s", true, true, Some("decade:1980s"), false),
            PlaylistKind::SystemAuto
        );
        assert_eq!(
            Playlist::classify_row(
                "Jazz Stations",
                true,
                false,
                Some("radio:tag=jazz;order=Votes;limit=0"),
                false
            ),
            PlaylistKind::StationList
        );
        // Even if a system playlist happened to have a radio: prefix, is_system wins.
        assert_eq!(
            Playlist::classify_row("System", true, true, Some("radio:tag=jazz"), false),
            PlaylistKind::SystemAuto
        );
    }

    #[test]
    fn playlist_kind_serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&PlaylistKind::Queue).unwrap(),
            r#""queue""#
        );
        assert_eq!(
            serde_json::to_string(&PlaylistKind::Custom).unwrap(),
            r#""custom""#
        );
        assert_eq!(
            serde_json::to_string(&PlaylistKind::Smart).unwrap(),
            r#""smart""#
        );
        assert_eq!(
            serde_json::to_string(&PlaylistKind::SystemAuto).unwrap(),
            r#""system_auto""#
        );
        assert_eq!(
            serde_json::to_string(&PlaylistKind::StationList).unwrap(),
            r#""station_list""#
        );
    }

    #[test]
    fn live_stream_sources_sql_matches_is_live_stream() {
        let sql_ids: Vec<i32> = LIVE_STREAM_SOURCES_SQL
            .split(',')
            .map(|s| s.trim().parse::<i32>().unwrap())
            .collect();
        let expected_ids: Vec<i32> = LIVE_STREAM_SOURCES.iter().map(|s| *s as i32).collect();
        assert_eq!(sql_ids, expected_ids);
        assert!(SongSource::RadioBrowser.is_live_stream());
        assert!(SongSource::Stream.is_live_stream());
        assert!(!SongSource::LocalFile.is_live_stream());
        assert!(!SongSource::Subsonic.is_live_stream());
    }

    #[test]
    fn song_serializes_is_live_for_all_live_variants() {
        let radio_path = Song {
            source: SongSource::LocalFile,
            filetype: FileType::Unknown,
            path: Some("radio://station-123".into()),
            ..Default::default()
        }
        .with_derived_fields();
        assert_eq!(serde_json::to_value(&radio_path).unwrap()["isLive"], true);

        let stream_source_http = Song {
            source: SongSource::Stream,
            filetype: FileType::Mp3,
            path: Some("https://icecast.example.com/live.mp3".into()),
            ..Default::default()
        }
        .with_derived_fields();
        assert_eq!(
            serde_json::to_value(&stream_source_http).unwrap()["isLive"],
            true
        );

        let stream_filetype = Song {
            source: SongSource::LocalFile,
            filetype: FileType::Stream,
            path: Some("https://icecast.example.com/aac".into()),
            ..Default::default()
        }
        .with_derived_fields();
        assert_eq!(
            serde_json::to_value(&stream_filetype).unwrap()["isLive"],
            true
        );

        let local_mp3 = Song {
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            path: Some("/music/track.mp3".into()),
            ..Default::default()
        }
        .with_derived_fields();
        assert_eq!(serde_json::to_value(&local_mp3).unwrap()["isLive"], false);
    }

    #[test]
    fn export_ts_bindings() {
        use ts_rs::TS;
        let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("src")
            .join("lib")
            .join("types")
            .join("generated");
        let cfg = ts_rs::Config::default().with_out_dir(&out_dir);
        SongSource::export_all(&cfg).expect("export SongSource");
        FileType::export_all(&cfg).expect("export FileType");
        PlayState::export_all(&cfg).expect("export PlayState");
        Song::export_all(&cfg).expect("export Song");
        PlaybackState::export_all(&cfg).expect("export PlaybackState");

        // `PlaybackState` references hand-written types in `../index` via `#[ts(type = "...")]`.
        // Prepend their type-only import so the generated file type-checks standalone.
        let playback_path = out_dir.join("PlaybackState.ts");
        let content = std::fs::read_to_string(&playback_path).expect("read PlaybackState.ts");
        let import_line = "import type { LoudnessGainSource, RepeatMode, ShuffleMode, StationNowPlaying, VolumeSafety } from \"../index\";\n";
        if !content.contains(import_line) {
            let mut lines = content.splitn(2, '\n');
            let header = lines.next().unwrap_or_default();
            let rest = lines.next().unwrap_or_default();
            let updated = format!("{header}\n{import_line}{rest}");
            std::fs::write(&playback_path, updated).expect("write PlaybackState.ts");
        }
    }

    #[test]
    fn title_or_file_name_falls_back_for_files_on_disk_only() {
        let song = |title: Option<&str>, path: &str| Song {
            title: title.map(str::to_string),
            path: Some(path.to_string()),
            ..Default::default()
        };
        assert_eq!(
            song(Some("Tagged"), "/m/a.wav").title_or_file_name(),
            Some("Tagged")
        );
        assert_eq!(
            song(Some("  "), "/m/001-Original Sin.wav").title_or_file_name(),
            Some("001-Original Sin")
        );
        assert_eq!(
            song(None, "https://radio.example.com/live.mp3").title_or_file_name(),
            None
        );
    }
}
