//! User-supplied cover art for albums, artists, playlists and radio stations (#2748).
//!
//! A custom cover is an image the user chose, normalized and copied into
//! `covers_dir` as `custom-<content hash>.<ext>`. It is app-internal (never
//! written to audio tags or music folders) and always beats automatic,
//! fetched and generated art, so it survives the source image being moved or
//! deleted and works the same for local files, remote sources and radio.
//!
//! Where the filename lives depends on the target, and that is this module's
//! secret:
//! - albums use `songs.art_manual` on every song of the album, because every
//!   existing reader (cards via `MAX(art_manual)`, now-playing, the OS media
//!   session) already honours it and rescans leave it alone;
//! - artists, playlists and radio stations use the `custom_covers` table.
//!   Radio stations cannot use `art_manual`: the station sync rewrites it with
//!   the favicon.
//!
//! The filename is a content hash, so a replacement always has a new URL (no
//! cache busting needed) and two targets given the same image share one file.
//! A file is deleted only once nothing references it.

use crate::covermanager::{detect_image_format_and_clean, downscale_for_cache};
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

/// Filename prefix of every custom cover in `covers_dir`.
pub const FILE_PREFIX: &str = "custom-";

/// Largest source image read, so a mistaken drop of a huge file can't exhaust memory.
const MAX_SOURCE_BYTES: u64 = 40 * 1024 * 1024;

/// Image extensions the app accepts for a custom cover.
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/// What a custom cover belongs to. `album_key` is the backend's composite
/// album identity (`songs.album_key`); the frontend passes it through rather
/// than recomputing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoverTarget {
    Album { album_key: String },
    Artist { key: String },
    Playlist { id: i64 },
    RadioStation { uuid: String },
}

impl CoverTarget {
    /// `(kind, key)` of the `custom_covers` row, or `None` for albums, which
    /// are stored on their songs.
    fn table_row(&self) -> Option<(&'static str, String)> {
        match self {
            CoverTarget::Album { .. } => None,
            CoverTarget::Artist { key } => Some(("artist", key.clone())),
            CoverTarget::Playlist { id } => Some(("playlist", id.to_string())),
            CoverTarget::RadioStation { uuid } => Some(("radio_station", uuid.clone())),
        }
    }

    /// The album key of an `Album` target; only called on the `table_row() == None` branch.
    fn album_key(&self) -> &str {
        match self {
            CoverTarget::Album { album_key } => album_key,
            _ => unreachable!("only album targets are stored on songs"),
        }
    }
}

/// One `custom_covers` row, for the frontend's lookup of artist, playlist and
/// radio station art.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomCover {
    pub kind: String,
    pub key: String,
    pub filename: String,
}

/// The filename of `target`'s custom cover, if it has one.
pub fn current(conn: &Connection, target: &CoverTarget) -> Result<Option<String>> {
    Ok(match target.table_row() {
        None => conn
            .query_row(
                "SELECT art_manual FROM songs
                 WHERE album_key = ?1 AND art_manual LIKE 'custom-%' LIMIT 1",
                params![target.album_key()],
                |row| row.get(0),
            )
            .optional()?,
        Some((kind, key)) => conn
            .query_row(
                "SELECT filename FROM custom_covers WHERE kind = ?1 AND key = ?2",
                params![kind, key],
                |row| row.get(0),
            )
            .optional()?,
    })
}

