//! Filesystem-reconciliation helpers shared by the scanner (`collection.rs`)
//! and the realtime watcher (`collection::watcher`) — matching a DB row whose
//! file has moved against where it actually is now, instead of treating the
//! move as a delete + a fresh insert. Split out of `collection.rs` (#577 item
//! 17).

use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// Resolves `path` to its real on-disk path when it differs only in case from
/// what's stored — e.g. a tag-driven rename shifted an album folder's casing.
/// `Path::exists()` treats a stale-cased path as a hit on a case-insensitive-
/// but-case-preserving filesystem (Windows, macOS), which is why this drift
/// only ever surfaces as a real playback failure on Linux/ext4. Returns
/// `None` if some component genuinely doesn't exist on disk under any case.
pub(crate) fn resolve_case_insensitive_path(path: &Path) -> Option<PathBuf> {
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => {
                // Don't shortcut on `current.join(name).exists()` — on
                // case-insensitive filesystems (Windows, default macOS) that
                // returns true even when `name`'s casing doesn't match what's
                // really on disk, which would defeat the whole point of this
                // function. Always resolve the real on-disk casing via
                // `read_dir`, preferring an exact match if one exists.
                if !current.is_dir() {
                    return None;
                }
                let target = name.to_string_lossy().to_lowercase();
                let mut case_insensitive_match = None;
                let real_name = std::fs::read_dir(&current)
                    .ok()?
                    .filter_map(|e| e.ok())
                    .find_map(|e| {
                        let entry_name = e.file_name();
                        if entry_name == name {
                            return Some(entry_name);
                        }
                        if case_insensitive_match.is_none()
                            && entry_name.to_string_lossy().to_lowercase() == target
                        {
                            case_insensitive_match = Some(entry_name);
                        }
                        None
                    })
                    .or(case_insensitive_match)?;
                current.push(real_name);
            }
            _ => current.push(component),
        }
    }
    Some(current)
}

/// Updates a song's `path` and folder `art_automatic` after a move/rename has
/// been matched to its on-disk file, without touching `mtime`.
///
/// Leaving `mtime` untouched is deliberate: path reconciliation owns *location*
/// only, while `scan_directory`'s `mtime` comparison owns *content freshness*.
/// If the file's tags were edited before or alongside the rename (e.g. on
/// another machine sharing a NAS), preserving the old `mtime` ensures the
/// subsequent `known_mtimes` check in `scan_directory` sees the mismatch and
/// re-reads the updated tags; if only the path changed, `mtime` still matches
/// and no extra tag read occurs.
pub(crate) fn repath_song_preserving_mtime(
    conn: &rusqlite::Connection,
    song_id: i64,
    new_path: &Path,
    old_art_automatic: Option<&str>,
) -> Result<()> {
    let new_path_str = new_path.to_string_lossy().to_string();
    let new_art_automatic = match old_art_automatic {
        Some(auto) if auto.starts_with("album-") => Some(auto.to_string()),
        _ => crate::covermanager::CoverManager::scan_folder_art_static(new_path)
            .map(|p| p.to_string_lossy().to_string()),
    };
    let mut stmt = conn.prepare_cached(
        "UPDATE songs SET path = ?1, art_automatic = ?2, unavailable = 0 WHERE id = ?3",
    )?;
    stmt.execute(params![new_path_str, new_art_automatic, song_id])?;
    Ok(())
}

/// Extracts the lowercase filename from a path that may originate on either
/// Unix (`/`) or Windows (`\`), so cross-platform backups reconcile cleanly.
fn cross_platform_filename_lower(path: &str) -> Option<String> {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase())
}

