//! Pure OneDrive AppFolder sync protocol, envelope framing, and compaction
//! planning (#2825).
//!
//! No Tauri, SQLite, or HTTP dependencies: every Graph path is formatted with
//! explicit forward slashes (`/`) and validated device IDs so Windows/Linux
//! path separator differences can never leak into AppFolder keys.

use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::clock::DeviceId;
use crate::error::SyncError;
use crate::ops::{wire_schema_version, DbVersion, SyncOp, CURRENT_SCHEMA_VERSION};
use crate::state::SyncedState;

/// Top-level folder under OneDrive AppFolder (`/Apps/Luminous Music Player/sync`).
pub const SYNC_ROOT_DIR: &str = "sync";

/// Shared content-addressed folder for synced custom cover images (`sync/covers`).
pub const SYNC_COVERS_DIR: &str = "sync/covers";

/// Hard per-file size limit for synced custom cover images (2 MiB).
pub const MAX_SYNC_COVER_BYTES: u64 = 2 * 1024 * 1024;

/// Compact a device's folder once it accumulates this many `ops-*.json.gz` files.
pub const DEFAULT_COMPACT_MAX_OPS_FILES: usize = 20;

/// Compact a device's folder once its `ops-*.json.gz` files reach this total byte size.
pub const DEFAULT_COMPACT_MAX_OPS_BYTES: u64 = 1024 * 1024;

const MAGIC: &[u8; 6] = b"LSYN1\n";
const FORMAT_VERSION: u32 = 1;

/// Self-describing header written before the gzipped payload in every sync file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncEnvelopeHeader {
    pub format_version: u32,
    pub schema_version: u32,
    pub device_id: DeviceId,
    pub created_at_ms: u64,
    pub payload_sha256: String,
    pub payload_len: u64,
}

/// Payload carried inside a OneDrive sync envelope.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncEnvelopePayload {
    Ops { ops: Vec<SyncOp> },
    Snapshot { state: Box<SyncedState> },
}

impl SyncEnvelopePayload {
    /// The sync schema version a reader needs. An envelope is accepted or
    /// refused whole, so it takes the highest of its contents.
    fn schema_version(&self) -> u32 {
        match self {
            Self::Ops { ops } => ops.iter().map(|op| op.schema_version).max().unwrap_or(1),
            Self::Snapshot { state } => wire_schema_version(state.min_writer_version),
        }
    }
}

/// Verified, decoded envelope returned by [`SyncEnvelope::decode`].
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedEnvelope {
    pub header: SyncEnvelopeHeader,
    pub payload: SyncEnvelopePayload,
}

/// Kind of file stored under `sync/<device-id>/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncFileKind {
    Ops { timestamp_ms: u64 },
    Snapshot { timestamp_ms: u64 },
}

/// Metadata for a single file in a remote `sync/<device-id>/` folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteSyncFile {
    pub item_id: String,
    pub name: String,
    pub size_bytes: u64,
}

/// Files to delete from `sync/<device-id>/` after a new snapshot is uploaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactionPlan {
    pub delete_item_ids: Vec<String>,
    pub superseded_ops_files: usize,
    pub superseded_ops_bytes: u64,
    pub superseded_total_bytes: u64,
}

/// Validates that `device_id` is safe to embed as a single Graph path segment.
pub fn validate_device_id(device_id: &DeviceId) -> Result<&str, SyncError> {
    let raw = device_id.as_str();
    if raw.is_empty()
        || raw.len() > 128
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(SyncError::InvalidInput(format!(
            "invalid sync device_id '{raw}'"
        )));
    }
    Ok(raw)
}

/// Returns the AppFolder-relative path for a device's sync folder (`sync/<device-id>`).
pub fn device_folder_path(device_id: &DeviceId) -> Result<String, SyncError> {
    let id = validate_device_id(device_id)?;
    Ok(format!("{SYNC_ROOT_DIR}/{id}"))
}

/// Returns the AppFolder-relative path for an immutable op-batch file.
pub fn ops_file_path(
    device_id: &DeviceId,
    created_at_ms: u64,
    batch_id: &str,
) -> Result<String, SyncError> {
    let id = validate_device_id(device_id)?;
    if batch_id.is_empty()
        || batch_id.len() > 64
        || !batch_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(SyncError::InvalidInput(format!(
            "invalid sync batch_id '{batch_id}'"
        )));
    }
    Ok(format!(
        "{SYNC_ROOT_DIR}/{id}/ops-{created_at_ms:016}-{batch_id}.json.gz"
    ))
}

/// Returns the AppFolder-relative path for a device's compacted snapshot file.
pub fn snapshot_file_path(device_id: &DeviceId, created_at_ms: u64) -> Result<String, SyncError> {
    let id = validate_device_id(device_id)?;
    Ok(format!(
        "{SYNC_ROOT_DIR}/{id}/snapshot-{created_at_ms:016}.json.gz"
    ))
}