/// Every artist, playlist and radio station custom cover.
pub fn list(conn: &Connection) -> Result<Vec<CustomCover>> {
    let mut stmt = conn.prepare("SELECT kind, key, filename FROM custom_covers")?;
    let rows = stmt.query_map([], |row| {
        Ok(CustomCover {
            kind: row.get(0)?,
            key: row.get(1)?,
            filename: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Makes the image at `source` the custom cover of `target`, replacing any
/// previous one, and returns the stored filename. Fails, changing nothing,
/// when `source` is not a readable image.
pub fn set(
    conn: &Connection,
    covers_dir: &Path,
    target: &CoverTarget,
    source: &Path,
) -> Result<String> {
    if let CoverTarget::Album { album_key } = target {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM songs WHERE album_key = ?1)",
            params![album_key],
            |row| row.get(0),
        )?;
        if !exists {
            bail!("album not found in the library");
        }
    }
    let filename = store_image(covers_dir, source)?;
    let previous = current(conn, target)?;

    match target.table_row() {
        None => {
            conn.execute(
                "UPDATE songs SET art_manual = ?1 WHERE album_key = ?2",
                params![filename, target.album_key()],
            )?;
        }
        Some((kind, key)) => {
            conn.execute(
                "INSERT INTO custom_covers (kind, key, filename, updated_at)
                 VALUES (?1, ?2, ?3, strftime('%s', 'now'))
                 ON CONFLICT(kind, key) DO UPDATE SET
                    filename = excluded.filename, updated_at = excluded.updated_at",
                params![kind, key, filename],
            )?;
        }
    }

    if let Some(previous) = previous.filter(|p| *p != filename) {
        remove_if_unreferenced(conn, covers_dir, &previous);
    }
    record_target_change(conn, target);
    Ok(filename)
}

/// Removes `target`'s custom cover so its automatic art shows again. Clearing
/// a target that has none is a no-op, so callers never check first.
pub fn clear(conn: &Connection, covers_dir: &Path, target: &CoverTarget) -> Result<()> {
    let Some(previous) = current(conn, target)? else {
        return Ok(());
    };
    match target.table_row() {
        None => {
            conn.execute(
                "UPDATE songs SET art_manual = NULL
                 WHERE album_key = ?1 AND art_manual LIKE 'custom-%'",
                params![target.album_key()],
            )?;
        }
        Some((kind, key)) => {
            conn.execute(
                "DELETE FROM custom_covers WHERE kind = ?1 AND key = ?2",
                params![kind, key],
            )?;
        }
    }
    remove_if_unreferenced(conn, covers_dir, &previous);
    record_target_change(conn, target);
    Ok(())
}

/// Applies a synced custom cover binding for an album, artist, playlist or radio
/// station.
///
/// Validates `filename` and only installs a `Some(name)` binding once the file
/// exists in `covers_dir`, so the UI never points at a missing local blob.
/// Returns `true` when the stored binding changed.
pub fn apply_synced(
    conn: &Connection,
    covers_dir: &Path,
    target: &CoverTarget,
    filename: Option<&str>,
) -> Result<bool> {
    let previous = current(conn, target)?;
    match filename {
        None => {
            let Some(prev) = previous else {
                return Ok(false);
            };
            match target.table_row() {
                None => {
                    conn.execute(
                        "UPDATE songs SET art_manual = NULL
                         WHERE album_key = ?1 AND art_manual LIKE 'custom-%'",
                        params![target.album_key()],
                    )?;
                }
                Some((kind, key)) => {
                    conn.execute(
                        "DELETE FROM custom_covers WHERE kind = ?1 AND key = ?2",
                        params![kind, key],
                    )?;
                }
            }
            remove_if_unreferenced(conn, covers_dir, &prev);
            Ok(true)
        }
        Some(name) => {
            if !luminous_sync::is_valid_cover_filename(name) {
                log::warn!("Ignoring invalid synced custom cover filename: {name}");
                return Ok(false);
            }
            if !covers_dir.join(name).is_file() {
                return Ok(false);
            }
            if previous.as_deref() == Some(name) {
                return Ok(false);
            }
            match target.table_row() {
                None => {
                    let album_key = target.album_key();
                    let exists: bool = conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM songs WHERE album_key = ?1)",
                        params![album_key],
                        |row| row.get(0),
                    )?;
                    if !exists {
                        return Ok(false);
                    }
                    conn.execute(
                        "UPDATE songs SET art_manual = ?1 WHERE album_key = ?2",
                        params![name, album_key],
                    )?;
                }
                Some((kind, key)) => {
                    conn.execute(
                        "INSERT INTO custom_covers (kind, key, filename, updated_at)
                         VALUES (?1, ?2, ?3, strftime('%s', 'now'))
                         ON CONFLICT(kind, key) DO UPDATE SET
                            filename = excluded.filename, updated_at = excluded.updated_at",
                        params![kind, key, name],
                    )?;
                }
            }
            if let Some(prev) = previous {
                remove_if_unreferenced(conn, covers_dir, &prev);
            }
            Ok(true)
        }
    }
}

/// All valid `custom-*` filenames currently referenced by albums, artists,
/// playlists or radio stations.
pub fn synced_filenames(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT filename FROM custom_covers
         WHERE kind IN ('playlist', 'radio_station', 'artist')
         UNION
         SELECT art_manual FROM songs WHERE art_manual LIKE 'custom-%'",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        let name = row?;
        if luminous_sync::is_valid_cover_filename(&name) {
            out.insert(name);
        }
    }
    Ok(out)
}

