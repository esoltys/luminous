//! The mirror of one drive's folders, audio files and folder images, and
//! which library song each audio file holds. Every change made here is
//! remembered and written back by [`DriveTree::save`].

use std::collections::{HashMap, HashSet};

use luminous_remote::onedrive::DeltaItem;
use rusqlite::{params, Connection};

use super::{MAX_FOLDER_ART_BYTES, REREAD_VERSION};
use crate::covermanager::{best_folder_art, folder_art_rank};
use crate::models::FileType;

/// An audio file whose tags have to be read.
pub(super) struct ProbeTarget {
    pub(super) item_id: String,
    pub(super) name: String,
    pub(super) size: u64,
    pub(super) version: Option<String>,
}

/// What [`DriveTree::plan`] found.
#[derive(Default)]
pub(super) struct Plan {
    /// Songs whose file is in no picked folder any more.
    pub(super) gone: Vec<i64>,
    /// Songs whose file is unchanged.
    pub(super) still_available: Vec<i64>,
    pub(super) to_probe: Vec<ProbeTarget>,
    /// Some of `to_probe` are read again only to repair their covers (#3139).
    pub(super) cover_repair: bool,
}

/// A folder's image and the library songs beside it.
pub(super) struct FolderCover {
    pub(super) art_id: String,
    pub(super) version: String,
    pub(super) songs: Vec<i64>,
}

/// One mirrored drive item: a folder, an audio file or a folder image.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node {
    parent_id: Option<String>,
    name: String,
    is_folder: bool,
    /// Current content version (`cTag`, else `eTag`).
    version: Option<String>,
    size: u64,
    /// The version whose tags the library song holds.
    probed_version: Option<String>,
    song_id: Option<i64>,
}

impl Node {
    fn is_audio(&self) -> bool {
        !self.is_folder
            && crate::remote_probe::detect_filetype_from_url(&self.name) != FileType::Unknown
    }

    fn is_folder_art(&self) -> bool {
        !self.is_folder && folder_art_rank(std::path::Path::new(&self.name)).is_some()
    }

    fn needs_probe(&self) -> bool {
        self.song_id.is_none() || self.probed_version != self.version
    }
}

/// The drive's folders, audio files and folder images by item id, as the
/// delta feed last described them.
#[derive(Debug, Default)]
pub(super) struct DriveTree {
    nodes: HashMap<String, Node>,
    /// Ids changed since loading, to write back.
    dirty: HashSet<String>,
    /// Ids removed since loading, to delete.
    removed: HashSet<String>,
}

impl DriveTree {
    /// Applies a delta feed. `full` means the feed enumerates the whole drive,
    /// so anything it doesn't mention is gone. Returns the song ids of audio
    /// files that disappeared.
    pub(super) fn apply(&mut self, items: &[DeltaItem], full: bool) -> Vec<i64> {
        let mut gone_songs = Vec::new();
        let mut seen = HashSet::new();
        for item in items {
            seen.insert(item.id.clone());
            if item.deleted.is_some() {
                self.remove(&item.id, &mut gone_songs);
                continue;
            }
            let Some(name) = item.name.clone() else {
                continue;
            };
            let is_folder = item.folder.is_some() || item.root.is_some();
            let parent_id = if item.root.is_some() {
                None
            } else {
                item.parent_reference.as_ref().and_then(|p| p.id.clone())
            };
            let candidate = Node {
                parent_id,
                name,
                is_folder,
                version: item.content_version().map(str::to_string),
                size: item.size.unwrap_or(0),
                probed_version: None,
                song_id: None,
            };
            if !(candidate.is_folder || candidate.is_audio() || candidate.is_folder_art()) {
                // Renamed to something that isn't music, or never was.
                self.remove(&item.id, &mut gone_songs);
                continue;
            }
            let node = match self.nodes.get(&item.id) {
                Some(old) if !old.is_folder && !candidate.is_folder => Node {
                    probed_version: old.probed_version.clone(),
                    song_id: old.song_id,
                    ..candidate
                },
                _ => candidate,
            };
            self.removed.remove(&item.id);
            self.dirty.insert(item.id.clone());
            self.nodes.insert(item.id.clone(), node);
        }
        if full {
            let stale: Vec<String> = self
                .nodes
                .keys()
                .filter(|id| !seen.contains(*id))
                .cloned()
                .collect();
            for id in stale {
                self.remove(&id, &mut gone_songs);
            }
        }
        gone_songs
    }