/// Validates that `name` is a safe content-addressed custom cover filename of
/// the form `custom-<lowercase-hex>.<ext>` with no path separators or `..`.
pub fn is_valid_cover_filename(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("custom-") else {
        return false;
    };
    let Some((hex, ext)) = rest.split_once('.') else {
        return false;
    };
    if hex.is_empty()
        || hex.len() > 64
        || !hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return false;
    }
    matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp")
}

/// Returns the AppFolder-relative path for a synced custom cover file (`sync/covers/<filename>`).
pub fn cover_file_path(filename: &str) -> Result<String, SyncError> {
    if !is_valid_cover_filename(filename) {
        return Err(SyncError::InvalidInput(format!(
            "invalid sync cover filename '{filename}'"
        )));
    }
    Ok(format!("{SYNC_COVERS_DIR}/{filename}"))
}

/// Classifies a filename inside `sync/<device-id>/`, ignoring unrelated or temp files.
pub fn parse_sync_file_kind(name: &str) -> Option<SyncFileKind> {
    if let Some(rest) = name.strip_prefix("ops-") {
        let ts_str = rest.split('-').next()?;
        let timestamp_ms = ts_str.parse::<u64>().ok()?;
        if name.ends_with(".json.gz") {
            return Some(SyncFileKind::Ops { timestamp_ms });
        }
    } else if let Some(rest) = name.strip_prefix("snapshot-") {
        let ts_str = rest.strip_suffix(".json.gz")?;
        let timestamp_ms = ts_str.parse::<u64>().ok()?;
        return Some(SyncFileKind::Snapshot { timestamp_ms });
    }
    None
}

