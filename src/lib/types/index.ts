// Frontend TypeScript types matching Rust models in models.rs

import { isWindows } from "../platform";
import type { FileType } from "./generated/FileType";
import type { PlaybackState } from "./generated/PlaybackState";
import type { PlayState } from "./generated/PlayState";
import type { Song } from "./generated/Song";
import type { SongSource } from "./generated/SongSource";

export type { FileType, PlaybackState, PlayState, Song, SongSource };

/** Whether `song` is an unbounded live stream (internet radio, #2002, #2320).
 *  Authoritatively computed by the backend and serialized as `Song.isLive`. */
export function isLiveSong(song: { isLive?: boolean } | null | undefined): boolean {
  return song?.isLive === true;
}

export function isLosslessFileType(filetype: FileType): boolean {
  return (
    filetype === "FLAC" ||
    filetype === "OGG_FLAC" ||
    filetype === "ALAC" ||
    filetype === "AIFF" ||
    filetype === "WAV" ||
    filetype === "WAV_PACK" ||
    filetype === "TRUE_AUDIO" ||
    filetype === "APE" ||
    filetype === "DSF" ||
    filetype === "DSDIFF"
  );
}

/** Whether `song` is a local lossless file eligible for provenance verification. */
export function isLocalSong(song: { source?: SongSource }): boolean {
  return !song.source || song.source === "local_file" || song.source === "collection";
}

export function isLocalLosslessSong(song: { filetype: FileType; source: SongSource }): boolean {
  return isLosslessFileType(song.filetype) && isLocalSong(song);
}

export type ProvenanceVerdict =
  "authentic" | "authentic_hires" | "suspected_lossy" | "suspected_upsampled" | "padded_bit_depth";

export interface SongProvenance {
  song_id: number;
  verdict: ProvenanceVerdict;
  cutoff_hz?: number;
  effective_bit_depth?: number;
  effective_sample_rate?: number;
  description: string;
  is_stale: boolean;
  analyzed_at: number;
}

/** Result of `get_song_context` — cached live enrichment for the Details
    pane's "Context & Bio" tab (MusicBrainz ratings/tags, CritiqueBrainz
    reviews, Wikipedia bio). Every field is optional/empty-array-default
    since each source degrades independently on the backend (#23). */
export interface SongContextEnrichment {
  mb_rating?: number;
  mb_rating_votes?: number;
  mb_tags: string[];
  critiquebrainz_rating?: number;
  critiquebrainz_review_count?: number;
  critiquebrainz_review_links: string[];
  wikipedia_extract?: string;
  wikipedia_page_url?: string;
  wikipedia_thumbnail_url?: string;
  artist_sort_name?: string;
  artist_type?: string;
  artist_gender?: string;
  artist_begin_date?: string;
  artist_end_date?: string;
  artist_ended?: boolean;
  artist_begin_area_name?: string;
  artist_begin_area_mbid?: string;
  artist_area_name?: string;
  artist_area_mbid?: string;
  artist_country?: string | null;
  station_country?: string;
  station_language?: string;
  station_homepage?: string;
  station_social_links?: ArtistSocialLink[];
  station_wikidata_id?: string;
  fetched_at?: number;
}

export interface ArtistEvent {
  id: string;
  name: string;
  event_type?: string | null;
  begin_date?: string | null;
  end_date?: string | null;
  time?: string | null;
  cancelled: boolean;
  venue_name?: string | null;
  venue_address?: string | null;
  venue_city?: string | null;
  venue_country?: string | null;
  venue_latitude?: number | null;
  venue_longitude?: number | null;
  ticket_urls: string[];
  event_urls: string[];
  disambiguation?: string | null;
}

export type PlaylistItemType = "song" | "stream" | "streaming_service";

export interface PlaylistItem {
  id: number;
  playlist_id: number;
  position: number;
  uuid: string;
  item_type: PlaylistItemType;
  /** For a song item. When its song is not in the library (deleted, or an
   * import that matched nothing), this is what the item remembers of it:
   * `id` 0 (library ids start at 1) and `unavailable` true. */
  song?: Song;
  url?: string;
  stream_url?: string;
  additional_metadata?: string;
}

export type PlaylistKind = "queue" | "custom" | "smart" | "system_auto" | "station_list";

export interface Playlist {
  id: number;
  name: string;
  dynamic_enabled: boolean;
  dynamic_spec?: string;
  population_mode?: QueuePopulationMode;
  last_played_row?: number;
  created: number;
  updated: number;
  track_count: number;
  /** True for the app's single built-in Queue playlist (backend-computed —
   * never derive this from the playlist name). */
  is_queue: boolean;
  /** Semantic kind of this playlist, computed by the backend. */
  kind: PlaylistKind;
  /** Parsed `radio:...` spec when `kind === "station_list"`. */
  station_list_spec?: RadioStationListSpec | null;
  /** True for system-managed auto-playlists; false for user custom and Smart Playlists (#2136). */
  is_system?: boolean;
  /** The playlist file in a library folder this playlist is kept in sync with
   * (#2280); absent/null for a playlist that lives only in Luminous. */
  source_path?: string | null;
  /** Both the playlist and its file changed since they last agreed; nothing is
   * written to either until the user keeps one (`resolve_playlist_file_conflict`). */
  source_conflict?: boolean;
  /** Size budget for the songs at the top of the playlist, in bytes (#344). */
  size_limit_bytes?: number | null;
  /** The device (a device profile id) the limit is measured for, in its
   * converted sizes; absent/null measures the library files as they are. */
  size_limit_device?: string | null;
  /** The `Song` field the playlist is sorted by; absent/null is manual order.
   * The backend returns tracks already in this order. */
  sort_field?: string | null;
  sort_asc?: boolean;
}

/** Which songs fit a playlist's size limit (backend `get_playlist_size_fit`).
 * `order` is the item uuid sequence the answer was computed over — the
 * answer only applies while the shown order matches it. */
export interface PlaylistSizeFit {
  limit_bytes: number;
  /** Number of items above the break (the index of the first that doesn't fit). */
  break_index: number;
  fit_songs: number;
  fit_bytes: number;
  total_bytes: number;
  order: string[];
  /** The device the limit is measured for (the playlist's `size_limit_device`); null for the library files. */
  device_id: string | null;
  /** That device's name when its converted sizes were counted; null when the library files were. */
  device_name: string | null;
}

/** One storage of a device: the volume of a USB drive, or an MTP player's internal memory or SD card. */
export interface DeviceStorage {
  id: string;
  /** What the device calls it ("SD card"), or the volume label. */
  label: string | null;
  /** Null over MTP, which has no path on this computer. */
  mountPath: string | null;
  filesystem: string;
  totalBytes: number;
  freeBytes: number;
}

export type ConvertMode = "unsupported" | "saveSpace" | "never";
export type TargetFormat = "aac" | "mp3" | "opus";
export type PlaylistFileFormat = "m3u8" | "m3uAscii" | "pls" | "none";
export type FolderArt = "none" | "cover" | "folder" | "both";
export type PathSeparator = "slash" | "backslash";

