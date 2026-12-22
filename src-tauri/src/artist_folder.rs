//! Which folders on disk belong to an artist: the one answer behind reading
//! `artist.jpg`/logo/banner and reading or writing `artist.md` (#3109). A
//! caller must not work the folder out from a song path itself — a song can be
//! a guest spot in someone else's folder, one disc of an album, or loose in the
//! library folder.
//!
//! A folder is the artist's when it isn't a library folder and is either named
//! after them or holds only their songs, at any depth. A folder that contains a
//! library folder has to be named after them: the rest of what's in it is
//! outside the library, so the songs can't vouch for it. Candidates are the
//! folder above each of their albums, plus a song's own folder when it's named
//! after them (`Artist/song.flac`).

use crate::library_paths;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The artist's folders, best first: folders named after them, then those with
/// more of their own songs. Empty when no folder is clearly theirs.
///
/// Answers from the database alone, so a folder may be missing on disk (an
/// unplugged drive).
pub fn artist_folders(conn: &Connection, artist: &str) -> Result<Vec<PathBuf>> {
    let artist = artist.trim();
    if artist.is_empty() {
        return Ok(Vec::new());
    }

    let library_folders: HashSet<String> = conn
        .prepare("SELECT path FROM directories")?
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(|r| r.ok())
        .map(|p| library_paths::key(&p))
        .collect();

    let mut albums: HashMap<PathBuf, Candidate> = HashMap::new();
    let sql = format!(
        "SELECT path, COALESCE(NULLIF(album_artist, ''), artist) FROM songs
         WHERE (album_artist = ?1 COLLATE NOCASE OR artist = ?1 COLLATE NOCASE)
           AND path IS NOT NULL
           AND (source IN ({}) OR source IS NULL)",
        *crate::models::FILE_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params![artist])?;
    while let Some(row) = rows.next()? {
        let path: String = row.get(0)?;
        if path.contains("://") {
            continue;
        }
        let owner: Option<String> = row.get(1)?;
        let own = owner.is_some_and(|o| same_artist(&o, artist));
        let Some(mut dir) = Path::new(&path).parent() else {
            continue;
        };
        if dir
            .file_name()
            .is_some_and(|n| library_paths::is_disc_folder_name(&n.to_string_lossy()))
        {
            dir = dir.parent().unwrap_or(dir);
        }
        let songs = albums.entry(dir.to_path_buf()).or_default();
        if own {
            songs.own += 1;
        } else {
            songs.guest += 1;
        }
    }

    let is_library =
        |dir: &Path| library_folders.contains(&library_paths::key(&dir.to_string_lossy()));
    let mut parents: HashMap<PathBuf, Candidate> = HashMap::new();
    for (album_dir, songs) in &albums {
        if let Some(parent) = album_dir.parent() {
            let entry = parents.entry(parent.to_path_buf()).or_default();
            entry.own += songs.own;
            entry.guest += songs.guest;
        }
    }

    let mut accepted: Vec<(bool, Candidate, PathBuf)> = Vec::new();
    for (dir, songs) in parents {
        if dir.as_os_str().is_empty() || is_library(&dir) {
            continue;
        }
        let named = is_named_after(&dir, artist);
        let key = library_paths::key(&dir.to_string_lossy());
        let contains_library = library_folders
            .iter()
            .any(|folder| library_paths::is_under_key(folder, &key));
        if named || (!contains_library && holds_only(conn, &dir, artist)?) {
            accepted.push((named, songs, dir));
        }
    }

    // A song folder named after the artist counts unless the folder above it is
    // named after them too: that one is the artist folder, and this is a
    // self-titled album. An unnamed folder above (`Rock/Band`) doesn't outrank it.
    let listed: HashSet<PathBuf> = accepted.iter().map(|(_, _, d)| d.clone()).collect();
    let named_above: HashSet<PathBuf> = accepted
        .iter()
        .filter(|(named, _, _)| *named)
        .map(|(_, _, d)| d.clone())
        .collect();
    for (dir, songs) in albums {
        let covered =
            listed.contains(&dir) || dir.parent().is_some_and(|p| named_above.contains(p));
        if !covered && !is_library(&dir) && is_named_after(&dir, artist) {
            accepted.push((true, songs, dir));
        }
    }

    accepted.sort_by(|a, b| (b.0, b.1.own, b.1.guest, &a.2).cmp(&(a.0, a.1.own, a.1.guest, &b.2)));
    Ok(accepted.into_iter().map(|(_, _, dir)| dir).collect())
}

/// How many of the artist's songs led to a candidate folder.
#[derive(Default)]
struct Candidate {
    own: usize,
    guest: usize,
}

