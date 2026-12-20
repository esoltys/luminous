//! Stable cross-machine song identity for library sync (#2798).
//!
//! Two-tier key scheme:
//! - **Local library files (`aud:<sha256>`):** SHA-256 of the demuxed compressed
//!   audio packets via `luminous-audio`. Immune to tag edits, Picard MBID
//!   additions, embedded cover-art changes, and folder moves; distinct encodings
//!   (e.g. FLAC vs. MP3) intentionally produce distinct keys.
//! - **Remote-only tracks (`tag:<sha256>`):** Subsonic, WebDAV, and OneDrive tracks where
//!   local audio bytes are not on disk use a SHA-256 of normalized metadata and
//!   duration rounded to the nearest second.

use crate::background_reads::{BackgroundRead, ReadOutcome, Skipped};
use crate::db::Database;
use crate::models::{library_song_where, local_song_where, Song, SongSource};
use icu_normalizer::ComposingNormalizerBorrowed;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::Arc;

/// A `sync_key` shared by more than one library song where the match is a
/// metadata collision rather than an intentional duplicate of the same audio.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SyncKeyCollision {
    pub sync_key: String,
    pub song_ids: Vec<i64>,
}

/// Normalizes a single tag string for `tag:<sha256>` hashing: converts to
/// Unicode NFC, lowercases, collapses whitespace, normalizes
/// `featuring`/`ft.`/`feat` to `feat.`, and strips a leading `"the "` prefix.
pub fn normalize_tag_component(raw: &str) -> String {
    let nfc = ComposingNormalizerBorrowed::new_nfc().normalize(raw.trim());
    let collapsed: String = nfc
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() {
        return String::new();
    }

    // Normalize featuring variants token-by-token so "(ft. X)", "featuring X",
    // and "feat X" all canonicalize to the same form.
    let normalized_feat: String = collapsed
        .split(' ')
        .map(|tok| match tok {
            "featuring" | "ft." | "ft" | "feat" => "feat.",
            "(featuring" | "(ft." | "(ft" | "(feat" => "(feat.",
            "[featuring" | "[ft." | "[ft" | "[feat" => "[feat.",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ");

    normalized_feat
        .strip_prefix("the ")
        .unwrap_or(&normalized_feat)
        .trim()
        .to_string()
}

/// Computes the `tag:<sha256>` sync key for a remote-only track (Subsonic /
/// WebDAV / OneDrive). Falls back to `artist` when `album_artist` is absent/blank, and
/// rounds `length_nanosec` to the nearest second.
pub fn compute_remote_sync_key(
    album_artist: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
    disc: Option<i32>,
    track: Option<i32>,
    title: Option<&str>,
    length_nanosec: Option<i64>,
) -> String {
    let effective_artist = album_artist
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| artist.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("");
    let norm_artist = normalize_tag_component(effective_artist);
    let norm_album = normalize_tag_component(album.unwrap_or(""));
    let norm_title = normalize_tag_component(title.unwrap_or(""));
    let disc_num = disc.unwrap_or(0).max(0);
    let track_num = track.unwrap_or(0).max(0);
    let duration_secs = length_nanosec
        .map(|ns| (ns.max(0) + 500_000_000) / 1_000_000_000)
        .unwrap_or(0);

    let mut hasher = Sha256::new();
    for part in [
        norm_artist.as_str(),
        norm_album.as_str(),
        &disc_num.to_string(),
        &track_num.to_string(),
        norm_title.as_str(),
        &duration_secs.to_string(),
    ] {
        hasher.update(part.as_bytes());
        hasher.update([0u8]);
    }
    let digest = hasher.finalize();
    format!("tag:{}", hex_lower(&digest))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Computes the `aud:<sha256>` key for a local audio file on disk.
pub fn compute_local_sync_key(
    path: &Path,
    beginning_nanosec: i64,
    end_nanosec: i64,
) -> Result<String, String> {
    let range = if beginning_nanosec > 0 || end_nanosec > 0 {
        Some((beginning_nanosec.max(0) as u64, end_nanosec.max(0) as u64))
    } else {
        None
    };
    let digest = luminous_audio::compute_audio_stream_hash(path, range)?;
    Ok(format!("aud:{}", hex_lower(&digest)))
}

/// Computes and persists `song_audio_hashes` + `songs.sync_key` for `song_id`.
pub fn compute_and_store_audio_hash(db: &Database, song_id: i64) -> Result<String, String> {
    compute_and_store_audio_hash_with_report(db, song_id).map(|(key, _)| key)
}

fn compute_and_store_audio_hash_with_report(
    db: &Database,
    song_id: i64,
) -> Result<(String, crate::sync::apply::ApplyReport), String> {
    let (path, mtime, filesize, begin_ns, end_ns): (String, Option<i64>, Option<i64>, i64, i64) = {
        let conn = db.pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        conn.query_row(
            "SELECT path, mtime, filesize, beginning_nanosec, end_nanosec
             FROM songs WHERE id = ?1",
            [song_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?
                        .ok_or(rusqlite::Error::QueryReturnedNoRows)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .map_err(|e| format!("Failed to load song {song_id} for sync_key: {e}"))?
    };

    let key = compute_local_sync_key(Path::new(&path), begin_ns, end_ns)?;
    let hash_hex = key.strip_prefix("aud:").unwrap_or(&key);
    let stamp_mtime = mtime.unwrap_or(0);

    let mut conn = db.pool.get().map_err(|e| format!("DB pool error: {e}"))?;
    let tx = conn
        .transaction()
        .map_err(|e| format!("Failed to start transaction: {e}"))?;
    tx.execute(
        "INSERT OR REPLACE INTO song_audio_hashes (song_id, mtime, filesize, hash)
         VALUES (?1, ?2, ?3, ?4)",
        params![song_id, stamp_mtime, filesize, hash_hex],
    )
    .map_err(|e| format!("Failed to store song_audio_hashes: {e}"))?;
    tx.execute(
        "UPDATE songs SET sync_key = ?2 WHERE id = ?1",
        params![song_id, key],
    )
    .map_err(|e| format!("Failed to update songs.sync_key: {e}"))?;
    let report = crate::sync::apply::apply_pending_for_sync_key(&tx, &key)
        .map_err(|e| format!("Failed to replay pending sync ops: {e}"))?;
    tx.commit()
        .map_err(|e| format!("Failed to commit sync_key: {e}"))?;

    Ok((key, report))
}

/// Persists the `tag:<sha256>` sync key for a remote-only library song
/// (`WebDav` / `Subsonic` / `OneDrive`) during scan upsert. No-op for all other sources.
pub(crate) fn sync_remote_song_key(conn: &Connection, song: &Song) -> rusqlite::Result<()> {
    if !song.source.is_remote() {
        return Ok(());
    }
    let Some(path) = song.path.as_deref() else {
        return Ok(());
    };
    let sync_key = compute_remote_sync_key(
        song.album_artist.as_deref(),
        song.artist.as_deref(),
        song.album.as_deref(),
        song.disc,
        song.track,
        song.title.as_deref(),
        song.length_nanosec,
    );
    conn.execute(
        "UPDATE songs SET sync_key = ?1 WHERE path = ?2 AND beginning_nanosec = ?3",
        params![sync_key, path, song.beginning_nanosec],
    )?;
    replay_pending_ops(conn, &sync_key);
    Ok(())
}

/// Replays sync ops queued for `sync_key` now that a song carries it. Failure
/// is logged, not propagated: the key is already stored and the ops stay queued.
fn replay_pending_ops(conn: &Connection, sync_key: &str) -> crate::sync::apply::ApplyReport {
    crate::sync::apply::apply_pending_for_sync_key(conn, sync_key).unwrap_or_else(|e| {
        log::warn!("Failed to replay pending sync ops for {sync_key}: {e}");
        Default::default()
    })
}

/// Songs keyed per transaction by [`backfill_remote_sync_keys`].
const BACKFILL_BATCH: usize = 500;

/// Gives every remote library song that lacks a `sync_key` its `tag:<sha256>`
/// key, from the tags already stored (no file or network reads). Scan upserts
/// only key songs they re-read, and rescans skip unchanged files, so remote
/// songs that predate sync keys would otherwise never get one (#2965).
/// Idempotent; returns the merged report of any pending ops this unblocked.
///
/// Works in short transactions of [`BACKFILL_BATCH`] songs so a large library
/// never holds the write lock for long; an interrupted run resumes where it
/// stopped because every keyed song leaves the query.
pub fn backfill_remote_sync_keys(
    conn: &mut Connection,
) -> rusqlite::Result<crate::sync::apply::ApplyReport> {
    let mut report = crate::sync::apply::ApplyReport::default();
    loop {
        let tx = conn.transaction()?;
        let rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare(&format!(
                "SELECT id, album_artist, artist, album, disc, track, title, length_nanosec
                 FROM songs
                 WHERE source IN ({remote}) AND path IS NOT NULL
                   AND (sync_key IS NULL OR sync_key = '')
                 LIMIT ?1",
                remote = remote_sources_sql(),
            ))?;
            let mapped = stmt.query_map([BACKFILL_BATCH as i64], |r| {
                let key = compute_remote_sync_key(
                    r.get::<_, Option<String>>(1)?.as_deref(),
                    r.get::<_, Option<String>>(2)?.as_deref(),
                    r.get::<_, Option<String>>(3)?.as_deref(),
                    r.get(4)?,
                    r.get(5)?,
                    r.get::<_, Option<String>>(6)?.as_deref(),
                    r.get(7)?,
                );
                Ok((r.get(0)?, key))
            })?;
            mapped.collect::<rusqlite::Result<_>>()?
        };
        if rows.is_empty() {
            return Ok(report);
        }
        for (id, key) in rows {
            tx.execute(
                "UPDATE songs SET sync_key = ?2 WHERE id = ?1",
                params![id, key],
            )?;
            report.merge(replay_pending_ops(&tx, &key));
        }
        tx.commit()?;
    }
}

/// Runs [`backfill_remote_sync_keys`] and emits the events for any pending ops
/// it unblocked. Failure is logged; the next launch retries.
pub fn backfill_remote_and_announce(app: &tauri::AppHandle, db: &Arc<Database>) {
    let result = db
        .pool
        .get()
        .map_err(|e| e.to_string())
        .and_then(|mut conn| backfill_remote_sync_keys(&mut conn).map_err(|e| e.to_string()));
    match result {
        Ok(report) if report.applied > 0 => {
            let (app, db) = (app.clone(), Arc::clone(db));
            tauri::async_runtime::spawn(async move {
                crate::sync::apply::emit_apply_events(&app, &db, &report).await;
            });
        }
        Ok(_) => {}
        Err(e) => log::warn!("Remote sync_key backfill failed: {e}"),
    }
}

/// SQL list of the remote `SongSource` values; mirrors `SongSource::is_remote`
/// (a test keeps the two aligned).
fn remote_sources_sql() -> String {
    [
        SongSource::WebDav,
        SongSource::Subsonic,
        SongSource::OneDrive,
    ]
    .map(|s| (s as i32).to_string())
    .join(", ")
}

struct SongSyncRow {
    existing_key: Option<String>,
    source_raw: i64,
    album_artist: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    disc: Option<i32>,
    track: Option<i32>,
    title: Option<String>,
    length_nanosec: Option<i64>,
}

/// Returns `song_id`'s `sync_key`, computing and storing it on demand if the
/// background reader has not reached it yet. Returns `Ok(None)` for non-library
/// / live-stream sources (`RadioBrowser`, `CustomStream`, `OpenedFile`).
pub fn ensure_song_sync_key(db: &Database, song_id: i64) -> Result<Option<String>, String> {
    let row: Option<SongSyncRow> = {
        let conn = db.pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        conn.query_row(
            "SELECT sync_key, source, album_artist, artist, album, disc, track, title, length_nanosec
             FROM songs WHERE id = ?1",
            [song_id],
            |r| {
                Ok(SongSyncRow {
                    existing_key: r.get(0)?,
                    source_raw: r.get(1)?,
                    album_artist: r.get(2)?,
                    artist: r.get(3)?,
                    album: r.get(4)?,
                    disc: r.get(5)?,
                    track: r.get(6)?,
                    title: r.get(7)?,
                    length_nanosec: r.get(8)?,
                })
            },
        )
        .optional()
        .map_err(|e| format!("Failed to query song {song_id}: {e}"))?
    };

    let Some(row) = row else {
        return Ok(None);
    };

    if let Some(key) = row.existing_key.filter(|k| !k.is_empty()) {
        return Ok(Some(key));
    }

    match SongSource::from(row.source_raw) {
        SongSource::LocalFile | SongSource::Collection => {
            compute_and_store_audio_hash(db, song_id).map(Some)
        }
        SongSource::WebDav | SongSource::Subsonic | SongSource::OneDrive => {
            let key = compute_remote_sync_key(
                row.album_artist.as_deref(),
                row.artist.as_deref(),
                row.album.as_deref(),
                row.disc,
                row.track,
                row.title.as_deref(),
                row.length_nanosec,
            );
            let conn = db.pool.get().map_err(|e| format!("DB pool error: {e}"))?;
            conn.execute(
                "UPDATE songs SET sync_key = ?2 WHERE id = ?1",
                params![song_id, key],
            )
            .map_err(|e| format!("Failed to store remote sync_key: {e}"))?;
            replay_pending_ops(&conn, &key);
            Ok(Some(key))
        }
        _ => Ok(None),
    }
}

/// Returns `tag:<sha256>` collisions among active library songs. Local `aud:`
/// duplicates share a key intentionally so stats across duplicate copies merge;
/// remote `tag:` collisions represent distinct tracks that share normalized
/// metadata and cannot be synced safely until disambiguated.
pub fn find_sync_key_collisions(conn: &Connection) -> rusqlite::Result<Vec<SyncKeyCollision>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT s.sync_key, s.id
         FROM songs s
         WHERE {lib_where}
           AND s.sync_key LIKE 'tag:%'
           AND s.sync_key IN (
               SELECT s2.sync_key
               FROM songs s2
               WHERE {lib_where2}
                 AND s2.sync_key LIKE 'tag:%'
               GROUP BY s2.sync_key
               HAVING COUNT(*) > 1
           )
         ORDER BY s.sync_key, s.id",
        lib_where = library_song_where("s"),
        lib_where2 = library_song_where("s2"),
    ))?;

    let mut out: Vec<SyncKeyCollision> = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let id: i64 = row.get(1)?;
        if let Some(last) = out.last_mut().filter(|c| c.sync_key == key) {
            last.song_ids.push(id);
        } else {
            out.push(SyncKeyCollision {
                sync_key: key,
                song_ids: vec![id],
            });
        }
    }
    Ok(out)
}

