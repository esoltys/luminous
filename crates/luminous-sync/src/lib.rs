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
pub mod ops;
pub mod state;

pub use client::{PullResponse, PushResponse, SyncClient, WireOp};
pub use clock::{DeviceId, Hlc, HlcClock};
pub use crypto::{E2eeVault, EncryptedOp, KdfParams, VaultMetadata};
pub use engine::{SubscriptionId, SyncConfig, SyncEngine, SyncReport, SyncStatus};
pub use error::SyncError;
pub use merge::{merge, MergeOutcome};
pub use ops::{
    AlbumProfileField, ArtistProfileField, EqPresetSnapshot, LocalChange, OpId, PlaylistSnapshot,
    RadioStationSnapshot, SmartPlaylistSnapshot, SyncKey, SyncOp, SyncPayload,
    CURRENT_SCHEMA_VERSION,
};
pub use state::{LwwRegister, PlayHistoryEntry, SyncedState};
