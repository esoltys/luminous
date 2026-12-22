//! Folder images that arrive after their songs were read.
//!
//! A folder image outranks embedded and downloaded covers (see the
//! `covermanager` module docs). Reading a song applies that order, but an
//! unchanged song isn't read again, so the library scan and the file watcher
//! apply it here to the songs they already know.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::{
    covermanager::{CoverManager, CACHED_ART_PREFIX},
    models::local_song_where,
};

/// [`adopt_folder_art`] for the folders of `changed_images`, using each
/// folder's best cover, which needn't be the image that changed.
pub(super) fn adopt_changed_folder_art(
    conn: &Connection,
    changed_images: &HashSet<PathBuf>,
) -> Result<usize> {
    let folder_art_by_dir = changed_images
        .iter()
        .filter_map(|image| {
            let dir = image.parent()?;
            Some((dir.to_path_buf(), CoverManager::folder_cover_in(dir)?))
        })
        .collect();
    adopt_folder_art(conn, &folder_art_by_dir)
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Database,
        models::{Song, SongSource},
    };

    #[test]
    fn test_changed_image_applies_the_folders_best_cover_to_album_songs() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        for (name, album) in [("01.flac", Some("Album")), ("single.flac", None)] {
            let song = Song {
                path: Some(dir.path().join(name).to_string_lossy().to_string()),
                source: SongSource::LocalFile,
                album: album.map(str::to_string),
                art_automatic: Some(format!("{CACHED_ART_PREFIX}1.jpg")),
                ..Default::default()
            };
            crate::collection::upsert_song(&conn, &song).unwrap();
        }
        let best = dir.path().join("cover.jpg");
        let changed = dir.path().join("album.jpg");
        std::fs::write(&best, b"image").unwrap();
        std::fs::write(&changed, b"image").unwrap();

        let switched = adopt_changed_folder_art(&conn, &HashSet::from([changed])).unwrap();

        // The albumless single keeps its own cover.
        assert_eq!(switched, 1);
        let art: String = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE album = 'Album'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(art, best.to_string_lossy());
    }
}
