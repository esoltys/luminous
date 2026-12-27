//! Remote changes and playlist memberships waiting for songs this library
//! doesn't have yet (`sync_unapplied_changes` and
//! `sync_unapplied_playlist_songs`).

use anyhow::Result;
use luminous_sync::LocalChange;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeSet;

/// Which earlier changes of the same kind for the same song a new one replaces.
#[derive(Copy, Clone)]
pub(crate) enum DeferPolicy {
    /// Only the newest one matters.
    ReplaceLatest,
    /// Every different one counts.
    AppendUnique,
}

/// Holds `change` until a song with `sync_key` is in the library.
pub(crate) fn queue(
    conn: &Connection,
    sync_key: &str,
    change_kind: &str,
    change: &LocalChange,
    policy: DeferPolicy,
) -> Result<()> {
    let payload_json = serde_json::to_string(change)?;
    let now = crate::clock::unix_now();
    match policy {
        DeferPolicy::ReplaceLatest => {
            conn.execute(
                "DELETE FROM sync_unapplied_changes WHERE sync_key = ?1 AND change_kind = ?2",
                params![sync_key, change_kind],
            )?;
        }
        DeferPolicy::AppendUnique => {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(
                     SELECT 1 FROM sync_unapplied_changes
                     WHERE sync_key = ?1 AND change_kind = ?2 AND payload_json = ?3
                 )",
                params![sync_key, change_kind, payload_json],
                |r| r.get(0),
            )?;
            if exists {
                return Ok(());
            }
        }
    }
    conn.execute(
        "INSERT INTO sync_unapplied_changes (sync_key, change_kind, payload_json, updated_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![sync_key, change_kind, payload_json, now],
    )?;
    Ok(())
}

/// Hands each change held for `sync_key` to `apply`, oldest first, and drops
/// the ones it takes. A change it rejects stays; one that can't be read is
/// dropped. Returns how many of either there were.
pub(crate) fn drain(
    conn: &Connection,
    sync_key: &str,
    mut apply: impl FnMut(&LocalChange) -> Result<()>,
) -> Result<usize> {
    let pending: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, payload_json
             FROM sync_unapplied_changes
             WHERE sync_key = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![sync_key], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let mut skipped = 0;
    for (row_id, payload_json) in pending {
        match serde_json::from_str::<LocalChange>(&payload_json) {
            Ok(change) => {
                if let Err(e) = apply(&change) {
                    log::warn!("sync::apply_pending failed for {sync_key}: {e}");
                    skipped += 1;
                    continue;
                }
            }
            Err(e) => {
                log::warn!("sync::apply_pending corrupt payload id={row_id}: {e}");
                skipped += 1;
            }
        }
        conn.execute(
            "DELETE FROM sync_unapplied_changes WHERE id = ?1",
            params![row_id],
        )?;
    }
    Ok(skipped)
}

/// The full remote membership of a playlist that is missing some of its songs.
pub(crate) fn playlist_keys(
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

/// Remembers `song_keys` as the membership of a playlist that is missing songs.
pub(crate) fn set_playlist_keys(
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

/// Forgets a playlist that no longer waits for songs.
pub(crate) fn clear_playlist_keys(conn: &Connection, playlist_sync_id: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_unapplied_playlist_songs WHERE playlist_sync_id = ?1",
        params![playlist_sync_id],
    )?;
    Ok(())
}

/// Every waiting playlist, as `(sync_id, song_keys)`. Unreadable rows are left out.
fn waiting_playlists(conn: &Connection) -> rusqlite::Result<Vec<(String, Vec<String>)>> {
    let mut stmt =
        conn.prepare("SELECT playlist_sync_id, song_keys_json FROM sync_unapplied_playlist_songs")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (sync_id, json) = row?;
        if let Ok(keys) = serde_json::from_str::<Vec<String>>(&json) {
            out.push((sync_id, keys));
        }
    }
    Ok(out)
}

/// The waiting playlists whose membership includes `sync_key`.
pub(crate) fn playlists_waiting_for(
    conn: &Connection,
    sync_key: &str,
) -> rusqlite::Result<Vec<(String, Vec<String>)>> {
    let mut playlists = waiting_playlists(conn)?;
    playlists.retain(|(_, keys)| keys.iter().any(|k| k == sync_key));
    Ok(playlists)
}

/// Every song key that a held change or a waiting playlist is for.
pub(crate) fn waiting_keys(conn: &Connection) -> rusqlite::Result<BTreeSet<String>> {
    let mut stmt = conn.prepare("SELECT DISTINCT sync_key FROM sync_unapplied_changes")?;
    let mut keys = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    for (_, playlist_keys) in waiting_playlists(conn)? {
        keys.extend(playlist_keys);
    }
    Ok(keys)
}