/** How Luminous syncs to a device (backend `DeviceProfile`, #835–#838). */
export interface DeviceProfile {
  nickname: string | null;
  icon: string | null;
  color: string | null;
  /** Folder music is synced into, relative to the storage root. */
  musicPath: string;
  playlistsPath: string;
  /** Bytes sync must leave free. */
  reserveBytes: number;
  supportedFormats: string[];
  maxSampleRate: number;
  maxBitDepth: number;
  convert: {
    mode: ConvertMode;
    format: TargetFormat;
    bitrateKbps: number;
    maxArtPx: number | null;
  };
  layout: {
    folderTemplate: string;
    playlistFormat: PlaylistFileFormat;
    pathSeparator: PathSeparator;
    folderArt: FolderArt;
  };
}

/** What sync can convert to on this computer (`get_transcode_capabilities`); the Convert picker offers only these. */
export interface TranscodeCapabilities {
  formats: { format: TargetFormat; bitratesKbps: number[] }[];
}

/** A connected portable player or drive (backend `get_connected_devices`, `devices-changed`). */
export interface ConnectedDevice {
  id: string;
  kind: "massStorage" | "mtp";
  /** Vendor and model ("Sony NW-A306"), when the device reports them. */
  model: string | null;
  /** Shown when `profile.nickname` is unset. Never blank. */
  defaultName: string;
  storages: DeviceStorage[];
  profile: DeviceProfile;
  /** Unix seconds of the last completed sync. */
  lastSyncedAt: number | null;
}

/** How one storage of a device is used (`get_device_storage_usage`). Show these; never recompute them. */
export interface StorageUsage {
  capacityBytes: number;
  freeBytes: number;
  reserveBytes: number;
  /** What sync copied there. */
  musicBytes: number;
  musicSongs: number;
  otherBytes: number;
}

/** A place music is read from or written to, in the Files view (#1841). */
export type FileSource =
  | { kind: "folder"; id: number }
  | { kind: "subsonic"; id: number }
  | { kind: "webdav"; id: number }
  | { kind: "onedrive"; id: number }
  | { kind: "device"; id: string; storage?: string | null };

/** A folder or server as the Files sidebar section lists it (`list_file_sources`). */
export interface FileSourceSummary {
  source: FileSource;
  name: string;
  /** Library songs from this source. */
  songCount: number;
  available: boolean;
}

/**
 * Where a library song or album is in the Files view (`locate_song_in_files`,
 * `locate_album_in_files`); the commands return null when it has no place there.
 */
export interface FileNavigationTarget {
  source: FileSource;
  path: string[];
  /** The entry to select, by listed name; null for an album or a file that's gone. */
  selectedName: string | null;
  /** False when the target had moved and `path` is the nearest folder still there. */
  exact: boolean;
}

/** A folder in a watched directory or media server matching a global search query (`search_source_folders`, #1886). */
export interface FolderSearchResult {
  source: FileSource;
  path: string[];
  name: string;
  breadcrumb: string;
}

/** What a file or folder is to the library. Word it in the UI; never show the code. */
export type FileEntryStatus =
  "inLibrary" | "notScanned" | "albumArt" | "notAudio" | "excluded" | "notFromLuminous";

/** The tag a Subsonic folder's songs lack; such a folder's name is empty. Word it with `shownName`. */
export type MissingTag = "artist" | "album";

/** What a file is, by its type; the backend lists no file of any other type (#1885). */
export type FileKind =
  "audio" | "image" | "lyrics" | "notes" | "pdf" | "cueSheet" | "log" | "playlist";

export interface FileEntry {
  /** Its identity in a path; empty only for a `missingTag` folder. */
  name: string;
  isDir: boolean;
  size: number | null;
  modified: number | null;
  /** Upper-case extension or codec, e.g. "FLAC". */
  fileType: string | null;
  /** Null for folders. Picks the row's icon; `opensInApp` says what activating it does. */
  kind: FileKind | null;
  /** Null for ordinary folders and device files. */
  status: FileEntryStatus | null;
  songId: number | null;
  missingTag: MissingTag | null;
  /** Where it is on this computer; null on servers and devices. */
  location: string | null;
  /** Enter, double-click and Open hand it to its default app (`open_source_file`) rather than playing it. */
  opensInApp: boolean;
}

/** What a right-click in the Files browser acts on: `entries`, all in the folder `dir`. */
export interface FileMenuTarget {
  dir: string[];
  entries: FileEntry[];
  /** The entry is a folder shown as a column, not a row of the open folder. */
  inColumn: boolean;
}

/** One folder of a source (`list_source_dir`): folders first, then files. */
export interface DirListing {
  /** The real local path or server URL, to show; null for a Subsonic index. */
  location: string | null;
  entries: FileEntry[];
  fileCount: number;
  /** Files left out because the Files view doesn't list their type. */
  hiddenCount: number;
  /** Null when the source doesn't report sizes. */
  totalBytes: number | null;
  inLibraryCount: number;
  /** The folder is one the scanner never looks in, or inside one. */
  excluded: boolean;
  /** For each name of the listed path, its `missingTag`; empty for sources that have none. */
  pathMissingTags: (MissingTag | null)[];
}

/** One thing checked to go on a device (backend `SyncSource`, #836). */
export type SyncSource =
  | { kind: "library" }
  | { kind: "playlist"; id: number }
  | { kind: "autoPlaylist"; autoType: string; name?: string }
  | { kind: "song"; id: number }
  | { kind: "artist"; name: string }
  | { kind: "album"; album: string; artist: string }
  | { kind: "folder"; path: string };

/** A device's sync selection (`get_device_sync_state`, `preview_device_sync`).
 * `unselected` is "Songs you unselect: Remove from device | Leave on device". */
export interface SyncSettings {
  /** The storage synced to; null is the device's first. */
  storageId: string | null;
  sources: SyncSource[];
  unselected: "remove" | "leave";
}

export interface SyncSourceRef {
  kind: "library" | "playlist" | "autoPlaylist" | "song" | "artist" | "album" | "folder";
  key: string;
  /** Playlist, artist or album name, or folder path; empty for the library. */
  name: string;
}

/** Why a song is in a sync plan's list. Word it in the UI; never show the code. */
export type SyncReason =
  | { code: "selected"; source: SyncSourceRef }
  | { code: "renamedBesideExisting"; source: SyncSourceRef; existingPath: string }
  | { code: "adopted" }
  | { code: "leftSource"; source: SyncSourceRef }
  | { code: "unselected"; source: SyncSourceRef | null }
  | { code: "deletedFromLibrary" }
  | { code: "tagsChanged" }
  | { code: "fileChanged" }
  | { code: "convertChanged" }
  | { code: "moved"; from: string }
  | { code: "unreadable" };

export interface SyncItem {
  artist: string | null;
  album: string | null;
  title: string | null;
  /** On the device, relative to the storage root. */
  path: string;
  bytes: number;
  reason: SyncReason;
}

/** `items` holds the first few in a preview; `get_device_sync_items` has them all. */
export interface SyncChangeList {
  songs: number;
  bytes: number;
  items: SyncItem[];
}

export interface SyncSourceSize {
  source: SyncSourceRef;
  songs: number;
  bytes: number;
  /** A size-capped playlist's limit: `songs` and `bytes` are then what fits under it. */
  capBytes: number | null;
}

/** What a sync will do (`preview_device_sync`). Show these values; never
 * recompute them. Now = stays + removed + other; After = stays + copied + other. */