/// Returns `(artist_keys, album_keys)` that currently have a custom cover,
/// used by the one-time publish pass for already-synced installs (#3015).
pub fn synced_artist_and_album_covers(conn: &Connection) -> Result<(Vec<String>, Vec<String>)> {
    let mut artists = Vec::new();
    let mut artist_stmt = conn.prepare("SELECT key FROM custom_covers WHERE kind = 'artist'")?;
    let artist_rows = artist_stmt.query_map([], |row| row.get::<_, String>(0))?;
    for row in artist_rows {
        let key = row?;
        if !key.trim().is_empty() {
            artists.push(key);
        }
    }

    let mut albums = Vec::new();
    let mut album_stmt = conn.prepare(
        "SELECT DISTINCT album_key FROM songs
         WHERE art_manual LIKE 'custom-%' AND COALESCE(album_key, '') != ''",
    )?;
    let album_rows = album_stmt.query_map([], |row| row.get::<_, String>(0))?;
    for row in album_rows {
        albums.push(row?);
    }

    Ok((artists, albums))
}

/// Returns `(playlist_ids, station_uuids)` that currently have a custom cover
/// row, used by the one-time publish pass for already-synced installs.
pub fn synced_targets_with_covers(conn: &Connection) -> Result<(Vec<i64>, Vec<String>)> {
    let mut playlists = Vec::new();
    let mut stations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT kind, key FROM custom_covers WHERE kind IN ('playlist', 'radio_station')",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (kind, key) = row?;
        match kind.as_str() {
            "playlist" => {
                if let Ok(id) = key.parse::<i64>() {
                    playlists.push(id);
                }
            }
            "radio_station" if !key.trim().is_empty() => {
                stations.push(key);
            }
            _ => {}
        }
    }
    Ok((playlists, stations))
}

/// Records the owning sync op when an album, artist, playlist or saved radio
/// station's custom cover changes. No-op when sync is disabled or suppressed.
pub fn record_target_change(conn: &Connection, target: &CoverTarget) {
    if !crate::sync::should_record(conn) {
        return;
    }
    match target {
        CoverTarget::Playlist { id } => {
            crate::sync::record_playlist_snapshot(conn, *id);
        }
        CoverTarget::RadioStation { uuid } => {
            let saved: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM radio_saved WHERE stationuuid = ?1)",
                    params![uuid],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            if !saved {
                return;
            }
            match crate::radio_directory::station_snapshot(conn, uuid) {
                Ok(Some(snapshot)) => {
                    crate::sync::record_best_effort(
                        conn,
                        luminous_sync::LocalChange::SetRadioStation {
                            station_uuid: uuid.clone(),
                            station: Some(snapshot),
                        },
                    );
                }
                Ok(None) => {}
                Err(e) => {
                    log::warn!("Failed to snapshot radio station {uuid} for cover sync: {e}");
                }
            }
        }
        CoverTarget::Artist { key } => {
            let value = current(conn, target).ok().flatten();
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetArtistProfileField {
                    artist_key: key.clone(),
                    field: luminous_sync::ArtistProfileField::CustomCoverHash,
                    value,
                },
            );
        }
        CoverTarget::Album { album_key } => {
            let value = current(conn, target).ok().flatten();
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetAlbumProfileField {
                    album_key: album_key.clone(),
                    field: luminous_sync::AlbumProfileField::CustomCoverHash,
                    value,
                },
            );
        }
    }
}

/// Deletes `custom-*` files in `covers_dir` that nothing references and that
/// are older than `grace` (a file may have just been written and not yet
/// stored). Catches the files left behind when a playlist is deleted or a
/// station unsaved, whose rows are removed by triggers. Returns the bytes
/// reclaimed and the number of files removed.
pub fn sweep_orphans(conn: &Connection, covers_dir: &Path, grace: Duration) -> Result<(u64, u32)> {
    let referenced = referenced_filenames(conn)?;
    let now = std::time::SystemTime::now();
    let (mut bytes, mut files) = (0u64, 0u32);
    let Ok(entries) = std::fs::read_dir(covers_dir) else {
        return Ok((0, 0));
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !name.starts_with(FILE_PREFIX) || referenced.contains(&name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let age = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .unwrap_or_default();
        if meta.is_file() && age >= grace && std::fs::remove_file(entry.path()).is_ok() {
            bytes += meta.len();
            files += 1;
        }
    }
    Ok((bytes, files))
}

pub(crate) fn referenced_filenames(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT filename FROM custom_covers
         UNION
         SELECT art_manual FROM songs WHERE art_manual LIKE 'custom-%'",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn remove_if_unreferenced(conn: &Connection, covers_dir: &Path, filename: &str) {
    let in_use = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM custom_covers WHERE filename = ?1)
                 OR EXISTS(SELECT 1 FROM songs WHERE art_manual = ?1)",
            params![filename],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(true);
    if !in_use {
        // Best effort: an orphan left here is picked up by `sweep_orphans`.
        let _ = std::fs::remove_file(covers_dir.join(filename));
    }
}

