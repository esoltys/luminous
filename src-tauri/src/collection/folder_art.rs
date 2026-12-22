//! Folder images that arrive after their songs were read.
//!
//! A folder image outranks embedded and downloaded covers (see the
//! `covermanager` module docs). Reading a song applies that order, but an
//! unchanged song isn't read again, so the library scan and the file watcher
//! apply it here to the songs they already know.

use std::{collections::HashMap, path::PathBuf};

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::{
    covermanager::{CoverManager, CACHED_ART_PREFIX},
    models::local_song_where,
};

/// Switches local album songs whose automatic cover is a cached copy to the
/// folder image in their own folder, and returns how many changed.
///
/// `folder_art_by_dir` maps a folder to the folder image found in it. Folders
/// holding more than one album are left alone. Covers the user chose
/// (`art_manual`) live in their own column and are never touched.
pub(super) fn adopt_folder_art(
    conn: &Connection,
    folder_art_by_dir: &HashMap<PathBuf, PathBuf>,
) -> Result<usize> {
    if folder_art_by_dir.is_empty() {
        return Ok(0);
    }

    let sql = format!(
        "SELECT id, path FROM songs
         WHERE {local_where}
           AND art_automatic LIKE ?1
           AND TRIM(COALESCE(album, '')) != ''",
        local_where = local_song_where("")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![format!("{CACHED_ART_PREFIX}%")], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;

    // Grouped by folder so each is checked for a second album only once,
    // rather than once per song (a network round trip each on a share).
    let mut songs_by_dir: HashMap<PathBuf, Vec<(i64, PathBuf)>> = HashMap::new();
    for row in rows {
        let (id, path) = row?;
        let path = PathBuf::from(path);
        let Some(dir) = path.parent() else {
            continue;
        };
        if folder_art_by_dir.contains_key(dir) {
            songs_by_dir
                .entry(dir.to_path_buf())
                .or_default()
                .push((id, path));
        }
    }

    let tx = conn.unchecked_transaction()?;
    let mut changed = 0;
    for songs in songs_by_dir.values() {
        // Every group has a song, and all share its folder.
        let Some(art) = CoverManager::resolve_discovered_folder_art(&songs[0].1, folder_art_by_dir)
        else {
            continue;
        };
        let art = art.to_string_lossy();
        for (id, _) in songs {
            changed += tx.execute(
                "UPDATE songs SET art_automatic = ?1, art_unset = 0 WHERE id = ?2",
                params![art, id],
            )?;
        }
    }
    tx.commit()?;

    Ok(changed)
}