/// Payload emitted on `"sync-key-hash-progress"` after each background hash (#2880).
pub type SyncKeyHashProgress = crate::models::BackgroundTaskProgress;

/// `song_audio_hashes.hash` of a row that records a failed read rather than a
/// hash: the file exists but could not be read. The row carries the file's
/// stamp, so a changed file is read again (#2973).
const UNREADABLE_HASH: &str = "";

/// SQL condition: the song has a failure row (see [`UNREADABLE_HASH`]) matching
/// its current file stamp, so the reader already tried it at this version of the file.
///
/// The row's `mtime` column can't be NULL, so a song with no stored mtime gets
/// a failure row with 0; the match reads its NULL as 0 too. Without that, such
/// a song would look changed forever and never settle.
fn unreadable_audio_hash_sql() -> String {
    format!(
        "(h.hash = '{UNREADABLE_HASH}'
          AND h.mtime IS COALESCE(s.mtime, 0)
          AND (h.filesize IS NULL OR s.filesize IS NULL OR h.filesize = s.filesize))"
    )
}

/// SQL condition: the song still needs a hash. Songs with a current failure
/// row don't: the reader already tried them, and they are reported as unreadable.
fn needs_audio_hash_sql() -> String {
    format!(
        "(NOT {unreadable} AND ({stale} OR s.sync_key IS NULL))",
        unreadable = unreadable_audio_hash_sql(),
        stale = crate::db::sql_stamp_stale("h"),
    )
}

