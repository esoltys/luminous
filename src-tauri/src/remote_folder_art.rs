//! The folder image on remote sources (WebDAV, OneDrive).
//!
//! A remote song ranks its own embedded cover above the folder image, so the
//! image goes to the songs of a folder that have none: no cover yet, a
//! downloaded one, or an earlier version of the folder image (#3136). The
//! cached copy's name carries the image's version, so a sync downloads an image
//! only while some song doesn't have it.
//!
//! A sync asks [`songs_needing`] after storing a folder's songs, downloads the
//! image if the answer isn't empty, and hands both to [`apply`].

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::covermanager::{holds_one_album, CoverManager};

/// A song waiting for its folder's image, with the cached name it will have.
pub(crate) struct Needing {
    song_id: i64,
    stem: String,
}

/// The songs among `folder_songs` (all the songs of one folder) that should
/// take version `image_version` of its image and don't have it yet. None when
/// the folder mixes albums (#3114). Covers the user chose are never replaced.
pub(crate) fn songs_needing(
    conn: &Connection,
    cover_manager: &CoverManager,
    folder_songs: &[i64],
    image_version: &str,
) -> rusqlite::Result<Vec<Needing>> {
    let mut stmt = conn.prepare(
        "SELECT album,
                COALESCE(NULLIF(TRIM(album_artist), ''), artist, ''),
                COALESCE(NULLIF(TRIM(album), ''), title, ''),
                art_manual IS NULL
                    AND (art_automatic IS NULL OR COALESCE(art_embedded, 0) = 0),
                art_automatic
         FROM songs WHERE id = ?1",
    )?;
    let mut albums: Vec<String> = Vec::new();
    let mut needing = Vec::new();
    for &song_id in folder_songs {
        let row = stmt
            .query_row([song_id], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .optional()?;
        let Some((album_tag, artist, album, replaceable, current)) = row else {
            continue;
        };
        albums.extend(album_tag);
        let stem = cover_manager.folder_art_stem(&artist, &album, image_version);
        let has_it = current
            .and_then(|name| name.strip_prefix(&stem).map(|rest| rest.starts_with('.')))
            .unwrap_or(false);
        if replaceable && !has_it {
            needing.push(Needing { song_id, stem });
        }
    }
    if !holds_one_album(&albums) {
        needing.clear();
    }
    Ok(needing)
}

/// Caches `image`, makes it the cover of the songs in `needing` and returns
/// their ids.
pub(crate) fn apply(
    conn: &Connection,
    cover_manager: &CoverManager,
    needing: &[Needing],
    image: &[u8],
) -> Result<Vec<i64>> {
    let mut names = std::collections::HashMap::new();
    for song in needing {
        if !names.contains_key(&song.stem) {
            names.insert(&song.stem, cover_manager.cache_art_as(&song.stem, image)?);
        }
    }
    let tx = conn.unchecked_transaction()?;
    for song in needing {
        tx.execute(
            "UPDATE songs SET art_automatic = ?1, art_unset = 0 WHERE id = ?2",
            params![names[&song.stem], song.song_id],
        )?;
    }
    tx.commit()?;
    Ok(needing.iter().map(|song| song.song_id).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Database,
        models::{Song, SongSource},
    };
    use std::sync::Arc;

    fn add(conn: &Connection, name: &str, album: &str, art: Option<&str>, embedded: bool) -> i64 {
        let song = Song {
            path: Some(format!("https://host/music/{name}")),
            source: SongSource::WebDav,
            artist: Some("Band".into()),
            album: Some(album.into()),
            art_automatic: art.map(Into::into),
            art_embedded: embedded,
            ..Default::default()
        };
        crate::collection::upsert_song(conn, &song).unwrap();
        conn.query_row("SELECT id FROM songs WHERE path = ?1", [song.path], |r| {
            r.get(0)
        })
        .unwrap()
    }

    fn art_of(conn: &Connection, id: i64) -> Option<String> {
        conn.query_row("SELECT art_automatic FROM songs WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    }

    fn fixture() -> (tempfile::TempDir, Arc<Database>, CoverManager) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
        let covers = CoverManager::new(Arc::clone(&db), dir.path().to_path_buf());
        (dir, db, covers)
    }

    #[test]
    fn test_folder_image_reaches_songs_without_a_cover_of_their_own() {
        let (_dir, db, covers) = fixture();
        let conn = db.pool.get().unwrap();
        let bare = add(&conn, "1.flac", "Album", None, false);
        let downloaded = add(&conn, "2.flac", "Album", Some("album-0.jpg"), false);
        let embedded = add(&conn, "3.flac", "Album", Some("album-1.jpg"), true);
        let chosen = add(&conn, "4.flac", "Album", None, false);
        conn.execute(
            "UPDATE songs SET art_manual = 'mine.jpg' WHERE id = ?1",
            [chosen],
        )
        .unwrap();
        let all = [bare, downloaded, embedded, chosen];

        let needing = songs_needing(&conn, &covers, &all, "v1").unwrap();
        assert_eq!(
            needing.iter().map(|n| n.song_id).collect::<Vec<_>>(),
            [bare, downloaded]
        );
        apply(&conn, &covers, &needing, b"image").unwrap();

        let first = art_of(&conn, bare).unwrap();
        assert_eq!(art_of(&conn, downloaded).as_deref(), Some(first.as_str()));
        assert_eq!(art_of(&conn, embedded).as_deref(), Some("album-1.jpg"));
        assert_eq!(art_of(&conn, chosen), None);

        // The same image isn't wanted again; a changed one replaces it.
        assert!(songs_needing(&conn, &covers, &all, "v1")
            .unwrap()
            .is_empty());
        let needing = songs_needing(&conn, &covers, &all, "v2").unwrap();
        apply(&conn, &covers, &needing, b"newer").unwrap();
        assert_ne!(art_of(&conn, bare), Some(first));
    }

    #[test]
    fn test_folder_image_goes_to_no_song_of_a_mixed_folder() {
        let (_dir, db, covers) = fixture();
        let conn = db.pool.get().unwrap();
        let blue = add(&conn, "1.flac", "Blue", None, false);
        let red = add(&conn, "2.flac", "Red", None, false);

        assert!(songs_needing(&conn, &covers, &[blue, red], "v1")
            .unwrap()
            .is_empty());
    }
}
