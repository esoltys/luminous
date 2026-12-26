use crate::clock::{DeviceId, Hlc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

/// Current operation schema version understood by this build of `luminous-sync`.
///
/// Version 2 means "carries a `min_writer_version` stamp" and is written only
/// for stamped data (see [`wire_schema_version`]). Builds that know only
/// version 1 refuse version 2, so they leave stamped data alone instead of
/// ignoring the stamp and misapplying it.
pub const CURRENT_SCHEMA_VERSION: u32 = 2;

/// The schema version to write for data stamped `min_writer_version`: the
/// lowest one whose readers handle it correctly.
pub(crate) fn wire_schema_version(min_writer_version: DbVersion) -> u32 {
    if min_writer_version == 0 {
        1
    } else {
        2
    }
}

/// A database schema version, as numbered by the app's migrations. Not to be
/// confused with [`CURRENT_SCHEMA_VERSION`], which versions the sync format.
pub type DbVersion = u32;

pub(crate) fn is_unstamped(min_writer_version: &DbVersion) -> bool {
    *min_writer_version == 0
}

/// Globally unique identifier for a single sync operation (used for idempotent deduplication).
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct OpId(pub String);

impl OpId {
    /// Creates an [`OpId`] from a string.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Generates a fresh random UUID v4 [`OpId`].
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// Returns the underlying string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OpId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Stable cross-machine song key (`aud:<sha256>` or `tag:<sha256>`).
pub type SyncKey = String;

const STATION_KEY_PREFIX: &str = "radio:";

/// The [`PlaylistSnapshot::song_keys`] entry for a radio station rather than a
/// song.
pub fn station_key(station_id: &str) -> SyncKey {
    format!("{STATION_KEY_PREFIX}{station_id}")
}

/// The station id of a [`PlaylistSnapshot::song_keys`] entry made by
/// [`station_key`]; `None` for a song.
pub fn station_key_id(key: &str) -> Option<&str> {
    key.strip_prefix(STATION_KEY_PREFIX)
}

/// Snapshot of a regular (manual) playlist for LWW per-playlist sync in v1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistSnapshot {
    pub name: String,
    pub description: Option<String>,
    /// Entries in playlist order: song sync keys and [`station_key`] entries.
    pub song_keys: Vec<SyncKey>,
    pub is_pinned: bool,
    pub custom_cover_hash: Option<String>,
    /// The playlist's spec (`radio:manual` for a station list).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    /// Data for the station entries of `song_keys`, by station id, so a PC
    /// without a station can recreate it. `None` means the writer predates
    /// station sync, so neither this nor `spec` says anything about the
    /// playlist and a reader must keep the stations it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stations: Option<BTreeMap<String, RadioStationSnapshot>>,
}

/// Snapshot of a smart playlist definition for LWW per-playlist sync in v1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartPlaylistSnapshot {
    pub name: String,
    pub rules_json: String,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_cover_hash: Option<String>,
}

/// Fields of an artist profile synced individually via LWW.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtistProfileField {
    Bio,
    Country,
    MusicBrainzId,
    CustomCoverHash,
}

/// Fields of an album profile synced individually via LWW.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlbumProfileField {
    Notes,
    MusicBrainzId,
    CustomCoverHash,
}

/// Snapshot of a user-defined equalizer preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqPresetSnapshot {
    pub name: String,
    pub mode: String,
    pub bands_json: String,
    pub preamp_db: f32,
}

/// Snapshot of a saved radio station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadioStationSnapshot {
    pub name: String,
    pub stream_url: String,
    pub homepage: Option<String>,
    pub favicon: Option<String>,
    pub country: Option<String>,
    pub tags: Vec<String>,
    pub custom_cover_hash: Option<String>,
    /// The directory's codec label (`"MP3"`, `"OGG,OPUS"`), so a PC whose
    /// directory mirror lacks the station can still judge it playable.
    /// `None` when unknown: a custom station, or a writer that predates these
    /// fields (#3286).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// Whether the directory lists the station as HLS; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hls: Option<bool>,
    /// The directory's comma-separated language list; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Snapshot of a user-created custom theme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSnapshot {
    pub id: String,
    pub name: String,
    pub colors: std::collections::BTreeMap<String, String>,
    #[serde(default, rename = "isCustom", skip_serializing_if = "Option::is_none")]
    pub is_custom: Option<bool>,
}