    /// What a scan of the picked folders `roots` has to do.
    pub(super) fn plan(&self, roots: &HashSet<String>) -> Plan {
        let wanted = self.audio_files_under(roots);
        let mut plan = Plan::default();
        let wanted_set: HashSet<&String> = wanted.iter().collect();
        plan.gone = self
            .nodes
            .iter()
            .filter(|(id, _)| !wanted_set.contains(id))
            .filter_map(|(_, n)| n.song_id)
            .collect();
        for id in &wanted {
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            if !node.needs_probe() {
                plan.still_available.extend(node.song_id);
                continue;
            }
            plan.cover_repair |= node.probed_version.as_deref() == Some(REREAD_VERSION);
            plan.to_probe.push(ProbeTarget {
                item_id: id.clone(),
                name: node.name.clone(),
                size: node.size,
                version: node.version.clone(),
            });
        }
        plan
    }

    /// Records that the library song `song_id` now holds the tags of `version`
    /// of a file. Returns whether the file already had a song, or `None` if
    /// there is no such file.
    pub(super) fn link(
        &mut self,
        item_id: &str,
        song_id: i64,
        version: Option<String>,
    ) -> Option<bool> {
        let node = self.nodes.get_mut(item_id)?;
        let had_song = node.song_id.is_some();
        node.song_id = Some(song_id);
        node.probed_version = version;
        self.dirty.insert(item_id.to_string());
        Some(had_song)
    }

    /// Forgets which files hold `song_ids`, so they are read again if wanted.
    pub(super) fn unlink(&mut self, song_ids: &HashSet<i64>) {
        for (id, node) in &mut self.nodes {
            if node.song_id.is_some_and(|s| song_ids.contains(&s)) {
                node.song_id = None;
                node.probed_version = None;
                self.dirty.insert(id.clone());
            }
        }
    }

    /// The library song of a file, if it has one.
    pub(super) fn song_id(&self, item_id: &str) -> Option<i64> {
        self.nodes.get(item_id)?.song_id
    }

    fn remove(&mut self, id: &str, gone_songs: &mut Vec<i64>) {
        if let Some(node) = self.nodes.remove(id) {
            gone_songs.extend(node.song_id);
            self.dirty.remove(id);
            self.removed.insert(id.to_string());
        }
    }

