//! Folder images that arrive or disappear after their songs were read.
//!
//! A folder image outranks embedded and downloaded covers (see the
//! `covermanager` module docs). Reading a song applies that order, but an
//! unchanged song isn't read again, so the library scan and the file watcher
//! apply it here to the songs they already know.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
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

/// Gives local songs the folder image in their own folder where a fresh read
/// would (see the `covermanager` module docs), and returns how many changed:
/// album songs with a cached cover or none, and songs without an album that
/// have no embedded picture to rank above it.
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
           AND (art_automatic IS NULL OR art_automatic LIKE ?1)
           AND (TRIM(COALESCE(album, '')) != '' OR COALESCE(art_embedded, 0) = 0)",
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

    // Resolving reads the folders' files, slow on a network share, so it is
    // all done before the write lock is taken.
    let resolved: Vec<_> = songs_by_dir
        .values()
        .filter_map(|songs| {
            let art = CoverManager::resolve_discovered_folder_art(&songs[0].1, folder_art_by_dir)?;
            Some((art.to_string_lossy(), songs))
        })
        .collect();

    let tx = conn.unchecked_transaction()?;
    let mut changed = 0;
    for (art, songs) in resolved {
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

/// Gives local songs whose folder cover no longer exists the art a fresh read
/// would give them (another cover in the folder, the embedded picture, or
/// none, which leaves them to the online lookup), and returns how many changed.
///
/// A cover counts as deleted only when its folder can still be listed and the
/// song can still be read, so songs on an unplugged drive or an unreachable
/// share keep their art.
pub(super) fn replace_missing_folder_art(
    conn: &Connection,
    cover_manager: &CoverManager,
) -> Result<usize> {
    let sql = format!(
        "SELECT id, path, art_automatic FROM songs
         WHERE {local_where} AND art_automatic IS NOT NULL",
        local_where = local_song_where("")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;

    // A folder cover is stored as its full path, a cached copy as a bare file
    // name. Songs share covers, so each is looked for once.
    let mut deleted: HashMap<String, bool> = HashMap::new();
    let mut orphaned = Vec::new();
    for row in rows {
        let (id, path, art) = row?;
        if !Path::new(&art).is_absolute() {
            continue;
        }
        if *deleted
            .entry(art)
            .or_insert_with_key(|art| is_deleted(Path::new(art)))
        {
            orphaned.push((id, PathBuf::from(path)));
        }
    }

    // The files are read before the write lock is taken, as above.
    let reread: Vec<_> = orphaned
        .into_iter()
        .filter_map(|(id, path)| {
            let song = super::read_and_prepare_song(cover_manager, &path).ok()?;
            Some((id, song.art_automatic))
        })
        .collect();

    let tx = conn.unchecked_transaction()?;
    let mut changed = 0;
    for (id, art) in reread {
        changed += tx.execute(
            "UPDATE songs SET art_automatic = ?1, art_unset = 0 WHERE id = ?2",
            params![art, id],
        )?;
    }
    tx.commit()?;

    Ok(changed)
}

/// Whether `file` is gone from a folder that is still there to be listed.
fn is_deleted(file: &Path) -> bool {
    matches!(file.try_exists(), Ok(false))
        && file
            .parent()
            .is_some_and(|dir| std::fs::read_dir(dir).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Database,
        models::{Song, SongSource},
    };

    #[test]
    fn test_changed_image_reaches_songs_without_an_album_that_have_no_cover_of_their_own() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        let cached = Some(format!("{CACHED_ART_PREFIX}1.jpg"));
        for (title, art_automatic, art_embedded, art_unset) in [
            ("bare", None, false, false),
            // What a failed online lookup leaves on an untagged song.
            ("unset", None, false, true),
            ("embedded", cached, true, false),
            ("chosen", None, false, false),
        ] {
            let song = Song {
                title: Some(title.to_string()),
                path: Some(
                    dir.path()
                        .join(format!("{title}.wav"))
                        .to_string_lossy()
                        .to_string(),
                ),
                source: SongSource::LocalFile,
                art_automatic,
                art_embedded,
                art_unset,
                ..Default::default()
            };
            crate::collection::upsert_song(&conn, &song).unwrap();
        }
        conn.execute(
            "UPDATE songs SET art_manual = 'mine.jpg' WHERE title = 'chosen'",
            [],
        )
        .unwrap();
        let cover = dir.path().join("cover.jpg");
        std::fs::write(&cover, b"image").unwrap();

        adopt_changed_folder_art(&conn, &HashSet::from([cover.clone()])).unwrap();

        let art = |title: &str| -> (Option<String>, Option<String>) {
            conn.query_row(
                "SELECT art_automatic, art_manual FROM songs WHERE title = ?1",
                [title],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
        };
        let folder = Some(cover.to_string_lossy().to_string());
        assert_eq!(art("bare").0, folder);
        assert_eq!(art("unset").0, folder);
        assert_eq!(art("embedded").0, Some(format!("{CACHED_ART_PREFIX}1.jpg")));
        assert_eq!(art("chosen").1.as_deref(), Some("mine.jpg"));
    }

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
                art_embedded: album.is_none(),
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