/// Matches DB rows whose file has vanished from its recorded path ("orphans")
/// against freshly discovered files that have no DB row yet ("candidates"),
/// using filename + file size as the identity heuristic, and repoints the
/// orphan's `path`/`mtime` in place instead of leaving it for delete+reinsert.
///
/// This is what lets a folder move/split (including across two different
/// watched roots) survive a rescan without losing the song's id — and with
/// it, its play count, rating, and playlist membership. A key only
/// reconciles when exactly one orphan and exactly one candidate share it;
/// ambiguous matches (e.g. duplicate files) are left alone and fall back to
/// the normal insert/prune behavior.
pub(crate) fn reconcile_moved_songs(
    conn: &rusqlite::Connection,
    all_paths: &[PathBuf],
) -> Result<usize> {
    let mut existing_paths_stmt = conn.prepare("SELECT path FROM songs WHERE path IS NOT NULL")?;
    let mut existing_paths: HashSet<String> = HashSet::with_capacity(all_paths.len());
    for row in existing_paths_stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(|r| r.ok())
    {
        existing_paths.insert(row);
    }
    drop(existing_paths_stmt);

    // Borrow UTF-8 paths via `to_string_lossy()` so an unchanged scan does
    // zero per-file String allocations when every path is already in `songs`.
    let unmatched_paths: Vec<&PathBuf> = all_paths
        .iter()
        .filter(|path| !existing_paths.contains(path.to_string_lossy().as_ref()))
        .collect();
    drop(existing_paths);

    if unmatched_paths.is_empty() {
        return Ok(0);
    }

    // Exact-cased paths this scan actually found on disk. Used below instead of
    // `Path::exists()` — on a case-insensitive-but-case-preserving filesystem
    // (Windows, macOS), `exists()` on a stale-cased stored path still resolves
    // to the real file, so a case-only rename (e.g. an album folder renamed to
    // match a retagged album name) would never be recognized as needing a
    // repath, and the next scan would insert a second row for the same file
    // instead of updating the first.
    let disk_paths: HashSet<std::borrow::Cow<'_, str>> =
        all_paths.iter().map(|p| p.to_string_lossy()).collect();

    // Opened files outside the library are never orphans of a move: a device
    // copy repathed onto a newly scanned library file would leave that file
    // hidden as an opened file (#1842).
    let mut stmt = conn.prepare(
        "SELECT id, path, filesize, art_automatic FROM songs WHERE path IS NOT NULL AND source != ?1",
    )?;
    let rows = stmt.query_map([crate::models::SongSource::OPENED_FILE_ID], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<i64>>(2)?,
            row.get::<_, Option<String>>(3)?,
        ))
    })?;

    struct RawOrphan {
        id: i64,
        path: String,
        filesize: Option<i64>,
        art_automatic: Option<String>,
    }

    let mut raw_orphans: Vec<RawOrphan> = Vec::new();
    for (id, path, filesize, art_automatic) in rows.flatten() {
        if disk_paths.contains(path.as_str()) {
            continue;
        }
        raw_orphans.push(RawOrphan {
            id,
            path,
            filesize,
            art_automatic,
        });
    }
    drop(disk_paths);

    // Bail out before statting `unmatched_paths` when there are no missing DB
    // rows to reconcile against (e.g. initial library scan or newly added files).
    if raw_orphans.is_empty() {
        return Ok(0);
    }

    let mut candidates: std::collections::HashMap<(String, i64), Vec<&PathBuf>> =
        std::collections::HashMap::new();
    let mut candidates_by_case_insensitive_path: std::collections::HashMap<String, Vec<&PathBuf>> =
        std::collections::HashMap::new();

    for path in unmatched_paths {
        let path_str = path.to_string_lossy();
        candidates_by_case_insensitive_path
            .entry(path_str.to_lowercase())
            .or_default()
            .push(path);

        if let (Some(filename), Ok(metadata)) = (
            path.file_name().map(|f| f.to_string_lossy().to_lowercase()),
            std::fs::metadata(path),
        ) {
            candidates
                .entry((filename, metadata.len() as i64))
                .or_default()
                .push(path);
        }
    }

    let mut reconciled = 0usize;

    // Phase 1: Case-only rename in the same directory.
    // If a file at the exact same path changed only in letter case, it is
    // undeniably the same file even if its byte size shifted due to tag editing,
    // transcoding, or padding. Match these before falling back to filename+size.
    let mut orphans_by_case_insensitive_path: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    for (idx, item) in raw_orphans.iter().enumerate() {
        orphans_by_case_insensitive_path
            .entry(item.path.to_lowercase())
            .or_default()
            .push(idx);
    }

    let mut matched_orphan_indices = std::collections::HashSet::new();
    let mut matched_candidate_paths: std::collections::HashSet<PathBuf> =
        std::collections::HashSet::new();

    for (lower_path, orphan_indices) in orphans_by_case_insensitive_path {
        if orphan_indices.len() != 1 {
            continue; // ambiguous — multiple missing songs share this case-insensitive path
        }
        let Some(candidate_paths) = candidates_by_case_insensitive_path.get(&lower_path) else {
            continue;
        };
        if candidate_paths.len() != 1 {
            continue; // ambiguous — multiple candidates share this case-insensitive path
        }

        let orphan_idx = orphan_indices[0];
        let orphan = &raw_orphans[orphan_idx];
        let new_path = candidate_paths[0];

        repath_song_preserving_mtime(conn, orphan.id, new_path, orphan.art_automatic.as_deref())?;
        reconciled += 1;
        matched_orphan_indices.insert(orphan_idx);
        matched_candidate_paths.insert(new_path.clone());
    }

    // Phase 2: Cross-folder move heuristic by filename + filesize.
    type OrphanKey = (String, i64);
    type OrphanRecord = (i64, Option<String>);
    let mut orphans: std::collections::HashMap<OrphanKey, Vec<OrphanRecord>> =
        std::collections::HashMap::new();
    for (idx, item) in raw_orphans.iter().enumerate() {
        if matched_orphan_indices.contains(&idx) {
            continue;
        }
        let Some(filesize) = item.filesize else {
            continue;
        };
        let Some(filename) = cross_platform_filename_lower(&item.path) else {
            continue;
        };
        orphans
            .entry((filename, filesize))
            .or_default()
            .push((item.id, item.art_automatic.clone()));
    }

    for (key, orphan_records) in orphans {
        if orphan_records.len() != 1 {
            continue; // ambiguous — multiple missing songs share this filename+size
        }
        let Some(candidate_paths) = candidates.get(&key) else {
            continue;
        };
        let available_candidates: Vec<&&PathBuf> = candidate_paths
            .iter()
            .filter(|p| !matched_candidate_paths.contains(**p))
            .collect();
        if available_candidates.len() != 1 {
            continue; // ambiguous — multiple new files share this filename+size
        }

        let (orphan_id, old_art_automatic) = &orphan_records[0];
        let new_path = *available_candidates[0];

        repath_song_preserving_mtime(conn, *orphan_id, new_path, old_art_automatic.as_deref())?;
        reconciled += 1;
    }

    Ok(reconciled)
}