/// Snapshot of EBU R128 loudness normalization settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoudnessSettingsSnapshot {
    pub enabled: bool,
    pub target_lufs: f32,
    pub mode: String,
    pub fallback_gain_db: f32,
}

/// Appearance metadata shared by synced music sources (matches watched folder badges).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAppearance {
    pub nickname: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
}

/// Non-secret definition of a music source synced between PCs.
///
/// Passwords and auth tokens are intentionally absent from this type so they
/// can never enter the sync log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MusicSourceSnapshot {
    WebDav {
        name: String,
        url: String,
        username: Option<String>,
        remote_path: String,
        #[serde(default)]
        appearance: SourceAppearance,
    },
    Subsonic {
        name: String,
        url: String,
        username: String,
        auth_mode: String,
        #[serde(default)]
        appearance: SourceAppearance,
    },
    OneDrive {
        /// Always lowercase hex (canonical drive id).
        drive_id: String,
        item_id: String,
        name: String,
        path: String,
        #[serde(default)]
        appearance: SourceAppearance,
    },
    LocalFolder {
        path: String,
        origin_device_name: Option<String>,
        #[serde(default)]
        appearance: SourceAppearance,
    },
}

/// Canonical sync key for a WebDAV server (`webdav:<trimmed-url>|<trimmed-path>`).
pub fn webdav_source_key(url: &str, remote_path: &str) -> String {
    let norm_url = url.trim().trim_end_matches('/').to_ascii_lowercase();
    let norm_path = if remote_path.trim().is_empty() {
        "/"
    } else {
        remote_path.trim()
    };
    format!("webdav:{norm_url}|{norm_path}")
}

/// Canonical sync key for a Subsonic server (`subsonic:<trimmed-url>|<username>`).
pub fn subsonic_source_key(url: &str, username: &str) -> String {
    let norm_url = url.trim().trim_end_matches('/').to_ascii_lowercase();
    format!("subsonic:{norm_url}|{}", username.trim())
}

/// Canonical sync key for a OneDrive source folder (`onedrive:<lowercase-drive-id>/<item-id>`).
///
/// Only the drive id is lowercased; Graph item ids are case-sensitive.
pub fn onedrive_source_key(drive_id: &str, item_id: &str) -> String {
    format!(
        "onedrive:{}/{}",
        drive_id.trim().to_ascii_lowercase(),
        item_id.trim()
    )
}

/// Canonical sync key for a local watched folder suggestion (`local:<device-id>:<path>`).
pub fn local_folder_source_key(device_id: &str, path: &str) -> String {
    format!("local:{}:{}", device_id.trim(), path.trim())
}

