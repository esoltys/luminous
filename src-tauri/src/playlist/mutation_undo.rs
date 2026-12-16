//! Playlist item mutation and undo/redo. Split out of `playlist.rs` (#577
//! item 18) — a second `impl PlaylistManager` block alongside the one in
//! `playlist.rs` that owns top-level playlist CRUD. Mutating item operations
//! (`add_songs_to_playlist`, `remove_from_playlist`, `clear_playlist`, the
//! `reorder_*` methods) `record` a `PlaylistOp`, so `undo`/`redo` can step
//! through each playlist's own history.

use super::snapshot::TrackSnapshot;
use super::{ClearedItem, PlaylistManager, PlaylistOp};
use crate::models::{PlaylistItem, PlaylistItemType};
use anyhow::Result;
use rusqlite::params;
use std::collections::HashSet;
use uuid::Uuid;

impl PlaylistManager {
    /// The playlist's items in its order: manual (by position) or sorted by
    /// its persisted sort field (see `playlist::sort`).
    pub fn get_playlist_tracks(&self, playlist_id: i64) -> Result<Vec<PlaylistItem>> {
        let conn = self.db.pool.get()?;
        Self::get_playlist_tracks_from_conn(&conn, playlist_id)
    }

    /// Same query as `get_playlist_tracks`, taking an already-open
    /// connection instead of getting a fresh one from the pool — for
    /// callers that already hold a connection and would otherwise need a
    /// second one from the (size-limited) pool just for this call, e.g.
    /// `player.rs`'s startup restore.
    pub fn get_playlist_tracks_from_conn(
        conn: &rusqlite::Connection,
        playlist_id: i64,
    ) -> Result<Vec<PlaylistItem>> {
        // Song columns start right after these `pi.*` columns — passed as the
        // offset into the shared `row_to_song_at`, so this query's song
        // fields can never drift out of sync with `SONG_SELECT_COLS_QUALIFIED`.
        const PI_COLS_LEN: usize = 9;

        crate::radio_directory::restore_missing_station_songs(conn, playlist_id)?;

        let mut stmt = conn.prepare(&format!(
            "SELECT pi.id, pi.playlist_id, pi.song_id, pi.position,
                         pi.uuid, pi.type, pi.url, pi.stream_url,
                         pi.additional_metadata,
                         {}
                  FROM playlist_items pi
                  LEFT JOIN songs s ON s.id = pi.song_id
                  WHERE pi.playlist_id = ?1
                  ORDER BY pi.position",
            crate::collection::SONG_SELECT_COLS_QUALIFIED
        ))?;

        let items = stmt
            .query_map(params![playlist_id], |row| {
                let additional_meta_str: Option<String> = row.get(8)?;

                let song = if row.get::<_, Option<i64>>(2)?.is_some() {
                    Some(crate::collection::row_to_song_at(row, PI_COLS_LEN)?)
                } else {
                    // Not in the library: show what the item remembers of it.
                    additional_meta_str
                        .as_deref()
                        .and_then(TrackSnapshot::parse)
                        .map(|snapshot| snapshot.to_song())
                };

                Ok(PlaylistItem {
                    id: row.get(0)?,
                    playlist_id: row.get(1)?,
                    position: row.get(3)?,
                    uuid: row.get(4)?,
                    item_type: PlaylistItemType::Song,
                    song,
                    url: row.get(6)?,
                    stream_url: row.get(7)?,
                    additional_metadata: additional_meta_str,
                })
            })?
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>();

        let mut items = items;
        super::sort::order_items(conn, playlist_id, &mut items)?;
        Ok(items)
    }