/// Folds song row `dup` into `survivor` — playlist entries and play history
/// move over, rating/loved keep the higher value, play/skip counts add up,
/// earliest `added` date is preserved, and genre tags are merged —
/// then deletes `dup`. Used wherever two rows turn out to be the same file
/// (`merge_duplicate_songs`, `relocate::relocate_root`, duplicate curation #1678).
pub(crate) fn merge_song_rows(conn: &rusqlite::Connection, survivor: i64, dup: i64) -> Result<()> {
    // 1. Playlist deduplication:
    // Delete any rows for `dup` where the target playlist already contains `survivor`.
    conn.execute(
        "DELETE FROM playlist_items
         WHERE song_id = ?2
           AND playlist_id IN (SELECT playlist_id FROM playlist_items WHERE song_id = ?1)",
        params![survivor, dup],
    )?;

    // Deduplicate multiple entries of `dup` within the same playlist if `survivor` wasn't there yet,
    // preserving the earliest position.
    conn.execute(
        "DELETE FROM playlist_items
         WHERE song_id = ?1
           AND id NOT IN (
               SELECT id FROM (
                   SELECT id, ROW_NUMBER() OVER (PARTITION BY playlist_id ORDER BY position ASC, id ASC) AS rn
                   FROM playlist_items
                   WHERE song_id = ?1
               ) WHERE rn = 1
           )",
        params![dup],
    )?;

    // Move surviving playlist items from `dup` to `survivor`.
    conn.execute(
        "UPDATE playlist_items SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;

    // 2. Play history reparenting:
    conn.execute(
        "UPDATE play_history SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;

    // 3. Stats, rating, loved, and earliest added timestamp preservation:
    conn.execute(
        "UPDATE songs SET
            rating = MAX(rating, (SELECT rating FROM songs WHERE id = ?2)),
            loved = MAX(loved, (SELECT loved FROM songs WHERE id = ?2)),
            playcount = playcount + COALESCE((SELECT playcount FROM songs WHERE id = ?2), 0),
            skipcount = skipcount + COALESCE((SELECT skipcount FROM songs WHERE id = ?2), 0),
            lastplayed = MAX(IFNULL(lastplayed, 0), IFNULL((SELECT lastplayed FROM songs WHERE id = ?2), 0)),
            added = CASE
                WHEN IFNULL(added, 0) <= 0 THEN (SELECT added FROM songs WHERE id = ?2)
                WHEN IFNULL((SELECT added FROM songs WHERE id = ?2), 0) <= 0 THEN added
                ELSE MIN(added, (SELECT added FROM songs WHERE id = ?2))
            END
         WHERE id = ?1",
        params![survivor, dup],
    )?;

    // 4. Genre / Tags preservation:
    let survivor_genre: Option<String> = conn
        .query_row(
            "SELECT genre FROM songs WHERE id = ?1",
            params![survivor],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let dup_genre: Option<String> = conn
        .query_row("SELECT genre FROM songs WHERE id = ?1", params![dup], |r| {
            r.get(0)
        })
        .optional()?
        .flatten();

    if let Some(dup_raw) = dup_genre {
        let survivor_tags = survivor_genre
            .as_deref()
            .map(crate::models::parse_multi_value)
            .unwrap_or_default();
        let dup_tags = crate::models::parse_multi_value(&dup_raw);

        let mut seen: HashSet<String> = survivor_tags
            .iter()
            .map(|t| t.trim().to_lowercase())
            .collect();
        let mut merged_tags = survivor_tags.clone();
        let mut added_any = false;

        for tag in dup_tags {
            let norm = tag.trim().to_lowercase();
            if !norm.is_empty() && seen.insert(norm) {
                merged_tags.push(tag);
                added_any = true;
            }
        }

        if added_any {
            let new_genre = crate::models::join_multi_value(&merged_tags);
            conn.execute(
                "UPDATE songs SET genre = ?1 WHERE id = ?2",
                params![new_genre, survivor],
            )?;
        }
    }

    // 5. Reparent song audit history:
    conn.execute(
        "UPDATE song_history SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;

    // 6. Preserve provenance analysis:
    conn.execute(
        "UPDATE OR IGNORE song_provenance SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;
    conn.execute(
        "DELETE FROM song_provenance WHERE song_id = ?1",
        params![dup],
    )?;

    // 7. Preserve waveforms:
    conn.execute(
        "UPDATE OR IGNORE waveforms SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;
    conn.execute("DELETE FROM waveforms WHERE song_id = ?1", params![dup])?;

    conn.execute(
        "UPDATE OR IGNORE band_waveforms SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;
    conn.execute(
        "DELETE FROM band_waveforms WHERE song_id = ?1",
        params![dup],
    )?;

    // 8. Preserve lyrics offsets:
    conn.execute(
        "UPDATE OR IGNORE song_lyrics_offsets SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;
    conn.execute(
        "DELETE FROM song_lyrics_offsets WHERE song_id = ?1",
        params![dup],
    )?;

    // 8b. Preserve metadata rejections (#1581):
    conn.execute(
        "UPDATE OR IGNORE metadata_rejections SET entity_id = ?1 WHERE entity_type = 'song' AND entity_id = ?2",
        params![survivor.to_string(), dup.to_string()],
    )?;
    conn.execute(
        "DELETE FROM metadata_rejections WHERE entity_type = 'song' AND entity_id = ?1",
        params![dup.to_string()],
    )?;

    // 9. Remote cache references:
    conn.execute(
        "UPDATE OR IGNORE subsonic_cache SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;
    conn.execute(
        "UPDATE OR IGNORE webdav_cache SET song_id = ?1 WHERE song_id = ?2",
        params![survivor, dup],
    )?;

    // 10. Delete retired song row:
    conn.execute("DELETE FROM songs WHERE id = ?1", params![dup])?;
    Ok(())
}

/// Watched directory roots that can't currently be read (disconnected drive,
/// sleeping network share, etc). Shared by the scanner's missing-file check
/// (`CollectionScanner::find_missing_song_ids`) and the realtime watcher
/// so a temporary disconnect is never treated as a bulk deletion by either
/// path.
pub(crate) fn unreachable_watched_roots(conn: &rusqlite::Connection) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(mut stmt) = conn.prepare("SELECT path FROM directories") {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
            for path in rows.flatten() {
                let p = PathBuf::from(&path);
                if std::fs::read_dir(&p).is_err() {
                    roots.push(p);
                }
            }
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::models::{Song, SongSource};
    use std::sync::Arc;

    #[test]
    fn test_reconcile_moved_songs_repaths_unique_match() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let old_dir = temp_dir.join("old");
        let new_dir = temp_dir.join("new");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // The file now lives only at `new_path` — `old_path` is what the DB
        // still has recorded, simulating a folder moved to a different
        // watched root between scans.
        let old_path = old_dir.join("track.mp3");
        let new_path = new_dir.join("track.mp3");
        let content = b"pretend audio bytes";
        std::fs::write(&new_path, content).unwrap();

        let song = Song {
            path: Some(old_path.to_string_lossy().to_string()),
            title: Some("Moved Track".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(content.len() as i64),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();
        let original_id: i64 = conn
            .query_row("SELECT id FROM songs", [], |r| r.get(0))
            .unwrap();
        // upsert_song() never touches playcount (it's only mutated via
        // stats::record_play) — set it directly to prove reconciliation's
        // UPDATE preserves stats tied to the id instead of resetting them.
        conn.execute(
            "UPDATE songs SET playcount = 7 WHERE id = ?1",
            params![original_id],
        )
        .unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&new_path)).unwrap();
        assert_eq!(reconciled, 1);

        let (id, path, playcount): (i64, String, i32) = conn
            .query_row("SELECT id, path, playcount FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(id, original_id, "repath must preserve the song's id");
        assert_eq!(path, new_path.to_string_lossy().to_string());
        assert_eq!(
            playcount, 7,
            "repath must not reset stats tied to the song id"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn test_reconcile_moved_songs_detects_case_only_rename() {
        // Regression test for a duplicate-song bug: renaming an album folder's
        // case only (e.g. "HERO" -> "Hero") on a case-insensitive-but-case-preserving
        // filesystem used to leave the stale-cased DB row undetected as an orphan,
        // because `Path::exists()` on the stale-cased path still resolved to the
        // real (renamed) file. The next scan would then insert a second row for
        // the same physical file instead of repathing the first.
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_case_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let album_dir = temp_dir.join("Hero");
        std::fs::create_dir_all(&album_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let real_path = album_dir.join("track.mp3");
        let content = b"pretend audio bytes";
        std::fs::write(&real_path, content).unwrap();

        // The stale, differently-cased path the DB still has recorded.
        let stale_path = temp_dir.join("HERO").join("track.mp3");
        assert!(
            stale_path.exists(),
            "sanity check: this test requires a case-insensitive filesystem"
        );

        let song = Song {
            path: Some(stale_path.to_string_lossy().to_string()),
            title: Some("Sugar".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(content.len() as i64),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();
        let original_id: i64 = conn
            .query_row("SELECT id FROM songs", [], |r| r.get(0))
            .unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&real_path)).unwrap();
        assert_eq!(
            reconciled, 1,
            "a case-only rename must be recognized as a repath, not left stale"
        );

        let (id, path): (i64, String) = conn
            .query_row("SELECT id, path FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(id, original_id, "repath must preserve the song's id");
        assert_eq!(path, real_path.to_string_lossy().to_string());

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_resolve_case_insensitive_path_finds_real_casing() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_resolve_case_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let album_dir = temp_dir.join("HERO");
        std::fs::create_dir_all(&album_dir).unwrap();
        let real_path = album_dir.join("Track.mp3");
        std::fs::write(&real_path, b"pretend audio bytes").unwrap();

        // Same path but with the stale casing a stored DB row might have.
        let stale_path = temp_dir.join("Hero").join("track.mp3");

        let resolved = resolve_case_insensitive_path(&stale_path)
            .expect("a case-only mismatch should still resolve to the real file");
        assert_eq!(resolved, real_path);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_resolve_case_insensitive_path_none_when_truly_missing() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_resolve_case_missing_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        std::fs::create_dir_all(&temp_dir).unwrap();

        let missing_path = temp_dir.join("Nonexistent").join("track.mp3");
        assert!(resolve_case_insensitive_path(&missing_path).is_none());

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_reconcile_moved_songs_skips_ambiguous_matches() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_ambiguous_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let old_dir = temp_dir.join("old");
        let new_dir_a = temp_dir.join("new_a");
        let new_dir_b = temp_dir.join("new_b");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&new_dir_a).unwrap();
        std::fs::create_dir_all(&new_dir_b).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // Two missing rows and two newly discovered files all share the same
        // filename + size — there's no way to know which orphan maps to
        // which candidate, so reconciliation must leave both alone.
        let content = b"duplicate track bytes";
        let new_path_a = new_dir_a.join("track.mp3");
        let new_path_b = new_dir_b.join("track.mp3");
        std::fs::write(&new_path_a, content).unwrap();
        std::fs::write(&new_path_b, content).unwrap();

        for i in 0..2 {
            let song = Song {
                path: Some(
                    old_dir
                        .join(format!("orphan{i}/track.mp3"))
                        .to_string_lossy()
                        .to_string(),
                ),
                title: Some(format!("Orphan {i}")),
                source: SongSource::LocalFile,
                filesize: Some(content.len() as i64),
                ..Default::default()
            };
            super::super::upsert_song(&conn, &song).unwrap();
        }

        let reconciled =
            reconcile_moved_songs(&conn, &[new_path_a.clone(), new_path_b.clone()]).unwrap();
        assert_eq!(
            reconciled, 0,
            "ambiguous filename+size matches must not be guessed at"
        );

        let mut stmt = conn
            .prepare("SELECT path FROM songs ORDER BY path")
            .unwrap();
        let paths: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        assert!(
            paths
                .iter()
                .all(|p| p.starts_with(&old_dir.to_string_lossy().to_string())),
            "orphan rows must be untouched, got {paths:?}"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_reconcile_moved_songs_refreshes_folder_cover_art() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_folder_art_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let old_dir = temp_dir.join("old");
        let new_dir = temp_dir.join("new");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let old_path = old_dir.join("track.mp3");
        let old_cover = old_dir.join("cover.jpg");
        let new_path = new_dir.join("track.mp3");
        let new_cover = new_dir.join("cover.jpg");
        let content = b"audio bytes for folder art test";
        std::fs::write(&new_path, content).unwrap();
        std::fs::write(&new_cover, b"new image bytes").unwrap();

        let song = Song {
            path: Some(old_path.to_string_lossy().to_string()),
            title: Some("Folder Art Track".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(content.len() as i64),
            art_automatic: Some(old_cover.to_string_lossy().to_string()),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&new_path)).unwrap();
        assert_eq!(reconciled, 1);

        let (path, art_automatic): (String, Option<String>) = conn
            .query_row("SELECT path, art_automatic FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(path, new_path.to_string_lossy().to_string());
        assert!(art_automatic.is_some());
        let art_path = art_automatic.unwrap();
        assert!(
            art_path.starts_with(&new_dir.to_string_lossy().to_string()),
            "art_automatic must point to the new folder's cover image, got: {art_path}"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_reconcile_moved_songs_clears_folder_cover_art_when_new_folder_has_none() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_clear_art_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let old_dir = temp_dir.join("old");
        let new_dir = temp_dir.join("new");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let old_path = old_dir.join("track.mp3");
        let old_cover = old_dir.join("cover.jpg");
        let new_path = new_dir.join("track.mp3");
        let content = b"audio bytes for clear art test";
        std::fs::write(&new_path, content).unwrap();

        let song = Song {
            path: Some(old_path.to_string_lossy().to_string()),
            title: Some("No Art Track".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(content.len() as i64),
            art_automatic: Some(old_cover.to_string_lossy().to_string()),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&new_path)).unwrap();
        assert_eq!(reconciled, 1);

        let (path, art_automatic): (String, Option<String>) = conn
            .query_row("SELECT path, art_automatic FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(path, new_path.to_string_lossy().to_string());
        assert_eq!(
            art_automatic, None,
            "art_automatic must be cleared when new directory has no cover art"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_reconcile_moved_songs_preserves_embedded_cover_art() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_embedded_art_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let old_dir = temp_dir.join("old");
        let new_dir = temp_dir.join("new");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::create_dir_all(&new_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let old_path = old_dir.join("track.mp3");
        let new_path = new_dir.join("track.mp3");
        let content = b"audio bytes for embedded art test";
        std::fs::write(&new_path, content).unwrap();

        let song = Song {
            path: Some(old_path.to_string_lossy().to_string()),
            title: Some("Embedded Art Track".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(content.len() as i64),
            art_embedded: true,
            art_automatic: Some("album-1234567890abcdef.jpg".to_string()),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&new_path)).unwrap();
        assert_eq!(reconciled, 1);

        let (path, art_automatic): (String, Option<String>) = conn
            .query_row("SELECT path, art_automatic FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(path, new_path.to_string_lossy().to_string());
        assert_eq!(
            art_automatic.as_deref(),
            Some("album-1234567890abcdef.jpg"),
            "embedded cached artwork filename must be preserved on repath"
        );

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_merge_song_rows_preserves_stats_deduplicates_playlists_and_merges_genres() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_merge_song_rows_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // 1. Insert survivor and dup
        let song_survivor = Song {
            path: Some("C:/music/track.flac".to_string()),
            title: Some("Song".to_string()),
            artist: Some("Band".to_string()),
            rating: 0.8,
            loved: 0,
            playcount: 10,
            skipcount: 2,
            lastplayed: Some(2000),
            added: Some(1500),
            genre: Some("Rock; Alternative".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };
        let song_dup = Song {
            path: Some("C:/music/track.mp3".to_string()),
            title: Some("Song".to_string()),
            artist: Some("Band".to_string()),
            rating: 1.0,
            loved: 1,
            playcount: 25,
            skipcount: 3,
            lastplayed: Some(3000),
            added: Some(1000), // earlier added timestamp!
            genre: Some("rock; Grunge; 90s".to_string()),
            source: SongSource::LocalFile,
            ..Default::default()
        };

        super::super::upsert_song(&conn, &song_survivor).unwrap();
        super::super::upsert_song(&conn, &song_dup).unwrap();

        let survivor_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = 'C:/music/track.flac'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let dup_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = 'C:/music/track.mp3'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // upsert_song does not overwrite stats columns, so set them explicitly
        conn.execute(
            "UPDATE songs SET rating = 0.8, loved = 0, playcount = 10, skipcount = 2, lastplayed = 2000, added = 1500 WHERE id = ?1",
            params![survivor_id],
        ).unwrap();
        conn.execute(
            "UPDATE songs SET rating = 1.0, loved = 1, playcount = 25, skipcount = 3, lastplayed = 3000, added = 1000 WHERE id = ?1",
            params![dup_id],
        ).unwrap();

        // 2. Setup playlists
        // Playlist 1 has BOTH survivor and dup
        conn.execute(
            "INSERT INTO playlists (id, name) VALUES (1, 'Rock Favorites')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES (1, ?1, 1, 'uuid-s1')",
            params![survivor_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES (1, ?1, 5, 'uuid-d1')",
            params![dup_id],
        ).unwrap();

        // Playlist 2 has only dup, but dup appears TWICE (positions 2 and 7)
        conn.execute(
            "INSERT INTO playlists (id, name) VALUES (2, 'Roadtrip')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES (2, ?1, 2, 'uuid-d2a')",
            params![dup_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES (2, ?1, 7, 'uuid-d2b')",
            params![dup_id],
        ).unwrap();

        // Setup play history for dup
        conn.execute(
            "INSERT INTO play_history (context_type, song_id, played_at) VALUES ('song', ?1, 10000)",
            params![dup_id],
        ).unwrap();

        // Setup song history for dup
        conn.execute(
            "INSERT INTO song_history (song_id, at, actor, field, old_value, new_value) VALUES (?1, 5000, 'tag_editor', 'title', 'Old', 'New')",
            params![dup_id],
        ).unwrap();

        // Setup song provenance for dup (survivor has none yet)
        conn.execute(
            "INSERT INTO song_provenance (song_id, mtime, verdict) VALUES (?1, 12345, 'authentic_lossless')",
            params![dup_id],
        ).unwrap();

        // Setup waveform for dup (survivor has none yet)
        conn.execute(
            "INSERT INTO waveforms (song_id, data) VALUES (?1, X'010203')",
            params![dup_id],
        )
        .unwrap();

        // Execute merge
        merge_song_rows(&conn, survivor_id, dup_id).unwrap();

        // Dup must be deleted
        let dup_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE id = ?1",
                params![dup_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dup_count, 0);

        // Survivor must have merged stats
        let (rating, loved, playcount, skipcount, lastplayed, added, genre): (f32, i32, i32, i32, i64, i64, String) = conn
            .query_row(
                "SELECT rating, loved, playcount, skipcount, lastplayed, added, genre FROM songs WHERE id = ?1",
                params![survivor_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .unwrap();

        assert_eq!(rating, 1.0);
        assert_eq!(loved, 1);
        assert_eq!(playcount, 35); // 10 + 25
        assert_eq!(skipcount, 5); // 2 + 3
        assert_eq!(lastplayed, 3000);
        assert_eq!(added, 1000); // MIN(1500, 1000)
        assert_eq!(genre, "Rock; Alternative; Grunge; 90s");

        // Playlist 1 should have exactly 1 item (survivor at position 1)
        let pl1_items: Vec<(i64, i64)> = conn
            .prepare("SELECT song_id, position FROM playlist_items WHERE playlist_id = 1")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(pl1_items, vec![(survivor_id, 1)]);

        // Playlist 2 should have exactly 1 item (survivor at earliest position 2)
        let pl2_items: Vec<(i64, i64)> = conn
            .prepare("SELECT song_id, position FROM playlist_items WHERE playlist_id = 2")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(pl2_items, vec![(survivor_id, 2)]);

        // Play history should point to survivor
        let ph_song_id: i64 = conn
            .query_row(
                "SELECT song_id FROM play_history WHERE played_at = 10000",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ph_song_id, survivor_id);

        // Song history should be reparented to survivor
        let sh_song_id: i64 = conn
            .query_row(
                "SELECT song_id FROM song_history WHERE at = 5000",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sh_song_id, survivor_id);

        // Provenance should be preserved for survivor
        let prov_verdict: String = conn
            .query_row(
                "SELECT verdict FROM song_provenance WHERE song_id = ?1",
                params![survivor_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(prov_verdict, "authentic_lossless");

        // Waveform should be preserved for survivor
        let wf_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM waveforms WHERE song_id = ?1",
                params![survivor_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wf_count, 1);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_reconcile_moved_songs_case_only_rename_with_changed_filesize() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_case_filesize_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let album_dir = temp_dir.join("Metallica");
        std::fs::create_dir_all(&album_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        // The file on disk has uppercase casing and 250 bytes
        let real_path = album_dir.join("1-01 Fight Fire With Fire.flac");
        let new_content = vec![0x42u8; 250];
        std::fs::write(&real_path, &new_content).unwrap();

        // Stale path in DB with lowercase casing and 100 bytes (e.g. from prior tag edit)
        let stale_path = album_dir.join("1-01 Fight Fire with Fire.flac");
        let song = Song {
            path: Some(stale_path.to_string_lossy().to_string()),
            title: Some("Fight Fire with Fire".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(100),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();
        let original_id: i64 = conn
            .query_row("SELECT id FROM songs", [], |r| r.get(0))
            .unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&real_path)).unwrap();
        assert_eq!(
            reconciled, 1,
            "case-only rename must reconcile even when filesize changed"
        );

        let (id, path): (i64, String) = conn
            .query_row("SELECT id, path FROM songs", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(id, original_id, "reconcile must keep original song id");
        assert_eq!(path, real_path.to_string_lossy().to_string());

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn reconcile_moved_songs_matches_windows_paths_and_clears_unavailable() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_reconcile_xplat_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let album_dir = temp_dir.join("Phoebe Bridgers");
        std::fs::create_dir_all(&album_dir).unwrap();

        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let real_path = album_dir.join("The Outside.flac");
        let content = vec![0x55u8; 320];
        std::fs::write(&real_path, &content).unwrap();

        let song = Song {
            path: Some(r"D:\Music\Phoebe Bridgers\The Outside.flac".to_string()),
            title: Some("The Outside".to_string()),
            source: SongSource::LocalFile,
            filesize: Some(320),
            ..Default::default()
        };
        super::super::upsert_song(&conn, &song).unwrap();
        conn.execute(
            "UPDATE songs SET unavailable = 1, sync_key = 'aud:outside-123'",
            [],
        )
        .unwrap();
        let original_id: i64 = conn
            .query_row("SELECT id FROM songs", [], |r| r.get(0))
            .unwrap();

        let reconciled = reconcile_moved_songs(&conn, std::slice::from_ref(&real_path)).unwrap();
        assert_eq!(reconciled, 1);

        let (id, path, unavailable, sync_key): (i64, String, i64, Option<String>) = conn
            .query_row(
                "SELECT id, path, unavailable, sync_key FROM songs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(id, original_id);
        assert_eq!(path, real_path.to_string_lossy().to_string());
        assert_eq!(unavailable, 0);
        assert_eq!(sync_key.as_deref(), Some("aud:outside-123"));

        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