fn pending_audio_hash_where(skip_clause: Option<&str>) -> String {
    let skip = skip_clause.unwrap_or("1");
    format!(
        "{local_where} AND s.path IS NOT NULL
         AND {needs}
         AND {skip}",
        local_where = local_song_where("s"),
        needs = needs_audio_hash_sql(),
    )
}

/// Progress of background `aud:<sha256>` sync-key hashing over local library songs.
pub fn progress(conn: &Connection) -> rusqlite::Result<crate::models::BackgroundTaskProgress> {
    conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN {needs} THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN {unreadable} THEN 1 ELSE 0 END), 0)
             FROM songs s
             LEFT JOIN song_audio_hashes h ON s.id = h.song_id
             WHERE {local_where} AND s.path IS NOT NULL",
            local_where = local_song_where("s"),
            needs = needs_audio_hash_sql(),
            unreadable = unreadable_audio_hash_sql(),
        ),
        [],
        |row| {
            let total = row.get::<_, i64>(0)?.max(0) as u64;
            let remaining = row.get::<_, i64>(1)?.max(0) as u64;
            let unreadable = row.get::<_, i64>(2)?.max(0) as u64;
            Ok(crate::models::BackgroundTaskProgress {
                remaining,
                total,
                unreadable,
            })
        },
    )
}

/// Number of local library songs still needing a background `aud:<sha256>` hash.
pub fn remaining(conn: &Connection) -> rusqlite::Result<u64> {
    progress(conn).map(|p| p.remaining)
}

/// Builds path-free `tag:<sha256>` → `aud:<sha256>` hints for local library
/// songs whose `aud:` key is in `referenced_aud_keys`.
///
/// Any `tag:` key shared by more than one distinct `aud:` hash is omitted so
/// collisions never guide the second PC toward the wrong file.
pub fn collect_sync_key_hints(
    conn: &Connection,
    referenced_aud_keys: &BTreeSet<String>,
) -> rusqlite::Result<BTreeMap<String, String>> {
    if referenced_aud_keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT s.sync_key, s.album_artist, s.artist, s.album, s.disc, s.track, s.title, s.length_nanosec
         FROM songs s
         WHERE {local_where} AND s.sync_key LIKE 'aud:%'",
        local_where = local_song_where("s"),
    ))?;
    let mut rows = stmt.query([])?;
    let mut hints: BTreeMap<String, String> = BTreeMap::new();
    let mut colliding_tags: BTreeSet<String> = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let aud_key: String = row.get(0)?;
        if !referenced_aud_keys.contains(&aud_key) {
            continue;
        }
        let tag_key = compute_remote_sync_key(
            row.get::<_, Option<String>>(1)?.as_deref(),
            row.get::<_, Option<String>>(2)?.as_deref(),
            row.get::<_, Option<String>>(3)?.as_deref(),
            row.get(4)?,
            row.get(5)?,
            row.get::<_, Option<String>>(6)?.as_deref(),
            row.get(7)?,
        );
        if colliding_tags.contains(&tag_key) {
            continue;
        }
        match hints.get(&tag_key) {
            Some(existing) if existing != &aud_key => {
                hints.remove(&tag_key);
                colliding_tags.insert(tag_key);
            }
            Some(_) => {}
            None => {
                hints.insert(tag_key, aud_key);
            }
        }
    }
    Ok(hints)
}