    /// Appends `song_ids` to `playlist_id` in order at the end of the playlist.
    ///
    /// Inserts and playlist timestamp updates execute atomically in a single
    /// batched transaction to ensure immediate responsiveness even when adding
    /// tens of thousands of tracks. An undo op is recorded on success. If
    /// `song_ids` is empty, this is a no-op.
    pub fn add_songs_to_playlist(&mut self, playlist_id: i64, song_ids: &[i64]) -> Result<()> {
        if song_ids.is_empty() {
            return Ok(());
        }

        let conn = self.db.pool.get()?;
        let tx = conn.unchecked_transaction()?;

        let max_pos: i32 = tx
            .query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_items WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(-1);

        let mut positions = Vec::with_capacity(song_ids.len());
        // Scope the cached prepared statement so its borrow on `tx` ends
        // before touching the updated timestamp and committing.
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO playlist_items (playlist_id, song_id, position, uuid, type)
                 VALUES (?1, ?2, ?3, ?4, 0)",
            )?;
            for (i, &song_id) in song_ids.iter().enumerate() {
                let pos = max_pos + 1 + i as i32;
                let uuid = Uuid::new_v4().to_string();
                stmt.execute(params![playlist_id, song_id, pos, uuid])?;
                positions.push((pos, song_id));
            }
        }
        self.touch_updated(&tx, playlist_id)?;
        tx.commit()?;

        self.record(PlaylistOp::Insert {
            playlist_id,
            items: positions,
        });

        Ok(())
    }

    /// Appends Auto Continue (#1235) picks to the end of `playlist_id`,
    /// marking each row with `continue_mix::MARKER_JSON` so the Queue view
    /// can set them apart, and returns the new items for the live player.
    /// Pushes no undo op: the user didn't make this change, so Ctrl+Z
    /// shouldn't silently take it back (the rows remove like any other).
    pub fn append_auto_continue_songs(
        &mut self,
        playlist_id: i64,
        song_ids: &[i64],
    ) -> Result<Vec<PlaylistItem>> {
        let mut conn = self.db.pool.get()?;
        // Acquire the write lock up front: a deferred transaction that reads
        // MAX(position) before inserting fails immediately with SQLITE_BUSY
        // (bypassing `busy_timeout`) if another writer is active.
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let max_pos: i32 = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) FROM playlist_items WHERE playlist_id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )?;
        let mut uuids = HashSet::new();
        for (i, &song_id) in song_ids.iter().enumerate() {
            let uuid = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO playlist_items
                     (playlist_id, song_id, position, uuid, type, additional_metadata)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                params![
                    playlist_id,
                    song_id,
                    max_pos + 1 + i as i32,
                    uuid,
                    crate::continue_mix::MARKER_JSON
                ],
            )?;
            uuids.insert(uuid);
        }
        self.touch_updated(&tx, playlist_id)?;
        tx.commit()?;

        Ok(Self::get_playlist_tracks_from_conn(&conn, playlist_id)?
            .into_iter()
            .filter(|item| uuids.contains(&item.uuid))
            .collect())
    }

    pub fn remove_from_playlist(&mut self, playlist_id: i64, uuids: &[String]) -> Result<()> {
        let conn = self.db.pool.get()?;
        let mut removed = Vec::new();

        for uuid in uuids {
            let result: Result<ClearedItem, _> = conn.query_row(
                "SELECT uuid, position, song_id, type, url, stream_url, additional_metadata
                 FROM playlist_items WHERE uuid = ?1",
                params![uuid],
                |row| {
                    Ok(ClearedItem {
                        uuid: row.get(0)?,
                        position: row.get(1)?,
                        song_id: row.get(2)?,
                        item_type: row.get(3)?,
                        url: row.get(4)?,
                        stream_url: row.get(5)?,
                        additional_metadata: row.get(6)?,
                    })
                },
            );
            if let Ok(item) = result {
                conn.execute("DELETE FROM playlist_items WHERE uuid = ?1", params![uuid])?;
                removed.push(item);
            }
        }

        self.renumber_positions(&conn, playlist_id)?;
        self.touch_updated(&conn, playlist_id)?;

        self.record(PlaylistOp::Remove {
            playlist_id,
            items: removed,
        });

        Ok(())
    }

    /// Removes duplicate items from a playlist, keeping the first occurrence
    /// of each. Identity is: DB song id when the item is a library song,
    /// else its url (streamed/imported items), else its own uuid (which is
    /// always unique, so that tier never actually flags a duplicate — it's
    /// just the fallback for items with neither). Returns the removed uuids.
    pub fn deduplicate_playlist(&mut self, playlist_id: i64) -> Result<Vec<String>> {
        let tracks = self.get_playlist_tracks(playlist_id)?;
        let mut seen = HashSet::new();
        let mut duplicate_uuids = Vec::new();

        for item in &tracks {
            let key = if let Some(song) = &item.song {
                format!("song-{}", song.id)
            } else if let Some(url) = &item.url {
                format!("url-{url}")
            } else {
                format!("uuid-{}", item.uuid)
            };

            if !seen.insert(key) {
                duplicate_uuids.push(item.uuid.clone());
            }
        }

        if !duplicate_uuids.is_empty() {
            self.remove_from_playlist(playlist_id, &duplicate_uuids)?;
        }

        Ok(duplicate_uuids)
    }

    /// Bumps a playlist's `updated` timestamp to now — called whenever its
    /// contents or name change, so "Updated" sort/display stays accurate —
    /// and nudges the writer of a playlist kept in sync with a file
    /// (`file_sync`).
    pub(super) fn touch_updated(
        &self,
        conn: &rusqlite::Connection,
        playlist_id: i64,
    ) -> Result<()> {
        conn.execute(
            "UPDATE playlists SET updated = ?1 WHERE id = ?2",
            params![crate::clock::unix_now(), playlist_id],
        )?;
        crate::sync::record_playlist_snapshot(conn, playlist_id);
        self.nudge_writer();
        Ok(())
    }

    fn reorder_item_internal(&self, playlist_id: i64, from: i32, to: i32) -> Result<()> {
        let conn = self.db.pool.get()?;
        if from == to {
            return Ok(());
        }

        let uuid: String = conn.query_row(
            "SELECT uuid FROM playlist_items WHERE playlist_id = ?1 AND position = ?2",
            params![playlist_id, from],
            |row| row.get(0),
        )?;

        if from < to {
            conn.execute(
                "UPDATE playlist_items SET position = position - 1
                 WHERE playlist_id = ?1 AND position > ?2 AND position <= ?3",
                params![playlist_id, from, to],
            )?;
        } else {
            conn.execute(
                "UPDATE playlist_items SET position = position + 1
                 WHERE playlist_id = ?1 AND position >= ?2 AND position < ?3",
                params![playlist_id, to, from],
            )?;
        }

        conn.execute(
            "UPDATE playlist_items SET position = ?1 WHERE uuid = ?2",
            params![to, uuid],
        )?;

        Ok(())
    }

    /// Move the single item at position `from` to position `to`, shifting
    /// everything between. The base single-item reorder that
    /// `reorder_playlist_item_by_uuid` resolves down to; for moving more
    /// than one item at once see `reorder_playlist_items_batch`.
    pub fn reorder_playlist_item(&mut self, playlist_id: i64, from: i32, to: i32) -> Result<()> {
        if from == to {
            return Ok(());
        }

        self.reorder_item_internal(playlist_id, from, to)?;
        let conn = self.db.pool.get()?;
        self.touch_updated(&conn, playlist_id)?;

        self.record(PlaylistOp::Move {
            playlist_id,
            from,
            to,
        });

        Ok(())
    }

    /// Same move as `reorder_playlist_item`, but addressed by item UUID
    /// instead of position — for callers (drag-and-drop in the UI) that
    /// only know which items moved, not their current numeric positions.
    /// A no-op (not an error) if either UUID isn't found in the playlist.
    pub fn reorder_playlist_item_by_uuid(
        &mut self,
        playlist_id: i64,
        source_uuid: &str,
        target_uuid: &str,
    ) -> Result<()> {
        if source_uuid == target_uuid {
            return Ok(());
        }

        // Scoped so the connection is back in the pool before
        // `reorder_playlist_item` takes its own.
        let items: Vec<(String, i32)> = {
            let conn = self.db.pool.get()?;
            let mut stmt = conn.prepare(
                "SELECT uuid, position FROM playlist_items WHERE playlist_id = ?1 ORDER BY position",
            )?;
            let items = stmt
                .query_map(params![playlist_id], |row| Ok((row.get(0)?, row.get(1)?)))?
                .filter_map(|r| r.ok())
                .collect();
            items
        };

        let from_idx = items.iter().position(|(u, _)| u == source_uuid);
        let to_idx = items.iter().position(|(u, _)| u == target_uuid);

        if let (Some(from), Some(to)) = (from_idx, to_idx) {
            self.reorder_playlist_item(playlist_id, from as i32, to as i32)?;
        }

        Ok(())
    }

    /// Move every item at a position in `from_indices` to sit consecutively
    /// starting at `to_index`, preserving their relative order — for
    /// multi-select drag-and-drop. Delegates to `reorder_playlist_item` for
    /// the single-index case.
    pub fn reorder_playlist_items_batch(
        &mut self,
        playlist_id: i64,
        from_indices: &[i32],
        to_index: i32,
    ) -> Result<()> {
        if from_indices.is_empty() {
            return Ok(());
        }
        if from_indices.len() == 1 {
            return self.reorder_playlist_item(playlist_id, from_indices[0], to_index);
        }

        let conn = self.db.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT uuid, position FROM playlist_items WHERE playlist_id = ?1 ORDER BY position",
        )?;
        let items: Vec<(String, i32)> = stmt
            .query_map(params![playlist_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();

        if items.is_empty() {
            return Ok(());
        }

        let mut valid_from: Vec<usize> = from_indices
            .iter()
            .filter_map(|&idx| {
                if idx >= 0 && (idx as usize) < items.len() {
                    Some(idx as usize)
                } else {
                    None
                }
            })
            .collect();

        valid_from.sort_unstable();
        valid_from.dedup();

        if valid_from.is_empty() {
            return Ok(());
        }

        let from_set: std::collections::HashSet<usize> = valid_from.iter().cloned().collect();

        let moving_items: Vec<(String, i32)> = items
            .iter()
            .enumerate()
            .filter(|(idx, _)| from_set.contains(idx))
            .map(|(_, item)| item.clone())
            .collect();

        let remaining_items: Vec<(String, i32)> = items
            .iter()
            .enumerate()
            .filter(|(idx, _)| !from_set.contains(idx))
            .map(|(_, item)| item.clone())
            .collect();

        let first_from = valid_from[0];
        let target_idx = (to_index as usize).min(items.len().saturating_sub(1));
        let insert_pos = if first_from < target_idx {
            remaining_items
                .iter()
                .filter(|(_, pos)| (*pos as usize) <= target_idx)
                .count()
        } else {
            remaining_items
                .iter()
                .filter(|(_, pos)| (*pos as usize) < target_idx)
                .count()
        };

        let mut new_order = Vec::with_capacity(items.len());
        new_order.extend(remaining_items[..insert_pos].iter().cloned());
        new_order.extend(moving_items);
        new_order.extend(remaining_items[insert_pos..].iter().cloned());

        let mut moves = Vec::new();
        for (new_pos, (uuid, _)) in new_order.iter().enumerate() {
            let new_pos = new_pos as i32;
            if let Some((_, old_pos)) = items.iter().find(|(u, _)| u == uuid) {
                if *old_pos != new_pos {
                    moves.push((uuid.clone(), *old_pos, new_pos));
                }
            }
        }

        if moves.is_empty() {
            return Ok(());
        }

        for (uuid, _, new_pos) in &moves {
            conn.execute(
                "UPDATE playlist_items SET position = ?1 WHERE uuid = ?2 AND playlist_id = ?3",
                params![new_pos, uuid, playlist_id],
            )?;
        }

        self.touch_updated(&conn, playlist_id)?;
        self.record(PlaylistOp::BatchMove { playlist_id, moves });

        Ok(())
    }

    /// Moves the items `uuids` to sit, in their current relative order,
    /// just before `before_uuid` in the playlist's order (`None`: at the
    /// end). The playlist's order is what its view shows, so for a sorted
    /// playlist this keeps the sorted order on screen as the new manual
    /// order and switches the playlist to manual order; one undo step
    /// restores both the old manual order and the sort. Unknown uuids are
    /// ignored, and an unknown or moved `before_uuid` means "at the end".
    pub fn move_playlist_items(
        &mut self,
        playlist_id: i64,
        uuids: &[String],
        before_uuid: Option<&str>,
    ) -> Result<()> {
        let conn = self.db.pool.get()?;
        let old_manual = Self::manual_order(&conn, playlist_id)?;
        let (old_field, old_asc) = super::sort::load_sort(&conn, playlist_id)?;
        let shown: Vec<String> = Self::get_playlist_tracks_from_conn(&conn, playlist_id)?
            .into_iter()
            .map(|i| i.uuid)
            .collect();

        let moving: HashSet<&str> = uuids.iter().map(String::as_str).collect();
        let (moved, mut rest): (Vec<String>, Vec<String>) =
            shown.into_iter().partition(|u| moving.contains(u.as_str()));
        if moved.is_empty() {
            return Ok(());
        }
        let insert_at = before_uuid
            .and_then(|b| rest.iter().position(|u| u == b))
            .unwrap_or(rest.len());
        rest.splice(insert_at..insert_at, moved);
        let new_manual = rest;

        let after = (new_manual, None, true);
        let before = (old_manual, old_field, old_asc);
        if after == before {
            return Ok(());
        }
        Self::write_arrangement(&conn, playlist_id, &after)?;
        self.touch_updated(&conn, playlist_id)?;
        self.record(PlaylistOp::Rearrange {
            playlist_id,
            before,
            after,
        });
        Ok(())
    }

    /// Item uuids by position — the manual order, ignoring any sort.
    fn manual_order(conn: &rusqlite::Connection, playlist_id: i64) -> Result<Vec<String>> {
        let mut stmt = conn
            .prepare("SELECT uuid FROM playlist_items WHERE playlist_id = ?1 ORDER BY position")?;
        let uuids = stmt
            .query_map(params![playlist_id], |row| row.get(0))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(uuids)
    }

    /// Writes a manual order (positions by index) and sort in one transaction.
    fn write_arrangement(
        conn: &rusqlite::Connection,
        playlist_id: i64,
        (order, field, asc): &(Vec<String>, Option<String>, bool),
    ) -> Result<()> {
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "UPDATE playlist_items SET position = ?1 WHERE uuid = ?2 AND playlist_id = ?3",
            )?;
            for (position, uuid) in order.iter().enumerate() {
                stmt.execute(params![position as i32, uuid, playlist_id])?;
            }
        }
        tx.execute(
            "UPDATE playlists SET sort_field = ?1, sort_asc = ?2 WHERE id = ?3",
            params![field, asc, playlist_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn clear_playlist(&mut self, playlist_id: i64) -> Result<()> {
        let conn = self.db.pool.get()?;
        let mut stmt = conn.prepare(
            "SELECT uuid, position, song_id, type, url, stream_url, additional_metadata
             FROM playlist_items WHERE playlist_id = ?1 ORDER BY position",
        )?;
        let items: Vec<ClearedItem> = stmt
            .query_map(params![playlist_id], |row| {
                Ok(ClearedItem {
                    uuid: row.get(0)?,
                    position: row.get(1)?,
                    song_id: row.get(2)?,
                    item_type: row.get(3)?,
                    url: row.get(4)?,
                    stream_url: row.get(5)?,
                    additional_metadata: row.get(6)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();

        if items.is_empty() {
            return Ok(());
        }

        conn.execute(
            "DELETE FROM playlist_items WHERE playlist_id = ?1",
            params![playlist_id],
        )?;
        self.touch_updated(&conn, playlist_id)?;

        self.record(PlaylistOp::Clear { playlist_id, items });

        Ok(())
    }

    /// Records a just-applied op as the newest undo step of its playlist and
    /// drops that playlist's redo steps. Other playlists' redo steps stay:
    /// history is per playlist (see [`Self::undo`]).
    fn record(&mut self, op: PlaylistOp) {
        let playlist_id = op.playlist_id();
        self.redo_stack.retain(|o| o.playlist_id() != playlist_id);
        self.undo_stack.push(op);
    }

    /// Takes the newest op of `playlist_id` out of `stack`, leaving other
    /// playlists' ops in place.
    fn take_newest(stack: &mut Vec<PlaylistOp>, playlist_id: i64) -> Option<PlaylistOp> {
        let index = stack
            .iter()
            .rposition(|op| op.playlist_id() == playlist_id)?;
        Some(stack.remove(index))
    }

    /// Reverts the most recent change to `playlist_id`. History is per
    /// playlist: Undo is offered from a playlist's own view, and changes
    /// elsewhere — above all the Queue being replaced whenever something
    /// starts playing — must not get in between. Ops of different playlists
    /// touch disjoint rows, so taking one out of order is safe.
    ///
    /// Returns `Ok(false)` rather than erroring when the playlist has
    /// nothing to undo — the frontend calls this with no error handling, and
    /// "nothing left to undo" is a routine state a user reaches by clicking
    /// one time too many, not a failure.
    pub fn undo(&mut self, playlist_id: i64) -> Result<bool> {
        let Some(op) = Self::take_newest(&mut self.undo_stack, playlist_id) else {
            return Ok(false);
        };
        match &op {
            PlaylistOp::Move {
                playlist_id,
                from,
                to,
            } => {
                self.reorder_item_internal(*playlist_id, *to, *from)?;
            }
            PlaylistOp::Insert { playlist_id, items } => {
                let conn = self.db.pool.get()?;
                for (pos, _song_id) in items {
                    conn.execute(
                        "DELETE FROM playlist_items WHERE playlist_id = ?1 AND position = ?2",
                        params![playlist_id, pos],
                    )?;
                }
                self.renumber_positions(&conn, *playlist_id)?;
            }
            PlaylistOp::Remove { playlist_id, items } => {
                let conn = self.db.pool.get()?;
                // Restore items in ascending original-position order, opening a
                // gap for each one before inserting it. Relying on
                // renumber_positions' `ORDER BY position` tiebreak instead would
                // be nondeterministic: SQLite doesn't guarantee tie order, so a
                // reinserted row can land one slot off from the row it displaces.
                let mut items_by_position: Vec<&ClearedItem> = items.iter().collect();
                items_by_position.sort_by_key(|item| item.position);
                for item in items_by_position {
                    conn.execute(
                        "UPDATE playlist_items SET position = position + 1 WHERE playlist_id = ?1 AND position >= ?2",
                        params![playlist_id, item.position],
                    )?;
                    conn.execute(
                        "INSERT INTO playlist_items (playlist_id, song_id, position, uuid, type, url, stream_url, additional_metadata)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            playlist_id,
                            item.song_id,
                            item.position,
                            item.uuid,
                            item.item_type,
                            item.url,
                            item.stream_url,
                            item.additional_metadata,
                        ],
                    )?;
                }
                self.renumber_positions(&conn, *playlist_id)?;
            }
            PlaylistOp::Clear { playlist_id, items } => {
                let conn = self.db.pool.get()?;
                for item in items {
                    conn.execute(
                        "INSERT INTO playlist_items (playlist_id, song_id, position, uuid, type, url, stream_url, additional_metadata)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            playlist_id,
                            item.song_id,
                            item.position,
                            item.uuid,
                            item.item_type,
                            item.url,
                            item.stream_url,
                            item.additional_metadata,
                        ],
                    )?;
                }
            }
            PlaylistOp::Rearrange {
                playlist_id,
                before,
                ..
            } => {
                let conn = self.db.pool.get()?;
                Self::write_arrangement(&conn, *playlist_id, before)?;
            }
            PlaylistOp::BatchMove { playlist_id, moves } => {
                let conn = self.db.pool.get()?;
                for (uuid, old_pos, _) in moves {
                    conn.execute(
                        "UPDATE playlist_items SET position = ?1 WHERE uuid = ?2 AND playlist_id = ?3",
                        params![old_pos, uuid, playlist_id],
                    )?;
                }
            }
        }
        self.nudge_writer();
        self.redo_stack.push(op);
        Ok(true)
    }

    /// Reapplies the most recently undone change to `playlist_id`. See
    /// [`Self::undo`] for the per-playlist history and why nothing to redo
    /// is `Ok(false)` rather than an error.
    pub fn redo(&mut self, playlist_id: i64) -> Result<bool> {
        let Some(op) = Self::take_newest(&mut self.redo_stack, playlist_id) else {
            return Ok(false);
        };
        match &op {
            PlaylistOp::Move {
                playlist_id,
                from,
                to,
            } => {
                self.reorder_item_internal(*playlist_id, *from, *to)?;
            }
            PlaylistOp::Insert { playlist_id, items } => {
                let conn = self.db.pool.get()?;
                for (pos, song_id) in items {
                    let uuid = Uuid::new_v4().to_string();
                    conn.execute(
                        "INSERT INTO playlist_items (playlist_id, song_id, position, uuid, type)
                         VALUES (?1, ?2, ?3, ?4, 0)",
                        params![playlist_id, song_id, pos, uuid],
                    )?;
                }
                self.renumber_positions(&conn, *playlist_id)?;
            }
            PlaylistOp::Remove { playlist_id, items } => {
                let conn = self.db.pool.get()?;
                for item in items {
                    conn.execute(
                        "DELETE FROM playlist_items WHERE uuid = ?1",
                        params![&item.uuid],
                    )?;
                }
                self.renumber_positions(&conn, *playlist_id)?;
            }
            PlaylistOp::Clear { playlist_id, .. } => {
                let conn = self.db.pool.get()?;
                conn.execute(
                    "DELETE FROM playlist_items WHERE playlist_id = ?1",
                    params![playlist_id],
                )?;
            }
            PlaylistOp::Rearrange {
                playlist_id, after, ..
            } => {
                let conn = self.db.pool.get()?;
                Self::write_arrangement(&conn, *playlist_id, after)?;
            }
            PlaylistOp::BatchMove { playlist_id, moves } => {
                let conn = self.db.pool.get()?;
                for (uuid, _, new_pos) in moves {
                    conn.execute(
                        "UPDATE playlist_items SET position = ?1 WHERE uuid = ?2 AND playlist_id = ?3",
                        params![new_pos, uuid, playlist_id],
                    )?;
                }
            }
        }
        self.nudge_writer();
        self.undo_stack.push(op);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn setup_test_db() -> (tempfile::TempDir, Database) {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_playlist_mutation_undo_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();
        (temp_dir, db)
    }

    #[test]
    fn test_undo_redo_on_empty_stack_returns_false() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();

        // A brand new manager has nothing to undo or redo — this must be a
        // routine `Ok(false)`, not an error, since the frontend calls these
        // with no error handling and reaching the end of the stack is
        // something a user can trigger just by clicking one time too many.
        assert!(!manager.undo(1).unwrap());
        assert!(!manager.redo(1).unwrap());
    }

    #[test]
    fn test_clear_playlist_undo_redo() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        {
            let conn = db_arc.pool.get().unwrap();
            conn.execute(
                "INSERT INTO songs (title, artist, path) VALUES ('Test Song', 'Test Artist', '/test.mp3')",
                [],
            ).unwrap();
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let pl = manager.create_playlist("Clear Test").unwrap();
        manager.add_songs_to_playlist(pl.id, &[1]).unwrap();

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks.len(), 1);

        manager.clear_playlist(pl.id).unwrap();
        let tracks_after_clear = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks_after_clear.len(), 0);

        manager.undo(pl.id).unwrap();
        let tracks_after_undo = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks_after_undo.len(), 1);
        assert_eq!(
            tracks_after_undo[0].song.as_ref().unwrap().title.as_deref(),
            Some("Test Song")
        );

        manager.redo(pl.id).unwrap();
        let tracks_after_redo = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks_after_redo.len(), 0);
    }

    #[test]
    fn test_remove_middle_item_undo_restores_exact_position() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        {
            let conn = db_arc.pool.get().unwrap();
            for i in 1..=5 {
                conn.execute(
                    "INSERT INTO songs (id, title) VALUES (?1, ?2)",
                    params![i, format!("Song {i}")],
                )
                .unwrap();
            }
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let pl = manager.create_playlist("Middle Remove Test").unwrap();
        manager
            .add_songs_to_playlist(pl.id, &[1, 2, 3, 4, 5])
            .unwrap();

        let original_tracks = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(original_tracks.len(), 5);
        let original_uuids: Vec<String> = original_tracks.iter().map(|t| t.uuid.clone()).collect();
        // Song 3 sits at index 2, flanked by items that will shift when it's removed.
        let middle_uuid = original_tracks[2].uuid.clone();
        assert_eq!(
            original_tracks[2].song.as_ref().unwrap().title.as_deref(),
            Some("Song 3")
        );

        manager
            .remove_from_playlist(pl.id, std::slice::from_ref(&middle_uuid))
            .unwrap();
        let after_remove = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(after_remove.len(), 4);
        assert!(after_remove.iter().all(|t| t.uuid != middle_uuid));

        manager.undo(pl.id).unwrap();
        let after_undo = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(after_undo.len(), 5);

        // The restored item must land back at its exact original index, not
        // merely somewhere in the list — and every other item's position must
        // be untouched too.
        let restored_uuids: Vec<String> = after_undo.iter().map(|t| t.uuid.clone()).collect();
        assert_eq!(restored_uuids, original_uuids);
        assert_eq!(after_undo[2].uuid, middle_uuid);
        assert_eq!(
            after_undo[2].song.as_ref().unwrap().title.as_deref(),
            Some("Song 3")
        );
        for (idx, track) in after_undo.iter().enumerate() {
            assert_eq!(track.position, idx as i32);
        }
    }

    #[test]
    fn test_reorder_playlist_item_by_uuid() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        {
            let conn = db_arc.pool.get().unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (1, 'Song 1')", [])
                .unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (2, 'Song 2')", [])
                .unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (3, 'Song 3')", [])
                .unwrap();
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let pl = manager.create_playlist("Test UUID Reorder").unwrap();
        manager.add_songs_to_playlist(pl.id, &[1]).unwrap();
        manager.add_songs_to_playlist(pl.id, &[2]).unwrap();
        manager.add_songs_to_playlist(pl.id, &[3]).unwrap();

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        let uuid0 = tracks[0].uuid.clone();
        let uuid2 = tracks[2].uuid.clone();

        manager
            .reorder_playlist_item_by_uuid(pl.id, &uuid0, &uuid2)
            .unwrap();

        let reordered = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(reordered[0].song.as_ref().unwrap().id, 2);
        assert_eq!(reordered[1].song.as_ref().unwrap().id, 3);
        assert_eq!(reordered[2].song.as_ref().unwrap().id, 1);
    }

    #[test]
    fn test_deduplicate_playlist_removes_repeat_songs_keeping_first_occurrence() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        {
            let conn = db_arc.pool.get().unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (1, 'Song 1')", [])
                .unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (2, 'Song 2')", [])
                .unwrap();
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let pl = manager.create_playlist("Dedup Test").unwrap();
        manager.add_songs_to_playlist(pl.id, &[1]).unwrap();
        manager.add_songs_to_playlist(pl.id, &[2]).unwrap();
        manager.add_songs_to_playlist(pl.id, &[1]).unwrap();

        let removed = manager.deduplicate_playlist(pl.id).unwrap();
        assert_eq!(removed.len(), 1);

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].song.as_ref().unwrap().id, 1);
        assert_eq!(tracks[1].song.as_ref().unwrap().id, 2);

        // No duplicates left — a second pass is a no-op.
        let removed_again = manager.deduplicate_playlist(pl.id).unwrap();
        assert!(removed_again.is_empty());
    }

    #[test]
    fn test_get_playlist_tracks_includes_song_added_timestamp() {
        // Regression test: get_playlist_tracks_from_conn used to hand-roll its
        // own song column list and row mapping, which silently omitted
        // `added` (and other trailing Song columns) instead of failing —
        // the Queue view showed "—" in the Added column while the Collection
        // view (backed by a different, complete query) showed a real date
        // for the exact same songs.
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        {
            let conn = db_arc.pool.get().unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (1, 'Song 1')", [])
                .unwrap();
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let pl = manager.create_playlist("Added Column Test").unwrap();
        manager.add_songs_to_playlist(pl.id, &[1]).unwrap();

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks.len(), 1);
        assert!(
            tracks[0].song.as_ref().unwrap().added.is_some(),
            "song.added should be populated from the `songs.added` column, not left at its Default::default() of None"
        );
    }

    /// A manager over songs titled "D", "B", "C", "A" (ids 1–4) with
    /// `filesize` 4, 3, 2, 1, all in one playlist in id order.
    fn sortable_playlist() -> (tempfile::TempDir, PlaylistManager, i64) {
        let (temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        {
            let conn = db_arc.pool.get().unwrap();
            for (id, title) in [(1, "D"), (2, "B"), (3, "C"), (4, "A")] {
                conn.execute(
                    "INSERT INTO songs (id, title, filesize) VALUES (?1, ?2, ?3)",
                    params![id, title, 5 - id],
                )
                .unwrap();
            }
        }
        let mut manager = PlaylistManager::new(db_arc).unwrap();
        let pl = manager.create_playlist("Sortable").unwrap();
        manager.add_songs_to_playlist(pl.id, &[1, 2, 3, 4]).unwrap();
        (temp_dir, manager, pl.id)
    }

    fn titles(manager: &PlaylistManager, id: i64) -> Vec<String> {
        manager
            .get_playlist_tracks(id)
            .unwrap()
            .into_iter()
            .map(|t| t.song.unwrap().title.unwrap())
            .collect()
    }

    fn uuid_of(manager: &PlaylistManager, id: i64, title: &str) -> String {
        manager
            .get_playlist_tracks(id)
            .unwrap()
            .into_iter()
            .find(|t| t.song.as_ref().unwrap().title.as_deref() == Some(title))
            .unwrap()
            .uuid
    }

    #[test]
    fn a_persisted_sort_orders_every_read_of_the_playlist() {
        let (_dir, manager, id) = sortable_playlist();
        manager.set_playlist_sort(id, Some("title"), true).unwrap();
        assert_eq!(titles(&manager, id), ["A", "B", "C", "D"]);
        let pl = manager
            .get_playlists()
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(
            (pl.sort_field.as_deref(), pl.sort_asc),
            (Some("title"), true)
        );

        manager
            .set_playlist_sort(id, Some("not_a_field"), true)
            .unwrap();
        assert_eq!(titles(&manager, id), ["D", "B", "C", "A"]);
    }

    #[test]
    fn the_queue_cannot_be_sorted_or_limited() {
        let (_dir, manager, _) = sortable_playlist();
        let queue = manager.queue().unwrap();
        manager
            .set_playlist_sort(queue.id, Some("title"), true)
            .unwrap();
        manager
            .set_playlist_size_limit(queue.id, Some(10), None)
            .unwrap();
        let queue = manager.queue().unwrap();
        assert_eq!((queue.sort_field, queue.size_limit_bytes), (None, None));
    }

    #[test]
    fn a_station_list_cannot_be_limited() {
        let (_dir, manager, id) = sortable_playlist();
        {
            let conn = manager.db.pool.get().unwrap();
            conn.execute(
                "UPDATE playlists SET dynamic_spec = ?1 WHERE id = ?2",
                params![crate::models::MANUAL_RADIO_SPEC, id],
            )
            .unwrap();
        }
        manager.set_playlist_size_limit(id, Some(10), None).unwrap();
        let playlist = manager
            .get_playlists()
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(playlist.kind, crate::models::PlaylistKind::StationList);
        assert_eq!(playlist.size_limit_bytes, None);
    }

    #[test]
    fn moving_in_a_sorted_playlist_keeps_the_shown_order_as_manual_order() {
        let (_dir, mut manager, id) = sortable_playlist();
        manager.set_playlist_sort(id, Some("title"), true).unwrap();
        // Shown: A B C D. Drag D to just before B.
        let d = uuid_of(&manager, id, "D");
        let b = uuid_of(&manager, id, "B");
        manager.move_playlist_items(id, &[d], Some(&b)).unwrap();
        assert_eq!(titles(&manager, id), ["A", "D", "B", "C"]);
        let pl = manager
            .get_playlists()
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(pl.sort_field, None);

        // One undo restores both the old manual order and the sort.
        assert!(manager.undo(pl.id).unwrap());
        assert_eq!(titles(&manager, id), ["A", "B", "C", "D"]);
        manager.set_playlist_sort(id, None, true).unwrap();
        assert_eq!(titles(&manager, id), ["D", "B", "C", "A"]);
        manager.set_playlist_sort(id, Some("title"), true).unwrap();

        assert!(manager.redo(pl.id).unwrap());
        assert_eq!(titles(&manager, id), ["A", "D", "B", "C"]);
    }

    #[test]
    fn moving_several_items_to_the_end_keeps_their_relative_order() {
        let (_dir, mut manager, id) = sortable_playlist();
        let d = uuid_of(&manager, id, "D");
        let c = uuid_of(&manager, id, "C");
        manager.move_playlist_items(id, &[c, d], None).unwrap();
        assert_eq!(titles(&manager, id), ["B", "A", "D", "C"]);
    }

    /// The fit by library file size, as the command computes it with no device.
    fn library_fit(manager: &PlaylistManager, id: i64) -> Option<super::super::PlaylistSizeFit> {
        manager
            .size_limit_input(id)
            .unwrap()
            .map(|input| input.fit(None, |_, bytes| bytes))
    }

    #[test]
    fn size_fit_follows_the_playlist_order() {
        let (_dir, manager, id) = sortable_playlist();
        assert_eq!(library_fit(&manager, id), None);
        // Sizes in manual order: D=4 B=3 C=2 A=1.
        manager.set_playlist_size_limit(id, Some(7), None).unwrap();
        let fit = library_fit(&manager, id).unwrap();
        assert_eq!(
            (fit.fit.break_index, fit.fit.fit_bytes, fit.fit.total_bytes),
            (2, 7, 10)
        );
        assert_eq!(fit.order.len(), 4);

        // Smallest first: A=1 C=2 B=3 fit (6), D=4 doesn't.
        manager
            .set_playlist_sort(id, Some("filesize"), true)
            .unwrap();
        let fit = library_fit(&manager, id).unwrap();
        assert_eq!((fit.fit.break_index, fit.fit.fit_songs), (3, 3));

        manager.set_playlist_size_limit(id, None, None).unwrap();
        assert_eq!(library_fit(&manager, id), None);
    }

    #[test]
    fn a_limit_remembers_its_device_until_removed() {
        let (_dir, manager, id) = sortable_playlist();
        let stored = manager
            .set_playlist_size_limit(id, Some(7), Some("vol-1"))
            .unwrap();
        assert_eq!(stored.as_deref(), Some("vol-1"));
        let input = manager.size_limit_input(id).unwrap().unwrap();
        assert_eq!(input.device_id.as_deref(), Some("vol-1"));

        let stored = manager
            .set_playlist_size_limit(id, None, Some("vol-1"))
            .unwrap();
        assert_eq!(stored, None, "no limit stores no device");
        let pl = manager
            .get_playlists()
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!((pl.size_limit_bytes, pl.size_limit_device), (None, None));
    }

    #[test]
    fn test_reorder_playlist_items_batch() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        {
            let conn = db_arc.pool.get().unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (1, 'Song 1')", [])
                .unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (2, 'Song 2')", [])
                .unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (3, 'Song 3')", [])
                .unwrap();
            conn.execute("INSERT INTO songs (id, title) VALUES (4, 'Song 4')", [])
                .unwrap();
        }

        let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
        let pl = manager.create_playlist("Batch Test").unwrap();
        manager.add_songs_to_playlist(pl.id, &[1, 2, 3, 4]).unwrap();

        // Drag items [0, 1] (Song 1, Song 2) to the end (index 3, Song 4)
        manager
            .reorder_playlist_items_batch(pl.id, &[0, 1], 3)
            .unwrap();

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        let titles: Vec<&str> = tracks
            .iter()
            .map(|t| t.song.as_ref().unwrap().title.as_deref().unwrap())
            .collect();
        assert_eq!(titles, vec!["Song 3", "Song 4", "Song 1", "Song 2"]);

        manager.undo(pl.id).unwrap();
        let tracks_undo = manager.get_playlist_tracks(pl.id).unwrap();
        let titles_undo: Vec<&str> = tracks_undo
            .iter()
            .map(|t| t.song.as_ref().unwrap().title.as_deref().unwrap())
            .collect();
        assert_eq!(titles_undo, vec!["Song 1", "Song 2", "Song 3", "Song 4"]);
    }

    #[test]
    fn test_add_songs_to_playlist_empty_slice_is_noop() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        let mut manager = PlaylistManager::new(db_arc).unwrap();
        let pl = manager.create_playlist("Empty Test").unwrap();

        manager.add_songs_to_playlist(pl.id, &[]).unwrap();

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        assert!(tracks.is_empty());
        // No-op operation does not pollute the undo stack
        assert!(!manager.undo(pl.id).unwrap());
    }

    /// #2479: reordering a radio playlist and then starting a station (which
    /// replaces the Queue) left Undo reverting the Queue instead.
    #[test]
    fn undo_and_redo_only_touch_the_given_playlists_history() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);
        {
            let conn = db_arc.pool.get().unwrap();
            for i in 1..=4 {
                conn.execute(
                    "INSERT INTO songs (id, title) VALUES (?1, ?2)",
                    params![i, format!("Station {i}")],
                )
                .unwrap();
            }
        }
        let mut manager = PlaylistManager::new(db_arc).unwrap();
        let stations = manager.create_playlist("Stations").unwrap();
        manager
            .add_songs_to_playlist(stations.id, &[1, 2, 3])
            .unwrap();
        let order = |m: &PlaylistManager| -> Vec<String> {
            m.get_playlist_tracks(stations.id)
                .unwrap()
                .into_iter()
                .map(|t| t.song.unwrap().title.unwrap())
                .collect()
        };
        let last = manager.get_playlist_tracks(stations.id).unwrap()[2]
            .uuid
            .clone();
        let first = manager.get_playlist_tracks(stations.id).unwrap()[0]
            .uuid
            .clone();
        manager
            .move_playlist_items(stations.id, &[last], Some(&first))
            .unwrap();
        assert_eq!(order(&manager), ["Station 3", "Station 1", "Station 2"]);

        let (queue_id, _) = manager.replace_queue(&[4]).unwrap();

        assert!(manager.undo(stations.id).unwrap());
        assert_eq!(order(&manager), ["Station 1", "Station 2", "Station 3"]);
        assert_eq!(manager.get_playlist_tracks(queue_id).unwrap().len(), 1);

        // A later edit elsewhere keeps this playlist's redo step.
        manager.replace_queue(&[1]).unwrap();
        assert!(manager.redo(stations.id).unwrap());
        assert_eq!(order(&manager), ["Station 3", "Station 1", "Station 2"]);

        // A new edit to the playlist itself does drop its redo step.
        assert!(manager.undo(stations.id).unwrap());
        manager.add_songs_to_playlist(stations.id, &[4]).unwrap();
        assert!(!manager.redo(stations.id).unwrap());
    }

    #[test]
    fn test_add_songs_to_playlist_batched_transaction_and_undo() {
        let (_temp_dir, db) = setup_test_db();
        let db_arc = std::sync::Arc::new(db);

        // Insert 1000 songs in a single transaction in setup
        {
            let mut conn = db_arc.pool.get().unwrap();
            let tx = conn.transaction().unwrap();
            {
                let mut stmt = tx
                    .prepare("INSERT INTO songs (id, title, artist, path) VALUES (?1, ?2, ?3, ?4)")
                    .unwrap();
                for i in 1..=1000 {
                    stmt.execute(params![
                        i,
                        format!("Title {i}"),
                        "Batch Artist",
                        format!("/song_{i}.mp3")
                    ])
                    .unwrap();
                }
            }
            tx.commit().unwrap();
        }

        let mut manager = PlaylistManager::new(db_arc).unwrap();
        let pl = manager.create_playlist("Batch Test").unwrap();

        let song_ids: Vec<i64> = (1..=1000).collect();
        let start = std::time::Instant::now();
        manager.add_songs_to_playlist(pl.id, &song_ids).unwrap();
        let elapsed = start.elapsed();
        // 1000 inserts in a single transaction should take single-digit milliseconds, well under 250ms
        assert!(
            elapsed.as_millis() < 250,
            "1000 batched inserts took too long: {elapsed:?}"
        );

        let tracks = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks.len(), 1000);
        for (idx, item) in tracks.iter().enumerate() {
            assert_eq!(item.position, idx as i32);
            assert_eq!(item.song.as_ref().map(|s| s.id), Some((idx + 1) as i64));
        }

        assert!(manager.undo(pl.id).unwrap());
        let tracks_after_undo = manager.get_playlist_tracks(pl.id).unwrap();
        assert!(tracks_after_undo.is_empty());

        assert!(manager.redo(pl.id).unwrap());
        let tracks_after_redo = manager.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks_after_redo.len(), 1000);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(32))]

        /// Undoing any sequence of `PlaylistOp::Move`s steps back through
        /// every intermediate order to the original, and redoing steps
        /// forward through them again (#1226).
        #[test]
        fn prop_move_undo_redo_walks_every_state(
            moves in proptest::collection::vec((0..6i32, 0..6i32), 1..12),
        ) {
            let (_temp_dir, db) = setup_test_db();
            let db_arc = std::sync::Arc::new(db);
            {
                let conn = db_arc.pool.get().unwrap();
                for i in 1..=6 {
                    conn.execute(
                        "INSERT INTO songs (id, title) VALUES (?1, ?2)",
                        params![i, format!("Song {i}")],
                    )
                    .unwrap();
                }
            }
            let mut manager = PlaylistManager::new(db_arc.clone()).unwrap();
            let pl = manager.create_playlist("Move Property").unwrap();
            manager.add_songs_to_playlist(pl.id, &[1, 2, 3, 4, 5, 6]).unwrap();
            let uuids = |m: &PlaylistManager| -> Vec<String> {
                m.get_playlist_tracks(pl.id).unwrap().into_iter().map(|t| t.uuid).collect()
            };

            // A same-position move is a no-op that records nothing to undo.
            let mut states = vec![uuids(&manager)];
            for &(from, to) in &moves {
                manager.reorder_playlist_item(pl.id, from, to).unwrap();
                if from != to {
                    states.push(uuids(&manager));
                }
            }

            let result = (|| {
                for expected in states.iter().rev().skip(1) {
                    proptest::prop_assert!(manager.undo(pl.id).unwrap());
                    proptest::prop_assert_eq!(&uuids(&manager), expected);
                }
                for expected in states.iter().skip(1) {
                    proptest::prop_assert!(manager.redo(pl.id).unwrap());
                    proptest::prop_assert_eq!(&uuids(&manager), expected);
                }
                Ok(())
            })();
            result?;
        }
    }
}