    /// Audio files with a picked folder (or the picked folder's own id) among
    /// their ancestors.
    fn audio_files_under(&self, roots: &HashSet<String>) -> Vec<String> {
        let mut memo: HashMap<String, bool> = HashMap::new();
        let mut files: Vec<String> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.is_audio())
            .filter(|(id, _)| self.is_under(id, roots, &mut memo))
            .map(|(id, _)| id.clone())
            .collect();
        files.sort();
        files
    }

    fn is_under(
        &self,
        id: &str,
        roots: &HashSet<String>,
        memo: &mut HashMap<String, bool>,
    ) -> bool {
        let mut chain = Vec::new();
        let mut current = self.nodes.get(id).and_then(|n| n.parent_id.clone());
        let mut verdict = false;
        // A depth bound guards against a malformed (cyclic) parent chain.
        while let Some(folder) = current.take() {
            if let Some(&known) = memo.get(&folder) {
                verdict = known;
                break;
            }
            if roots.contains(&folder) {
                verdict = true;
                chain.push(folder);
                break;
            }
            if chain.len() > 256 {
                break;
            }
            current = self.nodes.get(&folder).and_then(|n| n.parent_id.clone());
            chain.push(folder);
        }
        for folder in chain {
            memo.insert(folder, verdict);
        }
        verdict
    }

    /// The items directly inside each folder of `folders`, by folder id.
    fn contents_of<'a>(
        &'a self,
        folders: &HashSet<&str>,
    ) -> HashMap<&'a str, Vec<(&'a String, &'a Node)>> {
        let mut contents: HashMap<&str, Vec<_>> = HashMap::new();
        for (id, node) in &self.nodes {
            if let Some(parent) = node.parent_id.as_deref() {
                if folders.contains(parent) {
                    contents.entry(parent).or_default().push((id, node));
                }
            }
        }
        contents
    }

    /// Every folder holding both a folder image and library songs.
    pub(super) fn folder_covers(&self) -> Vec<FolderCover> {
        let folders: HashSet<&str> = self
            .nodes
            .values()
            .filter(|n| n.is_folder_art())
            .filter_map(|n| n.parent_id.as_deref())
            .collect();
        self.contents_of(&folders)
            .into_values()
            .filter_map(|items| {
                let songs: Vec<i64> = items.iter().filter_map(|(_, n)| n.song_id).collect();
                let images = items.iter().filter(|(_, n)| n.is_folder_art());
                let (art_id, art) =
                    *best_folder_art(images, |(_, n)| std::path::Path::new(&n.name))?;
                (!songs.is_empty() && art.size <= MAX_FOLDER_ART_BYTES).then(|| FolderCover {
                    art_id: art_id.clone(),
                    version: art.version.clone().unwrap_or_else(|| art.size.to_string()),
                    songs,
                })
            })
            .collect()
    }

    /// The mirror of `drive_id` as last saved.
    pub(super) fn load(conn: &Connection, drive_id: &str) -> rusqlite::Result<Self> {
        let mut stmt = conn.prepare(
            "SELECT item_id, parent_id, name, is_folder, version, size, probed_version, song_id
             FROM onedrive_items WHERE drive_id = ?1",
        )?;
        let nodes = stmt
            .query_map([drive_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Node {
                        parent_id: r.get(1)?,
                        name: r.get(2)?,
                        is_folder: r.get::<_, i64>(3)? != 0,
                        version: r.get(4)?,
                        size: r.get::<_, i64>(5)?.max(0) as u64,
                        probed_version: r.get(6)?,
                        song_id: r.get(7)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(DriveTree {
            nodes,
            ..Default::default()
        })
    }

    /// Writes back what changed since [`Self::load`].
    pub(super) fn save(&self, conn: &Connection, drive_id: &str) -> rusqlite::Result<()> {
        let mut delete =
            conn.prepare_cached("DELETE FROM onedrive_items WHERE drive_id = ?1 AND item_id = ?2")?;
        for id in &self.removed {
            delete.execute(params![drive_id, id])?;
        }
        let mut upsert = conn.prepare_cached(
            "INSERT INTO onedrive_items
                 (drive_id, item_id, parent_id, name, is_folder, version, size, probed_version, song_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(drive_id, item_id) DO UPDATE SET
                 parent_id = excluded.parent_id, name = excluded.name,
                 is_folder = excluded.is_folder, version = excluded.version,
                 size = excluded.size, probed_version = excluded.probed_version,
                 song_id = excluded.song_id",
        )?;
        for id in &self.dirty {
            let Some(n) = self.nodes.get(id) else {
                continue;
            };
            upsert.execute(params![
                drive_id,
                id,
                n.parent_id,
                n.name,
                n.is_folder as i64,
                n.version,
                n.size as i64,
                n.probed_version,
                n.song_id
            ])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luminous_remote::onedrive::ParentReference;

    fn folder(id: &str, parent: &str, name: &str) -> DeltaItem {
        DeltaItem {
            id: id.into(),
            name: Some(name.into()),
            folder: Some(serde_json::json!({})),
            parent_reference: Some(ParentReference {
                id: Some(parent.into()),
                drive_id: None,
            }),
            ..Default::default()
        }
    }

    fn file(id: &str, parent: &str, name: &str, ctag: &str) -> DeltaItem {
        DeltaItem {
            id: id.into(),
            name: Some(name.into()),
            size: Some(100),
            c_tag: Some(ctag.into()),
            file: Some(serde_json::json!({})),
            parent_reference: Some(ParentReference {
                id: Some(parent.into()),
                drive_id: None,
            }),
            ..Default::default()
        }
    }

    fn root() -> DeltaItem {
        DeltaItem {
            id: "root".into(),
            name: Some("root".into()),
            root: Some(serde_json::json!({})),
            folder: Some(serde_json::json!({})),
            ..Default::default()
        }
    }

    fn deleted(id: &str) -> DeltaItem {
        DeltaItem {
            id: id.into(),
            deleted: Some(serde_json::json!({})),
            ..Default::default()
        }
    }

    fn sample_tree() -> DriveTree {
        let mut tree = DriveTree::default();
        tree.apply(
            &[
                root(),
                folder("music", "root", "Music"),
                folder("rock", "music", "Rock"),
                folder("docs", "root", "Documents"),
                file("a", "rock", "a.flac", "c1"),
                file("b", "music", "b.mp3", "c1"),
                file("c", "docs", "c.mp3", "c1"),
                file("txt", "rock", "notes.txt", "c1"),
                file("art", "rock", "Cover.JPG", "c1"),
            ],
            true,
        );
        tree
    }

    #[test]
    fn only_audio_under_picked_folders_is_wanted() {
        let tree = sample_tree();
        assert!(!tree.nodes.contains_key("txt"));
        assert!(tree.nodes.contains_key("art"));
        let roots = HashSet::from(["music".to_string()]);
        assert_eq!(tree.audio_files_under(&roots), ["a", "b"]);
        let roots = HashSet::from(["rock".to_string(), "docs".to_string()]);
        assert_eq!(tree.audio_files_under(&roots), ["a", "c"]);
    }

    #[test]
    fn folder_covers_pairs_each_image_with_the_songs_beside_it() {
        let mut tree = sample_tree();
        assert!(
            tree.folder_covers().is_empty(),
            "no song in the library yet"
        );
        for (id, song_id) in [("a", 1), ("b", 2)] {
            tree.nodes.get_mut(id).unwrap().song_id = Some(song_id);
        }

        let covers = tree.folder_covers();

        // `b`'s folder has no image.
        assert_eq!(covers.len(), 1);
        assert_eq!(covers[0].art_id, "art");
        assert_eq!(covers[0].songs, [1]);
    }

    #[test]
    fn incremental_delta_keeps_song_links_and_flags_changed_content() {
        let mut tree = sample_tree();
        for id in ["a", "b"] {
            let n = tree.nodes.get_mut(id).unwrap();
            n.song_id = Some(if id == "a" { 1 } else { 2 });
            n.probed_version = Some("c1".into());
        }
        // `a` is renamed (same content), `b` is re-encoded, `c` is moved into Music.
        let gone = tree.apply(
            &[
                file("a", "rock", "A (remaster).flac", "c1"),
                file("b", "music", "b.mp3", "c2"),
                file("c", "music", "c.mp3", "c1"),
            ],
            false,
        );
        assert!(gone.is_empty());
        assert!(!tree.nodes["a"].needs_probe());
        assert!(tree.nodes["b"].needs_probe());
        let roots = HashSet::from(["music".to_string()]);
        assert_eq!(tree.audio_files_under(&roots), ["a", "b", "c"]);
    }

    #[test]
    fn deletions_and_full_listings_report_gone_songs() {
        let mut tree = sample_tree();
        tree.nodes.get_mut("a").unwrap().song_id = Some(1);
        tree.nodes.get_mut("b").unwrap().song_id = Some(2);
        assert_eq!(tree.apply(&[deleted("a")], false), [1]);
        assert!(tree.removed.contains("a"));
        // A full listing that no longer mentions `b` drops it too.
        let gone = tree.apply(
            &[
                root(),
                folder("music", "root", "Music"),
                folder("rock", "music", "Rock"),
            ],
            true,
        );
        assert_eq!(gone, [2]);
        assert!(!tree.nodes.contains_key("c"));
    }

    #[test]
    fn a_plan_splits_files_into_gone_available_and_to_probe() {
        let mut tree = sample_tree();
        assert_eq!(tree.link("a", 1, Some("c1".into())), Some(false));
        assert_eq!(tree.link("c", 3, Some("c1".into())), Some(false));
        assert_eq!(tree.link("missing", 4, None), None);
        let plan = tree.plan(&HashSet::from(["music".to_string()]));
        assert_eq!(plan.gone, [3]);
        assert_eq!(plan.still_available, [1]);
        let to_probe: Vec<&str> = plan.to_probe.iter().map(|t| t.item_id.as_str()).collect();
        assert_eq!(to_probe, ["b"]);

        tree.unlink(&HashSet::from([1]));
        assert_eq!(tree.song_id("a"), None);
    }

    #[test]
    fn a_cyclic_parent_chain_is_not_under_any_root() {
        let mut tree = DriveTree::default();
        tree.apply(
            &[
                folder("x", "y", "X"),
                folder("y", "x", "Y"),
                file("f", "x", "f.mp3", "c"),
            ],
            false,
        );
        assert!(tree
            .audio_files_under(&HashSet::from(["root".to_string()]))
            .is_empty());
    }
}