/// Persists received path-free `tag:<sha256>` → `aud:<sha256>` hints into
/// `sync_key_hints`. Invalid pairs are ignored; `songs.sync_key` is never touched.
pub fn store_sync_key_hints(
    conn: &Connection,
    hints: &BTreeMap<String, String>,
) -> rusqlite::Result<usize> {
    if hints.is_empty() {
        return Ok(0);
    }
    let mut stmt = conn.prepare(
        "INSERT INTO sync_key_hints (tag_key, aud_key) VALUES (?1, ?2)
         ON CONFLICT(tag_key) DO UPDATE SET aud_key = excluded.aud_key",
    )?;
    let mut stored = 0;
    for (tag_key, aud_key) in hints {
        if tag_key.starts_with("tag:") && aud_key.starts_with("aud:") {
            stmt.execute(params![tag_key, aud_key])?;
            stored += 1;
        }
    }
    Ok(stored)
}

/// Returns `tag:` keys whose hinted `aud:` key currently has waiting changes in
/// `sync_unapplied_changes` or `sync_unapplied_playlist_songs`.
fn waiting_hint_tag_keys(conn: &Connection) -> rusqlite::Result<BTreeSet<String>> {
    let mut waiting_aud: BTreeSet<String> = BTreeSet::new();
    {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT sync_key FROM sync_unapplied_changes WHERE sync_key LIKE 'aud:%'",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for key in rows {
            waiting_aud.insert(key?);
        }
    }
    {
        let mut stmt = conn.prepare("SELECT song_keys_json FROM sync_unapplied_playlist_songs")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for json in rows {
            if let Ok(keys) = serde_json::from_str::<Vec<String>>(&json?) {
                for key in keys {
                    if key.starts_with("aud:") {
                        waiting_aud.insert(key);
                    }
                }
            }
        }
    }
    if waiting_aud.is_empty() {
        return Ok(BTreeSet::new());
    }

    let mut stmt = conn.prepare("SELECT tag_key, aud_key FROM sync_key_hints")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = BTreeSet::new();
    for pair in rows {
        let (tag_key, aud_key) = pair?;
        if waiting_aud.contains(&aud_key) {
            out.insert(tag_key);
        }
    }
    Ok(out)
}

/// Background reader that backfills `aud:<sha256>` sync keys after scans
/// settle (#2798). Gated by `background_sync_key_hashing` (#2880).
///
/// Songs whose metadata matches a received `sync_key_hints` entry for a waiting
/// remote change are hashed before the rest of the library (#2967).
pub struct AudioHashReader {
    db: Arc<Database>,
    app: Option<tauri::AppHandle>,
    last_waiting_tags: BTreeSet<String>,
    priority_ids: VecDeque<i64>,
}

impl AudioHashReader {
    pub fn new(db: Arc<Database>) -> Self {
        Self {
            db,
            app: None,
            last_waiting_tags: BTreeSet::new(),
            priority_ids: VecDeque::new(),
        }
    }

    pub fn with_app(db: Arc<Database>, app: tauri::AppHandle) -> Self {
        Self {
            db,
            app: Some(app),
            last_waiting_tags: BTreeSet::new(),
            priority_ids: VecDeque::new(),
        }
    }

    fn rebuild_priority_queue(
        &mut self,
        conn: &Connection,
        waiting_tags: &BTreeSet<String>,
        where_clause: &str,
    ) -> rusqlite::Result<()> {
        self.priority_ids.clear();
        let mut stmt = conn.prepare(&format!(
            "SELECT s.id, s.album_artist, s.artist, s.album, s.disc, s.track, s.title, s.length_nanosec
             FROM songs s
             LEFT JOIN song_audio_hashes h ON s.id = h.song_id
             WHERE {where_clause}
             ORDER BY s.added DESC, s.id DESC",
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let tag_key = compute_remote_sync_key(
                row.get::<_, Option<String>>(1)?.as_deref(),
                row.get::<_, Option<String>>(2)?.as_deref(),
                row.get::<_, Option<String>>(3)?.as_deref(),
                row.get(4)?,
                row.get(5)?,
                row.get::<_, Option<String>>(6)?.as_deref(),
                row.get(7)?,
            );
            if waiting_tags.contains(&tag_key) {
                self.priority_ids.push_back(id);
            }
        }
        Ok(())
    }
}

impl BackgroundRead for AudioHashReader {
    fn name(&self) -> &'static str {
        "sync_key"
    }