export interface SyncPlan {
  planId: string;
  deviceId: string;
  storageId: string;
  storage: {
    capacityBytes: number;
    reserveBytes: number;
    otherBytes: number;
    staysBytes: number;
    removedBytes: number;
    copiedBytes: number;
    freeBytes: number;
    /** Negative when the selection runs past the capacity. */
    freeAfterBytes: number;
    fits: boolean;
  };
  copy: SyncChangeList;
  remove: SyncChangeList;
  update: SyncChangeList;
  adopted: SyncChangeList;
  skipped: SyncChangeList;
  convertedSongs: number;
  playlistFilesWritten: number;
  playlistFilesRemoved: number;
  folderArtWritten: number;
  /** What conversions use ("AAC 256"): set when any copy is converted or converting
   * everything is the suggested fix. Warn when `substituted` or not `devicePlays`. */
  conversionTarget: {
    format: "aac" | "mp3" | "opus";
    bitrateKbps: number;
    substituted: boolean;
    devicePlays: boolean;
  } | null;
  sources: SyncSourceSize[];
  shortfall: {
    bytes: number;
    largestSource: SyncSourceSize | null;
    convertAllSavingBytes: number | null;
  } | null;
}

interface SyncSongLabel {
  artist: string | null;
  album: string | null;
  title: string | null;
}

/** `device-sync-progress`. */
export interface SyncProgress {
  deviceId: string;
  step:
    | { kind: "removing" }
    | {
        kind: "converting";
        song: SyncSongLabel;
        format: "aac" | "mp3" | "opus";
        bitrateKbps: number;
      }
    | { kind: "copying"; song: SyncSongLabel }
    | { kind: "writingPlaylists" }
    | { kind: "writingFolderArt" }
    | { kind: "finishing" };
  songsDone: number;
  songsTotal: number;
  bytesDone: number;
  bytesTotal: number;
  bytesPerSec: number | null;
  etaSecs: number | null;
}

/** Why something couldn't be synced; worded by `devices.syncReason.*`. */
export type SyncFailureReason =
  | "fileChanged"
  | "fileMissing"
  | "deviceFull"
  | "accessDenied"
  | "conversionFailed"
  | "deviceDisconnected"
  | "manifestNotWritable"
  | "other";

/** A file a sync couldn't write or remove. `message` is the raw error, for copying. */
export interface SyncFailure {
  path: string;
  song: SyncSongLabel;
  reason: SyncFailureReason;
  message: string;
}

/** `device-sync-finished`: what the sync did next to what its plan estimated. */
export interface SyncSummary {
  deviceId: string;
  outcome:
    | { kind: "completed" }
    | { kind: "stopped" }
    | { kind: "failed"; reason: SyncFailureReason; message: string };
  finishedAt: number;
  songsWritten: number;
  songsPlanned: number;
  converted: number;
  removed: number;
  playlistFiles: number;
  folderArt: number;
  failures: SyncFailure[];
  plannedBytes: number;
  writtenBytes: number;
  plannedFreeAfterBytes: number;
  freeAfterBytes: number | null;
}

/** `get_device_sync_state`. */
export interface DeviceSyncState {
  settings: SyncSettings;
  lastSummary: SyncSummary | null;
  running: boolean;
}

/** Queue population bias — see #120. Tab order: All, Favourites, Familiar, Discover, Deep Cuts. */
export type QueuePopulationMode = "all" | "favourites" | "familiar" | "discover" | "deep_cuts";

export type ShuffleMode = "off" | "all" | "inside_album" | "albums" | "artists";
export type RepeatMode = "off" | "track" | "album" | "playlist" | "intro";
export type LoudnessGainSource =
  "disabled" | "analyzed" | "replay_gain" | "dynamic_range_log" | "fallback";
export type QualityTier = "lq" | "sq" | "hq" | "hi-res";

export interface AudioPipelineInfo {
  quality_tier: QualityTier;
  // Stage 1: Input
  input_source: SongSource;
  input_format: string;
  input_codec: string;
  input_bitrate_kbps?: number;
  input_sample_rate?: number;
  input_bit_depth?: number;
  input_channels?: number;
  input_path?: string;
  /** True when an HE-AAC stream is playing only its half-rate AAC core (no SBR/PS). */
  input_aac_core_only?: boolean;
  // Stage 2: Processing
  decoder_name: string;
  headroom: string;
  /** The rate the track is resampled to (the output rate); absent when it plays at its own rate. */
  resample_rate?: number;
  loudness_source: LoudnessGainSource;
  loudness_gain_db?: number;
  eq_enabled: boolean;
  eq_mode?: string;
  eq_preamp_db?: number;
  eq_active_bands_count: number;
  // Stage 3: Output
  limiter: string;
  output_sample_rate: number;
  output_channels: number;
  output_format: string;
  output_device_name: string;
  output_backend: string;
  /** Samples reach the device as sent, with no system mixer in between. */
  output_bypasses_mixer: boolean;
  /** The configured bit-perfect output couldn't open; this is shared output standing in for it. */
  output_fell_back: boolean;
  /** Whether volume control occurs in device hardware (keeping software gain at unity). */
  output_hardware_volume: boolean;
  /** The transition into the next song, while one is planned (Automix). */
  upcoming_transition?: UpcomingTransition;
}

/** How the next song will meet the current one. */
export interface UpcomingTransition {
  style: "blend" | "filter_fade" | "crossfade";
  /** The two tempos, when the incoming song is matched to the outgoing one. */
  outgoing_bpm?: number | null;
  incoming_bpm?: number | null;
}

export type AudioBackendKind = "cpal" | "asio" | "wasapi_exclusive" | "alsa";

/** Why a bit-perfect backend fell back to shared output (`audio-output-fallback`). */
export type OutputFallbackReason =
  "device_in_use" | "exclusive_mode_disabled" | "format_unsupported" | "unavailable";

export interface OutputFallbackPayload {
  requested: AudioBackendKind;
  reason: OutputFallbackReason;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  backend: AudioBackendKind;
  is_default: boolean;
  /** False for the chosen device while it's unplugged, listed under its last known name. */
  connected: boolean;
}

export interface AudioOutputConfig {
  backend: AudioBackendKind;
  device_id?: string | null;
}

/** The track an internet radio station announces in its stream metadata
 * (#2008), already split by the backend. Never stored on the song row. */
export interface StationNowPlaying {
  artist: string | null;
  title: string;
}

/** The volume safety ceiling (#1890), in volume-slider units. `ceiling` is
 * remembered while off; `min`/`max` are the bounds the backend keeps it in. */
export interface VolumeSafety {
  enabled: boolean;
  ceiling: number;
  min: number;
  max: number;
}

/** Shared shape for anything rendered as a `LibraryBadge` — a music source's
 * nickname/icon/colour plus the path or address it represents. */
export interface BadgeSource {
  path: string;
  is_available?: boolean;
  nickname?: string | null;
  icon?: string | null;
  color?: string | null;
}

export interface MusicDirectory extends BadgeSource {
  id: number;
}

/** A folder of files opened from outside the library that could be added to it (#1871). */
export interface SuggestedFolder {
  path: string;
  song_count: number;
  /** Most recent play of any file in the folder, Unix seconds. */
  last_played: number | null;
}