/// A domain-level change produced locally (passed to `SyncEngine::record`) or
/// emitted from `merge` for the app edge to apply to SQLite.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LocalChange {
    /// Set or clear a song's rating (e.g., 1..=5 or half-stars scaled).
    SetSongRating {
        sync_key: SyncKey,
        rating: Option<u8>,
    },
    /// Set or clear an album's rating.
    SetAlbumRating {
        album_key: String,
        rating: Option<u8>,
    },
    /// Record one or more plays for a song on the local device.
    AddPlays { sync_key: SyncKey, delta: u64 },
    /// Apply the merged total play count for a song across all devices.
    SetTotalPlayCount { sync_key: SyncKey, total_plays: u64 },
    /// Record one or more skips for a song on the local device.
    AddSkips { sync_key: SyncKey, delta: u64 },
    /// Apply the merged total skip count for a song across all devices.
    SetTotalSkipCount { sync_key: SyncKey, total_skips: u64 },
    /// Update the last-played timestamp (epoch milliseconds) for a song.
    SetLastPlayed {
        sync_key: SyncKey,
        played_at_ms: u64,
    },
    /// Append a play history entry (never scrobbled when applied remotely).
    AddPlayHistory {
        sync_key: SyncKey,
        played_at_ms: u64,
        duration_played_ms: Option<u64>,
    },
    /// Create or update a regular playlist.
    PutPlaylist {
        playlist_id: String,
        snapshot: PlaylistSnapshot,
    },
    /// Delete a regular playlist.
    DeletePlaylist { playlist_id: String },
    /// Create or update a smart playlist definition.
    PutSmartPlaylist {
        playlist_id: String,
        snapshot: SmartPlaylistSnapshot,
    },
    /// Delete a smart playlist definition.
    DeleteSmartPlaylist { playlist_id: String },
    /// Add or remove a user tag on a song.
    SetSongTag {
        sync_key: SyncKey,
        tag: String,
        present: bool,
    },
    /// Add or remove a tag on an artist.
    SetArtistTag {
        artist_key: String,
        tag: String,
        present: bool,
    },
    /// Set or clear a single field on an artist profile.
    SetArtistProfileField {
        artist_key: String,
        field: ArtistProfileField,
        value: Option<String>,
    },
    /// Set or clear a single field on an album profile.
    SetAlbumProfileField {
        album_key: String,
        field: AlbumProfileField,
        value: Option<String>,
    },
    /// Pin or unpin an item (`kind`: `"song"`, `"album"`, `"artist"`, `"playlist"`, etc.).
    SetPinnedItem {
        kind: String,
        item_key: String,
        pinned: bool,
    },
    /// Set the full ordered list of pinned Home items as `(kind, item_key)` pairs.
    SetPinnedOrder { order: Vec<(String, String)> },
    /// Create, update, or delete (`theme: None`) a user-created custom theme.
    SetCustomTheme {
        theme_id: String,
        theme: Option<ThemeSnapshot>,
    },
    /// Set EBU R128 loudness normalization settings.
    SetLoudnessSettings { settings: LoudnessSettingsSnapshot },
    /// Create, update, or delete (`preset: None`) a user EQ preset.
    SetEqPreset {
        preset_id: String,
        preset: Option<EqPresetSnapshot>,
    },
    /// Save or remove (`station: None`) a radio station.
    SetRadioStation {
        station_uuid: String,
        station: Option<RadioStationSnapshot>,
    },
    /// Add, update, or remove (`source: None`) a synced music source.
    ///
    /// Applying a `LocalFolder` never adds or scans a directory; it is recorded
    /// only as a dismissible suggestion. Removing a `LocalFolder` only removes
    /// the suggestion and never removes a directory already watched locally.
    SetMusicSource {
        source_key: String,
        source: Option<MusicSourceSnapshot>,
    },
    /// Set the lyric timing offset (in milliseconds) for a song.
    SetLyricOffset { sync_key: SyncKey, offset_ms: i64 },
    /// Exclude or include a song in listening statistics.
    SetStatsExclusion { sync_key: SyncKey, excluded: bool },
    /// Dismiss or restore a Discover / Fresh Releases item.
    SetDismissal {
        dismissal_key: String,
        dismissed: bool,
    },
    /// Set an allowlisted application setting.
    SetSetting {
        key: String,
        value: serde_json::Value,
    },
}

