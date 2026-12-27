//! Whether the welcome screen can offer "Quick start": adding the OS Music
//! folder in one click.
//!
//! The check only lists folders and reads file attributes. It never opens a
//! file and never creates the folder.

use crate::collection::{is_audio_file, is_reserved_dir_name};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// The folder to offer, or `None` when there is nothing safe to add: no Music
/// folder, one that is really the home folder, no playable songs in it, or any
/// song that is online-only. A scan reads every song's tags, which would make
/// OneDrive (or any Files On-Demand provider) download all of those.
pub fn offered_folder(music: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    let music = music?;
    if home.is_some_and(|home| same_folder(&music, &home)) {
        return None;
    }

    let mut has_song = false;
    let entries = WalkDir::new(&music)
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !is_reserved_dir_name(e.file_name()));
    for entry in entries.filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() || !is_audio_file(entry.path()) {
            continue;
        }
        if is_online_only(&entry.metadata().ok()?) {
            return None;
        }
        has_song = true;
    }
    has_song.then_some(music)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Whether reading the file would first download it.
#[cfg(windows)]
fn is_online_only(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(not(windows))]
fn is_online_only(_metadata: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn offers_a_music_folder_with_songs_in_subfolders() {
        let dir = tempdir().unwrap();
        let music = dir.path().join("Music");
        touch(&music.join("Artist/Album/01.flac"));

        assert_eq!(
            offered_folder(Some(music.clone()), Some(dir.path().to_path_buf())),
            Some(music)
        );
    }

    #[test]
    fn offers_nothing_without_playable_songs() {
        let dir = tempdir().unwrap();
        let music = dir.path().join("Music");
        assert_eq!(offered_folder(Some(music.clone()), None), None);
        assert!(!music.exists(), "the folder is never created");

        touch(&music.join("cover.jpg"));
        touch(&music.join("Duplicates/01.mp3"));
        assert_eq!(offered_folder(Some(music), None), None);
        assert_eq!(offered_folder(None, None), None);
    }

    #[test]
    fn offers_nothing_when_the_music_folder_is_the_home_folder() {
        let home = tempdir().unwrap();
        touch(&home.path().join("01.mp3"));

        assert_eq!(
            offered_folder(Some(home.path().to_path_buf()), Some(home.path().join("."))),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn offers_nothing_when_a_song_is_online_only() {
        let dir = tempdir().unwrap();
        touch(&dir.path().join("local.mp3"));
        let cloud = dir.path().join("cloud.mp3");
        touch(&cloud);
        // The offline attribute is the one of the three that can be set by hand.
        let status = std::process::Command::new("attrib")
            .arg("+O")
            .arg(&cloud)
            .status()
            .unwrap();
        assert!(status.success());

        assert_eq!(offered_folder(Some(dir.path().to_path_buf()), None), None);
    }
}