/// Validates the image at `source`, normalizes it like every other cached
/// cover (shrunk to the cache bound, formats unified) and writes it to
/// `covers_dir` under its content hash. Returns the filename.
fn store_image(covers_dir: &Path, source: &Path) -> Result<String> {
    let meta = std::fs::metadata(source).context("cannot read the image file")?;
    if !meta.is_file() {
        bail!("not a file");
    }
    if meta.len() > MAX_SOURCE_BYTES {
        bail!("image is too large");
    }
    let bytes = std::fs::read(source).context("cannot read the image file")?;
    let (cleaned, _, _) = detect_image_format_and_clean(&bytes);
    image::load_from_memory(cleaned).context("not a supported image")?;

    let (data, ext) = downscale_for_cache(&bytes);
    let digest = Sha256::digest(&data);
    let hash: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let filename = format!("{FILE_PREFIX}{hash}.{ext}");

    std::fs::create_dir_all(covers_dir)?;
    let dest = covers_dir.join(&filename);
    if !dest.exists() {
        std::fs::write(&dest, &data).context("cannot write the cover")?;
    }
    Ok(filename)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE songs (id INTEGER PRIMARY KEY, album_key TEXT, art_manual TEXT);
             CREATE TABLE playlists (id INTEGER PRIMARY KEY);
             CREATE TABLE radio_saved (stationuuid TEXT PRIMARY KEY);",
        )
        .unwrap();
        conn.execute_batch(crate::db::CUSTOM_COVERS_SCHEMA).unwrap();
        conn
    }

    /// A tiny solid-color PNG whose bytes differ with `shade`.
    fn write_png(dir: &Path, name: &str, shade: u8) -> std::path::PathBuf {
        let path = dir.join(name);
        image::RgbImage::from_pixel(8, 8, image::Rgb([shade, 40, 90]))
            .save(&path)
            .unwrap();
        path
    }

    fn custom_files(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with(FILE_PREFIX))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn set_replace_and_clear_a_table_target() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        let target = CoverTarget::Playlist { id: 7 };

        let first = set(&conn, &covers, &target, &write_png(dir.path(), "a.png", 10)).unwrap();
        assert_eq!(current(&conn, &target).unwrap(), Some(first.clone()));

        let second = set(
            &conn,
            &covers,
            &target,
            &write_png(dir.path(), "b.png", 200),
        )
        .unwrap();
        assert_ne!(first, second);
        assert_eq!(
            custom_files(&covers),
            vec![second.clone()],
            "old file removed"
        );

        clear(&conn, &covers, &target).unwrap();
        assert_eq!(current(&conn, &target).unwrap(), None);
        assert!(custom_files(&covers).is_empty());
        clear(&conn, &covers, &target).unwrap();
    }

    #[test]
    fn setting_the_same_image_twice_keeps_one_file() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        let target = CoverTarget::Playlist { id: 4 };
        let img = write_png(dir.path(), "a.png", 7);

        let first = set(&conn, &covers, &target, &img).unwrap();
        let second = set(&conn, &covers, &target, &img).unwrap();
        assert_eq!(first, second);
        assert_eq!(custom_files(&covers), vec![first.clone()]);
        assert_eq!(current(&conn, &target).unwrap(), Some(first));
    }

    #[test]
    fn album_art_goes_on_every_song_of_the_album() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        conn.execute_batch("INSERT INTO songs (album_key) VALUES ('a'), ('a'), ('b');")
            .unwrap();
        let target = CoverTarget::Album {
            album_key: "a".into(),
        };

        let name = set(&conn, &covers, &target, &write_png(dir.path(), "a.png", 1)).unwrap();
        let tagged: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE art_manual = ?1",
                [&name],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tagged, 2);

        clear(&conn, &covers, &target).unwrap();
        assert_eq!(current(&conn, &target).unwrap(), None);
        assert!(custom_files(&covers).is_empty());
    }

    #[test]
    fn unknown_album_is_an_error_and_writes_nothing() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        let target = CoverTarget::Album {
            album_key: "nope".into(),
        };
        assert!(set(&conn, &covers, &target, &write_png(dir.path(), "a.png", 1)).is_err());
        assert!(!covers.exists() || custom_files(&covers).is_empty());
    }

    #[test]
    fn rejects_a_file_that_is_not_an_image() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        let bad = dir.path().join("notes.png");
        std::fs::write(&bad, b"definitely not an image").unwrap();
        let target = CoverTarget::Artist { key: "X".into() };
        assert!(set(&conn, &covers, &target, &bad).is_err());
        assert_eq!(current(&conn, &target).unwrap(), None);
    }

    #[test]
    fn artist_keys_are_case_insensitive() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        let img = write_png(dir.path(), "a.png", 5);
        set(
            &conn,
            &covers,
            &CoverTarget::Artist {
                key: "The War on Drugs".into(),
            },
            &img,
        )
        .unwrap();
        let other = CoverTarget::Artist {
            key: "The War On Drugs".into(),
        };
        assert!(current(&conn, &other).unwrap().is_some());
        set(&conn, &covers, &other, &write_png(dir.path(), "b.png", 9)).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1, "one row for both spellings");
    }

    #[test]
    fn a_shared_file_survives_until_its_last_user_clears_it() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        let img = write_png(dir.path(), "a.png", 5);
        let (p1, p2) = (
            CoverTarget::Playlist { id: 1 },
            CoverTarget::Playlist { id: 2 },
        );
        set(&conn, &covers, &p1, &img).unwrap();
        set(&conn, &covers, &p2, &img).unwrap();
        assert_eq!(custom_files(&covers).len(), 1);
        clear(&conn, &covers, &p1).unwrap();
        assert_eq!(custom_files(&covers).len(), 1);
        clear(&conn, &covers, &p2).unwrap();
        assert!(custom_files(&covers).is_empty());
    }

    #[test]
    fn deleting_a_playlist_or_station_drops_its_row_and_the_sweep_its_file() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        conn.execute_batch(
            "INSERT INTO playlists (id) VALUES (3); INSERT INTO radio_saved VALUES ('u-1');",
        )
        .unwrap();
        let img = write_png(dir.path(), "a.png", 5);
        set(&conn, &covers, &CoverTarget::Playlist { id: 3 }, &img).unwrap();
        set(
            &conn,
            &covers,
            &CoverTarget::RadioStation { uuid: "u-1".into() },
            &write_png(dir.path(), "b.png", 6),
        )
        .unwrap();

        conn.execute_batch("DELETE FROM playlists WHERE id = 3; DELETE FROM radio_saved;")
            .unwrap();
        assert!(list(&conn).unwrap().is_empty());
        let (_, files) = sweep_orphans(&conn, &covers, Duration::ZERO).unwrap();
        assert_eq!(files, 2);
        assert!(custom_files(&covers).is_empty());
    }

    /// A rescan re-upserts every song; the custom cover rides on `songs.art_manual`, which the
    /// upsert must leave alone, or every custom album cover would vanish on the next scan.
    #[test]
    fn a_rescan_keeps_custom_album_art() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::Database::new(dir.path().join("data")).unwrap();
        let conn = db.pool.get().unwrap();
        let song = crate::models::Song {
            path: Some("a.mp3".into()),
            album: Some("Foo".into()),
            artist: Some("The Band".into()),
            source: crate::models::SongSource::LocalFile,
            filetype: crate::models::FileType::Mp3,
            ..Default::default()
        };
        crate::collection::upsert_song(&conn, &song).unwrap();
        let album_key: String = conn
            .query_row("SELECT album_key FROM songs", [], |r| r.get(0))
            .unwrap();
        let target = CoverTarget::Album { album_key };
        let covers = dir.path().join("covers");
        let name = set(&conn, &covers, &target, &write_png(dir.path(), "a.png", 3)).unwrap();

        let rescanned = crate::models::Song {
            title: Some("Renamed".into()),
            mtime: Some(12345),
            ..song
        };
        crate::collection::upsert_song(&conn, &rescanned).unwrap();

        assert_eq!(current(&conn, &target).unwrap(), Some(name));
    }

    #[test]
    fn sweep_keeps_young_and_referenced_files() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        set(
            &conn,
            &covers,
            &CoverTarget::Playlist { id: 1 },
            &write_png(dir.path(), "a.png", 5),
        )
        .unwrap();
        let (_, files) = sweep_orphans(&conn, &covers, Duration::ZERO).unwrap();
        assert_eq!(files, 0);
        std::fs::write(covers.join("custom-young.jpg"), b"x").unwrap();
        let (_, files) = sweep_orphans(&conn, &covers, Duration::from_secs(600)).unwrap();
        assert_eq!(files, 0);
    }

    #[test]
    fn apply_synced_validates_name_requires_local_file_and_clears() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        std::fs::create_dir_all(&covers).unwrap();
        let target = CoverTarget::Playlist { id: 9 };

        // Invalid filename is ignored.
        assert!(!apply_synced(&conn, &covers, &target, Some("../bad.jpg")).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), None);

        // Valid filename missing on disk leaves the binding unset.
        let valid = "custom-0123456789abcdef.png";
        assert!(!apply_synced(&conn, &covers, &target, Some(valid)).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), None);

        // Once the blob exists locally, apply_synced installs it idempotently.
        std::fs::write(covers.join(valid), b"png-bytes").unwrap();
        assert!(apply_synced(&conn, &covers, &target, Some(valid)).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), Some(valid.to_string()));
        assert!(!apply_synced(&conn, &covers, &target, Some(valid)).unwrap());

        // Clearing removes both the row and the unreferenced file.
        assert!(apply_synced(&conn, &covers, &target, None).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), None);
        assert!(!covers.join(valid).exists());
        assert!(!apply_synced(&conn, &covers, &target, None).unwrap());
    }

    #[test]
    fn apply_synced_album_validates_requires_song_and_clears() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        std::fs::create_dir_all(&covers).unwrap();
        let valid = "custom-abcdef0123456789.png";
        std::fs::write(covers.join(valid), b"png-bytes").unwrap();

        let target = CoverTarget::Album {
            album_key: "artist a\u{1f}album a".into(),
        };

        // Unknown album is a no-op and does not error.
        assert!(!apply_synced(&conn, &covers, &target, Some(valid)).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), None);

        // Once matching songs exist, apply_synced updates all of them.
        conn.execute_batch(
            "INSERT INTO songs (album_key, art_manual) VALUES
                ('artist a\u{1f}album a', NULL),
                ('artist a\u{1f}album a', 'manual-non-custom.jpg'),
                ('other\u{1f}album', 'keep-me.jpg');",
        )
        .unwrap();

        assert!(apply_synced(&conn, &covers, &target, Some(valid)).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), Some(valid.to_string()));
        assert!(!apply_synced(&conn, &covers, &target, Some(valid)).unwrap());

        let updated: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM songs WHERE art_manual = ?1",
                [valid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated, 2);

        // Invalid filename is ignored.
        assert!(!apply_synced(&conn, &covers, &target, Some("../bad.jpg")).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), Some(valid.to_string()));

        // Clearing removes art_manual on the album and deletes the unreferenced file.
        assert!(apply_synced(&conn, &covers, &target, None).unwrap());
        assert_eq!(current(&conn, &target).unwrap(), None);
        assert!(!covers.join(valid).exists());

        let other: String = conn
            .query_row(
                "SELECT art_manual FROM songs WHERE album_key = 'other\u{1f}album'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(other, "keep-me.jpg");
    }

    #[test]
    fn synced_filenames_includes_artists_and_albums() {
        let (dir, conn) = (tempfile::tempdir().unwrap(), conn());
        let covers = dir.path().join("covers");
        conn.execute_batch(
            "INSERT INTO songs (album_key, art_manual) VALUES ('artist a\u{1f}album a', NULL);",
        )
        .unwrap();

        let artist_name = set(
            &conn,
            &covers,
            &CoverTarget::Artist {
                key: "Artist A".into(),
            },
            &write_png(dir.path(), "artist.png", 10),
        )
        .unwrap();
        let album_name = set(
            &conn,
            &covers,
            &CoverTarget::Album {
                album_key: "artist a\u{1f}album a".into(),
            },
            &write_png(dir.path(), "album.png", 20),
        )
        .unwrap();

        let names = synced_filenames(&conn).unwrap();
        assert!(names.contains(&artist_name));
        assert!(names.contains(&album_name));

        let (artists, albums) = synced_artist_and_album_covers(&conn).unwrap();
        assert_eq!(artists, vec!["Artist A".to_string()]);
        assert_eq!(albums, vec!["artist a\u{1f}album a".to_string()]);
    }
}
