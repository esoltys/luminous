//! Automatic library database backups to Microsoft OneDrive AppFolder.
//!
//! Encapsulates:
//! - Consistent SQLite snapshotting via `rusqlite::backup::Backup` (never copying live files)
//! - Self-describing gzipped `.lbak` envelopes with SHA-256 integrity checks
//! - Resumable Graph upload sessions (persisting session URL + staged file across interruptions)
//! - Daily + post-large-import idle scheduling and retention pruning (default 7 snapshots)
//! - Schema-checked restore into a staged profile with per-machine paths/settings extracted
//!   as suggestions rather than applied blindly

use crate::user_error::UserError;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use luminous_remote::onedrive::{
    DriveItem, GraphClient, GraphError, APP_FOLDER_SCOPE, DEFAULT_UPLOAD_CHUNK_SIZE,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

use crate::db::{Database, CURRENT_SCHEMA_VERSION};
use crate::onedrive::{format_graph_error, OneDriveManager};

const MAGIC: &[u8; 6] = b"LBAK1\n";
const FORMAT_VERSION: u32 = 2;
const BACKUP_FOLDER: &str = "backups";
const DEFAULT_RETENTION_COUNT: usize = 7;
const DAILY_INTERVAL_SECS: u64 = 24 * 60 * 60;
const LARGE_IMPORT_TRACK_DELTA: u64 = 25;
const SCHEDULER_POLL_INTERVAL: Duration = Duration::from_secs(60);
const HEADER_PEEK_BYTES: u64 = 2048;

const KEY_ENABLED: &str = "onedrive_backup_enabled";
const KEY_LAST_AT: &str = "onedrive_backup_last_at";
const KEY_LAST_SIZE: &str = "onedrive_backup_last_size";
const KEY_LAST_ERROR: &str = "onedrive_backup_last_error";
const KEY_LAST_SONG_COUNT: &str = "onedrive_backup_last_song_count";
const KEY_PENDING_SESSION: &str = "onedrive_backup_pending_session";
const KEY_MACHINE_NICKNAME: &str = "onedrive_machine_nickname";

const PENDING_BACKUP_FILE: &str = "onedrive-backup-pending.lbak";
const PENDING_RESTORE_DB: &str = "luminous.db.pending-restore";
pub(crate) const PENDING_COVERS_DIR: &str = "covers.pending-restore";
const PENDING_SUGGESTIONS_FILE: &str = "onedrive-restore-suggestions.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupHeader {
    pub format_version: u32,
    pub schema_version: i32,
    pub app_version: String,
    pub created_at_epoch: u64,
    pub created_at_iso: String,
    pub uncompressed_size: u64,
    pub uncompressed_sha256: String,
    /// Compressed byte length of the SQLite database stream in v2 envelopes
    /// when a trailing custom-covers stream is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db_compressed_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_covers_uncompressed_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_covers_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupProgress {
    pub phase: String,
    pub uploaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreProgress {
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveBackupStatus {
    pub enabled: bool,
    pub busy: bool,
    pub last_backup_at_epoch: Option<u64>,
    pub last_backup_size_bytes: Option<u64>,
    pub last_error: Option<String>,
    pub retention_count: usize,
    pub machine_nickname: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupSnapshotInfo {
    pub item_id: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub created_at_epoch: Option<u64>,
    pub created_at_iso: Option<String>,
    pub app_version: Option<String>,
    pub schema_version: Option<i32>,
    pub compatible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderMapping {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSuggestions {
    pub folders: Vec<String>,
    /// Subset of `folders` that do not exist on this machine (e.g. Windows paths
    /// on Linux or an unplugged drive), computed when suggestions are loaded.
    #[serde(default)]
    pub missing_folders: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_library_path: Option<String>,
    pub audio_output_backend: Option<String>,
    pub audio_output_device_id: Option<String>,
    pub source_app_version: String,
    pub source_created_at_iso: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_machine_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingUploadSession {
    file_name: String,
    upload_url: String,
    envelope_sha256: String,
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn format_utc_iso(epoch: u64) -> String {
    jiff::Timestamp::from_second(epoch as i64)
        .map(|ts| ts.to_string())
        .unwrap_or_else(|_| epoch.to_string())
}

fn format_backup_filename(epoch: u64, app_version: &str) -> String {
    let ts = jiff::Timestamp::from_second(epoch as i64)
        .map(|t| t.strftime("%Y-%m-%dT%H-%M-%SZ").to_string())
        .unwrap_or_else(|_| epoch.to_string());
    let safe_ver: String = app_version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("luminous-backup-{ts}-v{safe_ver}.lbak")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Serializes a `BackupHeader` + gzip-compressed SQLite payload into the `.lbak`
/// envelope: `LBAK1\n` + 4-byte LE header length + JSON header + gzip bytes.
pub fn encode_snapshot(header: &BackupHeader, gzip_payload: &[u8]) -> Result<Vec<u8>, String> {
    let header_json =
        serde_json::to_vec(header).map_err(|e| format!("Failed to encode backup header: {e}"))?;
    let header_len = u32::try_from(header_json.len())
        .map_err(|_| "Backup header exceeds maximum size".to_string())?;
    let mut out = Vec::with_capacity(MAGIC.len() + 4 + header_json.len() + gzip_payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&header_len.to_le_bytes());
    out.extend_from_slice(&header_json);
    out.extend_from_slice(gzip_payload);
    Ok(out)
}

/// A backup file that can't be read; `detail` goes to the log.
fn unreadable(detail: impl std::fmt::Display) -> String {
    log::warn!("Unreadable backup: {detail}");
    UserError::BackupUnreadable.into()
}

/// Parses only the `BackupHeader` from the leading bytes of a `.lbak` file.
pub fn parse_snapshot_header(prefix: &[u8]) -> Result<(BackupHeader, usize), String> {
    if prefix.len() < MAGIC.len() + 4 || &prefix[..MAGIC.len()] != MAGIC {
        return Err(unreadable("Not a valid Luminous backup file."));
    }
    let len_bytes: [u8; 4] = prefix[MAGIC.len()..MAGIC.len() + 4]
        .try_into()
        .map_err(|_| unreadable("Truncated backup header."))?;
    let header_len = u32::from_le_bytes(len_bytes) as usize;
    let payload_offset = MAGIC.len() + 4 + header_len;
    if prefix.len() < payload_offset {
        return Err(unreadable("Truncated backup header."));
    }
    let header: BackupHeader = serde_json::from_slice(&prefix[MAGIC.len() + 4..payload_offset])
        .map_err(|e| unreadable(format!("Corrupt backup header: {e}")))?;
    if header.format_version == 0 {
        return Err(unreadable("Backup format version 0."));
    }
    if header.format_version > FORMAT_VERSION {
        log::warn!("Backup format version {} is newer", header.format_version);
        return Err(UserError::BackupNewer.into());
    }
    Ok((header, payload_offset))
}

struct TempFileGuard(std::path::PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Encodes referenced `custom-*` cover files from `covers_dir` into a simple
/// length-prefixed binary stream: `u32 count`, then `[u16 name_len, name, u32 data_len, data]`.
/// Returns `None` when there are no custom covers to bundle.
fn encode_custom_covers_archive(conn: &Connection, covers_dir: &Path) -> Option<Vec<u8>> {
    let Ok(names) = crate::custom_cover::referenced_filenames(conn) else {
        return None;
    };
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for name in names {
        if !is_safe_custom_cover_filename(&name) {
            continue;
        }
        if let Ok(bytes) = std::fs::read(covers_dir.join(&name)) {
            entries.push((name, bytes));
        }
    }
    if entries.is_empty() {
        return None;
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let count = u32::try_from(entries.len()).ok()?;
    let mut out = Vec::new();
    out.extend_from_slice(&count.to_le_bytes());
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let Ok(name_len) = u16::try_from(name_bytes.len()) else {
            continue;
        };
        let Ok(data_len) = u32::try_from(data.len()) else {
            continue;
        };
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&data);
    }
    Some(out)
}

fn is_safe_custom_cover_filename(name: &str) -> bool {
    name.starts_with(crate::custom_cover::FILE_PREFIX)
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.is_empty()
}

fn decode_custom_covers_archive(raw: &[u8], dest_dir: &Path) -> Result<(), String> {
    if raw.len() < 4 {
        return Err(unreadable("Custom covers archive is truncated."));
    }
    let count = u32::from_le_bytes(raw[..4].try_into().unwrap()) as usize;
    let mut pos = 4usize;
    let _ = std::fs::remove_dir_all(dest_dir);
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to prepare custom covers restore directory: {e}"))?;

    for _ in 0..count {
        if pos + 2 > raw.len() {
            return Err(unreadable("Custom covers archive is truncated."));
        }
        let name_len = u16::from_le_bytes(raw[pos..pos + 2].try_into().unwrap()) as usize;
        pos += 2;
        if pos + name_len + 4 > raw.len() {
            return Err(unreadable("Custom covers archive is truncated."));
        }
        let name = std::str::from_utf8(&raw[pos..pos + name_len])
            .map_err(|_| unreadable("Custom covers archive contains invalid filename."))?;
        pos += name_len;
        let data_len = u32::from_le_bytes(raw[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        if pos + data_len > raw.len() {
            return Err(unreadable("Custom covers archive is truncated."));
        }
        let data = &raw[pos..pos + data_len];
        pos += data_len;

        if !is_safe_custom_cover_filename(name) {
            return Err(format!("Unsafe custom cover filename in backup: {name}"));
        }
        std::fs::write(dest_dir.join(name), data)
            .map_err(|e| format!("Failed to stage custom cover {name}: {e}"))?;
    }
    Ok(())
}

fn gzip_compress(bytes: &[u8], label: &str) -> Result<Vec<u8>, String> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(bytes)
        .map_err(|e| format!("Failed to compress {label}: {e}"))?;
    encoder
        .finish()
        .map_err(|e| format!("Failed to finish {label} compression: {e}"))
}

/// Takes a consistent snapshot of `db` using SQLite's online backup API,
/// compresses it (plus any referenced `custom-*` cover files) with gzip,
/// and returns the header + `.lbak` envelope bytes.
pub fn create_snapshot_bytes(
    db: &Database,
    app_data_dir: &Path,
    app_version: &str,
) -> Result<(BackupHeader, Vec<u8>), String> {
    let temp_path = std::env::temp_dir().join(format!("luminous-snap-{}.db", uuid::Uuid::new_v4()));
    let _temp_guard = TempFileGuard(temp_path.clone());

    let (covers_raw, machine_name) = {
        let src = db
            .pool
            .get()
            .map_err(|e| format!("Failed to acquire database connection: {e}"))?;
        let mut dst = Connection::open(&temp_path)
            .map_err(|e| format!("Failed to open snapshot destination: {e}"))?;
        let backup = rusqlite::backup::Backup::new(&src, &mut dst)
            .map_err(|e| format!("Failed to initialize SQLite online backup: {e}"))?;
        backup
            .run_to_completion(256, Duration::from_millis(5), None)
            .map_err(|e| format!("SQLite online backup failed: {e}"))?;
        drop(backup);
        // Saved passwords and sign-ins never leave the machine.
        crate::secrets::strip(&dst)
            .map_err(|e| format!("Failed to remove sign-ins from the snapshot: {e}"))?;
        (
            encode_custom_covers_archive(&src, &app_data_dir.join("covers")),
            read_machine_nickname(&src),
        )
    };

    let raw_bytes =
        std::fs::read(&temp_path).map_err(|e| format!("Failed to read snapshot file: {e}"))?;
    let uncompressed_sha256 = sha256_hex(&raw_bytes);
    let uncompressed_size = raw_bytes.len() as u64;

    let mut payload_bytes = gzip_compress(&raw_bytes, "snapshot")?;

    let (db_compressed_size, custom_covers_uncompressed_size, custom_covers_sha256) =
        if let Some(raw_covers) = covers_raw {
            let db_gz_len = payload_bytes.len() as u64;
            let covers_sha = sha256_hex(&raw_covers);
            let covers_len = raw_covers.len() as u64;
            let covers_gz = gzip_compress(&raw_covers, "custom covers")?;
            payload_bytes.extend_from_slice(&covers_gz);
            (Some(db_gz_len), Some(covers_len), Some(covers_sha))
        } else {
            (None, None, None)
        };

    let created_at_epoch = now_epoch();
    let header = BackupHeader {
        format_version: FORMAT_VERSION,
        schema_version: db.schema_version,
        app_version: app_version.to_string(),
        created_at_epoch,
        created_at_iso: format_utc_iso(created_at_epoch),
        uncompressed_size,
        uncompressed_sha256,
        db_compressed_size,
        custom_covers_uncompressed_size,
        custom_covers_sha256,
        machine_name,
    };
    let envelope = encode_snapshot(&header, &payload_bytes)?;
    Ok((header, envelope))
}

/// Verifies a `.lbak` snapshot (format, schema compatibility, gzip stream,
/// SHA-256, and SQLite `PRAGMA quick_check`) and writes the verified SQLite
/// database to `dest_db_path` (plus any bundled custom covers to `covers.pending-restore/`
/// in the same parent directory).
pub fn decode_and_verify_snapshot(
    envelope: &[u8],
    dest_db_path: &Path,
) -> Result<BackupHeader, String> {
    let (header, payload_offset) = parse_snapshot_header(envelope)?;
    if header.schema_version > CURRENT_SCHEMA_VERSION {
        log::warn!(
            "Backup is from a newer Luminous (schema v{}, app v{})",
            header.schema_version,
            header.app_version
        );
        return Err(UserError::BackupNewer.into());
    }

    let payload_slice = &envelope[payload_offset..];
    if payload_slice.is_empty() {
        return Err(unreadable(
            "The backup file is truncated (missing database payload).",
        ));
    }

    let (gz_slice, covers_gz_slice) = match header.db_compressed_size {
        Some(db_len) => {
            let split = usize::try_from(db_len)
                .map_err(|_| unreadable("Backup database length is out of range."))?;
            if split > payload_slice.len() {
                return Err(unreadable(
                    "The backup file is truncated (incomplete database stream).",
                ));
            }
            (&payload_slice[..split], Some(&payload_slice[split..]))
        }
        None => (payload_slice, None),
    };

    let mut decoder = GzDecoder::new(gz_slice);
    let mut raw_bytes = Vec::new();
    decoder.read_to_end(&mut raw_bytes).map_err(|_| {
        unreadable("The backup file is corrupt or truncated and could not be decompressed.")
    })?;

    if raw_bytes.len() as u64 != header.uncompressed_size
        || sha256_hex(&raw_bytes) != header.uncompressed_sha256
    {
        return Err(unreadable(
            "The backup file is corrupt or truncated (checksum verification failed).",
        ));
    }

    if let Some(parent) = dest_db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to prepare restore directory: {e}"))?;
        let pending_covers = parent.join(PENDING_COVERS_DIR);
        let _ = std::fs::remove_dir_all(&pending_covers);

        if let (Some(covers_gz), Some(expected_size), Some(expected_sha)) = (
            covers_gz_slice,
            header.custom_covers_uncompressed_size,
            header.custom_covers_sha256.as_deref(),
        ) {
            let mut c_dec = GzDecoder::new(covers_gz);
            let mut raw_covers = Vec::new();
            c_dec.read_to_end(&mut raw_covers).map_err(|_| {
                unreadable(
                    "The backup file is corrupt or truncated (custom covers decompression failed).",
                )
            })?;
            if raw_covers.len() as u64 != expected_size || sha256_hex(&raw_covers) != expected_sha {
                return Err(unreadable(
                    "The backup file is corrupt or truncated (custom covers checksum failed).",
                ));
            }
            decode_custom_covers_archive(&raw_covers, &pending_covers)?;
        }
    }
    std::fs::write(dest_db_path, &raw_bytes)
        .map_err(|e| format!("Failed to write restored database: {e}"))?;

    let check_result: Result<(), String> = (|| {
        let conn = Connection::open(dest_db_path)
            .map_err(|e| format!("Restored file is not a valid SQLite database: {e}"))?;
        let qc: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(|e| format!("SQLite integrity check failed: {e}"))?;
        if !qc.eq_ignore_ascii_case("ok") {
            return Err(format!("SQLite integrity check failed: {qc}"));
        }
        let db_schema: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_version",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if db_schema > CURRENT_SCHEMA_VERSION {
            return Err(format!(
                "This backup uses a newer database schema (v{db_schema}) than this build supports (v{CURRENT_SCHEMA_VERSION})."
            ));
        }
        Ok(())
    })();

    if let Err(err) = check_result {
        let _ = std::fs::remove_file(dest_db_path);
        if let Some(parent) = dest_db_path.parent() {
            let _ = std::fs::remove_dir_all(parent.join(PENDING_COVERS_DIR));
        }
        return Err(err);
    }

    Ok(header)
}

/// Extracts per-machine library folders and audio output settings as
/// suggestions and strips machine-specific state from `db_path` so paths
/// from another PC are never applied blindly.
pub fn extract_and_strip_machine_state(
    db_path: &Path,
    header: &BackupHeader,
) -> Result<RestoreSuggestions, String> {
    let conn = Connection::open(db_path)
        .map_err(|e| format!("Failed to open staged restore database: {e}"))?;

    let folders = {
        let mut stmt = conn
            .prepare("SELECT path FROM directories ORDER BY id")
            .map_err(|e| format!("Failed to read library folders from backup: {e}"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| format!("Failed to query library folders: {e}"))?;
        rows.filter_map(Result::ok).collect::<Vec<_>>()
    };

    let audio_output_backend: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'audio_output_backend'",
            [],
            |row| row.get(0),
        )
        .ok()
        .filter(|s: &String| !s.is_empty());

    let audio_output_device_id: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'audio_output_device_id'",
            [],
            |row| row.get(0),
        )
        .ok()
        .filter(|s: &String| !s.is_empty());

    let default_library_path = read_app_state(&conn, crate::hierarchy_sidecar::SETTING_KEY)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // Strip machine-specific paths, audio device bindings, window geometry, and
    // transient upload/error state while preserving `onedrive_backup_enabled`
    // and last-backup metadata so backups continue seamlessly after restore.
    conn.execute_batch(
        "DELETE FROM subdirectories;
         DELETE FROM directories;
         DELETE FROM app_state WHERE key IN (
             'audio_output_backend',
             'audio_output_device_id',
             'onedrive_backup_last_error',
             'onedrive_backup_last_song_count',
             'onedrive_backup_pending_session',
             'onedrive_machine_nickname',
             'default_library_path'
         );
         DELETE FROM app_state WHERE key LIKE 'window_%';
         INSERT OR REPLACE INTO app_state (key, value) VALUES ('settings_files_seen', '1');",
    )
    .map_err(|e| format!("Failed to strip per-machine state from restore: {e}"))?;

    Ok(RestoreSuggestions {
        folders,
        missing_folders: Vec::new(),
        default_library_path,
        audio_output_backend,
        audio_output_device_id,
        source_app_version: header.app_version.clone(),
        source_created_at_iso: header.created_at_iso.clone(),
        source_machine_name: header.machine_name.clone(),
    })
}

fn read_app_state(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .ok()
}

fn write_app_state(conn: &Connection, key: &str, value: Option<&str>) {
    match value {
        Some(v) => {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                params![key, v],
            );
        }
        None => {
            let _ = conn.execute("DELETE FROM app_state WHERE key = ?1", params![key]);
        }
    }
}

fn default_machine_name() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn read_machine_nickname(conn: &Connection) -> Option<String> {
    read_app_state(conn, KEY_MACHINE_NICKNAME)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(default_machine_name)
}

pub fn set_machine_nickname(
    app: &AppHandle,
    db: &Database,
    nickname: &str,
) -> Result<OneDriveBackupStatus, String> {
    let conn = db
        .pool
        .get()
        .map_err(|e| format!("Database unavailable: {e}"))?;
    let trimmed = nickname.trim();
    write_app_state(
        &conn,
        KEY_MACHINE_NICKNAME,
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        },
    );
    drop(conn);
    Ok(emit_backup_status(app, db, false))
}

pub fn read_status(db: &Database, busy: bool) -> OneDriveBackupStatus {
    let Ok(conn) = db.pool.get() else {
        return OneDriveBackupStatus {
            enabled: false,
            busy,
            last_backup_at_epoch: None,
            last_backup_size_bytes: None,
            last_error: None,
            retention_count: DEFAULT_RETENTION_COUNT,
            machine_nickname: default_machine_name(),
        };
    };
    let enabled = read_app_state(&conn, KEY_ENABLED).as_deref() == Some("true");
    let last_backup_at_epoch =
        read_app_state(&conn, KEY_LAST_AT).and_then(|v| v.parse::<u64>().ok());
    let last_backup_size_bytes =
        read_app_state(&conn, KEY_LAST_SIZE).and_then(|v| v.parse::<u64>().ok());
    let last_error = read_app_state(&conn, KEY_LAST_ERROR).filter(|s| !s.is_empty());
    let machine_nickname = read_machine_nickname(&conn);
    OneDriveBackupStatus {
        enabled,
        busy,
        last_backup_at_epoch,
        last_backup_size_bytes,
        last_error,
        retention_count: DEFAULT_RETENTION_COUNT,
        machine_nickname,
    }
}

fn emit_backup_status(app: &AppHandle, db: &Database, busy: bool) -> OneDriveBackupStatus {
    let status = read_status(db, busy);
    let _ = app.emit("onedrive-backup-state-changed", &status);
    status
}

/// Clears any persisted backup error and notifies listeners (e.g. after sign-out/sign-in).
pub fn clear_last_error(app: &AppHandle, db: &Database) {
    if let Ok(conn) = db.pool.get() {
        write_app_state(&conn, KEY_LAST_ERROR, None);
    }
    emit_backup_status(app, db, false);
}

/// Manages OneDrive automatic backups, serialization of concurrent backup runs,
/// and restore staging.
pub struct BackupCoordinator {
    op_lock: Mutex<()>,
}

impl BackupCoordinator {
    pub fn new() -> Self {
        Self {
            op_lock: Mutex::new(()),
        }
    }

    pub fn status(&self, db: &Database) -> OneDriveBackupStatus {
        let busy = self.op_lock.try_lock().is_err();
        read_status(db, busy)
    }

    /// Enables or disables automatic OneDrive backups. Turning backups on
    /// requests `Files.ReadWrite.AppFolder` consent if not already granted.
    pub async fn set_enabled(
        &self,
        app: &AppHandle,
        db: &Database,
        onedrive: &OneDriveManager,
        enabled: bool,
    ) -> Result<OneDriveBackupStatus, String> {
        if enabled {
            onedrive.ensure_scope(app, APP_FOLDER_SCOPE).await?;
        }
        let conn = db
            .pool
            .get()
            .map_err(|e| format!("Database unavailable: {e}"))?;
        write_app_state(
            &conn,
            KEY_ENABLED,
            Some(if enabled { "true" } else { "false" }),
        );
        if enabled {
            // Compute sync_key audio hashes in the background whenever OneDrive
            // backup/sync is turned on so backups carry cross-machine identities.
            let _ = crate::ui_preferences::enable_background_sync_key_hashing(&conn);
        } else {
            write_app_state(&conn, KEY_LAST_ERROR, None);
        }
        drop(conn);
        Ok(emit_backup_status(
            app,
            db,
            self.op_lock.try_lock().is_err(),
        ))
    }

    /// Runs a backup immediately (or resumes an interrupted pending upload),
    /// pruning snapshots beyond the retention limit.
    pub async fn backup_now(
        &self,
        app: &AppHandle,
        db: &Database,
        onedrive: &OneDriveManager,
        app_data_dir: &Path,
    ) -> Result<OneDriveBackupStatus, String> {
        let _guard = self.op_lock.lock().await;
        if !onedrive.status().signed_in {
            return Err(UserError::OneDriveSignInRequired.into());
        }
        onedrive.ensure_scope(app, APP_FOLDER_SCOPE).await?;
        emit_backup_status(app, db, true);
        let _ = app.emit(
            "onedrive-backup-progress",
            Some(BackupProgress {
                phase: "snapshot".to_string(),
                uploaded_bytes: 0,
                total_bytes: 0,
            }),
        );

        let result = run_backup_with_graph(
            onedrive.graph(),
            db,
            app_data_dir,
            env!("CARGO_PKG_VERSION"),
            DEFAULT_UPLOAD_CHUNK_SIZE,
            DEFAULT_RETENTION_COUNT,
            |progress| {
                let _ = app.emit("onedrive-backup-progress", Some(progress));
            },
        )
        .await;

        let _ = app.emit("onedrive-backup-progress", Option::<BackupProgress>::None);
        if let Ok(conn) = db.pool.get() {
            match &result {
                Ok(_) => write_app_state(&conn, KEY_LAST_ERROR, None),
                Err(err) => write_app_state(&conn, KEY_LAST_ERROR, Some(err)),
            }
        }
        let status = emit_backup_status(app, db, false);
        result.map(|_| status)
    }

    pub async fn list_backups(
        &self,
        app: &AppHandle,
        onedrive: &OneDriveManager,
        interactive: bool,
    ) -> Result<Vec<BackupSnapshotInfo>, String> {
        if !onedrive.status().signed_in {
            return Err(UserError::OneDriveSignInRequired.into());
        }
        if interactive {
            onedrive.ensure_scope(app, APP_FOLDER_SCOPE).await?;
        } else if !onedrive.has_scope(APP_FOLDER_SCOPE) {
            return Ok(Vec::new());
        }
        let graph = onedrive.graph();
        let mut items: Vec<DriveItem> = graph
            .list_approot_children(BACKUP_FOLDER)
            .await
            .map_err(|e| format_graph_error(&e))?
            .into_iter()
            .filter(|i| i.name.ends_with(".lbak"))
            .collect();
        items.sort_by(|a, b| b.name.cmp(&a.name));

        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let header = graph
                .download_item_range(&item.id, 0, HEADER_PEEK_BYTES - 1)
                .await
                .ok()
                .and_then(|bytes| parse_snapshot_header(&bytes).ok())
                .map(|(h, _)| h);

            let compatible = header
                .as_ref()
                .map(|h| h.schema_version <= CURRENT_SCHEMA_VERSION)
                .unwrap_or(true);

            out.push(BackupSnapshotInfo {
                item_id: item.id,
                file_name: item.name,
                size_bytes: item.size,
                created_at_epoch: header.as_ref().map(|h| h.created_at_epoch),
                created_at_iso: header
                    .as_ref()
                    .map(|h| h.created_at_iso.clone())
                    .or(item.last_modified_date_time),
                app_version: header.as_ref().map(|h| h.app_version.clone()),
                schema_version: header.as_ref().map(|h| h.schema_version),
                compatible,
                machine_name: header.and_then(|h| h.machine_name),
            });
        }
        Ok(out)
    }

    pub async fn restore_backup(
        &self,
        app: &AppHandle,
        app_data_dir: &Path,
        onedrive: &OneDriveManager,
        item_id: &str,
    ) -> Result<RestoreSuggestions, String> {
        let _guard = self.op_lock.lock().await;
        if !onedrive.status().signed_in {
            return Err(UserError::OneDriveSignInRequired.into());
        }
        onedrive.ensure_scope(app, APP_FOLDER_SCOPE).await?;
        let _ = app.emit(
            "onedrive-restore-progress",
            Some(RestoreProgress {
                phase: "downloading".to_string(),
                downloaded_bytes: 0,
                total_bytes: 0,
            }),
        );

        let result: Result<RestoreSuggestions, String> = async {
            let bytes = onedrive
                .graph()
                .download_item_with_progress(item_id, |downloaded_bytes, total_bytes| {
                    let _ = app.emit(
                        "onedrive-restore-progress",
                        Some(RestoreProgress {
                            phase: "downloading".to_string(),
                            downloaded_bytes,
                            total_bytes,
                        }),
                    );
                })
                .await
                .map_err(|e| format_graph_error(&e))?;

            let _ = app.emit(
                "onedrive-restore-progress",
                Some(RestoreProgress {
                    phase: "verifying".to_string(),
                    downloaded_bytes: bytes.len() as u64,
                    total_bytes: bytes.len() as u64,
                }),
            );

            let staged_path = app_data_dir.join(PENDING_RESTORE_DB);
            let header = decode_and_verify_snapshot(&bytes, &staged_path)?;
            let suggestions = extract_and_strip_machine_state(&staged_path, &header)?;

            let has_suggestions = !suggestions.folders.is_empty()
                || suggestions.audio_output_backend.is_some()
                || suggestions.audio_output_device_id.is_some();
            if has_suggestions {
                let suggestions_path = app_data_dir.join(PENDING_SUGGESTIONS_FILE);
                let json = serde_json::to_string_pretty(&suggestions)
                    .map_err(|e| format!("Failed to serialize restore suggestions: {e}"))?;
                std::fs::write(&suggestions_path, json)
                    .map_err(|e| format!("Failed to save restore suggestions: {e}"))?;
            } else {
                clear_pending_suggestions(app_data_dir);
            }
            Ok(suggestions)
        }
        .await;

        let _ = app.emit("onedrive-restore-progress", Option::<RestoreProgress>::None);
        result
    }
}

impl Default for BackupCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

/// Core backup execution against `GraphClient` (separated from `AppHandle` for
/// direct round-trip and resumable-upload testing).
pub async fn run_backup_with_graph(
    graph: &GraphClient,
    db: &Database,
    app_data_dir: &Path,
    app_version: &str,
    chunk_size: usize,
    retention_count: usize,
    mut on_progress: impl FnMut(BackupProgress),
) -> Result<DriveItem, String> {
    on_progress(BackupProgress {
        phase: "snapshot".to_string(),
        uploaded_bytes: 0,
        total_bytes: 0,
    });
    let pending_file_path = app_data_dir.join(PENDING_BACKUP_FILE);
    let pending_session = db
        .pool
        .get()
        .ok()
        .and_then(|conn| read_app_state(&conn, KEY_PENDING_SESSION))
        .and_then(|raw| serde_json::from_str::<PendingUploadSession>(&raw).ok());

    let (file_name, envelope, existing_upload_url, envelope_sha) =
        if let (Some(session), true) = (pending_session, pending_file_path.exists()) {
            let bytes = std::fs::read(&pending_file_path)
                .map_err(|e| format!("Failed to read pending backup file: {e}"))?;
            let hash = sha256_hex(&bytes);
            if hash == session.envelope_sha256 {
                (session.file_name, bytes, Some(session.upload_url), hash)
            } else {
                prepare_fresh_pending_backup(db, app_data_dir, app_version, &pending_file_path)?
            }
        } else {
            prepare_fresh_pending_backup(db, app_data_dir, app_version, &pending_file_path)?
        };

    let remote_path = format!("{BACKUP_FOLDER}/{file_name}");
    let item = graph
        .upload_resumable(
            &remote_path,
            &envelope,
            existing_upload_url.as_deref(),
            chunk_size,
            |upload_url| {
                if let Ok(conn) = db.pool.get() {
                    let state = PendingUploadSession {
                        file_name: file_name.clone(),
                        upload_url: upload_url.to_string(),
                        envelope_sha256: envelope_sha.clone(),
                    };
                    if let Ok(json) = serde_json::to_string(&state) {
                        write_app_state(&conn, KEY_PENDING_SESSION, Some(&json));
                    }
                }
            },
            |uploaded_bytes, total_bytes| {
                on_progress(BackupProgress {
                    phase: "uploading".to_string(),
                    uploaded_bytes,
                    total_bytes,
                });
            },
        )
        .await
        .map_err(|e| format_graph_error(&e))?;

    let _ = std::fs::remove_file(&pending_file_path);
    if let Ok(conn) = db.pool.get() {
        let now = now_epoch().to_string();
        let size = envelope.len().to_string();
        let song_count: u64 = conn
            .query_row("SELECT COUNT(*) FROM songs", [], |row| row.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as u64;
        write_app_state(&conn, KEY_LAST_AT, Some(&now));
        write_app_state(&conn, KEY_LAST_SIZE, Some(&size));
        write_app_state(&conn, KEY_LAST_SONG_COUNT, Some(&song_count.to_string()));
        write_app_state(&conn, KEY_PENDING_SESSION, None);
    }

    let _ = prune_old_backups(graph, retention_count).await;
    Ok(item)
}

fn prepare_fresh_pending_backup(
    db: &Database,
    app_data_dir: &Path,
    app_version: &str,
    pending_file_path: &Path,
) -> Result<(String, Vec<u8>, Option<String>, String), String> {
    let (header, envelope) = create_snapshot_bytes(db, app_data_dir, app_version)?;
    let file_name = format_backup_filename(header.created_at_epoch, &header.app_version);
    if let Some(parent) = pending_file_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(pending_file_path, &envelope)
        .map_err(|e| format!("Failed to stage backup file: {e}"))?;
    let hash = sha256_hex(&envelope);
    Ok((file_name, envelope, None, hash))
}

async fn prune_old_backups(graph: &GraphClient, retention_count: usize) -> Result<(), GraphError> {
    if retention_count == 0 {
        return Ok(());
    }
    let mut items: Vec<DriveItem> = graph
        .list_approot_children(BACKUP_FOLDER)
        .await?
        .into_iter()
        .filter(|i| i.name.ends_with(".lbak"))
        .collect();
    items.sort_by(|a, b| b.name.cmp(&a.name));
    for stale in items.into_iter().skip(retention_count) {
        let _ = graph.delete_item(&stale.id).await;
    }
    Ok(())
}

/// Drops a half-uploaded snapshot staged by a version that still put saved
/// sign-ins in it, so it is neither resumed nor left on disk.
pub fn discard_staged_upload(conn: &Connection, app_data_dir: &Path) {
    let _ = std::fs::remove_file(app_data_dir.join(PENDING_BACKUP_FILE));
    write_app_state(conn, KEY_PENDING_SESSION, None);
}

pub fn load_pending_suggestions(app_data_dir: &Path) -> Option<RestoreSuggestions> {
    let path = app_data_dir.join(PENDING_SUGGESTIONS_FILE);
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Loads pending restore suggestions, omitting folders already configured on
/// this machine and marking any folder paths that do not exist on disk.
pub fn load_pending_suggestions_for_db(
    db: &Database,
    app_data_dir: &Path,
) -> Option<RestoreSuggestions> {
    let mut suggestions = load_pending_suggestions(app_data_dir)?;
    let existing: Vec<String> = db
        .pool
        .get()
        .ok()
        .and_then(|conn| {
            let mut stmt = conn.prepare("SELECT path FROM directories").ok()?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .ok()?
                .filter_map(Result::ok)
                .collect::<Vec<_>>();
            Some(rows)
        })
        .unwrap_or_default();

    suggestions.folders.retain(|f| {
        let p = Path::new(f.trim());
        !existing
            .iter()
            .any(|e| crate::library_paths::same(p, Path::new(e.trim())))
    });
    if let Some(ref dlp) = suggestions.default_library_path {
        let dlp_path = Path::new(dlp.trim());
        suggestions.default_library_path = suggestions
            .folders
            .iter()
            .find(|f| crate::library_paths::same(Path::new(f.trim()), dlp_path))
            .cloned();
    }
    suggestions.missing_folders = suggestions
        .folders
        .iter()
        .filter(|f| !Path::new(f.trim()).exists())
        .cloned()
        .collect();

    let has_any = !suggestions.folders.is_empty()
        || suggestions.audio_output_backend.is_some()
        || suggestions.audio_output_device_id.is_some();
    if !has_any {
        clear_pending_suggestions(app_data_dir);
        return None;
    }
    Some(suggestions)
}

pub fn clear_pending_suggestions(app_data_dir: &Path) {
    let _ = std::fs::remove_file(app_data_dir.join(PENDING_SUGGESTIONS_FILE));
}

fn repath_mapped_folder(conn: &Connection, covers_dir: &Path, from: &str, to: &str) {
    let from_prefix = from.trim().trim_end_matches(['/', '\\']);
    let to_prefix = to.trim().trim_end_matches(['/', '\\']);
    if from_prefix.is_empty() || to_prefix.is_empty() {
        return;
    }
    let windows_origin = from_prefix.contains('\\') || from_prefix.as_bytes().get(1) == Some(&b':');
    let from_lower = from_prefix.to_lowercase();

    let Ok(mut stmt) =
        conn.prepare("SELECT id, path, art_automatic FROM songs WHERE path IS NOT NULL")
    else {
        return;
    };
    let rows: Vec<(i64, String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .ok()
        .map(|it| it.filter_map(Result::ok).collect())
        .unwrap_or_default();
    drop(stmt);

    let sep = std::path::MAIN_SEPARATOR_STR;
    let mut update_plain = conn
        .prepare_cached(
            "UPDATE OR IGNORE songs SET path = ?1, art_automatic = ?2, unavailable = 0 WHERE id = ?3",
        )
        .ok();
    let mut update_clear_mtime = conn
        .prepare_cached(
            "UPDATE OR IGNORE songs SET path = ?1, art_automatic = ?2, unavailable = 0, mtime = NULL WHERE id = ?3",
        )
        .ok();

    for (song_id, song_path, art_automatic) in rows {
        let matches = if windows_origin {
            song_path.len() > from_prefix.len()
                && song_path
                    .get(..from_prefix.len())
                    .is_some_and(|p| p.to_lowercase() == from_lower)
        } else {
            song_path.len() > from_prefix.len() && song_path.starts_with(from_prefix)
        };
        if !matches {
            continue;
        }
        let rest = &song_path[from_prefix.len()..];
        let Some(rel) = rest.strip_prefix('/').or_else(|| rest.strip_prefix('\\')) else {
            continue;
        };
        let normalized_rel = rel.replace(['/', '\\'], sep);
        let new_path = format!("{to_prefix}{sep}{normalized_rel}");

        // Refresh `art_automatic` for the new OS: drop missing `album-*` cache
        // pointers (and clear mtime so the upcoming scan re-extracts them), and
        // re-scan folder art when `art_automatic` was a foreign file path.
        let (new_art, clear_mtime) = match art_automatic.as_deref() {
            Some(auto) if auto.starts_with("album-") => {
                if covers_dir.join(auto).exists() {
                    (Some(auto.to_string()), false)
                } else {
                    (None, true)
                }
            }
            Some(_) => (
                crate::covermanager::CoverManager::scan_folder_art_static(Path::new(&new_path))
                    .map(|p| p.to_string_lossy().to_string()),
                false,
            ),
            None => (None, false),
        };

        if clear_mtime {
            if let Some(stmt) = update_clear_mtime.as_mut() {
                let _ = stmt.execute(params![new_path, new_art, song_id]);
            }
        } else if let Some(stmt) = update_plain.as_mut() {
            let _ = stmt.execute(params![new_path, new_art, song_id]);
        }
    }
}

pub fn apply_restore_suggestions(
    db: &Database,
    app_data_dir: &Path,
    folders: &[String],
    mappings: &[FolderMapping],
    audio_output_backend: Option<&str>,
    audio_output_device_id: Option<&str>,
) -> Result<(), String> {
    let conn = db
        .pool
        .get()
        .map_err(|e| format!("Database unavailable: {e}"))?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start transaction: {e}"))?;
    for folder in folders {
        let trimmed = folder.trim();
        if trimmed.is_empty() {
            continue;
        }
        let _ = tx.execute(
            "INSERT OR IGNORE INTO directories (path) VALUES (?1)",
            params![trimmed],
        );
    }
    let covers_dir = app_data_dir.join("covers");
    for mapping in mappings {
        let to_trimmed = mapping.to.trim();
        if to_trimmed.is_empty() {
            continue;
        }
        let _ = tx.execute(
            "INSERT OR IGNORE INTO directories (path) VALUES (?1)",
            params![to_trimmed],
        );
        repath_mapped_folder(&tx, &covers_dir, &mapping.from, to_trimmed);
    }
    if let Some(backend) = audio_output_backend.filter(|s| !s.is_empty()) {
        write_app_state(&tx, "audio_output_backend", Some(backend));
    }
    if let Some(device_id) = audio_output_device_id.filter(|s| !s.is_empty()) {
        write_app_state(&tx, "audio_output_device_id", Some(device_id));
    }
    tx.commit()
        .map_err(|e| format!("Failed to commit restore suggestions: {e}"))?;
    clear_pending_suggestions(app_data_dir);
    Ok(())
}

/// Spawns the background scheduler that triggers automatic OneDrive backups
/// daily or after a large import, only while the app is online, signed in,
/// idle (not scanning and not playing), and backups are enabled.
pub fn spawn_scheduler(
    app: AppHandle,
    db: Arc<Database>,
    onedrive: Arc<OneDriveManager>,
    audio: Arc<Mutex<luminous_audio::AudioEngine>>,
    coordinator: Arc<BackupCoordinator>,
) {
    if let Ok(conn) = db.pool.get() {
        if read_app_state(&conn, KEY_ENABLED).as_deref() == Some("true") {
            let _ = crate::ui_preferences::enable_background_sync_key_hashing(&conn);
        }
    }
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(SCHEDULER_POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if !should_run_scheduled_backup(&db, &onedrive, &audio).await {
                continue;
            }
            let app_data_dir = crate::paths::resolve_app_data_dir(&app);
            if let Err(err) = coordinator
                .backup_now(&app, &db, &onedrive, &app_data_dir)
                .await
            {
                log::warn!("Scheduled OneDrive backup failed: {err}");
            }
        }
    });
}

async fn should_run_scheduled_backup(
    db: &Database,
    onedrive: &OneDriveManager,
    audio: &Mutex<luminous_audio::AudioEngine>,
) -> bool {
    let status = onedrive.status();
    if !status.signed_in || !onedrive.has_scope(APP_FOLDER_SCOPE) {
        return false;
    }
    if db.scan_gate.is_scanning() {
        return false;
    }
    let is_playing = {
        let engine = audio.lock().await;
        engine.current_state() == luminous_audio::EngineState::Playing
    };
    if is_playing {
        return false;
    }

    let Ok(conn) = db.pool.get() else {
        return false;
    };
    if read_app_state(&conn, KEY_ENABLED).as_deref() != Some("true") {
        return false;
    }
    if !crate::network_policy::is_online_enabled(&conn) {
        return false;
    }

    let now = now_epoch();
    let last_at = read_app_state(&conn, KEY_LAST_AT).and_then(|v| v.parse::<u64>().ok());
    let daily_due = match last_at {
        None => true,
        Some(prev) => now.saturating_sub(prev) >= DAILY_INTERVAL_SECS,
    };
    if daily_due {
        return true;
    }

    let last_count = read_app_state(&conn, KEY_LAST_SONG_COUNT)
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let current_count: u64 = conn
        .query_row("SELECT COUNT(*) FROM songs", [], |row| row.get::<_, i64>(0))
        .unwrap_or(0)
        .max(0) as u64;
    current_count.saturating_sub(last_count) >= LARGE_IMPORT_TRACK_DELTA
}

#[cfg(test)]
mod tests {
    use super::*;
    use luminous_remote::onedrive::{BoxFuture, TokenSource};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::matchers::{bearer_token, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct StaticTokenSource;
    impl TokenSource for StaticTokenSource {
        fn access_token(&self) -> BoxFuture<'_, Result<String, GraphError>> {
            Box::pin(async { Ok("test-tok".to_string()) })
        }
        fn force_refresh(&self) -> BoxFuture<'_, Result<String, GraphError>> {
            Box::pin(async { Ok("test-tok".to_string()) })
        }
    }

    #[test]
    fn a_snapshot_carries_no_saved_sign_ins() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        db.pool
            .get()
            .unwrap()
            .execute_batch(
                "INSERT INTO subsonic_servers (name, url, username, password)
                     VALUES ('s', 'https://x', 'u', 'NEEDLE-SERVER');
                 INSERT OR REPLACE INTO app_state (key, value)
                     VALUES ('lastfm_session_key', 'NEEDLE-SESSION');",
            )
            .unwrap();

        let (_, envelope) = create_snapshot_bytes(&db, dir.path(), "1.0.0").unwrap();
        let restored = dir.path().join("restored.db");
        decode_and_verify_snapshot(&envelope, &restored).unwrap();
        let bytes = std::fs::read(&restored).unwrap();
        assert!(!bytes.windows(6).any(|w| w == b"NEEDLE"));

        // The live database is untouched.
        let password: String = db
            .pool
            .get()
            .unwrap()
            .query_row("SELECT password FROM subsonic_servers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(password, "NEEDLE-SERVER");
    }

    #[test]
    fn round_trip_backup_and_restore_migrates_two_versions_old_and_strips_machine_state() {
        let src_dir = tempfile::tempdir().unwrap();
        let src_db = Database::new(src_dir.path().to_path_buf()).unwrap();
        {
            let conn = src_db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO directories (path) VALUES (?1)",
                params![r"D:\OldPcMusic"],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                params![crate::hierarchy_sidecar::SETTING_KEY, r"D:\OldPcMusic"],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO songs (path, title, artist, album, rating) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![r"D:\OldPcMusic\Track.flac", "My Song", "My Artist", "My Album", 5],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('audio_output_backend', 'wasapi')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('window_width', '1440')",
                [],
            )
            .unwrap();
        }

        let (mut header, envelope) =
            create_snapshot_bytes(&src_db, src_dir.path(), "2027.1.0").unwrap();
        // Simulate a snapshot taken two migrations ago by rolling back the
        // two newest schema_version rows inside a temp DB and re-packaging it.
        let staged = src_dir.path().join("old.db");
        decode_and_verify_snapshot(&envelope, &staged).unwrap();
        let older_version = CURRENT_SCHEMA_VERSION - 2;
        {
            let conn = Connection::open(&staged).unwrap();
            conn.execute(
                "DELETE FROM schema_version WHERE version > ?1",
                params![older_version],
            )
            .unwrap();
        }
        let older_raw = std::fs::read(&staged).unwrap();
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&older_raw).unwrap();
        let older_gz = enc.finish().unwrap();
        header.schema_version = older_version;
        header.uncompressed_size = older_raw.len() as u64;
        header.uncompressed_sha256 = sha256_hex(&older_raw);
        let older_envelope = encode_snapshot(&header, &older_gz).unwrap();

        // Restore into a fresh profile directory.
        let dst_dir = tempfile::tempdir().unwrap();
        let pending_restore = dst_dir.path().join(PENDING_RESTORE_DB);
        let parsed = decode_and_verify_snapshot(&older_envelope, &pending_restore).unwrap();
        assert_eq!(parsed.schema_version, older_version);

        let suggestions = extract_and_strip_machine_state(&pending_restore, &parsed).unwrap();
        assert_eq!(suggestions.folders, vec![r"D:\OldPcMusic".to_string()]);
        assert_eq!(suggestions.audio_output_backend.as_deref(), Some("wasapi"));

        // Opening Database::new swaps pending-restore into place and runs the 2 migrations.
        let restored_db = Database::new(dst_dir.path().to_path_buf()).unwrap();
        assert_eq!(restored_db.schema_version, CURRENT_SCHEMA_VERSION);

        let conn = restored_db.pool.get().unwrap();
        let title: String = conn
            .query_row("SELECT title FROM songs LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(title, "My Song");
        let dir_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM directories", [], |r| r.get(0))
            .unwrap();
        assert_eq!(dir_count, 0, "machine paths must not be applied blindly");
        let window_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM app_state WHERE key = 'window_width'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(window_count, 0);
    }

    #[test]
    fn rejects_corrupt_truncated_and_newer_schema_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let (mut header, envelope) = create_snapshot_bytes(&db, dir.path(), "2027.1.0").unwrap();

        // Truncated snapshot
        let truncated = &envelope[..envelope.len() - 10];
        let err = decode_and_verify_snapshot(truncated, &dir.path().join("t.db")).unwrap_err();
        assert_eq!(err, String::from(UserError::BackupUnreadable));

        // Corrupt byte in payload
        let mut corrupt = envelope.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0xFF;
        let err = decode_and_verify_snapshot(&corrupt, &dir.path().join("c.db")).unwrap_err();
        assert_eq!(err, String::from(UserError::BackupUnreadable));

        // Newer schema version
        header.schema_version = CURRENT_SCHEMA_VERSION + 1;
        let newer = encode_snapshot(&header, b"ignored").unwrap();
        let err = decode_and_verify_snapshot(&newer, &dir.path().join("n.db")).unwrap_err();
        assert_eq!(err, String::from(UserError::BackupNewer));
    }

    #[tokio::test]
    async fn interrupted_upload_persists_session_and_resumes() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let server = MockServer::start().await;
        let upload_url = format!("{}/session/1", server.uri());

        Mock::given(method("POST"))
            .and(bearer_token("test-tok"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "uploadUrl": upload_url,
                "nextExpectedRanges": ["0-"]
            })))
            .mount(&server)
            .await;

        // Fail on chunk 2 during first run (500), then succeed on resume.
        let put_calls = Arc::new(AtomicUsize::new(0));
        let put_calls_clone = Arc::clone(&put_calls);
        Mock::given(method("PUT"))
            .and(path("/session/1"))
            .respond_with(move |_req: &wiremock::Request| {
                let n = put_calls_clone.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    ResponseTemplate::new(202)
                } else if n == 1 {
                    ResponseTemplate::new(500).set_body_string("simulated drop")
                } else {
                    ResponseTemplate::new(201).set_body_json(serde_json::json!({
                        "id": "remote-1",
                        "name": "backup.lbak",
                        "size": 100
                    }))
                }
            })
            .mount(&server)
            .await;

        let graph = GraphClient::with_base_url(
            Arc::new(StaticTokenSource),
            server.uri(),
            crate::APP_USER_AGENT,
        );
        let first =
            run_backup_with_graph(&graph, &db, dir.path(), "2027.1.0", 512, 7, |_| {}).await;
        assert!(first.is_err(), "first attempt should fail on chunk 2");
        assert!(dir.path().join(PENDING_BACKUP_FILE).exists());

        // Mock GET upload_url returning nextExpectedRanges starting at 512
        Mock::given(method("GET"))
            .and(path("/session/1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "uploadUrl": upload_url,
                "nextExpectedRanges": ["512-"]
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/me/drive/special/approot:/backups:/children"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "value": []
            })))
            .mount(&server)
            .await;

        let resumed =
            run_backup_with_graph(&graph, &db, dir.path(), "2027.1.0", 1024 * 1024, 7, |_| {})
                .await
                .expect("resumed upload succeeds");
        assert_eq!(resumed.id, "remote-1");
        assert!(!dir.path().join(PENDING_BACKUP_FILE).exists());
    }

    #[test]
    fn round_trip_preserves_custom_covers_and_existing_target_sources() {
        let src_dir = tempfile::tempdir().unwrap();
        let src_db = Database::new(src_dir.path().to_path_buf()).unwrap();
        let src_covers = src_dir.path().join("covers");
        std::fs::create_dir_all(&src_covers).unwrap();
        let playlist_cover_bytes = b"fake-png-playlist-cover";
        let album_cover_bytes = b"fake-jpg-album-cover";
        std::fs::write(src_covers.join("custom-pl1.png"), playlist_cover_bytes).unwrap();
        std::fs::write(src_covers.join("custom-alb1.jpg"), album_cover_bytes).unwrap();

        {
            let conn = src_db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO directories (path) VALUES (?1)",
                params![r"D:\OldPcMusic"],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                params![crate::hierarchy_sidecar::SETTING_KEY, r"D:\OldPcMusic"],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlists (name, is_system) VALUES ('AOTY 2026', 0)",
                [],
            )
            .unwrap();
            let pl_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO custom_covers (kind, key, filename, updated_at) VALUES ('playlist', ?1, 'custom-pl1.png', 1)",
                params![pl_id.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO songs (path, title, art_manual) VALUES (?1, ?2, ?3)",
                params![r"D:\OldPcMusic\Track.flac", "Track", "custom-alb1.jpg"],
            )
            .unwrap();
        }

        let (_header, envelope) =
            create_snapshot_bytes(&src_db, src_dir.path(), "2027.1.0").unwrap();

        // Target machine already has its own watched folder and audio backend.
        let dst_dir = tempfile::tempdir().unwrap();
        let existing_folder = dst_dir.path().join("LocalMusic");
        std::fs::create_dir_all(&existing_folder).unwrap();
        let existing_folder_str = existing_folder.to_string_lossy().to_string();
        {
            let dst_db = Database::new(dst_dir.path().to_path_buf()).unwrap();
            let conn = dst_db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO directories (path) VALUES (?1)",
                params![&existing_folder_str],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('audio_output_backend', 'alsa')",
                [],
            )
            .unwrap();
        }

        let pending_restore = dst_dir.path().join(PENDING_RESTORE_DB);
        let parsed = decode_and_verify_snapshot(&envelope, &pending_restore).unwrap();
        assert!(dst_dir
            .path()
            .join(PENDING_COVERS_DIR)
            .join("custom-pl1.png")
            .exists());
        assert!(dst_dir
            .path()
            .join(PENDING_COVERS_DIR)
            .join("custom-alb1.jpg")
            .exists());

        let suggestions = extract_and_strip_machine_state(&pending_restore, &parsed).unwrap();
        let suggestions_json = serde_json::to_string_pretty(&suggestions).unwrap();
        std::fs::write(
            dst_dir.path().join(PENDING_SUGGESTIONS_FILE),
            suggestions_json,
        )
        .unwrap();

        // Restart: Database::new swaps pending-restore and moves pending covers into covers/.
        let restored_db = Database::new(dst_dir.path().to_path_buf()).unwrap();
        assert!(!dst_dir.path().join(PENDING_COVERS_DIR).exists());
        assert_eq!(
            std::fs::read(dst_dir.path().join("covers").join("custom-pl1.png")).unwrap(),
            playlist_cover_bytes
        );
        assert_eq!(
            std::fs::read(dst_dir.path().join("covers").join("custom-alb1.jpg")).unwrap(),
            album_cover_bytes
        );

        let conn = restored_db.pool.get().unwrap();
        let dirs: Vec<String> = conn
            .prepare("SELECT path FROM directories")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(dirs, vec![existing_folder_str]);
        let backend: String = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'audio_output_backend'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(backend, "alsa");

        let loaded = load_pending_suggestions_for_db(&restored_db, dst_dir.path()).unwrap();
        assert_eq!(loaded.folders, vec![r"D:\OldPcMusic".to_string()]);
        assert_eq!(loaded.missing_folders, vec![r"D:\OldPcMusic".to_string()]);
        assert_eq!(
            loaded.default_library_path.as_deref(),
            Some(r"D:\OldPcMusic")
        );
        // Foreign default_library_path must be stripped from the restored DB's app_state.
        let restored_default: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = ?1",
                params![crate::hierarchy_sidecar::SETTING_KEY],
                |r| r.get(0),
            )
            .ok();
        assert_eq!(restored_default, None);
    }

    #[test]
    fn apply_restore_suggestions_repaths_mapped_cross_platform_songs() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        {
            let conn = db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO songs (path, title, unavailable) VALUES (?1, ?2, 1)",
                params![
                    r"G:\Network Drive\Music Library\Phoebe Bridgers\2026 - Lost Weekend\1-07 Haunted.flac",
                    "Haunted",
                ],
            )
            .unwrap();
        }
        let target_root = dir.path().join("EMMA").join("Music Library");
        let target_root_str = target_root.to_string_lossy().to_string();
        apply_restore_suggestions(
            &db,
            dir.path(),
            &[],
            &[FolderMapping {
                from: r"G:\Network Drive\Music Library".to_string(),
                to: target_root_str.clone(),
            }],
            None,
            None,
        )
        .unwrap();

        let conn = db.pool.get().unwrap();
        let (path, unavailable): (String, i64) = conn
            .query_row("SELECT path, unavailable FROM songs LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        let expected = target_root
            .join("Phoebe Bridgers")
            .join("2026 - Lost Weekend")
            .join("1-07 Haunted.flac")
            .to_string_lossy()
            .to_string();
        assert_eq!(path, expected);
        assert_eq!(unavailable, 0);
    }

    #[test]
    fn load_pending_suggestions_clears_default_library_when_folder_already_configured() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let existing_folder = dir.path().join("Music");
        std::fs::create_dir_all(&existing_folder).unwrap();
        let existing_str = existing_folder.to_string_lossy().to_string();
        {
            let conn = db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO directories (path) VALUES (?1)",
                params![&existing_str],
            )
            .unwrap();
        }
        let suggestions = RestoreSuggestions {
            folders: vec![existing_str.clone(), r"E:\Extra".to_string()],
            missing_folders: Vec::new(),
            default_library_path: Some(existing_str),
            audio_output_backend: None,
            audio_output_device_id: None,
            source_app_version: "2027.1.0".to_string(),
            source_created_at_iso: "2026-12-14T00:00:00Z".to_string(),
            source_machine_name: None,
        };
        std::fs::write(
            dir.path().join(PENDING_SUGGESTIONS_FILE),
            serde_json::to_string_pretty(&suggestions).unwrap(),
        )
        .unwrap();

        let loaded = load_pending_suggestions_for_db(&db, dir.path()).unwrap();
        assert_eq!(loaded.folders, vec![r"E:\Extra".to_string()]);
        assert_eq!(loaded.default_library_path, None);
    }
}
