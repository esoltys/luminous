//! Pinned Home items in both directions: local `pinned_items.ref_key`s and the
//! portable keys sync carries.

use super::{record_best_effort, resolve_song_ids_for_sync_key, resolve_song_sync_key};
use anyhow::Result;
use luminous_sync::LocalChange;
use rusqlite::{params, Connection, OptionalExtension};

/// Returns the current pinned Home items in display order, mapped to portable
/// `(kind, item_key)` sync pairs (skipping items without a portable sync key).
pub(crate) fn resolve_pinned_sync_order(conn: &Connection) -> Result<Vec<(String, String)>> {
    Ok(crate::pins::pinned_refs(conn)?
        .into_iter()
        .filter_map(|(kind, ref_key)| {
            resolve_pinned_sync_key(conn, &kind, &ref_key).map(|item_key| (kind, item_key))
        })
        .collect())
}

/// Records the current portable pin order as a `SetPinnedOrder` op.
///
/// No-op when no pins have a portable sync key; logs and swallows errors so
/// local pin writes never fail due to sync bookkeeping.
pub(crate) fn record_pinned_order_best_effort(conn: &Connection) {
    match resolve_pinned_sync_order(conn) {
        Ok(order) if !order.is_empty() => {
            record_best_effort(conn, LocalChange::SetPinnedOrder { order });
        }
        Ok(_) => {}
        Err(e) => log::warn!("sync failed to resolve pinned order: {e}"),
    }
}

/// Maps a local `pinned_items.ref_key` to a portable sync key for `item_type`.
///
/// Playlists use their `playlists.sync_id` UUID (never the local integer `id`);
/// songs use `resolve_song_sync_key`. Returns `None` when the target lacks a
/// portable key so callers skip sync recording instead of leaking a local ID.
pub fn resolve_pinned_sync_key(
    conn: &Connection,
    item_type: &str,
    ref_key: &str,
) -> Option<String> {
    match item_type {
        "playlist" => {
            let playlist_id: i64 = ref_key.parse().ok()?;
            conn.query_row(
                "SELECT sync_id FROM playlists WHERE id = ?1",
                params![playlist_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
            .filter(|id| !id.is_empty())
        }
        "song" => {
            let song_id: i64 = ref_key.parse().ok()?;
            resolve_song_sync_key(conn, song_id)
        }
        _ => Some(ref_key.to_string()),
    }
}

pub(super) fn resolve_pinned_local_keys(
    conn: &Connection,
    kind: &str,
    item_key: &str,
) -> Result<Vec<String>> {
    Ok(match kind {
        "playlist" => {
            // Playlist pin sync keys are always `playlists.sync_id` UUIDs;
            // pre-release builds emitted local numeric ids, which we ignore.
            if item_key.is_empty() || item_key.bytes().all(|b| b.is_ascii_digit()) {
                return Ok(Vec::new());
            }
            let local_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM playlists WHERE sync_id = ?1",
                    params![item_key],
                    |r| r.get(0),
                )
                .optional()?;
            local_id.map(|id| vec![id.to_string()]).unwrap_or_default()
        }
        "song" => resolve_song_ids_for_sync_key(conn, item_key)?
            .into_iter()
            .map(|id| id.to_string())
            .collect(),
        _ => vec![item_key.to_string()],
    })
}