/// Versioned wire payload of a [`SyncOp`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SyncPayload {
    SetSongRating {
        sync_key: SyncKey,
        rating: Option<u8>,
    },
    SetAlbumRating {
        album_key: String,
        rating: Option<u8>,
    },
    AddPlays {
        sync_key: SyncKey,
        delta: u64,
    },
    AddSkips {
        sync_key: SyncKey,
        delta: u64,
    },
    SetLastPlayed {
        sync_key: SyncKey,
        played_at_ms: u64,
    },
    AddPlayHistory {
        sync_key: SyncKey,
        played_at_ms: u64,
        duration_played_ms: Option<u64>,
    },
    PutPlaylist {
        playlist_id: String,
        snapshot: PlaylistSnapshot,
    },
    DeletePlaylist {
        playlist_id: String,
    },
    PutSmartPlaylist {
        playlist_id: String,
        snapshot: SmartPlaylistSnapshot,
    },
    DeleteSmartPlaylist {
        playlist_id: String,
    },
    SetSongTag {
        sync_key: SyncKey,
        tag: String,
        present: bool,
    },
    SetArtistTag {
        artist_key: String,
        tag: String,
        present: bool,
    },
    SetArtistProfileField {
        artist_key: String,
        field: ArtistProfileField,
        value: Option<String>,
    },
    SetAlbumProfileField {
        album_key: String,
        field: AlbumProfileField,
        value: Option<String>,
    },
    SetPinnedItem {
        kind: String,
        item_key: String,
        pinned: bool,
    },
    SetPinnedOrder {
        order: Vec<(String, String)>,
    },
    SetCustomTheme {
        theme_id: String,
        theme: Option<ThemeSnapshot>,
    },
    SetLoudnessSettings {
        settings: LoudnessSettingsSnapshot,
    },
    SetEqPreset {
        preset_id: String,
        preset: Option<EqPresetSnapshot>,
    },
    SetRadioStation {
        station_uuid: String,
        station: Option<RadioStationSnapshot>,
    },
    SetMusicSource {
        source_key: String,
        source: Option<MusicSourceSnapshot>,
    },
    SetLyricOffset {
        sync_key: SyncKey,
        offset_ms: i64,
    },
    SetStatsExclusion {
        sync_key: SyncKey,
        excluded: bool,
    },
    SetDismissal {
        dismissal_key: String,
        dismissed: bool,
    },
    SetSetting {
        key: String,
        value: serde_json::Value,
    },
    /// The original JSON of an operation not interpreted yet: from a newer
    /// schema version, of an unknown kind, or stamped with a
    /// `min_writer_version`. Interpreting drops fields this build does not know,
    /// so it waits until [`SyncOp::payload_for`] can tell that is safe.
    #[serde(skip)]
    Uninterpreted {
        schema_version: u32,
        raw: serde_json::Value,
    },
}