export interface MassRemovalIncident {
  id: string;
  directory_id?: number | null;
  directory_path: string;
  missing_count: number;
  total_count: number;
  sample_missing_paths: string[];
}

export interface WebDavServer {
  id: number;
  name: string;
  url: string;
  username?: string | null;
  password?: string | null;
  remotePath: string;
  enabled: boolean;
  syncStatus: string;
  lastSyncedAt?: number | null;
  createdAt: number;
  nickname?: string | null;
  icon?: string | null;
  color?: string | null;
  autoSyncEnabled: boolean;
  syncIntervalMinutes: number;
  nextAutoSyncAt?: number | null;
  needsPassword?: boolean;
}

export interface WebDavSyncStats {
  added: number;
  updated: number;
  errors: number;
}

export interface WebDavSyncProgressPayload {
  server_id: number;
  server_name: string;
  current_path: string;
  current_count: number;
  added: number;
  updated: number;
  errors: number;
  done: boolean;
  /** True while an auto-sync does its once-a-day full listing (#1483). */
  daily_check: boolean;
  cover_repair: boolean;
}

/** How Luminous signs in to a Subsonic server (#1167): salted token
 * (default), legacy hex-encoded password, or an OpenSubsonic API key. */
export type SubsonicAuthMode = "token" | "password" | "apiKey";

/** A configured OpenSubsonic/Subsonic media server (#916). The password is
 * never serialized to the frontend. */
export interface SubsonicServer {
  id: number;
  name: string;
  url: string;
  username: string;
  authMode: SubsonicAuthMode;
  enabled: boolean;
  syncStatus: string;
  lastSyncedAt?: number | null;
  createdAt: number;
  nickname?: string | null;
  icon?: string | null;
  color?: string | null;
  autoSyncEnabled: boolean;
  syncIntervalMinutes: number;
  reportPlays: boolean;
  serverType?: string | null;
  serverVersion?: string | null;
  extensions: string[];
  nextAutoSyncAt?: number | null;
  needsPassword?: boolean;
}

/** A local music folder suggested by another PC via library sync (#2968). */
export interface SyncedFolderSuggestion {
  sourceKey: string;
  path: string;
  originDeviceName?: string | null;
  nickname?: string | null;
  icon?: string | null;
  color?: string | null;
}

/** Result of `test_subsonic_connection` / `check_subsonic_connection`. */
export interface SubsonicServerProbe {
  version: string;
  serverType?: string | null;
  serverVersion?: string | null;
  openSubsonic: boolean;
  extensions: { name: string; versions: number[] }[];
}

export interface SubsonicSyncStats {
  added: number;
  updated: number;
  removed: number;
  errors: number;
}

export interface SubsonicSyncProgressPayload {
  serverId: number;
  serverName: string;
  phase: "listing" | "artwork" | "saving" | "done";
  currentCount: number;
  stats: SubsonicSyncStats;
  done: boolean;
  error?: string | null;
}

export interface TagBatchProgressPayload {
  current: number;
  total: number;
  title: string;
  done: boolean;
}

export interface ArtworkSweepProgressPayload {
  current: number;
  total: number;
  done: boolean;
}

/** Why a scan was started; only labels it in the diagnostics export's timing log. */
export type ScanReason =
  "startup" | "manual" | "folder_added" | "folder_removed" | "folder_relocated";

export type ScanPhase =
  "discovering" | "reading_tags" | "checking_missing" | "resolving_artwork" | "updating" | "done";

export interface ScanProgress {
  phase: ScanPhase;
  scanned: number;
  total: number;
  current_path?: string;
  silent: boolean;
  directory_name?: string;
  directory_id?: number;
  external_changes?: number;
}

export type BatchPhase = "removing" | "adding" | "done";

export interface BatchProgress {
  batch_id: number;
  current_count: number;
  total_count: number;
  phase: BatchPhase;
}

export interface LibraryStats {
  total_songs: number;
  total_artists: number;
  total_albums: number;
  total_duration_nanosec: number;
  /** Music files only; the covers cache is split out below. */
  total_filesize_bytes: number;
  album_art_bytes: number;
  artist_art_bytes: number;
  thumbnail_bytes: number;
}

/** What this build may do with the database a newer build last wrote: `full`
 *  (carry on), `read_only` (a newer build changed how data is stored, so writes are
 *  refused), or `blocked` (a newer build changed what data means, so this build
 *  cannot read it correctly). */
export type DbAccess = "full" | "read_only" | "blocked";

/** See `DbAccess`. A `blocked` database makes song queries that name a
 *  since-changed column fail, which would look like an empty library; see
 *  LibraryWelcome.svelte. */
export interface DbSchemaStatus {
  db_version: number;
  app_version: number;
  db_access: DbAccess;
}

export interface AlbumItem {
  album_key?: string | null;
  artist: string | null;
  artist_sort?: string | null;
  album: string | null;
  albumsort?: string | null;
  year: number | null;
  originalyear?: number | null;
  track_count: number;
  disc_count: number;
  art_embedded: boolean;
  art_automatic: string | null;
  art_manual: string | null;
  genre?: string | null;
  sample_song_id?: number | null;
  /** Independent album rating (-1 = unrated, else 0.5–5.0), separate from any song's rating. */
  rating: number;
  added?: number | null;
  /** Sum of every track's length_nanosec; 0 for AlbumItems built outside get_albums() (e.g. Home rows). */
  total_duration_nanosec: number;
}

/** One album's entry in the Home "Top Albums" weekly chart (#662). */
export interface TopAlbumItem {
  album: AlbumItem;
  rank: number;
  /** Rank in the prior local calendar week, or null if not in last week's chart
   * ("new", or "reentry" when it charted in an earlier week). */
  previous_rank: number | null;
  /** Best (lowest) rank this album has ever held, including the current week. */
  peak_rank: number;
  /** Distinct weeks this album has appeared in the chart, including the current one. */
  weeks_on_chart: number;
  movement: "new" | "reentry" | "rising" | "falling" | "steady";
  /** This chart week's first local calendar date, encoded as that date's UTC midnight. */
  period_start: number;
}

/** Personal Stats time window (#130). */
export type StatsRange = "7d" | "28d" | "1y";

/** One ranked entry in a Personal Stats Top 10 list. */
export interface StatsTopItem {
  /** Exclusion-lookup identity: song id as a string, or the raw album/artist/genre text. */
  key: string;
  label: string;
  /** Secondary line (e.g. artist for a song/album row); null for artist/genre rows. */
  secondary: string | null;
  play_count: number;
  minutes: number;
  excluded: boolean;
  /** The song's album title, set only on top_songs rows — songs have no detail
   * page of their own, so clicking one navigates to this album instead. */
  album: string | null;
  song_id?: number | null;
  sample_song_id?: number | null;
  art_embedded?: boolean;
  art_automatic?: string | null;
  art_manual?: string | null;
  year?: number | null;
  originalyear?: number | null;
  rating?: number;
  loved?: number;
  /** Rank movement against the prior local calendar week, set only when this row
   * came from the weekly "Top Albums" chart (`get_top_albums`, #662). */
  movement?: "new" | "reentry" | "rising" | "falling" | "steady";
  previous_rank?: number | null;
  peak_rank?: number;
  weeks_on_chart?: number;
  /** The station behind a `kind="station"` Top list row (#2470). */
  station?: RadioDirectoryStation;
  /** Full `AlbumItem` when available (e.g. Home's weekly Top Albums chart),
   * avoiding lossy reconstruction from `StatsTopItem` fields. */
  album_item?: AlbumItem;
}