    fn next(
        &mut self,
        conn: &Connection,
        skipped: &Skipped,
    ) -> rusqlite::Result<Option<(i64, String)>> {
        if !crate::commands::settings::background_sync_key_hashing_enabled(conn) {
            return Ok(None);
        }
        let where_clause = pending_audio_hash_where(Some(&skipped.sql_excluding("s.id")));

        let waiting_tags = waiting_hint_tag_keys(conn)?;
        if waiting_tags.is_empty() {
            self.last_waiting_tags.clear();
            self.priority_ids.clear();
        } else {
            if waiting_tags != self.last_waiting_tags {
                self.rebuild_priority_queue(conn, &waiting_tags, &where_clause)?;
                self.last_waiting_tags = waiting_tags;
            }
            while let Some(id) = self.priority_ids.pop_front() {
                let candidate = conn
                    .query_row(
                        &format!(
                            "SELECT s.id, s.path FROM songs s
                             LEFT JOIN song_audio_hashes h ON s.id = h.song_id
                             WHERE s.id = ?1 AND {where_clause}",
                        ),
                        [id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                if candidate.is_some() {
                    return Ok(candidate);
                }
            }
        }

        conn.query_row(
            &format!(
                "SELECT s.id, s.path FROM songs s
                 LEFT JOIN song_audio_hashes h ON s.id = h.song_id
                 WHERE {where_clause}
                 ORDER BY s.added DESC, s.id DESC LIMIT 1",
            ),
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
    }

    fn read(&mut self, song_id: i64, _path: &Path) -> ReadOutcome {
        use tauri::Emitter;
        let report = match compute_and_store_audio_hash_with_report(&self.db, song_id) {
            Ok((_, report)) => report,
            Err(e) => {
                log::debug!("Background sync_key hash failed for song {song_id}: {e}");
                if let Err(e) = record_unreadable_audio_hash(&self.db, song_id) {
                    log::warn!("Couldn't record the unreadable song {song_id}: {e}");
                    return ReadOutcome::NothingStored;
                }
                crate::sync::apply::ApplyReport::default()
            }
        };
        if let Some(app) = self.app.clone() {
            if let Some(prog) = self.db.pool.get().ok().and_then(|c| progress(&c).ok()) {
                let _ = app.emit("sync-key-hash-progress", prog);
            }
            if report.applied > 0 {
                let db = Arc::clone(&self.db);
                tauri::async_runtime::spawn(async move {
                    crate::sync::apply::emit_apply_events(&app, &db, &report).await;
                });
            }
        }
        ReadOutcome::Stored
    }
}

/// Settles a song whose file could not be hashed, so it stops counting as
/// pending: a file gone from its stored path is marked unavailable, as a scan
/// would; a file that is there but unreadable gets a failure row stamped with
/// its current mtime and size, which a change to the file invalidates.
///
/// A file whose watched folder can't be reached (an unplugged or unmounted
/// drive) settles nothing: it is an error, so the runner skips the song for
/// the session and tries it again after a relaunch. A scan guards against
/// marking a whole drive unavailable the same way, and the lone-song view
/// here can't tell the two apart without this check.
fn record_unreadable_audio_hash(db: &Database, song_id: i64) -> Result<(), String> {
    let conn = db.pool.get().map_err(|e| format!("DB pool error: {e}"))?;
    let (path, mtime, filesize): (String, Option<i64>, Option<i64>) = conn
        .query_row(
            "SELECT path, mtime, filesize FROM songs WHERE id = ?1 AND path IS NOT NULL",
            [song_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| format!("Failed to load song {song_id}: {e}"))?;
    let missing = matches!(
        std::fs::metadata(&path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    );
    if missing {
        if watched_folder_unreachable(&conn, &path)? {
            return Err(format!("the library folder of {path} can't be reached"));
        }
        conn.execute("UPDATE songs SET unavailable = 1 WHERE id = ?1", [song_id])
    } else {
        conn.execute(
            "INSERT OR REPLACE INTO song_audio_hashes (song_id, mtime, filesize, hash)
             VALUES (?1, ?2, ?3, ?4)",
            params![song_id, mtime.unwrap_or(0), filesize, UNREADABLE_HASH],
        )
    }
    .map(|_| ())
    .map_err(|e| format!("Failed to record unreadable song {song_id}: {e}"))
}

/// Whether `path` lies under a watched folder that is not a readable directory now.
fn watched_folder_unreachable(conn: &Connection, path: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare("SELECT path FROM directories")
        .map_err(|e| format!("Failed to list watched folders: {e}"))?;
    let roots = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to list watched folders: {e}"))?;
    let unreachable = roots.flatten().any(|root| {
        let root = Path::new(&root);
        crate::collection::safeguard::song_matches_dir(Path::new(path), root) && !root.is_dir()
    });
    Ok(unreachable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_db() -> (tempfile::TempDir, Arc<Database>) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
        (dir, db)
    }

    #[test]
    fn normalize_tag_component_handles_case_whitespace_the_and_feat() {
        let cases = [
            ("  The   Beatles ", "beatles"),
            ("THE  WHO", "who"),
            ("Artist  Featuring  Guest", "artist feat. guest"),
            ("Artist ft. Guest", "artist feat. guest"),
            ("Artist ft Guest", "artist feat. guest"),
            ("Song (feat.   Guest)", "song (feat. guest)"),
            ("Song [ft. Guest]", "song [feat. guest]"),
            ("Cafe\u{0301} Tacvba", "caf\u{00e9} tacvba"),
            ("", ""),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize_tag_component(input), expected, "input={input:?}");
        }
    }

    #[test]
    fn remote_sync_key_rounds_duration_and_falls_back_to_artist() {
        let k1 = compute_remote_sync_key(
            None,
            Some("The National"),
            Some("Boxer"),
            Some(1),
            Some(3),
            Some("Fake Empire"),
            Some(205_400_000_000), // 205.4s -> 205s
        );
        let k2 = compute_remote_sync_key(
            Some("   "),
            Some("national"),
            Some("Boxer"),
            Some(1),
            Some(3),
            Some("fake  empire"),
            Some(204_600_000_000), // 204.6s -> 205s
        );
        assert!(k1.starts_with("tag:"));
        assert_eq!(k1, k2);

        let k_different_sec = compute_remote_sync_key(
            None,
            Some("The National"),
            Some("Boxer"),
            Some(1),
            Some(3),
            Some("Fake Empire"),
            Some(205_600_000_000), // 205.6s -> 206s
        );
        assert_ne!(k1, k_different_sec);
    }

    #[test]
    fn local_audio_hash_is_stored_and_survives_record_tag_write() {
        let (dir, db) = test_db();
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio/song_gamma.flac");
        let audio_copy = dir.path().join("song_gamma.flac");
        std::fs::copy(&fixture, &audio_copy).unwrap();

        let (mtime, filesize) = crate::tag_history::file_mtime_and_size(&audio_copy);
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (source, filetype, path, title, mtime, filesize, beginning_nanosec, end_nanosec, unavailable)
             VALUES (?1, 0, ?2, 'Gamma', ?3, ?4, 0, 0, 0)",
            params![
                SongSource::Collection as i32,
                audio_copy.to_string_lossy().as_ref(),
                mtime,
                filesize
            ],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();
        drop(conn);

        let key = compute_and_store_audio_hash(&db, song_id).unwrap();
        assert!(key.starts_with("aud:"));

        // Simulate a local tag edit changing mtime/filesize via record_tag_write.
        std::fs::write(&audio_copy, std::fs::read(&audio_copy).unwrap()).unwrap();
        let conn = db.pool.get().unwrap();
        crate::db::record_tag_write(&conn, &audio_copy);

        // Background reader should NOT consider this song stale after Luminous's own tag write.
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('background_sync_key_hashing', 'true')",
            [],
        )
        .unwrap();
        let mut reader = AudioHashReader::new(Arc::clone(&db));
        let next = reader.next(&conn, &Skipped::default()).unwrap();
        assert_eq!(next, None);
    }

    #[test]
    fn audio_hash_reader_respects_background_sync_key_hashing_setting() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (source, path, title, unavailable)
             VALUES (?1, '/music/track.flac', 'Track', 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();
        let song_id = conn.last_insert_rowid();

        assert_eq!(remaining(&conn).unwrap(), 1);

        // Off by default: AudioHashReader::next must return None.
        let mut reader = AudioHashReader::new(Arc::clone(&db));
        assert_eq!(reader.next(&conn, &Skipped::default()).unwrap(), None);

        // Once enabled, the reader picks up the pending song.
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('background_sync_key_hashing', 'true')",
            [],
        )
        .unwrap();
        assert_eq!(
            reader.next(&conn, &Skipped::default()).unwrap(),
            Some((song_id, "/music/track.flac".to_string()))
        );
    }

    fn insert_local_song(db: &Database, path: &str, mtime: i64, filesize: i64) -> i64 {
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (source, path, title, mtime, filesize, unavailable)
             VALUES (?1, ?2, 'Track', ?3, ?4, 0)",
            params![SongSource::Collection as i32, path, mtime, filesize],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn enable_background_hashing(db: &Database) {
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('background_sync_key_hashing', 'true')",
                [],
            )
            .unwrap();
    }

    #[test]
    fn a_song_whose_file_is_gone_leaves_the_progress_totals() {
        let (dir, db) = test_db();
        enable_background_hashing(&db);
        let gone = dir.path().join("renamed-folder-old-name.flac");
        let song_id = insert_local_song(&db, gone.to_str().unwrap(), 1, 1);
        let mut reader = AudioHashReader::new(Arc::clone(&db));
        let conn = db.pool.get().unwrap();
        assert_eq!(
            progress(&conn).unwrap(),
            crate::models::BackgroundTaskProgress {
                remaining: 1,
                total: 1,
                unreadable: 0
            }
        );

        assert_eq!(reader.read(song_id, &gone), ReadOutcome::Stored);

        assert_eq!(
            progress(&conn).unwrap(),
            crate::models::BackgroundTaskProgress::default(),
            "an unavailable song is neither work nor a failure"
        );
        assert_eq!(reader.next(&conn, &Skipped::default()).unwrap(), None);
    }

    #[test]
    fn a_missing_file_under_an_unreachable_watched_folder_is_not_marked_unavailable() {
        let (dir, db) = test_db();
        enable_background_hashing(&db);
        let unplugged = dir.path().join("unplugged-drive");
        let path = unplugged.join("track.flac");
        let song_id = insert_local_song(&db, path.to_str().unwrap(), 1, 1);
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            [unplugged.to_str().unwrap()],
        )
        .unwrap();
        let mut reader = AudioHashReader::new(Arc::clone(&db));

        assert_eq!(reader.read(song_id, &path), ReadOutcome::NothingStored);

        let unavailable: i64 = conn
            .query_row(
                "SELECT unavailable FROM songs WHERE id = ?1",
                [song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unavailable, 0, "an offline drive is not a deleted library");

        // The drive is back but the file is gone: now it is simply missing.
        std::fs::create_dir(&unplugged).unwrap();
        assert_eq!(reader.read(song_id, &path), ReadOutcome::Stored);
        let unavailable: i64 = conn
            .query_row(
                "SELECT unavailable FROM songs WHERE id = ?1",
                [song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unavailable, 1);
    }

    #[test]
    fn an_unreadable_file_is_counted_once_and_retried_when_it_changes() {
        let (dir, db) = test_db();
        enable_background_hashing(&db);
        let path = dir.path().join("broken.flac");
        std::fs::write(&path, b"not audio").unwrap();
        let (mtime, filesize) = crate::tag_history::file_mtime_and_size(&path);
        let song_id = insert_local_song(
            &db,
            path.to_str().unwrap(),
            mtime.unwrap_or(1),
            filesize.unwrap_or(1),
        );
        let mut reader = AudioHashReader::new(Arc::clone(&db));
        let conn = db.pool.get().unwrap();

        assert_eq!(reader.read(song_id, &path), ReadOutcome::Stored);

        assert_eq!(
            progress(&conn).unwrap(),
            crate::models::BackgroundTaskProgress {
                remaining: 0,
                total: 1,
                unreadable: 1
            }
        );
        assert_eq!(
            reader.next(&conn, &Skipped::default()).unwrap(),
            None,
            "a fresh failure row is not offered again, even after a relaunch"
        );

        // The file changes (a new stamp): it is pending again.
        conn.execute(
            "UPDATE songs SET mtime = mtime + 1, filesize = filesize + 1 WHERE id = ?1",
            [song_id],
        )
        .unwrap();
        assert_eq!(
            progress(&conn).unwrap(),
            crate::models::BackgroundTaskProgress {
                remaining: 1,
                total: 1,
                unreadable: 0
            }
        );
        assert!(reader.next(&conn, &Skipped::default()).unwrap().is_some());
    }

    #[test]
    fn an_unreadable_file_with_no_stored_mtime_still_settles() {
        let (dir, db) = test_db();
        enable_background_hashing(&db);
        let path = dir.path().join("broken.flac");
        std::fs::write(&path, b"not audio").unwrap();
        let song_id = insert_local_song(&db, path.to_str().unwrap(), 1, 1);
        let conn = db.pool.get().unwrap();
        conn.execute(
            "UPDATE songs SET mtime = NULL, filesize = NULL WHERE id = ?1",
            [song_id],
        )
        .unwrap();
        let mut reader = AudioHashReader::new(Arc::clone(&db));

        assert_eq!(reader.read(song_id, &path), ReadOutcome::Stored);

        assert_eq!(
            progress(&conn).unwrap(),
            crate::models::BackgroundTaskProgress {
                remaining: 0,
                total: 1,
                unreadable: 1
            }
        );
        assert_eq!(reader.next(&conn, &Skipped::default()).unwrap(), None);
    }

    #[test]
    fn find_sync_key_collisions_reports_only_remote_tag_collisions() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        // Two local copies sharing an aud: key are intentional duplicates, not collisions.
        conn.execute(
            "INSERT INTO songs (source, path, sync_key, unavailable) VALUES (?1, '/a/1.flac', 'aud:same', 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (source, path, sync_key, unavailable) VALUES (?1, '/b/1.flac', 'aud:same', 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();

        // Two remote tracks sharing a tag: key ARE a collision.
        conn.execute(
            "INSERT INTO songs (source, path, sync_key, unavailable) VALUES (?1, 'subsonic://1/a', 'tag:dup', 0)",
            [SongSource::Subsonic as i32],
        )
        .unwrap();
        let id1 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO songs (source, path, sync_key, unavailable) VALUES (?1, 'subsonic://1/b', 'tag:dup', 0)",
            [SongSource::Subsonic as i32],
        )
        .unwrap();
        let id2 = conn.last_insert_rowid();

        let collisions = find_sync_key_collisions(&conn).unwrap();
        assert_eq!(
            collisions,
            vec![SyncKeyCollision {
                sync_key: "tag:dup".to_string(),
                song_ids: vec![id1, id2],
            }]
        );
    }

    #[test]
    fn ensure_song_sync_key_computes_local_and_remote_on_demand_and_skips_radio() {
        let (dir, db) = test_db();
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio/song_gamma.flac");
        let audio_copy = dir.path().join("on_demand.flac");
        std::fs::copy(&fixture, &audio_copy).unwrap();

        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (source, path, title, beginning_nanosec, end_nanosec, unavailable)
             VALUES (?1, ?2, 'Gamma', 0, 0, 0)",
            params![
                SongSource::LocalFile as i32,
                audio_copy.to_string_lossy().as_ref()
            ],
        )
        .unwrap();
        let local_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO songs (source, path, artist, album, title, length_nanosec, unavailable)
             VALUES (?1, 'webdav://1/track.flac', 'Artist', 'Album', 'Title', 120000000000, 0)",
            [SongSource::WebDav as i32],
        )
        .unwrap();
        let remote_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO songs (source, path, title, unavailable)
             VALUES (?1, 'radio://station-1', 'Radio', 0)",
            [SongSource::RadioBrowser as i32],
        )
        .unwrap();
        let radio_id = conn.last_insert_rowid();
        drop(conn);