impl SyncPayload {
    /// Converts a [`LocalChange`] produced by the app into a [`SyncPayload`].
    ///
    /// Returns `None` for merge-output-only variants (`SetTotalPlayCount`, `SetTotalSkipCount`).
    pub fn from_local_change(change: &LocalChange) -> Option<Self> {
        Some(match change {
            LocalChange::SetSongRating { sync_key, rating } => Self::SetSongRating {
                sync_key: sync_key.clone(),
                rating: *rating,
            },
            LocalChange::SetAlbumRating { album_key, rating } => Self::SetAlbumRating {
                album_key: album_key.clone(),
                rating: *rating,
            },
            LocalChange::AddPlays { sync_key, delta } => Self::AddPlays {
                sync_key: sync_key.clone(),
                delta: *delta,
            },
            LocalChange::AddSkips { sync_key, delta } => Self::AddSkips {
                sync_key: sync_key.clone(),
                delta: *delta,
            },
            LocalChange::SetLastPlayed {
                sync_key,
                played_at_ms,
            } => Self::SetLastPlayed {
                sync_key: sync_key.clone(),
                played_at_ms: *played_at_ms,
            },
            LocalChange::AddPlayHistory {
                sync_key,
                played_at_ms,
                duration_played_ms,
            } => Self::AddPlayHistory {
                sync_key: sync_key.clone(),
                played_at_ms: *played_at_ms,
                duration_played_ms: *duration_played_ms,
            },
            LocalChange::PutPlaylist {
                playlist_id,
                snapshot,
            } => Self::PutPlaylist {
                playlist_id: playlist_id.clone(),
                snapshot: snapshot.clone(),
            },
            LocalChange::DeletePlaylist { playlist_id } => Self::DeletePlaylist {
                playlist_id: playlist_id.clone(),
            },
            LocalChange::PutSmartPlaylist {
                playlist_id,
                snapshot,
            } => Self::PutSmartPlaylist {
                playlist_id: playlist_id.clone(),
                snapshot: snapshot.clone(),
            },
            LocalChange::DeleteSmartPlaylist { playlist_id } => Self::DeleteSmartPlaylist {
                playlist_id: playlist_id.clone(),
            },
            LocalChange::SetSongTag {
                sync_key,
                tag,
                present,
            } => Self::SetSongTag {
                sync_key: sync_key.clone(),
                tag: tag.clone(),
                present: *present,
            },
            LocalChange::SetArtistTag {
                artist_key,
                tag,
                present,
            } => Self::SetArtistTag {
                artist_key: artist_key.clone(),
                tag: tag.clone(),
                present: *present,
            },
            LocalChange::SetArtistProfileField {
                artist_key,
                field,
                value,
            } => Self::SetArtistProfileField {
                artist_key: artist_key.clone(),
                field: field.clone(),
                value: value.clone(),
            },
            LocalChange::SetAlbumProfileField {
                album_key,
                field,
                value,
            } => Self::SetAlbumProfileField {
                album_key: album_key.clone(),
                field: field.clone(),
                value: value.clone(),
            },
            LocalChange::SetPinnedItem {
                kind,
                item_key,
                pinned,
            } => Self::SetPinnedItem {
                kind: kind.clone(),
                item_key: item_key.clone(),
                pinned: *pinned,
            },
            LocalChange::SetPinnedOrder { order } => Self::SetPinnedOrder {
                order: order.clone(),
            },
            LocalChange::SetCustomTheme { theme_id, theme } => Self::SetCustomTheme {
                theme_id: theme_id.clone(),
                theme: theme.clone(),
            },
            LocalChange::SetLoudnessSettings { settings } => Self::SetLoudnessSettings {
                settings: settings.clone(),
            },
            LocalChange::SetEqPreset { preset_id, preset } => Self::SetEqPreset {
                preset_id: preset_id.clone(),
                preset: preset.clone(),
            },
            LocalChange::SetRadioStation {
                station_uuid,
                station,
            } => Self::SetRadioStation {
                station_uuid: station_uuid.clone(),
                station: station.clone(),
            },
            LocalChange::SetMusicSource { source_key, source } => Self::SetMusicSource {
                source_key: source_key.clone(),
                source: source.clone(),
            },
            LocalChange::SetLyricOffset {
                sync_key,
                offset_ms,
            } => Self::SetLyricOffset {
                sync_key: sync_key.clone(),
                offset_ms: *offset_ms,
            },
            LocalChange::SetStatsExclusion { sync_key, excluded } => Self::SetStatsExclusion {
                sync_key: sync_key.clone(),
                excluded: *excluded,
            },
            LocalChange::SetDismissal {
                dismissal_key,
                dismissed,
            } => Self::SetDismissal {
                dismissal_key: dismissal_key.clone(),
                dismissed: *dismissed,
            },
            LocalChange::SetSetting { key, value } => Self::SetSetting {
                key: key.clone(),
                value: value.clone(),
            },
            LocalChange::SetTotalPlayCount { .. } | LocalChange::SetTotalSkipCount { .. } => {
                return None;
            }
        })
    }
}

/// A single versioned, causally ordered sync operation.
///
/// Read `payload` through [`Self::payload_for`] for any op that came from
/// another device.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncOp {
    pub op_id: OpId,
    pub schema_version: u32,
    /// The oldest database version that may apply this op: the emitting
    /// database's own writer floor when the change was made. 0 means any.
    pub min_writer_version: DbVersion,
    pub device_id: DeviceId,
    pub hlc: Hlc,
    pub payload: SyncPayload,
}

