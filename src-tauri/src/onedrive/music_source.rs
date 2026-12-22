//! OneDrive as a music source (#2824): folders the user picked in their own
//! OneDrive, scanned into the library and streamed, never stored on the PC.
//!
//! The source is read-only (`Files.Read`; tags are never written back), and its
//! songs get `tag:` sync keys like the other remote sources. A song's location
//! is `onedrive://<driveId>/<itemId>`, stable across renames and moves; playback
//! turns it into a short-lived download link at open time ([`super::stream`]).
//!
//! Scanning runs one root delta query per drive and keeps a mirror of the
//! drive's folders and audio files by item id (`onedrive_items`), because delta
//! responses carry no paths. A file belongs to the source when one of its
//! ancestors is a picked folder. The saved delta link makes a rescan fetch only
//! what changed, and tags are read with Range requests, so the audio is never
//! downloaded. Files that leave every picked folder (deleted, moved out, folder
//! removed) are marked unavailable and unlinked, which lets the library's orphan
//! cleanup prune them; signing out only marks songs unavailable.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use luminous_remote::onedrive::{DeltaChanges, DeltaItem, GraphClient, GraphError};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::covermanager::{best_folder_art, folder_art_rank, holds_one_album, CoverManager};
use crate::db::Database;
use crate::models::{FileType, Song, SongSource};

/// Scheme of a OneDrive song's stored location.
pub const URI_SCHEME: &str = "onedrive://";

/// Parallel tag reads during a scan.
const PROBE_CONCURRENCY: usize = 8;

/// Largest folder image downloaded for album art.
const MAX_FOLDER_ART_BYTES: u64 = 10 * 1024 * 1024;

/// Minimum interval between intermediate probe progress events.
const PROGRESS_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

use luminous_remote::onedrive::normalize_drive_id;

/// The stored location of a OneDrive file.
pub fn song_location(drive_id: &str, item_id: &str) -> String {
    format!("{URI_SCHEME}{drive_id}/{item_id}")
}

/// Splits a stored location into `(drive_id, item_id)`.
/// [`song_location`] as a SQL expression over the two columns, for queries that
/// match songs to drive items.
pub(crate) fn location_sql(drive_col: &str, item_col: &str) -> String {
    format!("'{URI_SCHEME}' || {drive_col} || '/' || {item_col}")
}

pub fn parse_location(location: &str) -> Option<(&str, &str)> {
    let rest = location.strip_prefix(URI_SCHEME)?;
    let (drive, item) = rest.split_once('/')?;
    (!drive.is_empty() && !item.is_empty()).then_some((drive, item))
}

/// A folder the user picked as a music source.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveMusicFolder {
    pub id: i64,
    pub drive_id: String,
    pub item_id: String,
    pub name: String,
    /// Display path inside the drive, e.g. `/Music/Rock`.
    pub path: String,
    /// The user's own name for it, shown instead of `name`.
    pub nickname: Option<String>,
    /// Badge icon and colour, like a watched folder's.
    pub icon: Option<String>,
    pub color: Option<String>,
    /// Library songs currently available from this folder.
    pub song_count: i64,
    /// When the folder's drive last finished a scan (Unix seconds), if ever.
    pub last_synced_at: Option<i64>,
}

/// What a scan did, also sent as progress while it runs.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MusicSyncProgress {
    /// Files whose tags still have to be read in this scan.
    pub to_read: usize,
    /// Files whose tags were read so far.
    pub read: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub errors: usize,
    pub done: bool,
    /// The scan is rereading songs whose covers were cleared as wrongly shared
    /// (#3139), so the app can say why.
    pub cover_repair: bool,
    /// Terminal failure message, set only when the scan aborts with an error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A `probed_version` no file has, which makes the next scan read the file