/** One row of the weekly "Top stations" chart (`get_top_radio_stations`, #2470). */
export interface TopStation {
  station: RadioDirectoryStation;
  previousRank: number | null;
  weeksOnChart: number;
  movement: NonNullable<StatsTopItem["movement"]>;
}

export interface TopStationsChart {
  /** UTC midnight of the charted week's first date; null when the chart is empty. */
  periodStart: number | null;
  items: TopStation[];
}

/** Personal Stats summary for one range (#130). */
export interface StatsSummary {
  range: StatsRange;
  top_songs: StatsTopItem[];
  /** MIN of plays across an album's tracks (completionist metric) — deliberately
   * different from the Home "Top Albums" chart's SUM-based engagement metric. */
  top_albums: StatsTopItem[];
  top_artists: StatsTopItem[];
  top_genres: StatsTopItem[];
  /** Unix-second timestamps of every in-range, non-excluded play, for
   * client-side local-time listening-clock bucketing. */
  play_timestamps: number[];
  /** Total minutes listened across every in-range, non-excluded play. */
  total_minutes: number;
}

/** One completed listen's timing, for the daily listening heatmap to bucket
 * into local calendar days and sum minutes played. */
export interface ListenEvent {
  played_at: number;
  duration_secs: number;
}

export interface ArtistItem {
  name: string | null;
  sort_artist?: string | null;
  album_count: number;
  song_count: number;
  total_playcount?: number;
  genre?: string | null;
  /** Locally-discovered artist visuals (#98/#761) — not returned by
   * `get_artists()`; populated on demand via
   * `collectionStore.getExtendedArtworkForArtist()` (see `ExtendedArtworkResponse`),
   * since scanning every artist's folder eagerly for a list view would be
   * far too expensive. `undefined` means "not fetched yet", not "none found". */
  portrait_uri?: string | null;
  band_logo_uri?: string | null;
  fanart_uri?: string | null;
}

export interface LibrarySnapshot {
  songs: Song[];
  albums: AlbumItem[];
  artists: ArtistItem[];
  total_songs?: number;
}

export interface ArtistSocialLink {
  platform: string;
  handle_or_url: string;
}

export interface ArtistProfile {
  artist_key: string;
  website?: string | null;
  tags: string[];
  social_links: ArtistSocialLink[];
  bio?: string | null;
  /** The artist's MusicBrainz ID, distinct from whatever MBID happens to be
   * embedded in an individual song's own tags — captured from a
   * release-group's `artist-credit` during "Retrieve Album Details", or from
   * a tagged song as a fallback, and used to drive "Retrieve Artist
   * Details" (#1123). */
  musicbrainz_artist_id?: string | null;
  /** Same on-demand artist visuals as {@link ArtistItem} — see there for why
   * these aren't populated by `get_artist_profile()`/`get_all_artist_profiles()`. */
  portrait_uri?: string | null;
  band_logo_uri?: string | null;
  fanart_uri?: string | null;
  /** Cache filename (build a URI with `luminous-art://${filename}`) of a
   * portrait fetched via "Retrieve Artist Image" (#1127) — distinct from
   * `portrait_uri`, which is scanned from files already sitting next to the
   * artist's music. */
  fetched_image_filename?: string | null;
  /** `"fanart"` or `"wikidata"` — which source `fetched_image_filename` came from. */
  fetched_image_source?: string | null;
  /** Whether artist details/links have already been automatically fetched (#1143). */
  details_fetched?: boolean;
  /** Whether artist image has already been automatically fetched or attempted (#1143). */
  image_fetched?: boolean;
  /** Cache filename of a band logo fetched from fanart.tv (#1276). */
  fetched_logo_filename?: string | null;
  /** Cache filename of a header background fetched from fanart.tv (#1276). */
  fetched_background_filename?: string | null;
  /** Whether a fanart.tv logo has already been fetched or attempted (#1276). */
  logo_fetched?: boolean;
  /** Whether a fanart.tv background has already been fetched or attempted (#1276). */
  background_fetched?: boolean;
  /** Uppercase ISO 3166-1 alpha-2 country code, e.g. "CA"; null when unknown (#2095). */
  country?: string | null;
}

export interface ArtistImageRetrievalResult {
  uri: string | null;
  source: string | null;
  logo_uri: string | null;
  background_uri: string | null;
  /** Existing local sidecar filenames that would be overwritten by a manual
   * retrieve. Non-empty only when the backend stopped early so the UI can
   * ask for confirmation first. */
  conflicting_sidecars?: string[];
  /** The artist's profile as saved by the call — replaces the cached copy. */
  profile: ArtistProfile;
}

export interface AlbumLink {
  platform: string;
  handle_or_url: string;
}

export interface AlbumProfile {
  album_key: string;
  artist_key?: string | null;
  description?: string | null;
  website?: string | null;
  links: AlbumLink[];
  /** Whether album details/links have already been automatically fetched (#1143). */
  details_fetched?: boolean;
  /** Cached fanart.tv album cover and disc art filenames (#1277). */
  fetched_cover_filename?: string | null;
  fetched_disc_filename?: string | null;
  /** Whether fanart.tv was asked for each type, so the automatic backfill doesn't repeat. */
  cover_fetched?: boolean;
  disc_fetched?: boolean;
}

export interface AlbumArtRetrievalResult {
  cover_uri: string | null;
  disc_uri: string | null;
  profile: AlbumProfile;
}

export interface AlbumDetailsRetrievalResult {
  profile: AlbumProfile;
  added_count: number;
  /** The album's representative artist's profile, freshly re-read after
   * this command's `musicbrainz_artist_id` backfill — lets callers refresh
   * their cached artist profile instead of it going stale until the whole
   * library's profile cache reloads. `null` if no representative artist
   * could be resolved for the album. */
  artist_profile: ArtistProfile | null;
}

export interface ArtistDetailsRetrievalResult {
  profile: ArtistProfile;
  added_count: number;
}

/**
 * Category within the Standardized Artwork Hierarchy (#98) — mirrors
 * `ArtworkCategory::as_str()` in `covermanager.rs` exactly. Don't rename a
 * value here without updating there.
 */
export type ExtendedArtworkCategory =
  | "primary_cover"
  | "back_cover"
  | "disc_media"
  | "booklet"
  | "matrix"
  | "artist_portrait"
  | "band_logo"
  | "fanart_banner"
  | "subfolder";

/** One discovered artwork file, as returned by `get_extended_artwork_for_song`/
 * `get_extended_artwork_for_artist`. `uri` is a raw `luminous-art://` URI —
 * resolve it with {@link getCoverArtUrl} before using it in an `<img>` src,
 * same as any other cover art URI in this codebase. */
export interface ExtendedArtworkItem {
  category: ExtendedArtworkCategory;
  uri: string;
}