impl SyncOp {
    /// Creates a new [`SyncOp`] that any build may apply.
    pub fn new(op_id: OpId, device_id: DeviceId, hlc: Hlc, payload: SyncPayload) -> Self {
        let schema_version = match &payload {
            SyncPayload::Uninterpreted { schema_version, .. } => *schema_version,
            _ => wire_schema_version(0),
        };
        Self {
            op_id,
            schema_version,
            min_writer_version: 0,
            device_id,
            hlc,
            payload,
        }
    }

    /// Stamps the op with the emitting database's writer floor (0 for none).
    pub fn with_min_writer_version(mut self, min_writer_version: DbVersion) -> Self {
        self.min_writer_version = min_writer_version;
        self.schema_version = self
            .schema_version
            .max(wire_schema_version(min_writer_version));
        self
    }

    /// Whether only a newer build than `build` may apply this op.
    pub fn needs_newer_build(&self, build: DbVersion) -> bool {
        self.schema_version > CURRENT_SCHEMA_VERSION || self.min_writer_version > build
    }

    /// The payload, if a build whose database version is `build` may apply it.
    /// `None` means the op must be kept as it is for a later build.
    pub fn payload_for(&self, build: DbVersion) -> Option<Cow<'_, SyncPayload>> {
        if self.needs_newer_build(build) {
            return None;
        }
        match &self.payload {
            SyncPayload::Uninterpreted { raw, .. } => {
                SyncPayload::deserialize(raw).ok().map(Cow::Owned)
            }
            known => Some(Cow::Borrowed(known)),
        }
    }

    /// The op with its payload interpreted, if `build` may apply it; otherwise
    /// unchanged.
    pub fn interpreted_for(mut self, build: DbVersion) -> Self {
        if let Some(payload) = self.payload_for(build).map(Cow::into_owned) {
            self.payload = payload;
        }
        self
    }
}

#[derive(Serialize, Deserialize)]
struct SyncOpWire {
    op_id: OpId,
    schema_version: u32,
    #[serde(default, skip_serializing_if = "is_unstamped")]
    min_writer_version: DbVersion,
    device_id: DeviceId,
    hlc: Hlc,
    payload: serde_json::Value,
}

impl Serialize for SyncOp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let payload_value = match &self.payload {
            SyncPayload::Uninterpreted { raw, .. } => raw.clone(),
            other => serde_json::to_value(other).map_err(serde::ser::Error::custom)?,
        };
        let wire = SyncOpWire {
            op_id: self.op_id.clone(),
            schema_version: self.schema_version,
            min_writer_version: self.min_writer_version,
            device_id: self.device_id.clone(),
            hlc: self.hlc.clone(),
            payload: payload_value,
        };
        wire.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SyncOp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = SyncOpWire::deserialize(deserializer)?;
        let interpreted =
            if wire.schema_version > CURRENT_SCHEMA_VERSION || wire.min_writer_version > 0 {
                None
            } else {
                SyncPayload::deserialize(&wire.payload).ok()
            };
        let payload = interpreted.unwrap_or(SyncPayload::Uninterpreted {
            schema_version: wire.schema_version,
            raw: wire.payload,
        });
        Ok(Self {
            op_id: wire.op_id,
            schema_version: wire.schema_version,
            min_writer_version: wire.min_writer_version,
            device_id: wire.device_id,
            hlc: wire.hlc,
            payload,
        })
    }
}

