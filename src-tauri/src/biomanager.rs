//! Artist/album bio sidecar files (`artist.md`, `album.md`).
//!
//! Bios follow the same folder convention as artwork (#98): `album.md` sits
//! in the album folder ([`album_folders`]); `artist.md` sits in the artist's folder ([`crate::artist_folder`]),
//! right where `artist.jpg` lives. That
//! means a curated bio travels with the library folder itself — copy, sync,
//! or share the folder and another Luminous instance (or a human with a text
//! editor) picks it up the same way it already picks up folder artwork.
//!
//! The `artist_profiles`/`album_profiles` DB tables remain the fast-lookup
//! cache the UI reads from; these files are the portable source callers
//! mirror writes to and adopt from when the DB cache is empty.

use crate::library_paths;
use anyhow::Result;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const ARTIST_BIO_FILENAME: &str = "artist.md";
pub const ALBUM_BIO_FILENAME: &str = "album.md";

/// The folders that can hold an album's `album.md`, best first: the album
/// folders (most songs first), then its disc folders, where a file may already
/// sit. A library folder is never taken for the folder above a disc.
///
/// `library_folders` are [`library_paths::key`]s.
pub fn album_folders(song_paths: &[String], library_folders: &HashSet<String>) -> Vec<PathBuf> {
    let mut album_dirs: HashMap<&Path, usize> = HashMap::new();
    let mut disc_dirs: Vec<&Path> = Vec::new();
    for song_dir in song_paths.iter().filter_map(|p| Path::new(p).parent()) {
        let mut album = library_paths::album_folder(song_dir);
        if library_folders.contains(&library_paths::key(&album.to_string_lossy())) {
            album = song_dir;
        }
        *album_dirs.entry(album).or_default() += 1;
        if album != song_dir {
            disc_dirs.push(song_dir);
        }
    }
    let mut album_dirs: Vec<(&Path, usize)> = album_dirs.into_iter().collect();
    album_dirs.sort_by(|a, b| (b.1, a.0).cmp(&(a.1, b.0)));
    disc_dirs.sort_unstable();
    disc_dirs.dedup();
    album_dirs
        .into_iter()
        .map(|(dir, _)| dir)
        .chain(disc_dirs)
        .map(Path::to_path_buf)
        .collect()
}

/// Read a bio file's contents (trimmed), or `None` if it's missing, empty, or
/// unreadable.
pub fn read_bio(dir: &Path, filename: &str) -> Option<String> {
    let text = fs::read_to_string(dir.join(filename)).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Write `content` to a bio file in `dir`, creating the directory if it
/// somehow doesn't exist yet.
pub fn write_bio(dir: &Path, filename: &str, content: &str) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(filename), content)?;
    Ok(())
}

/// Remove a bio file, if present. Not an error if it's already gone.
pub fn remove_bio(dir: &Path, filename: &str) -> Result<()> {
    let path = dir.join(filename);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(songs: &[&str], library: &[&str]) -> Vec<PathBuf> {
        let songs: Vec<String> = songs.iter().map(ToString::to_string).collect();
        let library = library.iter().map(|p| library_paths::key(p)).collect();
        album_folders(&songs, &library)
    }

    #[test]
    fn test_album_folders_put_the_album_folder_before_its_discs() {
        assert_eq!(
            folders(
                &["/music/A/Album/CD2/1.flac", "/music/A/Album/CD1/1.flac"],
                &["/music"]
            ),
            ["/music/A/Album", "/music/A/Album/CD1", "/music/A/Album/CD2"].map(PathBuf::from)
        );
        assert_eq!(
            folders(&["/music/A/Album/1.flac"], &["/music"]),
            [PathBuf::from("/music/A/Album")]
        );
    }

    #[test]
    fn test_album_folders_never_step_up_into_a_library_folder() {
        assert_eq!(
            folders(&["/music/CD1/1.flac"], &["/music"]),
            [PathBuf::from("/music/CD1")]
        );
    }

    #[test]
    fn test_read_bio_missing_file_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_bio(dir.path(), ALBUM_BIO_FILENAME), None);
    }

    #[test]
    fn test_read_bio_blank_file_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(ARTIST_BIO_FILENAME), "   \n\n  ").unwrap();
        assert_eq!(read_bio(dir.path(), ARTIST_BIO_FILENAME), None);
    }

    #[test]
    fn test_write_then_read_bio_round_trips_trimmed_content() {
        let dir = tempfile::tempdir().unwrap();
        write_bio(dir.path(), ARTIST_BIO_FILENAME, "  A short bio.  \n").unwrap();
        assert_eq!(
            read_bio(dir.path(), ARTIST_BIO_FILENAME),
            Some("A short bio.".to_string())
        );
    }

    #[test]
    fn test_remove_bio_deletes_existing_file_and_is_noop_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        write_bio(dir.path(), ALBUM_BIO_FILENAME, "notes").unwrap();
        assert!(dir.path().join(ALBUM_BIO_FILENAME).exists());
        remove_bio(dir.path(), ALBUM_BIO_FILENAME).unwrap();
        assert!(!dir.path().join(ALBUM_BIO_FILENAME).exists());
        remove_bio(dir.path(), ALBUM_BIO_FILENAME).unwrap();
    }
}