fn same_artist(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Whether the folder's name is the artist's, ignoring case and punctuation:
/// file systems can't hold `AC/DC`, so it's stored as `AC_DC` and the like.
fn is_named_after(dir: &Path, artist: &str) -> bool {
    let letters = |s: &str| -> String {
        let kept: String = s
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        // A name of symbols alone (`!!!`) has to match as written.
        if kept.is_empty() {
            s.trim().to_lowercase()
        } else {
            kept
        }
    };
    dir.file_name()
        .is_some_and(|n| letters(&n.to_string_lossy()) == letters(artist))
}

/// Whether every local song under `dir`, at any depth, is by `artist` (by
/// album artist where there is one).
fn holds_only(conn: &Connection, dir: &Path, artist: &str) -> Result<bool> {
    let dir = dir.to_string_lossy();
    let dir = dir.trim_end_matches(['/', '\\']);
    // Stored paths may use either separator. A range per spelling uses the
    // path index, which `LIKE` wouldn't, and needs no wildcard escaping.
    let back = format!("{}\\", dir.replace('/', "\\"));
    let forward = format!("{}/", dir.replace('\\', "/"));
    let end = |prefix: &str| format!("{prefix}{}", char::MAX);
    let sql = format!(
        "SELECT COALESCE(NULLIF(album_artist, ''), artist) FROM songs
         WHERE ((path >= ?1 AND path < ?2) OR (path >= ?3 AND path < ?4))
           AND (source IN ({}) OR source IS NULL)",
        *crate::models::FILE_SOURCES_SQL
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params![back, end(&back), forward, end(&forward)])?;
    let mut any = false;
    while let Some(row) = rows.next()? {
        let owner: Option<String> = row.get(0)?;
        if !owner.is_some_and(|o| same_artist(&o, artist)) {
            return Ok(false);
        }
        any = true;
    }
    Ok(any)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A library rooted at `/music` holding `(path, artist, album_artist)`.
    fn library(songs: &[(&str, &str, &str)]) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE directories (path TEXT);
             CREATE TABLE songs (path TEXT, artist TEXT, album_artist TEXT, source INTEGER);
             INSERT INTO directories VALUES ('/music');",
        )
        .unwrap();
        for (path, artist, album_artist) in songs {
            conn.execute(
                "INSERT INTO songs VALUES (?1, ?2, ?3, NULL)",
                params![path, artist, album_artist],
            )
            .unwrap();
        }
        conn
    }

    fn folders(conn: &Connection, artist: &str) -> Vec<String> {
        artist_folders(conn, artist)
            .unwrap()
            .iter()
            .map(|p| library_paths::key(&p.to_string_lossy()))
            .collect()
    }

    fn keys(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| library_paths::key(p)).collect()
    }

    #[test]
    fn disc_folders_are_stepped_over() {
        let conn = library(&[
            ("/music/Band/Album/CD1/a.flac", "Band", ""),
            ("/music/Band/Album/CD2/b.flac", "Band", ""),
        ]);
        assert_eq!(folders(&conn, "Band"), keys(&["/music/Band"]));
    }

    #[test]
    fn a_guest_spot_never_lends_the_hosts_folder() {
        let conn = library(&[
            ("/music/Host/Album/a.flac", "Guest", "Host"),
            ("/music/Guest/Own/b.flac", "Guest", ""),
        ]);
        assert_eq!(folders(&conn, "Guest"), keys(&["/music/Guest"]));
        assert_eq!(folders(&conn, "Host"), keys(&["/music/Host"]));
    }

    #[test]
    fn an_album_in_the_library_folder_gives_no_artist_folder() {
        let conn = library(&[("/music/Album/a.flac", "Band", "")]);
        assert!(folders(&conn, "Band").is_empty());
    }

    #[test]
    fn songs_directly_in_the_artist_folder() {
        let conn = library(&[("/music/Band/a.flac", "Band", "")]);
        assert_eq!(folders(&conn, "Band"), keys(&["/music/Band"]));
    }

    #[test]
    fn a_folder_named_after_the_artist_may_hold_featured_tracks() {
        let conn = library(&[
            ("/music/AC_DC/Album/a.flac", "AC/DC", ""),
            ("/music/AC_DC/Album/b.flac", "AC/DC feat. Guest", ""),
        ]);
        assert_eq!(folders(&conn, "AC/DC"), keys(&["/music/AC_DC"]));
        assert!(folders(&conn, "AC/DC feat. Guest").is_empty());
    }

    #[test]
    fn a_self_titled_album_stays_below_the_artist_folder() {
        let conn = library(&[("/music/Band/Band/a.flac", "Band", "")]);
        assert_eq!(folders(&conn, "Band"), keys(&["/music/Band"]));
    }

    #[test]
    fn every_library_folder_of_the_artist_is_listed_fullest_first() {
        let conn = library(&[
            ("/music/Band/Album/a.flac", "Band", ""),
            ("/other/Band/Album/b.flac", "Band", ""),
            ("/other/Band/Album/c.flac", "Band", ""),
        ]);
        assert_eq!(
            folders(&conn, "band"),
            keys(&["/other/Band", "/music/Band"])
        );
    }

    #[test]
    fn a_library_folder_is_never_an_artist_folder() {
        let conn = library(&[("/music/Band/Album/a.flac", "Band", "")]);
        conn.execute("INSERT INTO directories VALUES ('/music/Band/')", [])
            .unwrap();
        assert!(folders(&conn, "Band").is_empty());
    }

    #[test]
    fn a_named_folder_outranks_an_unnamed_one_around_it() {
        let conn = library(&[("/music/Rock/Band/a.flac", "Band", "")]);
        assert_eq!(
            folders(&conn, "Band"),
            keys(&["/music/Rock/Band", "/music/Rock"])
        );
    }

    #[test]
    fn a_folder_around_a_library_folder_must_be_named_after_the_artist() {
        let conn = library(&[
            ("/downloads/Album/a.flac", "Band", ""),
            ("/elsewhere/Band/Album/b.flac", "Band", ""),
        ]);
        conn.execute_batch(
            "INSERT INTO directories VALUES ('/downloads/Album');
             INSERT INTO directories VALUES ('/elsewhere/Band/Album');",
        )
        .unwrap();
        assert_eq!(folders(&conn, "Band"), keys(&["/elsewhere/Band"]));
    }

    #[test]
    fn a_shared_folder_belongs_to_nobody() {
        let conn = library(&[
            ("/music/Mixed/One/a.flac", "Band", ""),
            ("/music/Mixed/Two/b.flac", "Other", ""),
        ]);
        assert!(folders(&conn, "Band").is_empty());
    }
}