impl LocalChange {
    /// The hashes of the custom covers this change binds.
    pub fn referenced_cover_hashes(&self) -> Vec<&str> {
        let hashes: Vec<Option<&String>> = match self {
            Self::PutPlaylist { snapshot, .. } => std::iter::once(&snapshot.custom_cover_hash)
                .chain(
                    snapshot
                        .stations
                        .iter()
                        .flatten()
                        .map(|(_, station)| &station.custom_cover_hash),
                )
                .map(Option::as_ref)
                .collect(),
            Self::PutSmartPlaylist { snapshot, .. } => vec![snapshot.custom_cover_hash.as_ref()],
            Self::SetRadioStation {
                station: Some(station),
                ..
            } => vec![station.custom_cover_hash.as_ref()],
            Self::SetArtistProfileField {
                field: ArtistProfileField::CustomCoverHash,
                value,
                ..
            }
            | Self::SetAlbumProfileField {
                field: AlbumProfileField::CustomCoverHash,
                value,
                ..
            } => vec![value.as_ref()],
            _ => Vec::new(),
        };
        hashes.into_iter().flatten().map(String::as_str).collect()
    }

    /// What this change binds a cover to, for changes that can bind one.
    pub(crate) fn cover_target(&self) -> Option<(u8, &str)> {
        match self {
            Self::PutPlaylist { playlist_id, .. } | Self::PutSmartPlaylist { playlist_id, .. } => {
                Some((0, playlist_id))
            }
            Self::SetRadioStation { station_uuid, .. } => Some((1, station_uuid)),
            Self::SetArtistProfileField {
                artist_key,
                field: ArtistProfileField::CustomCoverHash,
                ..
            } => Some((2, artist_key)),
            Self::SetAlbumProfileField {
                album_key,
                field: AlbumProfileField::CustomCoverHash,
                ..
            } => Some((3, album_key)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_future_schema_version_round_trips_without_error() {
        let raw_json = r#"{
            "op_id": "op-future-1",
            "schema_version": 99,
            "device_id": "dev-future",
            "hlc": { "wall_ms": 12345, "counter": 0, "device_id": "dev-future" },
            "payload": { "op": "quantum_mood_ring", "color": "indigo" }
        }"#;

        let op: SyncOp = serde_json::from_str(raw_json).expect("future op must deserialize");
        assert_eq!(op.schema_version, 99);
        assert!(matches!(
            op.payload,
            SyncPayload::Uninterpreted {
                schema_version: 99,
                ..
            }
        ));

        let reserialized = serde_json::to_value(&op).expect("re-serialize unknown op");
        assert_eq!(reserialized["payload"]["op"], "quantum_mood_ring");
        assert_eq!(reserialized["payload"]["color"], "indigo");
    }

    fn rating_op() -> SyncOp {
        SyncOp::new(
            OpId::new("op-1"),
            DeviceId::new("dev-1"),
            Hlc::new(100, 0, DeviceId::new("dev-1")),
            SyncPayload::SetSongRating {
                sync_key: "aud:1".into(),
                rating: Some(8),
            },
        )
    }

    #[test]
    fn an_unstamped_op_is_written_exactly_as_released_builds_expect() {
        let json = serde_json::to_value(rating_op()).unwrap();
        assert_eq!(json["schema_version"], 1);
        assert!(json.get("min_writer_version").is_none());

        let decoded: SyncOp = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, rating_op(), "a missing field means unrestricted");
        assert!(!decoded.needs_newer_build(0));
    }

    #[test]
    fn a_stamped_op_is_refused_by_released_builds_and_readable_from_its_stamp_on() {
        let op = rating_op().with_min_writer_version(130);
        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json["schema_version"], 2, "released builds refuse 2");
        assert_eq!(json["min_writer_version"], 130);

        let decoded: SyncOp = serde_json::from_value(json).unwrap();
        assert_eq!(decoded.payload_for(129), None);
        assert_eq!(decoded.payload_for(130).unwrap().as_ref(), &op.payload);
        assert_eq!(decoded.payload_for(131).unwrap().as_ref(), &op.payload);
    }

