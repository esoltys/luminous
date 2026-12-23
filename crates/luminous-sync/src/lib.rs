//! Shared library sync engine for Luminous (#2799, epic #2872).
//!
//! This crate is an engine crate with **no Tauri or SQLite dependency** (CI-checked).
//! It provides:
//! - A pure, deterministic CRDT/LWW core (`clock`, `ops`, `state`, `merge`) shared
//!   by both hosted live sync and OneDrive sync.
//! - Optional end-to-end encryption (`crypto::E2eeVault`) using Argon2id key wrapping
//!   and XChaCha20-Poly1305 authenticated encryption.
//! - A hosted sync client and coordinator (`client`, `engine::SyncEngine`) exposing
//!   `record`, `sync_now`, `subscribe`, and `status`.

pub mod client;
pub mod clock;
pub mod crypto;
pub mod engine;
pub mod error;
pub mod merge;
pub mod onedrive_format;
pub mod ops;
pub mod state;

pub use client::{PullResponse, PushResponse, SyncClient, WireOp};
pub use clock::{DeviceId, Hlc, HlcClock};
pub use crypto::{E2eeVault, EncryptedOp, KdfParams, VaultMetadata};
pub use engine::{SubscriptionId, SyncConfig, SyncEngine, SyncReport, SyncStatus};
pub use error::SyncError;
pub use merge::{merge, merge_snapshot, merge_uploaded, release_held_ops, MergeOutcome};
pub use onedrive_format::{
    cover_file_path, device_folder_path, is_valid_cover_filename, ops_file_path,
    parse_sync_file_kind, plan_compaction, snapshot_file_path, validate_device_id, CompactionPlan,
    DecodedEnvelope, RemoteSyncFile, SyncEnvelope, SyncEnvelopeHeader, SyncEnvelopePayload,
    SyncFileKind, DEFAULT_COMPACT_MAX_OPS_BYTES, DEFAULT_COMPACT_MAX_OPS_FILES,
    MAX_SYNC_COVER_BYTES, SYNC_COVERS_DIR, SYNC_ROOT_DIR,
};
pub use ops::{
    local_folder_source_key, onedrive_source_key, station_key, station_key_id, subsonic_source_key,
    webdav_source_key, AlbumProfileField, ArtistProfileField, DbVersion, EqPresetSnapshot,
    LocalChange, LoudnessSettingsSnapshot, MusicSourceSnapshot, OpId, PlaylistSnapshot,
    RadioStationSnapshot, SmartPlaylistSnapshot, SourceAppearance, SyncKey, SyncOp, SyncPayload,
    ThemeSnapshot, CURRENT_SCHEMA_VERSION,
};
pub use state::{is_valid_sync_key_hint, LwwRegister, PlayHistoryEntry, SyncedState};