/// again. Migration 125 sets it.
pub(crate) const REREAD_VERSION: &str = "";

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
struct DriveTree {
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
    fn apply(&mut self, items: &[DeltaItem], full: bool) -> Vec<i64> {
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
}

fn load_tree(conn: &Connection, drive_id: &str) -> rusqlite::Result<DriveTree> {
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

fn save_tree(conn: &Connection, drive_id: &str, tree: &DriveTree) -> rusqlite::Result<()> {
    let mut delete =
        conn.prepare_cached("DELETE FROM onedrive_items WHERE drive_id = ?1 AND item_id = ?2")?;
    for id in &tree.removed {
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
    for id in &tree.dirty {
        let Some(n) = tree.nodes.get(id) else {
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

fn picked_folders(conn: &Connection, drive_id: &str) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT item_id FROM onedrive_sources WHERE drive_id = ?1")?;
    let ids = stmt
        .query_map([drive_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(ids)
}

/// Marks songs unavailable and unlinks them from their drive items, so the
/// library's orphan cleanup prunes them.
fn retire_songs(conn: &Connection, song_ids: &[i64]) -> rusqlite::Result<()> {
    let mut flag = conn.prepare_cached("UPDATE songs SET unavailable = 1 WHERE id = ?1")?;
    let mut unlink = conn.prepare_cached(
        "UPDATE onedrive_items SET song_id = NULL, probed_version = NULL WHERE song_id = ?1",
    )?;
    for id in song_ids {
        flag.execute([id])?;
        unlink.execute([id])?;
    }
    Ok(())
}

/// How deep the Files view follows folders, only a guard against a corrupt cycle.
const MAX_DEPTH: usize = 64;

/// One item of a picked OneDrive folder, as the Files view lists it.
pub struct DriveEntry {
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
    /// The available library song this file is.
    pub song_id: Option<i64>,
    /// Whether that song is marked "Not included".
    pub not_included: bool,
}

/// The drive and item of picked folder `id`; `None` when it isn't picked.
fn picked_folder_ids(conn: &Connection, id: i64) -> rusqlite::Result<Option<(String, String)>> {
    conn.query_row(
        "SELECT drive_id, item_id FROM onedrive_sources WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

/// The item id of the folder `path` names below picked folder `id`.
fn folder_at(
    conn: &Connection,
    id: i64,
    path: &[String],
) -> rusqlite::Result<Option<(String, String)>> {
    let Some((drive_id, mut item)) = picked_folder_ids(conn, id)? else {
        return Ok(None);
    };
    for name in path {
        let next: Option<String> = conn
            .query_row(
                "SELECT item_id FROM onedrive_items
                 WHERE drive_id = ?1 AND parent_id = ?2 AND is_folder = 1 AND name = ?3",
                params![drive_id, item, name],
                |r| r.get(0),
            )
            .optional()?;
        match next {
            Some(n) => item = n,
            None => return Ok(None),
        }
    }
    Ok(Some((drive_id, item)))
}

/// Folders and files directly inside `path` of picked folder `id`. `None`
/// when the picked folder, or the folder at `path`, isn't there.
pub fn list_entries(
    conn: &Connection,
    id: i64,
    path: &[String],
) -> rusqlite::Result<Option<Vec<DriveEntry>>> {
    let Some((drive_id, item)) = folder_at(conn, id, path)? else {
        return Ok(None);
    };
    let mut stmt = conn.prepare(
        "SELECT i.name, i.is_folder, i.size, s.id, s.not_included
         FROM onedrive_items i
         LEFT JOIN songs s ON s.id = i.song_id AND s.unavailable = 0
         WHERE i.drive_id = ?1 AND i.parent_id = ?2",
    )?;
    let entries = stmt
        .query_map(params![drive_id, item], |r| {
            Ok(DriveEntry {
                name: r.get(0)?,
                is_folder: r.get::<_, i64>(1)? != 0,
                size: r.get::<_, i64>(2)? as u64,
                song_id: r.get(3)?,
                not_included: r.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some(entries))
}

/// Library song ids at and below `path` of picked folder `id`, in the order a
/// listing lays them out (by name, folder by folder).
pub fn song_ids_under(conn: &Connection, id: i64, path: &[String]) -> rusqlite::Result<Vec<i64>> {
    let Some((drive_id, item)) = folder_at(conn, id, path)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    collect_songs(conn, &drive_id, &item, &mut out, 0)?;
    Ok(out)
}

fn collect_songs(
    conn: &Connection,
    drive_id: &str,
    parent: &str,
    out: &mut Vec<i64>,
    depth: usize,
) -> rusqlite::Result<()> {
    // A drive can't nest this deep; the bound only guards a corrupt cycle.
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let mut stmt = conn.prepare(
        "SELECT item_id, is_folder, song_id FROM onedrive_items
         WHERE drive_id = ?1 AND parent_id = ?2 ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map(params![drive_id, parent], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, Option<i64>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    for (item, is_folder, song) in rows {
        if is_folder {
            collect_songs(conn, drive_id, &item, out, depth + 1)?;
        } else if let Some(song) = song {
            out.push(song);
        }
    }
    Ok(())
}

/// Every folder below picked folder `id`, as its names from the picked
/// folder, for the Files view's folder search.
pub fn folder_paths(conn: &Connection, id: i64) -> rusqlite::Result<Vec<Vec<String>>> {
    let Some((drive_id, item)) = picked_folder_ids(conn, id)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    collect_folders(conn, &drive_id, &item, &mut Vec::new(), &mut out)?;
    Ok(out)
}

fn collect_folders(
    conn: &Connection,
    drive_id: &str,
    parent: &str,
    names: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) -> rusqlite::Result<()> {
    if names.len() > MAX_DEPTH {
        return Ok(());
    }
    let mut stmt = conn.prepare(
        "SELECT item_id, name FROM onedrive_items
         WHERE drive_id = ?1 AND parent_id = ?2 AND is_folder = 1",
    )?;
    let rows = stmt
        .query_map(params![drive_id, parent], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    for (item, name) in rows {
        names.push(name);
        out.push(names.clone());
        collect_folders(conn, drive_id, &item, names, out)?;
        names.pop();
    }
    Ok(())
}

/// Where library song `song_id` is: the picked folder holding it and the names
/// from there to the file. `None` when it sits in no picked folder.
pub fn place_of_song(
    conn: &Connection,
    song_id: i64,
) -> rusqlite::Result<Option<(i64, Vec<String>)>> {
    let start: Option<(String, String, String)> = conn
        .query_row(
            "SELECT drive_id, item_id, name FROM onedrive_items WHERE song_id = ?1",
            [song_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((drive_id, mut item, file_name)) = start else {
        return Ok(None);
    };
    let roots: HashMap<String, i64> = {
        let mut stmt =
            conn.prepare("SELECT item_id, id FROM onedrive_sources WHERE drive_id = ?1")?;
        let rows = stmt
            .query_map([&drive_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        rows
    };
    // Names from the file up to the nearest picked folder.
    let mut names = vec![file_name];
    for _ in 0..MAX_DEPTH {
        let up: Option<(Option<String>, String)> = conn
            .query_row(
                "SELECT parent_id, name FROM onedrive_items WHERE drive_id = ?1 AND item_id = ?2",
                params![drive_id, item],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((Some(parent), _)) = up else {
            return Ok(None);
        };
        if let Some(source) = roots.get(&parent) {
            names.reverse();
            return Ok(Some((*source, names)));
        }
        let parent_name: Option<String> = conn
            .query_row(
                "SELECT name FROM onedrive_items WHERE drive_id = ?1 AND item_id = ?2",
                params![drive_id, parent],
                |r| r.get(0),
            )
            .optional()?;
        let Some(parent_name) = parent_name else {
            return Ok(None);
        };
        names.push(parent_name);
        item = parent;
    }
    Ok(None)
}

/// Forgets every drive other than `drive_id`: its songs are retired and its
/// folders, items and delta state dropped. Signing in with a different
/// Microsoft account would otherwise leave the previous account's songs linked,
/// unavailable and never pruned.
fn forget_other_drives(conn: &Connection, drive_id: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(
        "SELECT song_id FROM onedrive_items WHERE drive_id != ?1 AND song_id IS NOT NULL",
    )?;
    let songs = stmt
        .query_map([drive_id], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    retire_songs(conn, &songs)?;
    for table in ["onedrive_items", "onedrive_sources", "onedrive_drive_state"] {
        conn.execute(
            &format!("DELETE FROM {table} WHERE drive_id != ?1"),
            [drive_id],
        )?;
    }
    Ok(())
}

/// Song ids linked to drive items, for the library's orphan cleanup: a
/// OneDrive song that no item links to has left every picked folder.
pub(crate) fn linked_song_ids(conn: &Connection) -> HashSet<i64> {
    let Ok(mut stmt) = conn.prepare("SELECT song_id FROM onedrive_items WHERE song_id IS NOT NULL")
    else {
        return HashSet::new();
    };
    stmt.query_map([], |r| r.get::<_, i64>(0))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

/// Reads a file's tags through `download_url` with Range requests.
fn probe_file(
    download_url: &str,
    name: &str,
    size: u64,
) -> anyhow::Result<(Song, Option<Vec<u8>>)> {
    let fetch = |start: u64, end: u64| -> anyhow::Result<Vec<u8>> {
        let resp = super::stream::blocking_client()
            .get(download_url)
            .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
            .send()?;
        if !resp.status().is_success() {
            anyhow::bail!("Range request failed with HTTP {}", resp.status());
        }
        Ok(resp.bytes()?.to_vec())
    };
    crate::remote_probe::probe_remote_song(&fetch, name, size, SongSource::OneDrive)
}

fn fetch_whole(download_url: &str) -> anyhow::Result<Vec<u8>> {
    let resp = super::stream::blocking_client().get(download_url).send()?;
    if !resp.status().is_success() {
        anyhow::bail!("Download failed with HTTP {}", resp.status());
    }
    Ok(resp.bytes()?.to_vec())
}

struct Probed {
    item_id: String,
    version: Option<String>,
    result: anyhow::Result<(Song, Option<Vec<u8>>)>,
}

/// Fetches each file's download link and reads its tags, `PROBE_CONCURRENCY` at a time.
async fn probe_all(
    graph: &GraphClient,
    drive_id: &str,
    tree: &DriveTree,
    ids: Vec<String>,
    mut on_read: impl FnMut(usize),
) -> Vec<Probed> {
    let semaphore = Arc::new(tokio::sync::Semaphore::new(PROBE_CONCURRENCY));
    let mut set = tokio::task::JoinSet::new();
    for id in ids {
        let Some(node) = tree.nodes.get(&id) else {
            continue;
        };
        let (name, size, version) = (node.name.clone(), node.size, node.version.clone());
        let graph = graph.clone();
        let drive_id = drive_id.to_string();
        let semaphore = Arc::clone(&semaphore);
        set.spawn(async move {
            let _permit = semaphore.acquire_owned().await;
            let result = match graph.download_url(&drive_id, &id).await {
                Ok(url) => tokio::task::spawn_blocking(move || probe_file(&url, &name, size))
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!("tag read task failed: {e}"))),
                Err(e) => Err(anyhow::anyhow!(e)),
            };
            Probed {
                item_id: id,
                version,
                result,
            }
        });
    }
    let mut out = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(probed) = joined {
            out.push(probed);
            on_read(out.len());
        }
    }
    out
}

/// The folder image each newly read song without embedded art should use, as
/// audio item id to image item id. A folder whose songs name more than one
/// album gives its image to none of them (#3114), counting the songs already in
/// the library as well as the ones just read.
fn folder_art_for(
    conn: &Connection,
    tree: &DriveTree,
    probed: &[Probed],
) -> rusqlite::Result<HashMap<String, String>> {
    let parent_of = |item_id: &str| tree.nodes.get(item_id)?.parent_id.as_deref();
    // Each newly read song that has no picture of its own, with its folder.
    let artless: Vec<(&str, &str)> = probed
        .iter()
        .filter(|p| matches!(p.result, Ok((_, None))))
        .filter_map(|p| Some((p.item_id.as_str(), parent_of(&p.item_id)?)))
        .collect();
    let folders: HashSet<&str> = artless.iter().map(|(_, folder)| *folder).collect();
    let read: HashMap<&str, &Song> = probed
        .iter()
        .filter_map(|p| Some((p.item_id.as_str(), &p.result.as_ref().ok()?.0)))
        .collect();
    let mut library_album = conn.prepare("SELECT album FROM songs WHERE id = ?1")?;

    let mut art_by_folder: HashMap<&str, &String> = HashMap::new();
    for (folder, items) in tree.contents_of(&folders) {
        let images = items.iter().filter(|(_, n)| n.is_folder_art());
        let Some((art_id, _)) = best_folder_art(images, |(_, n)| std::path::Path::new(&n.name))
        else {
            continue;
        };
        let mut albums: Vec<String> = Vec::new();
        for (id, node) in &items {
            if let Some(song) = read.get(id.as_str()) {
                albums.extend(song.album.clone());
            } else if let Some(song_id) = node.song_id {
                let album = library_album
                    .query_row([song_id], |r| r.get::<_, Option<String>>(0))
                    .optional()?;
                albums.extend(album.flatten());
            }
        }
        if holds_one_album(&albums) {
            art_by_folder.insert(folder, art_id);
        }
    }

    Ok(artless
        .into_iter()
        .filter_map(|(item_id, folder)| {
            let art_id = art_by_folder.get(folder)?;
            Some((item_id.to_string(), (*art_id).clone()))
        })
        .collect())
}

/// Downloads the folder images chosen by [`folder_art_for`].
async fn fetch_folder_art(
    graph: &GraphClient,
    drive_id: &str,
    tree: &DriveTree,
    art_for: &HashMap<String, String>,
) -> HashMap<String, Vec<u8>> {
    let wanted: HashSet<&String> = art_for.values().collect();
    let mut out = HashMap::new();
    for art_id in wanted {
        if tree
            .nodes
            .get(art_id)
            .is_some_and(|n| n.size > MAX_FOLDER_ART_BYTES)
        {
            continue;
        }
        let Ok(url) = graph.download_url(drive_id, art_id).await else {
            continue;
        };
        match tokio::task::spawn_blocking(move || fetch_whole(&url)).await {
            Ok(Ok(bytes)) => {
                out.insert(art_id.clone(), bytes);
            }
            Ok(Err(e)) => log::warn!("Failed to download OneDrive folder art: {e}"),
            Err(e) => log::warn!("OneDrive folder art task failed: {e}"),
        }
    }
    out
}

/// One scan at a time: a scheduled scan and a click on "Sync now" never overlap.
static SYNC_RUNNING: AtomicBool = AtomicBool::new(false);

struct SyncRunning;

impl SyncRunning {
    fn acquire() -> Option<Self> {
        SYNC_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| SyncRunning)
    }
}

impl Drop for SyncRunning {
    fn drop(&mut self) {
        SYNC_RUNNING.store(false, Ordering::Release);
    }
}

/// Whether a scan is running right now.
pub fn is_syncing() -> bool {
    SYNC_RUNNING.load(Ordering::Acquire)
}

/// Scans the picked folders of the signed-in user's drive into the library.
///
/// The first scan lists the drive's item metadata and reads every audio file's
/// tags; later scans fetch only the changes since the saved delta link and read
/// only new or changed files. The delta link is saved once every write landed,
/// so an interrupted scan repeats rather than skips changes. A file whose tags
/// couldn't be read is retried by the next scan. Returns `Ok` with nothing done
/// when there are no picked folders, or a scan is already running.
///
/// Emits `on_progress` with `done: false` immediately upon acquiring the scan
/// lock and pairs it with a `done: true` event on `Ok` (including when there
/// are no picked folders). If a scan is already running, nothing is emitted.
/// On `Err`, callers such as [`sync_and_notify`] emit the terminal error event.
pub async fn sync_drive(
    graph: &GraphClient,
    db: &Arc<Database>,
    cover_manager: &Arc<CoverManager>,
    on_progress: impl Fn(&MusicSyncProgress) + Send + Sync,
) -> Result<MusicSyncProgress, GraphError> {
    let Some(_running) = SyncRunning::acquire() else {
        return Ok(MusicSyncProgress::default());
    };
    // Emit immediately so callers show an active scan while fetching the drive
    // id and paging through the delta feed (which can take over a minute).
    on_progress(&MusicSyncProgress::default());
    let drive_id = graph.my_drive_id().await?;
    let db_err = |e: rusqlite::Error| GraphError::Http {
        status: 0,
        message: format!("Database error: {e}"),
    };

    let (roots, mut tree, delta_link) = {
        let conn = db.pool.get().map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Database error: {e}"),
        })?;
        let roots = picked_folders(&conn, &drive_id).map_err(db_err)?;
        let tree = load_tree(&conn, &drive_id).map_err(db_err)?;
        let link: Option<String> = conn
            .query_row(
                "SELECT delta_link FROM onedrive_drive_state WHERE drive_id = ?1",
                [&drive_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?
            .flatten();
        (roots, tree, link)
    };
    if roots.is_empty() {
        let done = MusicSyncProgress {
            done: true,
            ..Default::default()
        };
        on_progress(&done);
        return Ok(done);
    }

    let (changes, full): (DeltaChanges, bool) = match graph.drive_delta(delta_link.as_deref()).await
    {
        Ok(c) => (c, delta_link.is_none()),
        Err(GraphError::ResyncRequired) => {
            log::info!("OneDrive delta link expired; listing the drive again");
            (graph.drive_delta(None).await?, true)
        }
        Err(e) => return Err(e),
    };
    let mut gone = tree.apply(&changes.items, full);

    let wanted = tree.audio_files_under(&roots);
    let wanted_set: HashSet<&String> = wanted.iter().collect();
    // Songs whose file left every picked folder.
    gone.extend(
        tree.nodes
            .iter()
            .filter(|(id, n)| n.song_id.is_some() && !wanted_set.contains(id))
            .filter_map(|(_, n)| n.song_id),
    );
    let still_available: Vec<i64> = wanted
        .iter()
        .filter_map(|id| tree.nodes.get(id))
        .filter(|n| !n.needs_probe())
        .filter_map(|n| n.song_id)
        .collect();
    let to_probe: Vec<String> = wanted
        .iter()
        .filter(|id| tree.nodes.get(*id).is_some_and(Node::needs_probe))
        .cloned()
        .collect();

    let cover_repair = to_probe.iter().any(|id| {
        tree.nodes
            .get(id)
            .is_some_and(|n| n.probed_version.as_deref() == Some(REREAD_VERSION))
    });
    let mut progress = MusicSyncProgress {
        cover_repair,
        to_read: to_probe.len(),
        ..Default::default()
    };
    on_progress(&progress);
    let mut last_emit = std::time::Instant::now();
    let probed = probe_all(graph, &drive_id, &tree, to_probe, |read| {
        if last_emit.elapsed() >= PROGRESS_INTERVAL || read == progress.to_read {
            last_emit = std::time::Instant::now();
            on_progress(&MusicSyncProgress {
                read,
                ..progress.clone()
            });
        }
    })
    .await;
    progress.read = probed.len();
    let art_for = {
        let conn = db.pool.get().map_err(|e| GraphError::Http {
            status: 0,
            message: format!("Database error: {e}"),
        })?;
        folder_art_for(&conn, &tree, &probed).map_err(db_err)?
    };
    let folder_art = fetch_folder_art(graph, &drive_id, &tree, &art_for).await;

    let db = Arc::clone(db);
    let cover_manager = Arc::clone(cover_manager);
    let delta_link = changes.delta_link;
    let result = tokio::task::spawn_blocking(move || {
        write_scan(
            &db,
            &cover_manager,
            &drive_id,
            tree,
            probed,
            &art_for,
            &folder_art,
            &gone,
            &still_available,
            &delta_link,
            progress,
        )
    })
    .await
    .map_err(|e| GraphError::Http {
        status: 0,
        message: format!("OneDrive scan task failed: {e}"),
    })?
    .map_err(db_err)?;
    on_progress(&result);
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn write_scan(
    db: &Database,
    cover_manager: &CoverManager,
    drive_id: &str,
    mut tree: DriveTree,
    probed: Vec<Probed>,
    art_for: &HashMap<String, String>,
    folder_art: &HashMap<String, Vec<u8>>,
    gone: &[i64],
    still_available: &[i64],
    delta_link: &str,
    mut progress: MusicSyncProgress,
) -> rusqlite::Result<MusicSyncProgress> {
    let mut conn = db
        .pool
        .get()
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let tx = conn.transaction()?;
    let mut art_cache: HashMap<(String, String), String> = HashMap::new();

    for p in probed {
        let (mut song, embedded) = match p.result {
            Ok(ok) => ok,
            Err(e) => {
                log::warn!("Failed to read tags of a OneDrive file: {e}");
                progress.errors += 1;
                continue;
            }
        };
        let location = song_location(drive_id, &p.item_id);
        song.path = Some(location.clone());
        song.url = Some(location.clone());
        song.stream_url = Some(location.clone());
        let art_bytes = embedded.as_ref().or_else(|| {
            art_for
                .get(&p.item_id)
                .and_then(|art_id| folder_art.get(art_id))
        });
        if let (None, Some(bytes)) = (&song.art_automatic, art_bytes) {
            let artist = song
                .album_artist
                .clone()
                .filter(|a| !a.trim().is_empty())
                .or_else(|| song.artist.clone())
                .unwrap_or_default();
            let album = song
                .album
                .clone()
                .filter(|a| !a.trim().is_empty())
                .or_else(|| song.title.clone())
                .unwrap_or_default();
            let key = (artist, album);
            if let Some(cached) = art_cache.get(&key) {
                song.art_automatic = Some(cached.clone());
            } else {
                match cover_manager.cache_art_bytes(&key.0, &key.1, bytes) {
                    Ok(file) => {
                        art_cache.insert(key, file.clone());
                        song.art_automatic = Some(file);
                    }
                    Err(e) => log::warn!("Failed to cache OneDrive art: {e}"),
                }
            }
        }
        if let Err(e) = crate::collection::upsert_song(&tx, &song) {
            log::warn!("Failed to store a OneDrive song: {e}");
            progress.errors += 1;
            continue;
        }
        let song_id: i64 = tx.query_row(
            "SELECT id FROM songs WHERE path = ?1 AND beginning_nanosec = 0",
            [&location],
            |r| r.get(0),
        )?;
        tx.execute("UPDATE songs SET unavailable = 0 WHERE id = ?1", [song_id])?;
        if let Some(node) = tree.nodes.get_mut(&p.item_id) {
            if node.song_id.is_some() {
                progress.updated += 1;
            } else {
                progress.added += 1;
            }
            node.song_id = Some(song_id);
            node.probed_version = p.version;
            tree.dirty.insert(p.item_id);
        }
    }

    let mut restore = tx.prepare_cached("UPDATE songs SET unavailable = 0 WHERE id = ?1")?;
    for id in still_available {
        restore.execute([id])?;
    }
    drop(restore);
    // Unlink in the tree as well, so `save_tree` doesn't write the links back.
    let gone_ids: HashSet<&i64> = gone.iter().collect();
    for (id, node) in tree.nodes.iter_mut() {
        if node.song_id.is_some_and(|s| gone_ids.contains(&s)) {
            node.song_id = None;
            node.probed_version = None;
            tree.dirty.insert(id.clone());
        }
    }
    retire_songs(&tx, gone)?;
    forget_other_drives(&tx, drive_id)?;
    progress.removed = gone_ids.len();
    save_tree(&tx, drive_id, &tree)?;
    tx.execute(
        "INSERT INTO onedrive_drive_state (drive_id, delta_link, last_synced_at)
         VALUES (?1, ?2, strftime('%s', 'now'))
         ON CONFLICT(drive_id) DO UPDATE SET
             delta_link = excluded.delta_link, last_synced_at = excluded.last_synced_at",
        params![drive_id, delta_link],
    )?;
    tx.commit()?;
    progress.done = true;
    Ok(progress)
}

/// The picked folders of `drive_id`, with how many available songs each holds.
pub fn list_folders(
    conn: &Connection,
    drive_id: Option<&str>,
) -> rusqlite::Result<Vec<OneDriveMusicFolder>> {
    let mut stmt = conn.prepare(
        "SELECT id, drive_id, item_id, name, path, nickname, icon, color,
                (SELECT last_synced_at FROM onedrive_drive_state d WHERE d.drive_id = onedrive_sources.drive_id)
         FROM onedrive_sources
         WHERE ?1 IS NULL OR drive_id = ?1 ORDER BY lower(path), id",
    )?;
    let mut folders = stmt
        .query_map([drive_id], |r| {
            Ok(OneDriveMusicFolder {
                id: r.get(0)?,
                drive_id: r.get(1)?,
                item_id: r.get(2)?,
                name: r.get(3)?,
                path: r.get(4)?,
                nickname: r.get(5)?,
                icon: r.get(6)?,
                color: r.get(7)?,
                song_count: 0,
                last_synced_at: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for folder in &mut folders {
        folder.song_count = conn.query_row(
            &format!(
                "WITH RECURSIVE {}
                 SELECT COUNT(DISTINCT i.song_id) FROM onedrive_items i
                 JOIN under u ON i.drive_id = u.drive_id AND i.item_id = u.item_id
                 JOIN songs s ON s.id = i.song_id AND s.unavailable = 0",
                items_under_source("?1")
            ),
            [folder.id],
            |r| r.get(0),
        )?;
    }
    Ok(folders)
}

impl OneDriveMusicFolder {
    /// What to call the folder: the user's nickname, else its OneDrive name.
    pub fn display_name(&self) -> &str {
        self.nickname
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(&self.name)
    }
}

/// Which picked folder each audio file belongs to, by drive item id, so the
/// library can badge a song with its folder. A file in nested picked folders
/// belongs to the one added last.
pub fn item_folders(conn: &Connection) -> rusqlite::Result<HashMap<String, i64>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE under(source_id, drive_id, item_id) AS (
             SELECT id, drive_id, item_id FROM onedrive_sources
             UNION
             SELECT u.source_id, i.drive_id, i.item_id FROM onedrive_items i
             JOIN under u ON i.drive_id = u.drive_id AND i.parent_id = u.item_id)
         SELECT u.item_id, u.source_id FROM under u
         JOIN onedrive_items i ON i.drive_id = u.drive_id AND i.item_id = u.item_id
         WHERE i.song_id IS NOT NULL ORDER BY u.source_id",
    )?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, i64)>>>()?;
    Ok(rows.into_iter().collect())
}

/// The recursive-query body `under(drive_id, item_id)`: picked folder
/// `source_param` and every item below it. Callers write `WITH RECURSIVE` and
/// join `under`; `UNION` (not `UNION ALL`) keeps a corrupt cycle from recursing
/// forever. Shared so the song count, the library and the `onedrive:` smart
/// playlist filter all read "below a picked folder" the same way.
///
/// A portable `<drive_id>/<item_id>` token is matched with its drive part
/// lowercased (the stored spelling, see `luminous_remote::onedrive::normalize_drive_id`), so a playlist
/// synced from a PC that stored the other case still matches (#2964). The item
/// id is compared exactly.
pub(crate) fn items_under_source(source_param: &str) -> String {
    let token = format!("CAST({source_param} AS TEXT)");
    format!(
        "under(drive_id, item_id) AS (
             SELECT drive_id, item_id FROM onedrive_sources
             WHERE CAST(id AS TEXT) = {token}
                OR (drive_id || '/' || item_id) = CASE WHEN instr({token}, '/') > 0
                    THEN lower(substr({token}, 1, instr({token}, '/') - 1)) || substr({token}, instr({token}, '/'))
                    ELSE {token} END
             UNION
             SELECT i.drive_id, i.item_id FROM onedrive_items i
             JOIN under u ON i.drive_id = u.drive_id AND i.parent_id = u.item_id)"
    )
}

/// Sets a picked folder's nickname, badge icon and colour. A blank nickname
/// goes back to the folder's own name; an unknown folder is a no-op.
pub fn set_folder_appearance(
    conn: &Connection,
    id: i64,
    nickname: Option<&str>,
    icon: Option<&str>,
    color: Option<&str>,
) -> rusqlite::Result<()> {
    let nickname = nickname.map(str::trim).filter(|n| !n.is_empty());
    conn.execute(
        "UPDATE onedrive_sources SET nickname = ?2, icon = ?3, color = ?4 WHERE id = ?1",
        params![id, nickname, icon, color],
    )?;
    if let Ok(Some((drive_id, item_id))) = conn
        .query_row(
            "SELECT drive_id, item_id FROM onedrive_sources WHERE id = ?1",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
    {
        crate::sync::sources::record_onedrive_source(conn, &drive_id, &item_id);
    }
    Ok(())
}

/// Adds a picked folder. Adding one already picked is a no-op. The drive id is
/// stored in its canonical lowercase spelling whatever the caller passes.
pub fn add_folder(
    conn: &Connection,
    drive_id: &str,
    item_id: &str,
    name: &str,
    path: &str,
) -> rusqlite::Result<()> {
    let canon = normalize_drive_id(drive_id);
    conn.execute(
        "INSERT INTO onedrive_sources (drive_id, item_id, name, path) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(drive_id, item_id) DO NOTHING",
        params![canon, item_id, name, path],
    )?;
    crate::sync::sources::record_onedrive_source(conn, &canon, item_id);
    Ok(())
}

/// Removes a picked folder. Its songs that no other picked folder still holds
/// are marked unavailable and unlinked, so the orphan cleanup prunes them.
/// Removing an unknown folder is a no-op.
pub fn remove_folder(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT drive_id, item_id FROM onedrive_sources WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((drive_id, item_id)) = row else {
        return Ok(());
    };
    tx.execute("DELETE FROM onedrive_sources WHERE id = ?1", [id])?;
    crate::sync::sources::record_onedrive_removed(&tx, &drive_id, &item_id);
    let tree = load_tree(&tx, &drive_id)?;
    let remaining = picked_folders(&tx, &drive_id)?;
    let kept: HashSet<String> = tree.audio_files_under(&remaining).into_iter().collect();
    let orphaned: Vec<i64> = tree
        .nodes
        .iter()
        .filter(|(item_id, _)| !kept.contains(*item_id))
        .filter_map(|(_, n)| n.song_id)
        .collect();
    retire_songs(&tx, &orphaned)?;
    tx.commit()
}

/// On sign-out: every OneDrive song becomes unavailable, nothing is deleted.
/// The next scan after signing in again makes them available.
pub fn mark_all_unavailable(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE songs SET unavailable = 1 WHERE source = ?1",
        [SongSource::ONEDRIVE_ID],
    )
}

/// Event carrying [`MusicSyncProgress`] while a scan runs.
pub const PROGRESS_EVENT: &str = "onedrive-music-sync-progress";

/// How often the music source is rescanned while the app runs.
const SCAN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Whether the account can scan: signed in, and `Files.Read` granted.
pub fn can_scan(onedrive: &super::OneDriveManager) -> bool {
    onedrive.status().signed_in && onedrive.has_scope(luminous_remote::onedrive::FILES_READ_SCOPE)
}

/// Scans with progress events, then tells the library what changed. A signed
/// out account, or one without `Files.Read`, scans nothing.
pub async fn sync_and_notify(
    app: &tauri::AppHandle,
    db: &Arc<Database>,
    onedrive: &super::OneDriveManager,
    cover_manager: &Arc<CoverManager>,
) -> Result<MusicSyncProgress, String> {
    use tauri::Emitter;
    if !can_scan(onedrive) {
        return Ok(MusicSyncProgress::default());
    }
    let started = std::time::Instant::now();
    let emitter = app.clone();
    let result = sync_drive(onedrive.graph(), db, cover_manager, move |p| {
        let _ = emitter.emit(PROGRESS_EVENT, p);
    })
    .await;
    match result {
        Ok(progress) => {
            if progress.added + progress.updated + progress.removed > 0 {
                let _ = app.emit("library-changed", ());
            }
            let summary = format!(
                "onedrive music scan: {} ms | {} read, {} added, {} updated, {} removed, {} error(s)",
                started.elapsed().as_millis(),
                progress.read,
                progress.added,
                progress.updated,
                progress.removed,
                progress.errors
            );
            log::info!("{summary}");
            crate::diagnostics::record_operation(&summary);
            Ok(progress)
        }
        Err(e) => {
            let message = super::format_graph_error(&e);
            let _ = app.emit(
                PROGRESS_EVENT,
                MusicSyncProgress {
                    done: true,
                    error: Some(message.clone()),
                    ..Default::default()
                },
            );
            Err(message)
        }
    }
}

/// Rescans the music source shortly after startup, then every half hour, while
/// the account can scan and no library scan is running.
pub fn spawn_scheduler(
    app: tauri::AppHandle,
    db: Arc<Database>,
    onedrive: Arc<super::OneDriveManager>,
    cover_manager: Arc<CoverManager>,
) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let mut interval = tokio::time::interval(SCAN_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if !can_scan(&onedrive) || db.scan_gate.is_scanning() {
                continue;
            }
            if let Err(e) = sync_and_notify(&app, &db, &onedrive, &cover_manager).await {
                log::warn!("Scheduled OneDrive music scan failed: {e}");
            }
        }
    });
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
    fn locations_round_trip() {
        let loc = song_location("d!1", "i!2");
        assert_eq!(loc, "onedrive://d!1/i!2");
        assert_eq!(parse_location(&loc), Some(("d!1", "i!2")));
        assert_eq!(parse_location("onedrive://d"), None);
        assert_eq!(parse_location("subsonic://1/2"), None);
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

    /// A newly read song with no embedded art.
    fn read(item_id: &str, album: &str) -> Probed {
        let song = Song {
            album: Some(album.to_string()),
            ..Default::default()
        };
        Probed {
            item_id: item_id.to_string(),
            version: None,
            result: Ok((song, None)),
        }
    }

    #[test]
    fn folder_art_goes_only_to_folders_holding_one_album() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE songs (id INTEGER PRIMARY KEY, album TEXT);
             INSERT INTO songs (id, album) VALUES (7, 'Other');",
        )
        .unwrap();
        let mut tree = sample_tree();
        tree.apply(&[file("a2", "rock", "a2.flac", "c1")], false);
        let art_for =
            |tree: &DriveTree, probed: &[Probed]| folder_art_for(&conn, tree, probed).unwrap();

        let one = art_for(
            &tree,
            &[read("a", "Blue"), read("a2", " blue "), read("b", "Loose")],
        );
        assert_eq!(one.get("a").map(String::as_str), Some("art"));
        assert_eq!(one.get("a2").map(String::as_str), Some("art"));
        assert!(!one.contains_key("b"), "its folder has no image");

        assert!(art_for(&tree, &[read("a", "Blue"), read("a2", "Red")]).is_empty());

        // Only `a` is read; `a2` is already in the library under another album.
        tree.nodes.get_mut("a2").unwrap().song_id = Some(7);
        assert!(art_for(&tree, &[read("a", "Blue")]).is_empty());
        assert!(art_for(&tree, &[read("a", "Other")]).contains_key("a"));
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

    mod scan {
        use super::super::*;
        use luminous_remote::onedrive::{BoxFuture, TokenSource};
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

        struct StaticToken;
        impl TokenSource for StaticToken {
            fn access_token(&self) -> BoxFuture<'_, Result<String, GraphError>> {
                Box::pin(async { Ok("tok".to_string()) })
            }
            fn force_refresh(&self) -> BoxFuture<'_, Result<String, GraphError>> {
                Box::pin(async { Ok("tok".to_string()) })
            }
        }

        /// Serves a file honouring `Range: bytes=a-b`, like a OneDrive download link.
        struct RangedFile(Vec<u8>);
        impl Respond for RangedFile {
            fn respond(&self, req: &Request) -> ResponseTemplate {
                let len = self.0.len();
                let range = req
                    .headers
                    .get("range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.strip_prefix("bytes="))
                    .and_then(|v| v.split_once('-'))
                    .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
                match range {
                    Some((start, end)) if start < len => {
                        let end = end.min(len - 1);
                        ResponseTemplate::new(206)
                            .insert_header("content-range", format!("bytes {start}-{end}/{len}"))
                            .set_body_bytes(self.0[start..=end].to_vec())
                    }
                    _ => ResponseTemplate::new(200).set_body_bytes(self.0.clone()),
                }
            }
        }

        fn fixture(name: &str) -> Vec<u8> {
            std::fs::read(format!(
                "{}/tests/fixtures/audio/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        }

        fn item(id: &str, parent: &str, name: &str, size: usize, ctag: &str) -> serde_json::Value {
            serde_json::json!({
                "id": id, "name": name, "size": size, "cTag": ctag, "file": {},
                "parentReference": {"id": parent, "driveId": "d1"}
            })
        }

        async fn mount_delta(server: &MockServer, at: &str, items: serde_json::Value, next: &str) {
            Mock::given(method("GET"))
                .and(path(at))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "value": items,
                    "@odata.deltaLink": format!("{}{next}", server.uri())
                })))
                .up_to_n_times(1)
                .mount(server)
                .await;
        }

        async fn mount_file(server: &MockServer, id: &str, bytes: Vec<u8>) {
            Mock::given(method("GET"))
                .and(path(format!("/drives/d1/items/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "id": id,
                    "@microsoft.graph.downloadUrl": format!("{}/content/{id}", server.uri())
                })))
                .mount(server)
                .await;
            Mock::given(method("GET"))
                .and(path(format!("/content/{id}")))
                .respond_with(RangedFile(bytes))
                .mount(server)
                .await;
        }

        fn content_requests(requests: &[Request], id: &str) -> usize {
            let target = format!("/content/{id}");
            requests.iter().filter(|r| r.url.path() == target).count()
        }

        fn song_row(db: &Database, id: &str) -> Option<(String, bool, Option<String>)> {
            let conn = db.pool.get().unwrap();
            conn.query_row(
                "SELECT title, unavailable, sync_key FROM songs WHERE path = ?1",
                [song_location("d1", id)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap()
        }

        #[tokio::test]
        async fn scans_incrementally_reads_only_changes_and_survives_resync() {
            let server = MockServer::start().await;
            let gamma = fixture("song_gamma.flac");
            let alpha = fixture("song_alpha.mp3");
            Mock::given(method("GET"))
                .and(path("/me/drive"))
                .respond_with(
                    ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "d1"})),
                )
                .mount(&server)
                .await;
            mount_file(&server, "a", gamma.clone()).await;
            mount_file(&server, "b", alpha.clone()).await;

            // First scan: the whole drive; only Music/a.flac is under the picked folder.
            mount_delta(
                &server,
                "/me/drive/root/delta",
                serde_json::json!([
                    {"id": "root", "name": "root", "root": {}, "folder": {}},
                    {"id": "music", "name": "Music", "folder": {}, "parentReference": {"id": "root"}},
                    {"id": "docs", "name": "Docs", "folder": {}, "parentReference": {"id": "root"}},
                    item("a", "music", "a.flac", gamma.len(), "c1"),
                    item("x", "docs", "x.mp3", alpha.len(), "c1"),
                ]),
                "/delta2",
            )
            .await;

            let dir = tempfile::tempdir().unwrap();
            let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
            let covers = Arc::new(CoverManager::new(Arc::clone(&db), dir.path().to_path_buf()));
            {
                let conn = db.pool.get().unwrap();
                add_folder(&conn, "d1", "music", "Music", "/Music").unwrap();
            }
            let graph = GraphClient::with_base_url(
                Arc::new(StaticToken),
                server.uri(),
                crate::APP_USER_AGENT,
            );

            let first = sync_drive(&graph, &db, &covers, |_| {}).await.unwrap();
            assert_eq!((first.added, first.errors), (1, 0));
            let (title, unavailable, key) = song_row(&db, "a").unwrap();
            assert_eq!(title, "Song Gamma");
            assert!(!unavailable);
            assert!(key.unwrap().starts_with("tag:"));
            assert!(
                song_row(&db, "x").is_none(),
                "files outside picked folders are skipped"
            );
            let requests = server.received_requests().await.unwrap();
            let gamma_reads = content_requests(&requests, "a");
            assert!(gamma_reads >= 1);
            // Range reads only: the whole file is never requested.
            assert!(requests
                .iter()
                .filter(|r| r.url.path() == "/content/a")
                .all(|r| r.headers.contains_key("range")));

            // Rescan after one change: only the new file is read, never `a` again.
            mount_delta(
                &server,
                "/delta2",
                serde_json::json!([item("b", "music", "b.mp3", alpha.len(), "c1")]),
                "/delta3",
            )
            .await;
            let second = sync_drive(&graph, &db, &covers, |_| {}).await.unwrap();
            assert_eq!((second.to_read, second.added), (1, 1));
            let requests = server.received_requests().await.unwrap();
            assert_eq!(content_requests(&requests, "a"), gamma_reads);
            assert!(content_requests(&requests, "b") >= 1);

            // A deletion marks the song unavailable and unlinks it.
            mount_delta(
                &server,
                "/delta3",
                serde_json::json!([{"id": "b", "deleted": {}}]),
                "/delta4",
            )
            .await;
            let third = sync_drive(&graph, &db, &covers, |_| {}).await.unwrap();
            assert_eq!(third.removed, 1);
            assert!(song_row(&db, "b").unwrap().1);
            {
                let conn = db.pool.get().unwrap();
                assert!(!linked_song_ids(&conn).is_empty());
                assert_eq!(linked_song_ids(&conn).len(), 1);
            }

            // An expired delta link re-lists the drive; unchanged `a` isn't re-read.
            Mock::given(method("GET"))
                .and(path("/delta4"))
                .respond_with(ResponseTemplate::new(410).set_body_json(serde_json::json!({
                    "error": {"code": "resyncRequired", "message": "Resync required"}
                })))
                .mount(&server)
                .await;
            mount_delta(
                &server,
                "/me/drive/root/delta",
                serde_json::json!([
                    {"id": "root", "name": "root", "root": {}, "folder": {}},
                    {"id": "music", "name": "Music", "folder": {}, "parentReference": {"id": "root"}},
                    item("a", "music", "a.flac", gamma.len(), "c1"),
                ]),
                "/delta5",
            )
            .await;
            let fourth = sync_drive(&graph, &db, &covers, |_| {}).await.unwrap();
            assert_eq!((fourth.to_read, fourth.errors), (0, 0));
            let requests = server.received_requests().await.unwrap();
            assert_eq!(content_requests(&requests, "a"), gamma_reads);
            assert!(!song_row(&db, "a").unwrap().1);

            // Signing out keeps the songs, unavailable; removing the folder unlinks them.
            {
                let mut conn = db.pool.get().unwrap();
                assert_eq!(mark_all_unavailable(&conn).unwrap(), 2);
                assert!(song_row(&db, "a").unwrap().1);
                let folder_id: i64 = conn
                    .query_row("SELECT id FROM onedrive_sources", [], |r| r.get(0))
                    .unwrap();
                remove_folder(&mut conn, folder_id).unwrap();
                assert!(linked_song_ids(&conn).is_empty());
            }
        }
    }

    #[test]
    fn songs_are_badged_with_their_picked_folder_and_appearance_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        add_folder(&conn, "d", "rock", "Rock", "/Music/Rock").unwrap();
        for (item, parent, name, folder) in [
            ("music", "root", "Music", 1),
            ("rock", "music", "Rock", 1),
            ("jazz", "music", "Jazz", 1),
            ("a", "rock", "a.mp3", 0),
            ("b", "jazz", "b.mp3", 0),
        ] {
            conn.execute(
                "INSERT INTO onedrive_items (drive_id, item_id, parent_id, name, is_folder)
                 VALUES ('d', ?1, ?2, ?3, ?4)",
                params![item, parent, name, folder],
            )
            .unwrap();
        }
        // Only files that are library songs are badged.
        for (item, title) in [("a", "A"), ("b", "B")] {
            conn.execute(
                "INSERT INTO songs (source, path, title) VALUES (?1, ?2, ?3)",
                params![
                    crate::models::SongSource::OneDrive as i32,
                    song_location("d", item),
                    title
                ],
            )
            .unwrap();
            conn.execute(
                "UPDATE onedrive_items SET song_id = last_insert_rowid() WHERE item_id = ?1",
                [item],
            )
            .unwrap();
        }
        let map = item_folders(&conn).unwrap();
        let id = list_folders(&conn, None).unwrap()[0].id;
        assert_eq!(map.get("a"), Some(&id));
        assert_eq!(map.get("b"), None);

        set_folder_appearance(&conn, id, Some("  Loud  "), Some("guitar"), Some("#fff")).unwrap();
        let folder = &list_folders(&conn, None).unwrap()[0];
        assert_eq!(folder.display_name(), "Loud");
        assert_eq!(folder.icon.as_deref(), Some("guitar"));
        set_folder_appearance(&conn, id, Some(" "), None, None).unwrap();
        assert_eq!(list_folders(&conn, None).unwrap()[0].display_name(), "Rock");
    }

    #[test]
    fn the_onedrive_filter_selects_the_songs_below_a_picked_folder() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        add_folder(&conn, "d", "rock", "Rock", "/Music/Rock").unwrap();
        for (item, parent, name, folder) in [
            ("rock", "music", "Rock", 1),
            ("deep", "rock", "Deep", 1),
            ("a", "rock", "a.mp3", 0),
            ("c", "deep", "c.mp3", 0),
            ("b", "jazz", "b.mp3", 0),
        ] {
            conn.execute(
                "INSERT INTO onedrive_items (drive_id, item_id, parent_id, name, is_folder)
                 VALUES ('d', ?1, ?2, ?3, ?4)",
                params![item, parent, name, folder],
            )
            .unwrap();
        }
        for item in ["a", "b", "c"] {
            conn.execute(
                "INSERT INTO songs (source, path, title) VALUES (?1, ?2, ?3)",
                params![
                    crate::models::SongSource::OneDrive as i32,
                    song_location("d", item),
                    item
                ],
            )
            .unwrap();
        }
        let id = list_folders(&conn, None).unwrap()[0].id;
        let titles = |spec: String| -> Vec<String> {
            let filter = &crate::filter_parser::parse_query(&spec).field_filters[0];
            let sql = format!(
                "SELECT title FROM songs WHERE {} ORDER BY title",
                filter.to_sql_clause(1)
            );
            let mut stmt = conn.prepare(&sql).unwrap();
            stmt.query_map([id], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(titles("onedrive:=1".into()), ["a", "c"]);
        assert_eq!(titles("onedrive:!=1".into()), ["b"]);
    }

    #[test]
    fn a_portable_token_matches_whatever_case_the_other_pc_stored_the_drive_in() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        // An uppercase caller is stored lowercase.
        add_folder(&conn, "751D3EDC", "751D3EDC!sRock", "Rock", "/Rock").unwrap();
        assert_eq!(list_folders(&conn, None).unwrap()[0].drive_id, "751d3edc");
        conn.execute(
            "INSERT INTO onedrive_items (drive_id, item_id, parent_id, name, is_folder)
             VALUES ('751d3edc', '751D3EDC!sA', '751D3EDC!sRock', 'a.mp3', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO songs (source, path, title) VALUES (?1, ?2, 'a')",
            params![
                crate::models::SongSource::OneDrive as i32,
                song_location("751d3edc", "751D3EDC!sA")
            ],
        )
        .unwrap();
        let count = |token: &str| -> i64 {
            let filter =
                &crate::filter_parser::parse_query(&format!("onedrive:={token}")).field_filters[0];
            conn.query_row(
                &format!(
                    "SELECT COUNT(*) FROM songs WHERE {}",
                    filter.to_sql_clause(1)
                ),
                [token],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(count("751D3EDC/751D3EDC!sRock"), 1, "uppercase drive");
        assert_eq!(count("751d3edc/751D3EDC!sRock"), 1, "lowercase drive");
        assert_eq!(count("751D3EDC/751d3edc!srock"), 0, "item id is exact");
    }

    #[test]
    fn another_accounts_drive_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        add_folder(&conn, "old", "m", "Music", "/Music").unwrap();
        add_folder(&conn, "new", "m", "Music", "/Music").unwrap();
        conn.execute(
            "INSERT INTO songs (id, path, title, source) VALUES (1, 'onedrive://old/a', 't', 13)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO onedrive_items (drive_id, item_id, name, is_folder, song_id)
             VALUES ('old', 'a', 'a.mp3', 0, 1)",
            [],
        )
        .unwrap();
        forget_other_drives(&conn, "new").unwrap();
        assert!(linked_song_ids(&conn).is_empty());
        let unavailable: i64 = conn
            .query_row("SELECT unavailable FROM songs WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(unavailable, 1);
        assert_eq!(list_folders(&conn, Some("old")).unwrap().len(), 0);
        assert_eq!(list_folders(&conn, Some("new")).unwrap().len(), 1);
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

    #[test]
    fn music_sync_progress_omits_error_when_none() {
        let ok = serde_json::to_value(MusicSyncProgress::default()).unwrap();
        assert!(ok.get("error").is_none());

        let err = serde_json::to_value(MusicSyncProgress {
            done: true,
            error: Some("network down".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            err.get("error").and_then(|v| v.as_str()),
            Some("network down")
        );
        assert_eq!(err.get("done").and_then(|v| v.as_bool()), Some(true));
    }
}
