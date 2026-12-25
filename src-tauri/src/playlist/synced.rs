//! Playlist rows as another PC's snapshot writes them.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

/// The syncable playlist `sync_id` names here.
pub(crate) fn find(conn: &Connection, sync_id: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT id FROM playlists WHERE sync_id = ?1 AND {}",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![sync_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// Finds an existing syncable dynamic playlist matching `sync_id`, or falls back
/// to one with identical `name` and `rules_json` (created independently before
/// syncing). Returns `(id, canonical_sync_id)`.
pub(crate) fn find_smart(
    conn: &Connection,
    sync_id: &str,
    name: &str,
    rules_json: &str,
) -> Result<Option<(i64, String)>> {
    let by_sync_id: Option<i64> = conn
        .query_row(
            &format!(
                "SELECT id FROM playlists WHERE sync_id = ?1 AND {}",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![sync_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = by_sync_id {
        return Ok(Some((id, sync_id.to_string())));
    }

    let by_identity: Option<(i64, Option<String>)> = conn
        .query_row(
            &format!(
                "SELECT id, sync_id FROM playlists
                 WHERE dynamic_enabled = 1
                   AND name = ?1
                   AND dynamic_spec = ?2
                   AND {}
                 ORDER BY
                   CASE WHEN sync_id IS NULL OR sync_id = '' THEN 1 ELSE 0 END ASC,
                   sync_id ASC,
                   id ASC
                 LIMIT 1",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![name, rules_json],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    Ok(by_identity.map(|(id, existing_sync_id)| {
        // When both PCs already assigned different sync_ids, keep the
        // lexicographically smaller one so both converge instead of flipping.
        let canonical = match existing_sync_id.filter(|s| !s.is_empty()) {
            Some(local) if local.as_str() < sync_id => local,
            _ => sync_id.to_string(),
        };
        (id, canonical)
    }))
}

/// The spec of a playlist that isn't dynamic.
pub(crate) fn static_spec(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT CASE WHEN dynamic_enabled = 0 THEN dynamic_spec END
         FROM playlists WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )?)
}

/// Updates the regular playlist `existing`, or creates it.
pub(crate) fn put_list(
    conn: &Connection,
    existing: Option<i64>,
    sync_id: &str,
    name: &str,
    spec: Option<&str>,
    now: i64,
) -> Result<i64> {
    if let Some(id) = existing {
        conn.execute(
            "UPDATE playlists
             SET name = ?1, dynamic_enabled = 0, dynamic_spec = ?2, updated = ?3
             WHERE id = ?4",
            params![name, spec, now, id],
        )?;
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, created, updated, sync_id)
         VALUES (?1, 0, ?4, ?2, ?2, ?3)",
        params![name, now, sync_id, spec],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Updates the smart playlist `existing` (its id and the `sync_id` to keep), or
/// creates it.
pub(crate) fn put_smart(
    conn: &Connection,
    existing: Option<(i64, String)>,
    sync_id: &str,
    name: &str,
    rules_json: &str,
    now: i64,
) -> Result<i64> {
    if let Some((id, canonical_sync_id)) = existing {
        conn.execute(
            "UPDATE playlists
             SET name = ?1, dynamic_enabled = 1, dynamic_spec = ?2, updated = ?3, sync_id = ?4
             WHERE id = ?5",
            params![name, rules_json, now, canonical_sync_id, id],
        )?;
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, created, updated, sync_id)
         VALUES (?1, 1, ?2, ?3, ?3, ?4)",
        params![name, rules_json, now, sync_id],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Replaces the items of playlist `id` with `song_ids`, in order.
pub(crate) fn replace_items(conn: &Connection, id: i64, song_ids: &[i64]) -> Result<()> {
    conn.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1",
        params![id],
    )?;
    let mut insert = conn.prepare(
        "INSERT INTO playlist_items (playlist_id, song_id, position, uuid)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (position, song_id) in song_ids.iter().enumerate() {
        let item_uuid = uuid::Uuid::new_v4().to_string();
        insert.execute(params![id, song_id, position as i64, item_uuid])?;
    }
    Ok(())
}

pub(crate) fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
    Ok(())
}