/** Response shape for `get_extended_artwork_for_song`/`_for_artist` (#758).
 * `items` carries every discovered file in hierarchy order; the `*_uri`
 * fields pull out the ones most callers actually need without having to
 * scan `items` themselves. `primary_uri` is the album cover-stack's
 * thumbnail and "Open Images" target (#760); the artist fields feed
 * `ArtistDetailView`/`ArtistCard`/`TopNavigation` (#761). */
export interface ExtendedArtworkResponse {
  count: number;
  primary_uri: string | null;
  artist_portrait_uri: string | null;
  band_logo_uri: string | null;
  fanart_uri: string | null;
  items: ExtendedArtworkItem[];
}

/** A Luminous-native song tag (#224), independent of the embedded `Song.genre`. */
export interface Tag {
  name: string;
  song_count: number;
}

/** One stored spelling of an artist tag and the artists carrying it. */
export interface TagSpelling {
  name: string;
  artist_count: number;
}

/** Artist-tag spellings that differ only in case, accents, spacing or
 * punctuation (#2096). `spellings` is most-used first; `suggested` is the
 * first one — the spelling the others merge into by default. */
export interface TagDuplicateGroup {
  suggested: string;
  spellings: TagSpelling[];
}

/** One child entry under a {@link GenreGroup}'s main tag. */
export interface TagCount {
  name: string;
  song_count: number;
}

/**
 * One node of the emergent tag-hierarchy graph — a tag that has appeared as
 * a song's first ("main category") tag on at least one song, with every tag
 * seen as a subgenre of it. A tag can appear as a child under more than one
 * group if different songs disagree about its main category.
 */
export interface GenreGroup {
  main_tag: string;
  song_count: number;
  children: TagCount[];
}

/** One sub-genre chip assigned under a {@link TagGroup} (#545). A tag that's
 * also the name of some (other) top-level group elsewhere in the library
 * never appears here — the backend strips that link on sight. */
export interface TagGroupChild {
  name: string;
  song_count: number;
}

/** One primary-genre "card" in the persisted Genres curation hierarchy
 * (#545) — distinct from the emergent, per-song-order {@link GenreGroup}. */
/** One non-destructive genre alias (#1942): `alias` is read as `canonical`
 * everywhere in the app; no file tag is touched. `song_count` is how many
 * library songs carry the alias spelling in their raw genre tag. */
export interface GenreAlias {
  alias: string;
  canonical: string;
  song_count: number;
}

export interface TagGroup {
  name: string;
  color_index: number;
  song_count: number;
  children: TagGroupChild[];
}

/**
 * Converts a custom luminous-art protocol URI (e.g. luminous-art://...)
 * to a platform-appropriate URL (e.g. http://luminous-art.localhost/ on Windows).
 */
export function getCoverArtUrl(uri: string | null | undefined): string | null {
  if (!uri || typeof uri !== "string") return null;
  if (uri.startsWith("luminous-art://")) {
    // On Windows, WebView2 does not intercept non-standard URI schemes (like luminous-art://)
    // directly. Instead, wry sets up an AddWebResourceRequestedFilter for `http://luminous-art.*`
    // (see custom_protocol_workaround.rs in wry). The webview must therefore request
    // `http://luminous-art.localhost/...`. wry's handler intercepts this and internally
    // reverts the URI back to `luminous-art://localhost/...` before invoking the Tauri
    // protocol handler (which is why backend logs display `URI = luminous-art://...`).
    // Do not remove this rewrite (see #715).
    if (isWindows) {
      // A `local/` filesystem path is percent-encoded into the URL: as an
      // http URL, `#`/`?` in a folder name would otherwise be cut off as a
      // fragment/query and a literal `%` misdecoded. `serve_art_request`
      // percent-decodes `local/` paths.
      for (const form of ["local", "thumb"]) {
        const prefix = `luminous-art://${form}/`;
        if (uri.startsWith(prefix)) {
          return `http://luminous-art.localhost/${form}/${encodeURIComponent(uri.slice(prefix.length))}`;
        }
      }
      return uri.replace("luminous-art://", "http://luminous-art.localhost/");
    }
  }
  return uri;
}

let remoteArtAllowed: () => boolean = () => true;

/** The prefs store registers the Online/Offline toggle here; `resolveArtUrl`
 * then drops remote artwork (e.g. station favicons) while Offline. */
export function setRemoteArtGate(allowed: () => boolean): void {
  remoteArtAllowed = allowed;
}

/**
 * Resolves an art_manual or art_automatic string (which may be a remote HTTP URL,
 * a cached embedded art filename like "album-123.jpg", or an absolute local file path)
 * into a proper platform webview URL. Folder art (an absolute path) is served
 * as a cached thumbnail unless `original` asks for the file in place.
 */
export function resolveArtUrl(art: string | null | undefined, original = false): string | null {
  if (!art || typeof art !== "string") return null;
  const trimmed = art.trim();
  const lower = trimmed.toLowerCase();
  if (!trimmed || lower === "null" || lower === "undefined") return null;
  if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
    return remoteArtAllowed() ? trimmed : null;
  }
  if (trimmed.startsWith("luminous-art://")) {
    return getCoverArtUrl(trimmed);
  }
  if (trimmed.startsWith("album-")) {
    return getCoverArtUrl(`luminous-art://${trimmed}`);
  }
  return getCoverArtUrl(`luminous-art://${original ? "local" : "thumb"}/${trimmed}`);
}

/**
 * Extracts the raw filesystem path from a `luminous-art://local/...` URI —
 * the reverse of `local_artwork_uri()` in covermanager.rs. Extended artwork
 * URIs (#98) are always in this form, since `scan_extended_artwork` only
 * ever returns absolute filesystem paths. Returns null for any other URI
 * shape (e.g. a cached `luminous-art://album-....jpg` single-cover URI,
 * which has no real folder path for the OS image viewer to open).
 */
export function extractLocalArtworkPath(uri: string | null | undefined): string | null {
  if (!uri) return null;
  const prefix = "luminous-art://local/";
  if (!uri.startsWith(prefix)) return null;
  // Not percent-decoded: `local_artwork_uri()` in covermanager.rs writes the
  // path unencoded (see its doc comment), so this is the exact inverse —
  // decoding here would wrongly throw on a path containing a literal '%'.
  return uri.slice(prefix.length);
}

export type HomeItem =
  | { type: "song"; song: Song }
  | { type: "album"; album: AlbumItem }
  | { type: "playlist"; playlist: Playlist };

/** A user-pinned Home-shelf entry (#222) — a superset of {@link HomeItem} that
 * also allows Artist, since pins are explicitly user-curated across all four
 * browsable entity types. */
export type PinnedItemType = "song" | "album" | "artist" | "playlist" | "auto_playlist";

export interface LanguageSummary {
  code: string;
  song_count: number;
  album_count: number;
}

/** A pinned auto-playlist (genre/decade/BPM/artist-tag/Favourites/Recently
 * Added/Most Played/History) — enough of {@link AutoPlaylistRef}'s shape for
 * `AutoPlaylistCard` to render it directly. Favourites/Recently Added/Most
 * Played/History have no backing playlist row, so `playlistId`/`updated` are
 * absent for those kinds. */