        let local_key = ensure_song_sync_key(&db, local_id).unwrap().unwrap();
        assert!(local_key.starts_with("aud:"));
        // Second call returns the persisted key directly.
        assert_eq!(
            ensure_song_sync_key(&db, local_id).unwrap(),
            Some(local_key)
        );

        let remote_key = ensure_song_sync_key(&db, remote_id).unwrap().unwrap();
        assert!(remote_key.starts_with("tag:"));

        assert_eq!(ensure_song_sync_key(&db, radio_id).unwrap(), None);
    }

    fn insert_song(conn: &Connection, source: SongSource, path: &str, key: Option<&str>) -> i64 {
        conn.execute(
            "INSERT INTO songs (source, path, artist, album, title, length_nanosec, sync_key, unavailable)
             VALUES (?1, ?2, 'Artist', 'Album', ?3, 120000000000, ?4, 0)",
            params![source as i32, path, path, key],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn stored_key(conn: &Connection, id: i64) -> Option<String> {
        conn.query_row("SELECT sync_key FROM songs WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    }

    #[test]
    fn remote_sources_sql_matches_is_remote() {
        let all = [
            SongSource::LocalFile,
            SongSource::Collection,
            SongSource::Subsonic,
            SongSource::WebDav,
            SongSource::OneDrive,
            SongSource::Unknown,
            SongSource::Stream,
            SongSource::RadioBrowser,
            SongSource::OpenedFile,
        ];
        let sql = remote_sources_sql();
        let listed: Vec<String> = sql.split(", ").map(str::to_string).collect();
        for source in all {
            assert_eq!(
                listed.contains(&(source as i32).to_string()),
                source.is_remote(),
                "{source:?}"
            );
        }
    }

    #[test]
    fn backfill_keys_remote_songs_without_one_and_is_idempotent() {
        let (_dir, db) = test_db();
        let mut conn = db.pool.get().unwrap();
        let dav = insert_song(&conn, SongSource::WebDav, "webdav://1/a.flac", None);
        let sub = insert_song(&conn, SongSource::Subsonic, "subsonic://1/b", Some(""));
        let od = insert_song(&conn, SongSource::OneDrive, "onedrive://c", None);
        let keyed = insert_song(
            &conn,
            SongSource::WebDav,
            "webdav://1/d.flac",
            Some("tag:x"),
        );
        let local = insert_song(&conn, SongSource::LocalFile, "C:/music/e.flac", None);
        let radio = insert_song(&conn, SongSource::RadioBrowser, "radio://f", None);

        backfill_remote_sync_keys(&mut conn).unwrap();

        for id in [dav, sub, od] {
            assert!(stored_key(&conn, id).unwrap().starts_with("tag:"));
        }
        assert_eq!(stored_key(&conn, keyed).as_deref(), Some("tag:x"));
        assert_eq!(stored_key(&conn, local), None);
        assert_eq!(stored_key(&conn, radio), None);

        // The key matches what a scan upsert / on-demand call would compute.
        assert_eq!(
            stored_key(&conn, dav).unwrap(),
            compute_remote_sync_key(
                None,
                Some("Artist"),
                Some("Album"),
                None,
                None,
                Some("webdav://1/a.flac"),
                Some(120_000_000_000)
            )
        );

        let before: Vec<_> = [dav, sub, od].map(|id| stored_key(&conn, id)).into();
        let report = backfill_remote_sync_keys(&mut conn).unwrap();
        assert_eq!(report.applied, 0);
        let after: Vec<_> = [dav, sub, od].map(|id| stored_key(&conn, id)).into();
        assert_eq!(before, after);
    }

    #[test]
    fn backfill_keys_every_song_across_several_batches() {
        let (_dir, db) = test_db();
        let mut conn = db.pool.get().unwrap();
        let ids: Vec<i64> = (0..=BACKFILL_BATCH)
            .map(|i| insert_song(&conn, SongSource::WebDav, &format!("webdav://1/{i}"), None))
            .collect();

        backfill_remote_sync_keys(&mut conn).unwrap();

        for id in ids {
            assert!(stored_key(&conn, id).unwrap().starts_with("tag:"));
        }
    }

    #[test]
    fn backfill_replays_sync_ops_queued_for_the_new_key() {
        let (_dir, db) = test_db();
        let mut conn = db.pool.get().unwrap();
        let id = insert_song(&conn, SongSource::WebDav, "webdav://1/a.flac", None);
        let key = compute_remote_sync_key(
            None,
            Some("Artist"),
            Some("Album"),
            None,
            None,
            Some("webdav://1/a.flac"),
            Some(120_000_000_000),
        );

        // No song carries the key yet, so the remote rating is deferred.
        crate::sync::apply::apply_changes_on_conn(
            &conn,
            &[luminous_sync::LocalChange::SetSongRating {
                sync_key: key,
                rating: Some(8),
            }],
        )
        .unwrap();
        let rating = |c: &Connection| -> Option<f64> {
            c.query_row("SELECT rating FROM songs WHERE id = ?1", [id], |r| r.get(0))
                .unwrap()
        };
        assert_ne!(rating(&conn), Some(0.8));

        let report = backfill_remote_sync_keys(&mut conn).unwrap();
        assert_eq!(report.applied, 1);
        assert_eq!(report.changed_song_ids, vec![id]);
        assert!(rating(&conn).is_some_and(|r| r > 0.0));
    }

    #[test]
    fn collect_and_store_sync_key_hints_skips_collisions_and_invalid_prefixes() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (source, path, artist, album, title, length_nanosec, sync_key, unavailable)
             VALUES (?1, '/music/a.flac', 'Artist A', 'Album A', 'Track A', 180000000000, 'aud:aaa', 0),
                    (?1, '/music/b.flac', 'Artist B', 'Album B', 'Track B', 200000000000, 'aud:bbb', 0),
                    (?1, '/music/c1.flac', 'Dup', 'Dup', 'Dup', 100000000000, 'aud:ccc1', 0),
                    (?1, '/music/c2.flac', 'Dup', 'Dup', 'Dup', 100000000000, 'aud:ccc2', 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();

        let referenced = BTreeSet::from([
            "aud:aaa".to_string(),
            "aud:ccc1".to_string(),
            "aud:ccc2".to_string(),
        ]);
        let hints = collect_sync_key_hints(&conn, &referenced).unwrap();
        let tag_a = compute_remote_sync_key(
            None,
            Some("Artist A"),
            Some("Album A"),
            None,
            None,
            Some("Track A"),
            Some(180_000_000_000),
        );
        // Only the non-colliding, referenced song is emitted.
        assert_eq!(hints.len(), 1);
        assert_eq!(hints.get(&tag_a).map(String::as_str), Some("aud:aaa"));

        let mut mixed = hints.clone();
        mixed.insert("bad:key".to_string(), "aud:xxx".to_string());
        mixed.insert("tag:yyy".to_string(), "bad:val".to_string());
        assert_eq!(store_sync_key_hints(&conn, &mixed).unwrap(), 1);
    }

    #[test]
    fn audio_hash_reader_prioritizes_hinted_songs_with_waiting_changes() {
        let (_dir, db) = test_db();
        enable_background_hashing(&db);
        let conn = db.pool.get().unwrap();

        // Older song has a waiting synced rating via hint; newer songs do not.
        conn.execute(
            "INSERT INTO songs (source, path, artist, album, title, length_nanosec, added, unavailable)
             VALUES (?1, '/music/old_rated.flac', 'Rated Artist', 'Album', 'Song', 180000000000, 100, 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();
        let old_rated_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO songs (source, path, artist, album, title, length_nanosec, added, unavailable)
             VALUES (?1, '/music/old_playlist.flac', 'List Artist', 'Album', 'Song', 190000000000, 150, 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();
        let old_playlist_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO songs (source, path, artist, album, title, length_nanosec, added, unavailable)
             VALUES (?1, '/music/newer.flac', 'New Artist', 'Album', 'Song', 200000000000, 300, 0)",
            [SongSource::Collection as i32],
        )
        .unwrap();
        let newer_id = conn.last_insert_rowid();

        let tag_rated = compute_remote_sync_key(
            None,
            Some("Rated Artist"),
            Some("Album"),
            None,
            None,
            Some("Song"),
            Some(180_000_000_000),
        );
        let tag_playlist = compute_remote_sync_key(
            None,
            Some("List Artist"),
            Some("Album"),
            None,
            None,
            Some("Song"),
            Some(190_000_000_000),
        );
        let hints = BTreeMap::from([
            (tag_rated, "aud:rated123".to_string()),
            (tag_playlist, "aud:list456".to_string()),
        ]);
        store_sync_key_hints(&conn, &hints).unwrap();

        conn.execute(
            "INSERT INTO sync_unapplied_changes (sync_key, change_kind, payload_json, updated_at)
             VALUES ('aud:rated123', 'song_rating', '{}', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_unapplied_playlist_songs (playlist_sync_id, song_keys_json, updated_at)
             VALUES ('pl-1', '[\"aud:list456\"]', 1)",
            [],
        )
        .unwrap();

        let mut reader = AudioHashReader::new(Arc::clone(&db));
        let first = reader.next(&conn, &Skipped::default()).unwrap();
        assert_eq!(first.map(|(id, _)| id), Some(old_playlist_id));

        let mut skipped = Skipped::default();
        skipped.insert(old_playlist_id);
        let second = reader.next(&conn, &skipped).unwrap();
        assert_eq!(second.map(|(id, _)| id), Some(old_rated_id));

        skipped.insert(old_rated_id);
        let third = reader.next(&conn, &skipped).unwrap();
        assert_eq!(third.map(|(id, _)| id), Some(newer_id));
    }
}
