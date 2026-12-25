//! Playlists as sync sees them: the snapshots sent to other PCs, and the songs
//! still awaited from them (`sync_unapplied_playlist_songs`).

use super::{is_colliding_tag_key, record_best_effort, resolve_playlist_key_ids, should_record};
use anyhow::Result;
use luminous_sync::{station_key, LocalChange};
use rusqlite::{params, Connection, OptionalExtension};

/// One item of a playlist, as sync identifies it.
struct PlaylistEntry {
    sync_key: Option<String>,
    station_id: Option<String>,
}

fn playlist_entries(conn: &Connection, playlist_id: i64) -> Result<Vec<PlaylistEntry>> {
    // An item can outlive its `songs` row, keeping only its `radio://` url.
    let mut stmt = conn.prepare(
        "SELECT s.sync_key, COALESCE(s.path, pi.url)
         FROM playlist_items pi
         LEFT JOIN songs s ON s.id = pi.song_id
         WHERE pi.playlist_id = ?1
         ORDER BY pi.position ASC",
    )?;
    let entries = stmt
        .query_map(params![playlist_id], |r| {
            let path: Option<String> = r.get(1)?;
            Ok(PlaylistEntry {
                sync_key: r.get(0)?,
                station_id: path
                    .as_deref()
                    .and_then(crate::radio_directory::parse_station_uuid)
                    .map(str::to_string),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(entries)
}

/// The station entries of a playlist, in order, as snapshot song keys.
pub(crate) fn station_keys(conn: &Connection, playlist_id: i64) -> Result<Vec<String>> {
    Ok(playlist_entries(conn, playlist_id)?
        .iter()
        .filter_map(|e| e.station_id.as_deref())
        .map(station_key)
        .collect())
}

/// Loads the deferred remote `song_keys` for a playlist's `sync_id`, if any.
pub(crate) fn load_unapplied_playlist_songs(
    conn: &Connection,
    playlist_sync_id: &str,
) -> Result<Option<Vec<String>>> {
    let json: Option<String> = conn
        .query_row(
            "SELECT song_keys_json
             FROM sync_unapplied_playlist_songs
             WHERE playlist_sync_id = ?1",
            params![playlist_sync_id],
            |r| r.get(0),
        )
        .optional()?;
    json.map(|raw| serde_json::from_str::<Vec<String>>(&raw).map_err(Into::into))
        .transpose()
}

/// Persists `song_keys` in `sync_unapplied_playlist_songs` for `playlist_sync_id`.
pub(crate) fn upsert_unapplied_playlist_songs(
    conn: &Connection,
    playlist_sync_id: &str,
    song_keys: &[String],
    updated_at: i64,
) -> Result<()> {
    let keys_json = serde_json::to_string(song_keys)?;
    conn.execute(
        "INSERT INTO sync_unapplied_playlist_songs (playlist_sync_id, song_keys_json, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(playlist_sync_id) DO UPDATE SET
            song_keys_json = excluded.song_keys_json,
            updated_at = excluded.updated_at",
        params![playlist_sync_id, keys_json, updated_at],
    )?;
    Ok(())
}

/// Removes any deferred `sync_unapplied_playlist_songs` row for `playlist_sync_id`.
pub(crate) fn delete_unapplied_playlist_songs(
    conn: &Connection,
    playlist_sync_id: &str,
) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_unapplied_playlist_songs WHERE playlist_sync_id = ?1",
        params![playlist_sync_id],
    )?;
    Ok(())
}

/// Merges local resolved playlist keys with any unresolved keys still waiting in
/// `sync_unapplied_playlist_songs`.
///
/// Returns `(merged_keys, has_unresolved)`:
/// - Keys in `pending_keys` that match an occurrence in `local_keys` act as
///   resolved anchors.
/// - Keys in `pending_keys` absent from `local_keys` that still do not resolve
///   in `songs` are kept as unresolved entries.
/// - Keys in `pending_keys` absent from `local_keys` that *do* resolve in
///   `songs` were intentionally removed locally and are dropped.
///
/// The returned order follows `local_keys` for all resolved entries while
/// keeping unresolved entries anchored after their preceding resolved anchor
/// (or at the start for leading unresolved entries).
fn merge_playlist_keys_with_pending(
    conn: &Connection,
    local_keys: Vec<String>,
    pending_keys: Vec<String>,
) -> Result<(Vec<String>, bool)> {
    // Track remaining unmatched occurrences in `local_keys` so duplicates
    // match 1-to-1.
    let mut local_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for key in &local_keys {
        *local_counts.entry(key.clone()).or_insert(0) += 1;
    }

    enum PendingEntry {
        Resolved(String),
        Unresolved(String),
    }

    let mut filtered = Vec::with_capacity(pending_keys.len());
    let mut has_unresolved = false;
    for key in pending_keys {
        if let Some(count) = local_counts.get_mut(&key) {
            if *count > 0 {
                *count -= 1;
                filtered.push(PendingEntry::Resolved(key));
                continue;
            }
        }
        // Not matched in local_keys: keep only if it is still unresolved locally.
        if resolve_playlist_key_ids(conn, &key)?.is_empty() {
            has_unresolved = true;
            filtered.push(PendingEntry::Unresolved(key));
        }
    }

    if !has_unresolved {
        return Ok((local_keys, false));
    }

    let mut leading: Vec<String> = Vec::new();
    let mut trailing_by_anchor: std::collections::HashMap<
        String,
        std::collections::VecDeque<Vec<String>>,
    > = std::collections::HashMap::new();
    let mut current_anchor: Option<String> = None;
    let mut pending_run: Vec<String> = Vec::new();

    for entry in filtered {
        match entry {
            PendingEntry::Unresolved(u) => pending_run.push(u),
            PendingEntry::Resolved(anchor) => {
                match &current_anchor {
                    None => {
                        if !pending_run.is_empty() {
                            leading.append(&mut pending_run);
                        }
                    }
                    Some(prev) => {
                        // Push even when empty so duplicate anchors keep
                        // per-occurrence alignment.
                        trailing_by_anchor
                            .entry(prev.clone())
                            .or_default()
                            .push_back(std::mem::take(&mut pending_run));
                    }
                }
                current_anchor = Some(anchor);
            }
        }
    }
    if !pending_run.is_empty() {
        match &current_anchor {
            None => leading.append(&mut pending_run),
            Some(prev) => trailing_by_anchor
                .entry(prev.clone())
                .or_default()
                .push_back(pending_run),
        }
    }

    let mut merged = Vec::with_capacity(local_keys.len() + leading.len());
    merged.extend(leading);
    for key in local_keys {
        merged.push(key.clone());
        if let Some(runs) = trailing_by_anchor.get_mut(&key) {
            if let Some(run) = runs.pop_front() {
                merged.extend(run);
            }
        }
    }
    debug_assert!(trailing_by_anchor
        .values()
        .all(std::collections::VecDeque::is_empty));

    Ok((merged, true))
}

struct BuiltPlaylistSnapshot {
    snapshot: luminous_sync::PlaylistSnapshot,
    had_pending_row: bool,
    has_unresolved: bool,
}

fn build_playlist_snapshot_inner(
    conn: &Connection,
    playlist_id: i64,
    name: String,
    colliding_keys: Option<&std::collections::HashSet<String>>,
) -> Result<BuiltPlaylistSnapshot> {
    let entries = playlist_entries(conn, playlist_id)?;
    let mut song_keys = Vec::with_capacity(entries.len());
    let mut stations = std::collections::BTreeMap::new();
    for PlaylistEntry {
        sync_key,
        station_id,
    } in entries
    {
        if let Some(id) = station_id {
            if let Some(station) = crate::radio_directory::station_snapshot(conn, &id)? {
                stations.insert(id.clone(), station);
            }
            song_keys.push(station_key(&id));
            continue;
        }
        let Some(key) = sync_key.filter(|k| !k.is_empty()) else {
            continue;
        };
        let collides = match colliding_keys {
            Some(set) => set.contains(&key),
            None => key.starts_with("tag:") && is_colliding_tag_key(conn, &key),
        };
        if !collides {
            song_keys.push(key);
        }
    }

    let (sync_id, spec): (Option<String>, Option<String>) = conn.query_row(
        "SELECT sync_id, dynamic_spec FROM playlists WHERE id = ?1",
        params![playlist_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let mut had_pending_row = false;
    let mut has_unresolved = false;
    if let Some(sid) = sync_id.as_deref().filter(|s| !s.is_empty()) {
        if let Some(pending_keys) = load_unapplied_playlist_songs(conn, sid)? {
            had_pending_row = true;
            (song_keys, has_unresolved) =
                merge_playlist_keys_with_pending(conn, song_keys, pending_keys)?;
        }
    }

    let is_pinned: bool = conn
        .query_row(
            "SELECT 1 FROM pinned_items WHERE item_type = 'playlist' AND ref_key = ?1",
            params![playlist_id.to_string()],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);

    let custom_cover_hash = crate::custom_cover::current(
        conn,
        &crate::custom_cover::CoverTarget::Playlist { id: playlist_id },
    )?;

    Ok(BuiltPlaylistSnapshot {
        snapshot: luminous_sync::PlaylistSnapshot {
            name,
            description: None,
            song_keys,
            is_pinned,
            custom_cover_hash,
            spec,
            stations: Some(stations),
        },
        had_pending_row,
        has_unresolved,
    })
}

/// Builds a [`luminous_sync::PlaylistSnapshot`] for a regular playlist.
/// Fails rather than returning a partial one, which would replace the whole
/// playlist on other PCs.
pub fn build_playlist_snapshot(
    conn: &Connection,
    playlist_id: i64,
    name: String,
    colliding_keys: Option<&std::collections::HashSet<String>>,
) -> Result<luminous_sync::PlaylistSnapshot> {
    Ok(build_playlist_snapshot_inner(conn, playlist_id, name, colliding_keys)?.snapshot)
}

/// Snapshots a regular or smart playlist by local `playlist_id` and records a
/// `PutPlaylist` or `PutSmartPlaylist` op when sync is enabled and the playlist
/// is not the built-in Queue.
pub fn record_playlist_snapshot(conn: &Connection, playlist_id: i64) {
    if !should_record(conn) {
        return;
    }
    struct PlaylistSnapshotRow {
        sync_id: Option<String>,
        name: String,
        dynamic_enabled: bool,
        dynamic_spec: Option<String>,
        is_system: bool,
    }
    let row: Option<PlaylistSnapshotRow> = conn
        .query_row(
            "SELECT sync_id, name, dynamic_enabled, dynamic_spec, COALESCE(is_system, 0)
             FROM playlists
             WHERE id = ?1",
            params![playlist_id],
            |r| {
                Ok(PlaylistSnapshotRow {
                    sync_id: r.get(0)?,
                    name: r.get(1)?,
                    dynamic_enabled: r.get(2)?,
                    dynamic_spec: r.get(3)?,
                    is_system: r.get(4)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten();
    let Some(PlaylistSnapshotRow {
        sync_id: Some(sync_id),
        name,
        dynamic_enabled,
        dynamic_spec,
        is_system,
    }) = row
    else {
        return;
    };
    if sync_id.is_empty()
        || !crate::models::Playlist::is_syncable_row(&name, dynamic_enabled, is_system)
    {
        return;
    }
    if dynamic_enabled {
        if let Some(spec) = dynamic_spec {
            match build_smart_playlist_snapshot(conn, playlist_id, name, &spec) {
                Ok(snapshot) => record_best_effort(
                    conn,
                    LocalChange::PutSmartPlaylist {
                        playlist_id: sync_id,
                        snapshot,
                    },
                ),
                Err(e) => log::warn!(
                    "sync: skipping smart playlist {playlist_id} snapshot after cover lookup failed: {e}"
                ),
            }
        }
        return;
    }

    match build_playlist_snapshot_inner(conn, playlist_id, name, None) {
        Ok(built) => {
            if built.had_pending_row {
                let res = if built.has_unresolved {
                    upsert_unapplied_playlist_songs(
                        conn,
                        &sync_id,
                        &built.snapshot.song_keys,
                        crate::clock::unix_now(),
                    )
                } else {
                    delete_unapplied_playlist_songs(conn, &sync_id)
                };
                if let Err(e) = res {
                    log::warn!(
                        "Failed to update pending sync keys for playlist {playlist_id}: {e}"
                    );
                }
            }
            record_best_effort(
                conn,
                LocalChange::PutPlaylist {
                    playlist_id: sync_id,
                    snapshot: built.snapshot,
                },
            );
        }
        Err(e) => log::warn!("Failed to snapshot playlist {playlist_id} for sync: {e}"),
    }
}

/// Records deletion of a regular or smart playlist by its stable `sync_id`.
pub fn record_playlist_deleted(conn: &Connection, sync_id: &str, is_dynamic: bool) {
    if sync_id.is_empty() {
        return;
    }
    let change = if is_dynamic {
        LocalChange::DeleteSmartPlaylist {
            playlist_id: sync_id.to_string(),
        }
    } else {
        LocalChange::DeletePlaylist {
            playlist_id: sync_id.to_string(),
        }
    };
    record_best_effort(conn, change);
}

/// Rewrites `onedrive:<id>` tokens in a smart playlist spec to portable
/// `onedrive:<op><drive_id>/<item_id>` tokens.
pub(crate) fn portable_smart_rules(conn: &Connection, spec: &str) -> String {
    crate::filter_parser::rewrite_onedrive_tokens(spec, |source_id| {
        conn.query_row(
            "SELECT drive_id, item_id FROM onedrive_sources WHERE id = ?1",
            params![source_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    })
}

/// Builds the snapshot of a smart playlist whose rules are `spec`.
pub(crate) fn build_smart_playlist_snapshot(
    conn: &Connection,
    playlist_id: i64,
    name: String,
    spec: &str,
) -> Result<luminous_sync::SmartPlaylistSnapshot> {
    Ok(luminous_sync::SmartPlaylistSnapshot {
        name,
        rules_json: portable_smart_rules(conn, spec),
        sort_by: None,
        sort_dir: None,
        limit: None,
        custom_cover_hash: crate::custom_cover::current(
            conn,
            &crate::custom_cover::CoverTarget::Playlist { id: playlist_id },
        )?,
    })
}