export interface AutoPlaylistItem {
  kind:
    | "favourites"
    | "recently_added"
    | "most_played"
    | "history"
    | "genre"
    | "decade"
    | "bpm"
    | "artist_tag"
    | "missing_metadata"
    | "missing_musicbrainz"
    | "daypart"
    | "language"
    | "country";
  /** Kind-specific selector (genre name, decade, bpm spec, artist tag,
   * canonical language code, or uppercase ISO 3166-1 alpha-2 country code). */
  selector?: string;
  playlistId?: number;
  updated?: number;
  trackCount: number;
}

export type PinnedItem =
  | { type: "song"; song: Song }
  | { type: "album"; album: AlbumItem }
  | { type: "artist"; artist: ArtistItem }
  | { type: "playlist"; playlist: Playlist }
  | { type: "auto_playlist"; autoPlaylist: AutoPlaylistItem };

/** The stable ref_key for a pinned auto-playlist: the bare kind for
 * Favourites/Recently Added/Most Played/History (no backing row to key on),
 * or `kind:selector` for genre/decade/bpm/artist_tag/language/country — keyed
 * by the selector value rather than the materialized playlist's id, since that
 * row can be dropped and recreated by a background sync while the selector
 * stays stable. */
export function autoPlaylistRefKeyFor(ref: { kind: string; selector?: string }): string {
  switch (ref.kind) {
    case "genre":
    case "decade":
    case "bpm":
    case "artist_tag":
    case "language":
    case "country":
      return `${ref.kind}:${ref.selector ?? ""}`;
    default:
      return ref.kind;
  }
}

/** The `(item_type, ref_key)` identity Luminous stores for a pin — song/playlist
 * id as a string, bare album title, or effective-artist name. Shared by the
 * pinned store and every pin/unpin entry point so they agree on how to key
 * each item type. */
export function pinnedRefKeyFor(item: PinnedItem): string {
  switch (item.type) {
    case "song":
      return String(item.song.id);
    case "album":
      return item.album.album ?? "";
    case "artist":
      return item.artist.name ?? "";
    case "playlist":
      return String(item.playlist.id);
    case "auto_playlist":
      return autoPlaylistRefKeyFor(item.autoPlaylist);
  }
}

/** The Radio Browser uuid of a live station song (`radio://<uuid>`), or null. */
export function stationUuidOf(song: { path?: string | null } | null | undefined): string | null {
  const uuid = song?.path?.startsWith("radio://") ? song.path.slice("radio://".length).trim() : "";
  return uuid || null;
}

/** The station the player is on, as `playback.status()` reports it to scripts (#2010).
 * Derived from the materialized station song, so it needs no extra backend state. */
export interface PlayingStation {
  uuid: string;
  name: string;
  homepage?: string;
  tags?: string;
  country?: string;
  bitrate?: number;
}

export function playingStationFor(song: Song | null | undefined): PlayingStation | undefined {
  const uuid = stationUuidOf(song);
  if (!song || !uuid) return undefined;
  return {
    uuid,
    name: song.title ?? "",
    homepage: song.url || undefined,
    tags: song.genre || undefined,
    country: song.artist || undefined,
    bitrate: song.bitrate || undefined,
  };
}

/** What `playback.status()` returns: the backend snapshot plus the derived station. */
export type ScriptPlaybackSnapshot = Omit<PlaybackState, "volume_safety"> & {
  volume_safety?: VolumeSafety | null;
  current_station?: PlayingStation;
};

// What the user was inside when a play started — lets "Recently Played"
// show an Album/Playlist card instead of always collapsing to a Song.
export type PlayContext =
  | { type: "song" }
  | { type: "album"; album: string; albumArtist?: string }
  | { type: "playlist"; playlistId: number };

export type RecentSearchKind = "query" | "artist" | "album" | "song" | "playlist" | "station";

export interface RecentSearchItem {
  id: string;
  kind: RecentSearchKind;
  title: string;
  subtitle?: string;
  query?: string;
  artUrl?: string | null;
  entityId?: string | number;
  timestamp: number;
}

export type RadioSeed = { type: "song"; songId: number } | { type: "artist"; artist: string };

export interface RadioResult {
  songIds: number[];
  contextName: string;
  seedTitle: string;
  songCount: number;
}

export type LyricsSource =
  "embedded" | "sidecar" | "lrclib" | "netease" | "lyrics_ovh" | "manual" | "unknown";

export function isOnlineLyricsSource(source?: LyricsSource | string | null): boolean {
  return source === "lrclib" || source === "netease" || source === "lyrics_ovh";
}

export interface LyricsPayload {
  text: string;
  source: LyricsSource;
}

export interface MetadataRejection {
  id: number;
  entity_type: string;
  entity_id: string;
  entity_label?: string | null;
  category: string;
  provider: string;
  rejected_identifier: string;
  created_at: string;
}

// ---------------------------------------------------------------------------
// Curation & Duplicate Resolution (#1586, #1678)
// ---------------------------------------------------------------------------

export interface CurationAlbumItem {
  album_key: string;
  album: string;
  artist?: string | null;
  year?: number | null;
  originalyear?: number | null;
  track_count: number;
  disc_count: number;
  art_embedded: boolean;
  art_automatic?: string | null;
  art_manual?: string | null;
  genre?: string | null;
  rating: number;
  sample_song_id?: number | null;
  song_ids: number[];
}

export interface IncompleteAlbumItem extends CurationAlbumItem {
  unnumbered_count: number;
  duplicate_track_number_count: number;
}

export interface DuplicateCandidate {
  song: Song;
  playlist_count: number;
  tags: string[];
  provenance?: string | null;
}

export interface DuplicateTrackGroup {
  group_key: string;
  title: string;
  artist: string;
  album?: string | null;
  candidates: DuplicateCandidate[];
}

export interface CorruptSongItem {
  id: number;
  title: string | null;
  artist: string | null;
  album: string | null;
  path: string;
  format: string;
  error_detail: string;
  verified_at: number;
}

export type AudioIssueCategory = "integrity" | "provenance";

export type AudioIssueSeverity = "high" | "medium" | "low";

export type RepairKind = "native" | "ffmpeg";

export interface FfmpegStatus {
  available: boolean;
  path: string | null;
  version: string | null;
}

export interface AudioIssueKey {
  song_id: number;
  issue_code: string;
}

export interface AudioIssueItem {
  song: Song;
  category: AudioIssueCategory;
  severity: AudioIssueSeverity;
  issue_code: string;
  error_detail: string | null;
  cutoff_hz: number | null;
  effective_bit_depth: number | null;
  effective_sample_rate: number | null;
  fixable: boolean;
  repair_kind?: RepairKind | null;
  checked_at: number;
}

export interface SongIntegrityIssue {
  status: "warning" | "corrupt";
  error_detail: string;
  verified_at: number;
}

export interface TrashAudioIssuesResult {
  trashed_count: number;
  failed: string[];
}

export interface FixAudioIssuesReport {
  fixed_ids: number[];
  skipped: number;
  reclassified_count: number;
  errors: string[];
}

export interface CurationOverview {
  unillustrated_albums: CurationAlbumItem[];
  incomplete_albums: IncompleteAlbumItem[];
  /** Songs missing title, artist or album. */
  missing_core_tags_song_ids: number[];
  suspected_provenance_songs: Song[];
  duplicate_groups: DuplicateTrackGroup[];
  corrupt_songs: CorruptSongItem[];
  integrity_warnings: CorruptSongItem[];
  audio_issues?: AudioIssueItem[];
  dismissed_audio_issues?: AudioIssueItem[];
  audio_health_last_scan_at?: number | null;
}