/// Plans compaction for a device's own `sync/<device-id>/` folder.
///
/// Returns `None` when the folder is within budget. When `Some`, callers must
/// upload the new snapshot *first* and only then delete `delete_item_ids`.
pub fn plan_compaction(
    files: &[RemoteSyncFile],
    max_ops_files: usize,
    max_ops_bytes: u64,
) -> Option<CompactionPlan> {
    let mut ops_files = Vec::new();
    let mut snapshot_files = Vec::new();
    let mut ops_bytes = 0u64;
    let mut snapshot_bytes = 0u64;

    for f in files {
        match parse_sync_file_kind(&f.name) {
            Some(SyncFileKind::Ops { .. }) => {
                ops_bytes = ops_bytes.saturating_add(f.size_bytes);
                ops_files.push(f.item_id.clone());
            }
            Some(SyncFileKind::Snapshot { timestamp_ms }) => {
                snapshot_bytes = snapshot_bytes.saturating_add(f.size_bytes);
                snapshot_files.push((timestamp_ms, f.item_id.clone()));
            }
            None => {}
        }
    }

    let needs_compact =
        ops_files.len() >= max_ops_files || ops_bytes >= max_ops_bytes || snapshot_files.len() > 1;
    if !needs_compact {
        return None;
    }

    let mut delete_item_ids = ops_files.clone();
    for (_, id) in snapshot_files {
        delete_item_ids.push(id);
    }

    Some(CompactionPlan {
        delete_item_ids,
        superseded_ops_files: ops_files.len(),
        superseded_ops_bytes: ops_bytes,
        superseded_total_bytes: ops_bytes.saturating_add(snapshot_bytes),
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Encodes and verifies `LSYN1` gzipped sync envelopes.
pub struct SyncEnvelope;

impl SyncEnvelope {
    /// Encodes a batch of [`SyncOp`]s into a checksummed `LSYN1` envelope.
    pub fn encode_ops(
        device_id: &DeviceId,
        created_at_ms: u64,
        ops: &[SyncOp],
    ) -> Result<Vec<u8>, SyncError> {
        validate_device_id(device_id)?;
        Self::encode_payload(
            device_id,
            created_at_ms,
            &SyncEnvelopePayload::Ops { ops: ops.to_vec() },
        )
    }

    /// Encodes a compacted [`SyncedState`] snapshot into a checksummed `LSYN1` envelope.
    pub fn encode_snapshot(
        device_id: &DeviceId,
        created_at_ms: u64,
        state: &SyncedState,
    ) -> Result<Vec<u8>, SyncError> {
        validate_device_id(device_id)?;
        Self::encode_payload(
            device_id,
            created_at_ms,
            &SyncEnvelopePayload::Snapshot {
                state: Box::new(state.clone()),
            },
        )
    }

    fn encode_payload(
        device_id: &DeviceId,
        created_at_ms: u64,
        payload: &SyncEnvelopePayload,
    ) -> Result<Vec<u8>, SyncError> {
        let json = serde_json::to_vec(payload)?;
        let sha = sha256_hex(&json);
        let header = SyncEnvelopeHeader {
            format_version: FORMAT_VERSION,
            schema_version: payload.schema_version(),
            device_id: device_id.clone(),
            created_at_ms,
            payload_sha256: sha,
            payload_len: json.len() as u64,
        };
        let header_json = serde_json::to_vec(&header)?;

        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&json)
            .map_err(|e| SyncError::InvalidInput(format!("gzip encode failed: {e}")))?;
        let compressed = gz
            .finish()
            .map_err(|e| SyncError::InvalidInput(format!("gzip finish failed: {e}")))?;

        let mut out = Vec::with_capacity(MAGIC.len() + header_json.len() + 1 + compressed.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&header_json);
        out.push(b'\n');
        out.extend_from_slice(&compressed);
        Ok(out)
    }

    /// Decodes and verifies a `LSYN1` envelope for a build whose database
    /// version is `build`, rejecting truncated or corrupt payloads.
    ///
    /// Returns [`SyncError::NeedsNewerBuild`] for an intact envelope this build
    /// may not read: a newer sync schema, or a snapshot stamped above `build`.
    /// Ops are held one by one instead, by [`crate::merge()`].
    pub fn decode(bytes: &[u8], build: DbVersion) -> Result<DecodedEnvelope, SyncError> {
        let rest = bytes
            .strip_prefix(MAGIC)
            .ok_or_else(|| SyncError::InvalidInput("missing LSYN1 magic header".to_string()))?;
        let nl = rest
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| SyncError::InvalidInput("truncated LSYN1 header".to_string()))?;
        let header: SyncEnvelopeHeader = serde_json::from_slice(&rest[..nl])?;
        if header.format_version != FORMAT_VERSION {
            return Err(SyncError::InvalidInput(format!(
                "unsupported sync envelope format version {}",
                header.format_version
            )));
        }
        if header.schema_version > CURRENT_SCHEMA_VERSION {
            return Err(SyncError::NeedsNewerBuild);
        }

        let compressed = &rest[nl + 1..];
        let mut decoder = GzDecoder::new(compressed);
        let mut raw = Vec::new();
        decoder
            .read_to_end(&mut raw)
            .map_err(|e| SyncError::InvalidInput(format!("corrupt gzip sync payload: {e}")))?;

        if raw.len() as u64 != header.payload_len {
            return Err(SyncError::InvalidInput(format!(
                "sync payload length mismatch: expected {}, got {}",
                header.payload_len,
                raw.len()
            )));
        }
        let actual_sha = sha256_hex(&raw);
        if actual_sha != header.payload_sha256 {
            return Err(SyncError::InvalidInput(
                "sync payload SHA-256 mismatch".to_string(),
            ));
        }

        let payload: SyncEnvelopePayload = serde_json::from_slice(&raw)?;
        if matches!(&payload, SyncEnvelopePayload::Snapshot { state } if state.min_writer_version > build)
        {
            return Err(SyncError::NeedsNewerBuild);
        }
        Ok(DecodedEnvelope { header, payload })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Hlc;
    use crate::ops::{LocalChange, OpId, SyncPayload};

    #[test]
    fn device_id_validation_rejects_path_traversal_and_separators() {
        assert!(validate_device_id(&DeviceId::new("pc-win_1")).is_ok());
        assert!(validate_device_id(&DeviceId::new("")).is_err());
        assert!(validate_device_id(&DeviceId::new("../evil")).is_err());
        assert!(validate_device_id(&DeviceId::new("a/b")).is_err());
        assert!(validate_device_id(&DeviceId::new("a\\b")).is_err());
    }

    #[test]
    fn graph_paths_always_use_forward_slashes() {
        let dev = DeviceId::new("dev-win-1");
        assert_eq!(device_folder_path(&dev).unwrap(), "sync/dev-win-1");
        assert_eq!(
            ops_file_path(&dev, 42, "abc").unwrap(),
            "sync/dev-win-1/ops-0000000000000042-abc.json.gz"
        );
        assert_eq!(
            snapshot_file_path(&dev, 99).unwrap(),
            "sync/dev-win-1/snapshot-0000000000000099.json.gz"
        );
    }

    #[test]
    fn envelope_round_trip_and_truncation_rejection() {
        let dev = DeviceId::new("pc-1");
        let op = SyncOp::new(
            OpId::new("op-1"),
            dev.clone(),
            Hlc::new(1000, 0, dev.clone()),
            SyncPayload::from_local_change(&LocalChange::SetSongRating {
                sync_key: "aud:abc".to_string(),
                rating: Some(8),
            })
            .unwrap(),
        );
        let bytes = SyncEnvelope::encode_ops(&dev, 1000, std::slice::from_ref(&op)).unwrap();
        let decoded = SyncEnvelope::decode(&bytes, 123).unwrap();
        assert_eq!(decoded.header.device_id, dev);
        assert_eq!(decoded.payload, SyncEnvelopePayload::Ops { ops: vec![op] });

        // Truncated or bit-flipped envelopes are rejected cleanly.
        assert!(SyncEnvelope::decode(&bytes[..bytes.len() - 4], 123).is_err());
        let mut corrupt = bytes.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0xFF;
        assert!(SyncEnvelope::decode(&corrupt, 123).is_err());
    }

    fn header_schema_version(bytes: &[u8]) -> u32 {
        let rest = bytes.strip_prefix(MAGIC).unwrap();
        let end = rest.iter().position(|&b| b == b'\n').unwrap();
        serde_json::from_slice::<SyncEnvelopeHeader>(&rest[..end])
            .unwrap()
            .schema_version
    }

    #[test]
    fn only_stamped_envelopes_are_refused_by_released_builds() {
        let dev = DeviceId::new("pc-1");
        let op = SyncOp::new(
            OpId::new("op-1"),
            dev.clone(),
            Hlc::new(1000, 0, dev.clone()),
            SyncPayload::DeletePlaylist {
                playlist_id: "p".into(),
            },
        );
        let stamped = SyncOp {
            op_id: OpId::new("op-2"),
            ..op.clone()
        }
        .with_min_writer_version(130);

        let plain = SyncEnvelope::encode_ops(&dev, 1, std::slice::from_ref(&op)).unwrap();
        assert_eq!(header_schema_version(&plain), 1);
        let mixed = SyncEnvelope::encode_ops(&dev, 1, &[op, stamped]).unwrap();
        assert_eq!(header_schema_version(&mixed), 2);
        assert!(
            SyncEnvelope::decode(&mixed, 123).is_ok(),
            "this build holds the stamped op on its own"
        );
    }

    #[test]
    fn a_snapshot_is_readable_from_its_stamp_on() {
        let dev = DeviceId::new("pc-1");
        let plain = SyncEnvelope::encode_snapshot(&dev, 1, &SyncedState::default()).unwrap();
        assert_eq!(header_schema_version(&plain), 1);

        let state = SyncedState {
            min_writer_version: 130,
            ..Default::default()
        };
        let bytes = SyncEnvelope::encode_snapshot(&dev, 1, &state).unwrap();
        assert_eq!(header_schema_version(&bytes), 2);
        assert!(matches!(
            SyncEnvelope::decode(&bytes, 129),
            Err(SyncError::NeedsNewerBuild)
        ));
        assert!(SyncEnvelope::decode(&bytes, 130).is_ok());
    }

    #[test]
    fn compaction_plans_deletion_when_ops_exceed_budget() {
        let files = vec![
            RemoteSyncFile {
                item_id: "id-s1".into(),
                name: "snapshot-0000000000000001.json.gz".into(),
                size_bytes: 500,
            },
            RemoteSyncFile {
                item_id: "id-o1".into(),
                name: "ops-0000000000000002-a.json.gz".into(),
                size_bytes: 600,
            },
            RemoteSyncFile {
                item_id: "id-o2".into(),
                name: "ops-0000000000000003-b.json.gz".into(),
                size_bytes: 600,
            },
            RemoteSyncFile {
                item_id: "id-other".into(),
                name: "notes.txt".into(),
                size_bytes: 9999,
            },
        ];
        assert!(plan_compaction(&files, 10, 2000).is_none());
        let plan = plan_compaction(&files, 2, 2000).expect("count threshold triggers");
        assert_eq!(plan.superseded_ops_files, 2);
        assert_eq!(plan.superseded_ops_bytes, 1200);
        assert_eq!(plan.superseded_total_bytes, 1700);
        assert_eq!(plan.delete_item_ids, vec!["id-o1", "id-o2", "id-s1"]);
    }

    #[test]
    fn validates_cover_filenames_and_builds_paths() {
        assert!(is_valid_cover_filename("custom-0123456789abcdef.jpg"));
        assert!(is_valid_cover_filename("custom-deadbeef.png"));
        assert!(!is_valid_cover_filename("../custom-0123456789abcdef.jpg"));
        assert!(!is_valid_cover_filename("custom-0123/4567.jpg"));
        assert!(!is_valid_cover_filename("custom-0123456789abcdef.JPG"));
        assert!(!is_valid_cover_filename("custom-ABCDEF.jpg"));
        assert!(!is_valid_cover_filename("custom-0123.exe"));
        assert!(!is_valid_cover_filename("other-0123.jpg"));
        assert_eq!(
            cover_file_path("custom-0123456789abcdef.jpg").unwrap(),
            "sync/covers/custom-0123456789abcdef.jpg"
        );
        assert!(cover_file_path("../evil.jpg").is_err());
    }
}