    #[test]
    fn a_stamped_op_keeps_fields_this_build_does_not_know() {
        let mut json = serde_json::to_value(rating_op().with_min_writer_version(130)).unwrap();
        json["payload"]["half_steps"] = serde_json::json!(17);

        let held: SyncOp = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&held).unwrap(), json);
    }

    #[test]
    fn music_source_snapshot_round_trips_and_contains_no_password_field() {
        let cases = vec![
            MusicSourceSnapshot::WebDav {
                name: "Home NAS".into(),
                url: "https://nas.example.com/music".into(),
                username: Some("alice".into()),
                remote_path: "/flac".into(),
                appearance: SourceAppearance {
                    nickname: Some("NAS".into()),
                    icon: Some("cloud".into()),
                    color: Some("#3366ff".into()),
                },
            },
            MusicSourceSnapshot::Subsonic {
                name: "Navidrome".into(),
                url: "https://nd.example.com".into(),
                username: "alice".into(),
                auth_mode: "token".into(),
                appearance: SourceAppearance::default(),
            },
            MusicSourceSnapshot::OneDrive {
                drive_id: "751d3edcabf3cc34".into(),
                item_id: "751D3EDCABF3CC34!sf4e67ceaa87947b5952e63d6989cc7fe".into(),
                name: "BandCamp".into(),
                path: "/Music/BandCamp".into(),
                appearance: SourceAppearance::default(),
            },
            MusicSourceSnapshot::LocalFolder {
                path: "C:\\Users\\alice\\Music".into(),
                origin_device_name: Some("Desktop".into()),
                appearance: SourceAppearance::default(),
            },
        ];

        for source in cases {
            let op = SyncOp::new(
                OpId::new("op-src"),
                DeviceId::new("dev-1"),
                Hlc::new(100, 0, DeviceId::new("dev-1")),
                SyncPayload::SetMusicSource {
                    source_key: "test".into(),
                    source: Some(source.clone()),
                },
            );
            let json = serde_json::to_string(&op).expect("serialize");
            assert!(
                !json.contains("password") && !json.contains("token_secret"),
                "music source payload must not carry credentials: {json}"
            );
            let decoded: SyncOp = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(
                decoded.payload,
                SyncPayload::SetMusicSource {
                    source_key: "test".into(),
                    source: Some(source),
                }
            );
        }
    }

    #[test]
    fn source_key_helpers_normalize_consistently() {
        assert_eq!(
            webdav_source_key("HTTPS://NAS.Example.com/music/", "/flac"),
            webdav_source_key("https://nas.example.com/music", "/flac")
        );
        assert_eq!(
            subsonic_source_key("HTTPS://ND.Example.com/", "alice"),
            subsonic_source_key("https://nd.example.com", "alice")
        );
        assert_eq!(
            onedrive_source_key("751D3EDCABF3CC34", "ABC!123"),
            "onedrive:751d3edcabf3cc34/ABC!123"
        );
        assert_eq!(
            local_folder_source_key("dev-1", "/home/alice/Music"),
            "local:dev-1:/home/alice/Music"
        );
    }

    #[test]
    fn radio_station_snapshot_playback_fields_are_optional_on_the_wire() {
        // A writer that predates the fields (#3286) sends none of them.
        let old: RadioStationSnapshot = serde_json::from_value(serde_json::json!({
            "name": "KEXP",
            "stream_url": "https://example.org/stream",
            "homepage": null,
            "favicon": null,
            "country": "US",
            "tags": ["indie"],
            "custom_cover_hash": null
        }))
        .unwrap();
        assert_eq!((old.codec, old.hls, old.language), (None, None, None));

        let json = serde_json::to_value(&old).unwrap();
        for field in ["codec", "hls", "language"] {
            assert!(json.get(field).is_none(), "an unknown {field} is omitted");
        }

        let known = RadioStationSnapshot {
            codec: Some("AAC".into()),
            hls: Some(true),
            language: Some("english,french".into()),
            ..old
        };
        let decoded: RadioStationSnapshot =
            serde_json::from_value(serde_json::to_value(&known).unwrap()).unwrap();
        assert_eq!(decoded, known);
    }
}