/** Kind of removable tag cruft (#1939); mirrors `luminous_metadata::CruftKind`. */
export type CruftKind =
  | "promo_link"
  | "encoder"
  | "encoded_by"
  | "rip_signature"
  | "itunes_normalization"
  | "id3v1_duplicate";

/** One removable tag field and its current value. */
export interface CruftField {
  kind: CruftKind;
  value: string;
}

/** A song's removable fields, from `preview_tag_cleanup`. */
export interface SongCruft {
  song_id: number;
  title: string;
  artist: string;
  fields: CruftField[];
}

export interface TagCleanupPreview {
  /** Only songs with something to remove. */
  songs: SongCruft[];
  /** Songs that couldn't be checked: CUE-sheet, remote or unreadable. */
  skipped: number;
}

/** The fields to remove from one song. */
export interface TagCleanupSelection {
  song_id: number;
  fields: CruftField[];
}

export interface TagCleanupResult {
  cleaned_songs: number;
  removed_fields: number;
  errors: string[];
}

export interface SongHistorySource {
  path: string;
  filesize: number | null;
  format: string;
  added: number | null;
  isRemote: boolean;
  isCueTrack: boolean;
  syncKey?: string | null;
}

export interface SongHistoryEntry {
  id: number;
  songId: number;
  at: number; // unix timestamp in seconds
  actor: "luminous" | "scan";
  field: string; // one of the 22 tracked field names, e.g. "title", "artist", "album_artist", "disc_subtitle", etc.
  oldValue: string | null;
  newValue: string | null;
  batchId: string | null;
  batchOtherTracks: number;
}

export interface SongTagHistory {
  songId: number;
  source: SongHistorySource;
  entries: SongHistoryEntry[];
}

export type RestoreTarget =
  { type: "entry"; historyId: number } | { type: "batch"; batchId: string };

/** A file the backend couldn't handle (`file_failure.rs`). */
export interface FileFailure {
  path: string;
  reason:
    | "fileMissing"
    | "diskFull"
    | "accessDenied"
    | "folderNotCreated"
    | "libraryNotUpdated"
    | "notEditable"
    | "other";
  /** The raw error. */
  message: string;
}

export interface RestoreTagHistoryResult {
  restoredTracks: number;
  unchangedTracks: number;
  skippedTracks: number;
  errors: FileFailure[];
}

export interface RadioDirectoryStatus {
  optedIn: boolean;
  stationCount: number;
  playableStationCount: number;
  lastSyncedAt: number | null;
  lastFullSyncAt: number | null;
  nextAutoSyncAt: number | null;
  syncInProgress: boolean;
  lastError: string | null;
  attributionUrl: string;
}

export interface RadioDirectorySyncProgress {
  mode: "incremental" | "full" | string;
  fetchedStations: number;
  page: number;
  done: boolean;
}

export interface RadioDirectorySyncStats {
  mode: "incremental" | "full" | string;
  upserted: number;
  removed: number;
  totalStations: number;
  syncedAt: number;
}

export interface RadioDirectoryStation {
  stationuuid: string;
  name: string;
  urlResolved: string;
  homepage: string;
  favicon: string;
  tags: string;
  country: string;
  countrycode: string;
  language: string;
  codec: string;
  bitrate: number;
  hls: boolean;
  votes: number;
  clickcount: number;
  lastcheckok: boolean;
  changeuuid: string;
  updatedAt: number;
  playable: boolean;
  /** Playable, but only at reduced quality on this platform (HE-AAC core only, #2011). */
  reducedQuality: boolean;
  /** True when the station's last playback attempt failed and flagged it offline (#2737). */
  unavailable?: boolean;
}

export interface RadioConnectionTestResult {
  ok: boolean;
  status: number | null;
  resolvedUrl: string;
  contentType: string | null;
  bitrate: number | null;
  stationName: string | null;
  error: string | null;
}

export type RadioDirectoryOrder = "clickcount" | "votes" | "name" | "bitrate" | "relevance";

export interface RadioDirectoryQuery {
  search?: string | null;
  tag?: string | null;
  countrycode?: string | null;
  language?: string | null;
  codec?: string | null;
  hls?: boolean | null;
  minBitrate?: number | null;
  hideUnsupported?: boolean;
  orderBy?: RadioDirectoryOrder;
  offset?: number;
  limit?: number;
}

export interface RadioBrowserFacetEntry {
  name: string;
  code?: string | null;
  stationcount: number;
}

export interface RadioDirectoryFacets {
  tags: RadioBrowserFacetEntry[];
  countries: RadioBrowserFacetEntry[];
  languages: RadioBrowserFacetEntry[];
  codecs: RadioBrowserFacetEntry[];
}

/** An opened/dropped playlist file made up entirely of radio streams, set
 * aside by `open_and_play` / `add_paths_to_queue` for the user to import as a
 * station list instead of playing it (#2279). */
export interface StationListFile {
  path: string;
  name: string;
  station_count: number;
}

/** Authoritative audio and playlist file extensions returned by `get_supported_extensions`. */
export interface SupportedExtensions {
  audio: string[];
  playlists: string[];
  /** Image types accepted as custom cover art (#2748). */
  images: string[];
}

export interface RadioStationListSpec {
  search?: string | null;
  tags: string[];
  country?: string | null;
  lang?: string | null;
  codec?: string | null;
  hls?: boolean | null;
  minBitrate?: number | null;
  order: RadioDirectoryOrder;
  limit: number;
}

export interface RadioStationListTags {
  tags: RadioBrowserFacetEntry[];
  suggestedFromLibrary: RadioBrowserFacetEntry[];
}

/** Discriminator for computed mixes shown on Home (#2295, #2296). */
export type MixKind =
  { type: "daily"; number: number } | { type: "on_repeat" } | { type: "rewind" };

/** Summary of a computed mix (#2295, #2296). */
export interface MixSummary {
  key: string;
  kind: MixKind;
  seedArtists: string[];
  songCount: number;
  coverSongs: Song[];
  /** Unix seconds when this mix's songs last changed. */
  updated: number;
}

export type DiscoverFeedbackKind = "more_like_this" | "less_like_this" | "not_interested";

export interface DiscoverReason {
  artist_name: string;
  weight: number;
}

export interface DiscoverRecommendation {
  artist_key: string;
  artist_name: string;
  musicbrainz_artist_id: string | null;
  official_url?: string | null;
  score: number;
  reasons: DiscoverReason[];
  matched_tags: string[];
  feedback: DiscoverFeedbackKind | null;
  first_seen_at: number;
}

export interface DiscoverResponse {
  items: DiscoverRecommendation[];
  online_enabled: boolean;
  updated_at: number | null;
}

export interface FreshReleaseItem {
  release_group_mbid: string;
  release_mbid: string | null;
  release_name: string;
  artist_key: string;
  artist_name: string;
  artist_mbid: string;
  release_date: string;
  primary_type: string | null;
  artist_plays_90d: number;
}

export interface FreshReleaseResponse {
  items: FreshReleaseItem[];
  online_enabled: boolean;
  updated_at: number | null;
}
