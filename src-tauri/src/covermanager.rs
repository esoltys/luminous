//! Cover art acquisition, caching, and lookup.
//!
//! Art comes from three sources, tried in this order by the collection
//! scanner: image files sitting next to the song (`scan_folder_art`),
//! embedded tag pictures (`extract_embedded_art`), then an iTunes Search API
//! fallback (`fetch_remote_cover`). Folder art goes first because it's used
//! in place, while embedded art costs a copy in the cache — so a library
//! that has both doesn't duplicate every cover. Albumless singles are the
//! exception: they check embedded art first, since a shared `cover.jpg` in
//! a singles folder isn't any one single's cover. For the same reason folder
//! art is ignored in any folder whose audio files carry more than one album
//! tag. Whichever source succeeds
//! writes into `songs.art_automatic`; a user-picked cover instead goes in
//! `art_manual` and always takes precedence (see `get_cover_art_path`/
//! `get_cover_art_uri`). Extracted/downloaded images are cached as files
//! under `covers_dir`, keyed by `get_album_hash`.

use crate::collection::SelfWriteTracker;
use crate::custom_cover::IMAGE_EXTENSIONS;
use crate::db::Database;
use crate::library_paths;
use anyhow::{Context, Result};
use lofty::{file::TaggedFileExt, picture::PictureType, probe::Probe, tag::Accessor};
use parking_lot::{Condvar, Mutex};
use rusqlite::{params, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

/// Position in the Standardized Artwork Hierarchy (#98). Declaration order is
/// significant: `derive(PartialOrd, Ord)` sorts variants in this order, which
/// is exactly the discovery priority the issue specifies — primary cover
/// first, unnamed subfolder finds last. Embedded tag pictures are folded into
/// the same ordering via `category_for_picture_type` so a `CoverFront` image
/// embedded in the file and a `cover.jpg` sitting next to it rank the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArtworkCategory {
    PrimaryCover,
    BackCover,
    DiscMedia,
    Booklet,
    Matrix,
    ArtistPortrait,
    BandLogo,
    FanartBanner,
    /// Catch-all for files found in a nested artwork subfolder (`Artwork/`,
    /// `Scans/`, etc.) whose name doesn't match any of the categories above.
    Subfolder,
}

impl ArtworkCategory {
    /// Stable snake_case key used across the IPC boundary (#758) — the
    /// frontend's `ExtendedArtworkCategory` union type (#759) mirrors these
    /// exact values, so don't rename a variant here without updating there.
    pub fn as_str(&self) -> &'static str {
        match self {
            ArtworkCategory::PrimaryCover => "primary_cover",
            ArtworkCategory::BackCover => "back_cover",
            ArtworkCategory::DiscMedia => "disc_media",
            ArtworkCategory::Booklet => "booklet",
            ArtworkCategory::Matrix => "matrix",
            ArtworkCategory::ArtistPortrait => "artist_portrait",
            ArtworkCategory::BandLogo => "band_logo",
            ArtworkCategory::FanartBanner => "fanart_banner",
            ArtworkCategory::Subfolder => "subfolder",
        }
    }

    /// True for categories that belong to an album (primary cover, back cover,
    /// disc media, booklet, matrix, or unnamed subfolder finds). Excludes
    /// parent artist-level categories (portrait, band logo, fanart banner).
    pub fn is_album_level(&self) -> bool {
        matches!(
            self,
            ArtworkCategory::PrimaryCover
                | ArtworkCategory::BackCover
                | ArtworkCategory::DiscMedia
                | ArtworkCategory::Booklet
                | ArtworkCategory::Matrix
                | ArtworkCategory::Subfolder
        )
    }
}

/// One discovered artwork file, categorized and ready to sort by
/// `ArtworkCategory` (primary key) then filename (tiebreaker) — see
/// `ExtendedArtworkSet::sorted`.
#[derive(Debug, Clone)]
pub struct ArtworkEntry {
    pub category: ArtworkCategory,
    pub path: PathBuf,
}

/// Result of a hierarchical local-filesystem artwork scan for one song, built
/// by `scan_extended_artwork`. Purely a discovery/ordering result — callers
/// decide what to do with the paths (cache, expose via IPC, etc.).
#[derive(Debug, Clone, Default)]
pub struct ExtendedArtworkSet {
    pub entries: Vec<ArtworkEntry>,
}

impl ExtendedArtworkSet {
    /// Entries ordered by the Standardized Artwork Hierarchy (category, then
    /// filename as a tiebreaker) — not flat alphabetical, which would put
    /// e.g. `booklet.jpg` ahead of `cover.jpg`. Primary covers are ordered
    /// album folder before subfolders, then by `COVER_NAMES`, so the first one
    /// is the file `folder_art_rank` picks as the album's cover.
    pub fn sorted(mut self) -> Self {
        self.entries.sort_by_cached_key(|e| {
            let name = e
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase());
            let preference = (e.category == ArtworkCategory::PrimaryCover).then(|| {
                // Fewer path components puts the album folder's covers ahead
                // of those in its artwork subfolders.
                let rank = folder_art_rank(&e.path).map_or(usize::MAX, |(rank, _)| rank);
                (e.path.components().count(), rank)
            });
            (e.category, preference, name)
        });
        self
    }

    /// The top-ranked entry, if any — the album cover-stack's thumbnail and
    /// the file the "Open Images" action opens first (#760).
    pub fn primary(&self) -> Option<&ArtworkEntry> {
        self.entries.first()
    }
}

/// Filename prefix of the covers this module copies into `covers_dir`
/// (extracted or downloaded). A `songs.art_automatic` starting with it is such
/// a cached copy; a cover used in place is stored as a full path.
pub(crate) const CACHED_ART_PREFIX: &str = "album-";

/// Derived provenance of a song's active cover art, exposed over IPC so the
/// frontend never has to inspect internal `art_automatic` cache filename
/// prefixes (such as `CACHED_ART_PREFIX`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverArtSource {
    /// User-picked cover stored in `songs.art_manual`.
    Manual,
    /// Embedded picture extracted from the audio file.
    Embedded,
    /// Image file living next to the song in its folder.
    Folder,
    /// Downloaded remote cover cached under `CACHED_ART_PREFIX`.
    Remote,
    /// No active cover art (either unset or never resolved).
    None,
}

/// Classifies a song's active cover art using the same precedence as
/// `CoverManager::get_cover_art_path` (`art_manual` > `art_unset` >
/// `art_automatic`), distinguishing cached embedded art from cached remote
/// downloads via `art_embedded`.
pub fn classify_art_source(
    art_manual: Option<&str>,
    art_automatic: Option<&str>,
    art_embedded: bool,
    art_unset: bool,
) -> CoverArtSource {
    if art_manual.is_some() {
        return CoverArtSource::Manual;
    }
    if art_unset {
        return CoverArtSource::None;
    }
    match art_automatic {
        Some(auto) if auto.starts_with(CACHED_ART_PREFIX) => {
            if art_embedded {
                CoverArtSource::Embedded
            } else {
                CoverArtSource::Remote
            }
        }
        Some(_) => CoverArtSource::Folder,
        None => CoverArtSource::None,
    }
}

/// File stems that make an image in an album folder that album's cover, best
/// first. Shared by the folder-art lookup, the artwork hierarchy and the
/// organizer.
const COVER_NAMES: &[&str] = &[
    "cover",
    "folder",
    "front",
    "album",
    "albumart",
    "artwork",
    "cover-art",
    "album-art",
    "folder-art",
];
const BACK_COVER_NAMES: &[&str] = &["back", "rear", "backcover"];
const DISC_MEDIA_NAMES: &[&str] = &["disc", "cd", "discart", "medium"];
const BOOKLET_NAMES: &[&str] = &["booklet", "insert", "inlay", "liner"];
const MATRIX_NAMES: &[&str] = &["tray", "matrix", "spine"];
const ARTIST_PORTRAIT_NAMES: &[&str] = &["artist", "folder", "thumb", "photo"];
const BAND_LOGO_NAMES: &[&str] = &["logo", "clearlogo"];
const FANART_NAMES: &[&str] = &["fanart", "backdrop", "background", "banner"];
const SUBFOLDER_DIR_NAMES: &[&str] = &["artwork", "art", "scans", "extrafanart"];

fn cover_name_rank(stem_lower: &str) -> Option<usize> {
    COVER_NAMES.iter().position(|name| *name == stem_lower)
}

/// Whether `path` has one of the artwork formats, in any letter case.
pub(crate) fn has_artwork_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
}

/// `None` unless `path` is named like a folder cover (`cover.jpg`,
/// `AlbumArt.PNG`, ...). Otherwise its preference among the covers of one
/// folder, lowest first, so the choice doesn't depend on listing order. Reads
/// only the name, so remote listings (WebDAV, OneDrive) can use it too.
pub(crate) fn folder_art_rank(path: &Path) -> Option<(usize, String)> {
    if !has_artwork_extension(path) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?.to_lowercase();
    let name = path.file_name()?.to_str()?.to_lowercase();
    Some((cover_name_rank(&stem)?, name))
}

/// The folder cover among `candidates`, each named by `path_of`: the one with
/// the lowest `folder_art_rank`, or `None` if none is named like a cover.
pub(crate) fn best_folder_art<T>(
    candidates: impl IntoIterator<Item = T>,
    path_of: impl Fn(&T) -> &Path,
) -> Option<T> {
    candidates
        .into_iter()
        .filter_map(|c| Some((folder_art_rank(path_of(&c))?, c)))
        .min_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, c)| c)
}

/// Whether `stem_lower` names an album-level image (cover, back, disc,
/// booklet or tray).
pub(crate) fn is_album_art_stem(stem_lower: &str) -> bool {
    categorize_album_art_name(stem_lower, None).is_some()
}

/// Categorize a same-album-directory (or subfolder) filename stem against the
/// album-level categories (Primary Cover, Back Cover, Disc/Vinyl Media,
/// Booklet & Inserts, Matrix/Tray), plus an exact `{AlbumName}.*` match for
/// Primary Cover. Returns `None` for names that don't match any album-level
/// category (artist/band/fanart names are matched separately by
/// `categorize_artist_folder_name`, since they only apply in the parent
/// artist directory).
fn categorize_album_art_name(
    stem_lower: &str,
    album_name: Option<&str>,
) -> Option<ArtworkCategory> {
    if cover_name_rank(stem_lower).is_some() {
        return Some(ArtworkCategory::PrimaryCover);
    }
    if let Some(album) = album_name {
        let album_lower = album.trim().to_lowercase();
        if !album_lower.is_empty() && stem_lower == album_lower {
            return Some(ArtworkCategory::PrimaryCover);
        }
    }
    if BACK_COVER_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::BackCover);
    }
    if DISC_MEDIA_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::DiscMedia);
    }
    if BOOKLET_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::Booklet);
    }
    if MATRIX_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::Matrix);
    }
    None
}

/// Categorize a filename stem found in the *parent* (artist-level) directory
/// against the artist/band categories (Artist Portraits, Band Logos,
/// Background & Hero Banners). Returns `None` for names that don't match.
fn categorize_artist_folder_name(stem_lower: &str) -> Option<ArtworkCategory> {
    if ARTIST_PORTRAIT_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::ArtistPortrait);
    }
    if BAND_LOGO_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::BandLogo);
    }
    if FANART_NAMES.contains(&stem_lower) {
        return Some(ArtworkCategory::FanartBanner);
    }
    None
}

/// Windows Media Player's album-art cache: alongside `Folder.jpg` it writes
/// `AlbumArtSmall.jpg` and `AlbumArt_{GUID}_Large.jpg`/`_Small.jpg`, which are
/// resized copies of the same cover. Counting them would show one cover as
/// four images, so the extended-artwork scan skips them and keeps `Folder.jpg`.
fn is_wmp_album_art_thumbnail(stem_lower: &str) -> bool {
    stem_lower == "albumartsmall"
        || (stem_lower.starts_with("albumart_{")
            && (stem_lower.ends_with("}_large") || stem_lower.ends_with("}_small")))
}

/// A file the extended-artwork scan should consider: a supported image
/// extension, and not one of WMP's derived thumbnails.
fn is_extended_artwork_candidate(path: &Path) -> bool {
    path.is_file()
        && has_artwork_extension(path)
        && !path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| is_wmp_album_art_thumbnail(&stem.to_lowercase()))
}

/// Map a lofty embedded-picture `PictureType` onto the same hierarchy used
/// for filesystem finds, so an embedded `CoverFront` picture and a
/// `cover.jpg` on disk sort identically. Unmapped/`Other` types fall back to
/// `Subfolder`, the lowest-priority category, per #98's ordering rules.
pub fn category_for_picture_type(picture_type: PictureType) -> ArtworkCategory {
    match picture_type {
        PictureType::CoverFront => ArtworkCategory::PrimaryCover,
        PictureType::CoverBack => ArtworkCategory::BackCover,
        PictureType::Leaflet => ArtworkCategory::Booklet,
        PictureType::Media => ArtworkCategory::DiscMedia,
        PictureType::Artist | PictureType::LeadArtist => ArtworkCategory::ArtistPortrait,
        PictureType::Band => ArtworkCategory::ArtistPortrait,
        PictureType::BandLogo => ArtworkCategory::BandLogo,
        _ => ArtworkCategory::Subfolder,
    }
}

/// Scan one directory (non-recursively) for files matching `categorize`,
/// pushing a categorized `ArtworkEntry` for each match into `out`.
fn scan_dir_for_category(
    dir: &Path,
    categorize: impl Fn(&str) -> Option<ArtworkCategory>,
    out: &mut Vec<ArtworkEntry>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !is_extended_artwork_candidate(&path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(category) = categorize(stem.to_lowercase().as_str()) {
            out.push(ArtworkEntry { category, path });
        }
    }
}

/// Like `scan_dir_for_category`, but a file that doesn't match a named
/// category still gets included as `Subfolder` fallback instead of being
/// silently dropped — for a directory whose *entire* contents are known to
/// be artwork scans (the album directory itself, or a nested artwork
/// subfolder), a compound or numbered filename (`Booklet 1.jpg`,
/// `Front + OBI.jpg`) is still legitimate album artwork, just unranked
/// (#855).
fn scan_dir_for_category_with_fallback(
    dir: &Path,
    categorize: impl Fn(&str) -> Option<ArtworkCategory>,
    out: &mut Vec<ArtworkEntry>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !is_extended_artwork_candidate(&path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let category =
            categorize(stem.to_lowercase().as_str()).unwrap_or(ArtworkCategory::Subfolder);
        out.push(ArtworkEntry { category, path });
    }
}

/// Scan a nested artwork subfolder (`Artwork/`, `Scans/`, etc.): files whose
/// name matches an album-level or artist-level category keep that category;
/// everything else with a supported extension falls back to `Subfolder`, per
/// #98's "Common Subfolder Conventions" — content is still discoverable, it
/// just sorts after the named categories.
fn scan_subfolder(dir: &Path, album_name: Option<&str>, out: &mut Vec<ArtworkEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !is_extended_artwork_candidate(&path) {
            continue;
        }
        let stem_lower = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        let category = categorize_album_art_name(&stem_lower, album_name)
            .or_else(|| categorize_artist_folder_name(&stem_lower))
            .unwrap_or(ArtworkCategory::Subfolder);
        out.push(ArtworkEntry { category, path });
    }
}

/// Full hierarchical artwork scan for a song at `audio_path`, per #98's
/// Standardized Artwork Hierarchy: the album directory (primary/secondary
/// categories, including an exact `{album_name}.*` match), its artwork
/// subfolders (`Artwork/`, `Art/`, `Scans/`, `extrafanart/`). Artist images
/// come from [`scan_artist_artwork`]. Purely a discovery pass — doesn't touch
/// the DB or copy/cache anything; call `.sorted()` on the result for hierarchy
/// order.
pub fn scan_extended_artwork(audio_path: &Path, album_name: Option<&str>) -> ExtendedArtworkSet {
    let mut entries = Vec::new();

    let Some(album_dir) = audio_path.parent() else {
        return ExtendedArtworkSet { entries };
    };

    scan_dir_for_category_with_fallback(
        album_dir,
        |stem| categorize_album_art_name(stem, album_name),
        &mut entries,
    );

    if let Ok(dir_entries) = std::fs::read_dir(album_dir) {
        for entry in dir_entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if SUBFOLDER_DIR_NAMES.contains(&name.to_lowercase().as_str()) {
                scan_subfolder(&path, album_name, &mut entries);
            }
        }
    }

    ExtendedArtworkSet { entries }
}

/// The artist portraits, band logos and banners in the artist's folders
/// ([`crate::artist_folder::artist_folders`], best first). Each category comes
/// from the first folder that has it.
pub fn scan_artist_artwork(folders: &[PathBuf]) -> ExtendedArtworkSet {
    let mut entries: Vec<ArtworkEntry> = Vec::new();
    for folder in folders {
        let mut found = Vec::new();
        scan_dir_for_category(folder, categorize_artist_folder_name, &mut found);
        found.retain(|f| entries.iter().all(|e| e.category != f.category));
        entries.append(&mut found);
    }
    ExtendedArtworkSet { entries }.sorted()
}

/// Build a `luminous-art://local/` webview URI for an absolute filesystem
/// path discovered by `scan_extended_artwork` — same convention the existing
/// single-cover folder-art path uses (see `get_cover_art_uri`'s
/// `local/` branch), so the frontend `<img>` tag handling doesn't need a
/// second code path for extended artwork.
pub fn local_artwork_uri(path: &Path) -> String {
    format!("luminous-art://local/{}", path.to_string_lossy())
}

/// Narrowest `?w=` a `luminous-art://` request may ask for (#1528): smaller
/// isn't worth a cache entry. At `CACHE_MAX_EDGE` and above, the regular
/// cached copy already is the answer.
const MIN_SIZED_EDGE: u32 = 64;

/// Splits the query off a `luminous-art://` URI and returns the `w=<px>`
/// width it asks for (#1528), so a card loads a cover no larger than it's
/// drawn. `v=<n>` is the frontend's cover-art version (#1755): it only makes
/// the webview re-request a rescanned cover, so it's dropped here. A suffix
/// is a query only when every `k=v` pair has one of those keys; anything
/// else after a `?` stays part of the path (a Linux folder-art path isn't
/// percent-encoded, so it may hold a `?`).
fn split_size_query(uri: &str) -> (&str, Option<u32>) {
    let Some((base, query)) = uri.rsplit_once('?') else {
        return (uri, None);
    };
    let mut width = None;
    for pair in query.split('&') {
        match pair.split_once('=') {
            Some(("w", w)) => match w.parse::<u32>() {
                Ok(w) => width = Some(w),
                Err(_) => return (uri, None),
            },
            Some(("v", v)) if v.parse::<u64>().is_ok() => {}
            _ => return (uri, None),
        }
    }
    let width = width.filter(|w| (MIN_SIZED_EDGE..CACHE_MAX_EDGE).contains(w));
    (base, width)
}

/// Serves a `luminous-art://` request: `local/<percent-encoded absolute path>`
/// for folder art used in place, anything else a filename in `covers_dir`.
/// A `?w=<px>` suffix on a cached cover or a folder-art thumbnail asks for a
/// copy downscaled to fit that edge (see `serve_sized_copy`).
/// Blocking file I/O — the protocol handler in `lib.rs` runs it on the
/// blocking pool, never on the UI thread.
pub fn serve_art_request(covers_dir: &Path, uri: &str) -> tauri::http::Response<Vec<u8>> {
    let (uri, width) = split_size_query(uri);
    let mut trimmed = uri;
    // On Windows WebView2, requests are made to `http://luminous-art.localhost/`
    // via the frontend rewrite in `getCoverArtUrl()`. wry intercepts the HTTP request
    // and runs `revert_uri_work_around` which rewrites the URI to `luminous-art://localhost/`
    // before calling this handler (see #715). We strip either prefix here.
    if let Some(t) = uri.strip_prefix("http://luminous-art.localhost/") {
        trimmed = t;
    } else if let Some(t) = uri.strip_prefix("luminous-art://") {
        trimmed = t;
    }

    // If the webview prepends localhost/ to the authority, strip it
    if trimmed.starts_with("localhost/") {
        trimmed = trimmed.strip_prefix("localhost/").unwrap_or(trimmed);
    }

    // Webviews normalize empty paths to trailing slashes (e.g. URI/ -> path/)
    trimmed = trimmed.trim_end_matches('/');

    if let Some(rest) = trimmed.strip_prefix("embedded/") {
        return serve_embedded_art(covers_dir, rest);
    }

    if let Some(rest) = trimmed.strip_prefix("thumb/") {
        let decoded = percent_encoding::percent_decode_str(rest)
            .decode_utf8_lossy()
            .into_owned();
        if let Some(width) = width {
            return serve_sized_copy(covers_dir, Path::new(&decoded), width);
        }
        return serve_folder_art_thumbnail(covers_dir, Path::new(&decoded));
    }

    let file_path = if trimmed.starts_with("local/") {
        let local_path = trimmed.strip_prefix("local/").unwrap_or(trimmed);
        let decoded = percent_encoding::percent_decode_str(local_path)
            .decode_utf8_lossy()
            .into_owned();
        std::path::PathBuf::from(decoded)
    } else {
        let decoded = percent_encoding::percent_decode_str(trimmed)
            .decode_utf8_lossy()
            .into_owned();
        if let Some(width) = width {
            return serve_sized_copy(covers_dir, &covers_dir.join(&decoded), width);
        }
        covers_dir.join(decoded)
    };

    log::trace!(
        "Custom protocol: URI = {}, Resolved path = {:?} (exists: {})",
        uri,
        file_path,
        file_path.exists()
    );

    serve_image_file(&file_path)
}

/// Serve `source` (folder art used in place, often megabytes and often on a
/// slow or network drive) as a `CACHE_MAX_EDGE` thumbnail, generated once into
/// `covers_dir/thumbs/` and keyed on path + mtime + size so an edited file is
/// re-thumbnailed. Lists and grids show folder art at the same size as cached
/// embedded art; only the first view of a file pays to read it in full.
/// Falls back to the original on any failure.
fn serve_folder_art_thumbnail(covers_dir: &Path, source: &Path) -> tauri::http::Response<Vec<u8>> {
    serve_cached_downscale(covers_dir, source, "", CACHE_MAX_EDGE)
}

/// Serve `source` — a covers-cache file or folder art — downscaled to fit
/// `max_edge` (#1528), so a grid card decodes a cover the size it's drawn
/// rather than the `CACHE_MAX_EDGE` copy, which is 2–3x the pixels a 240 px
/// card needs. Made from `source` on first request and cached in `thumbs/`
/// beside the folder-art thumbnails, so scanning never pays for it.
fn serve_sized_copy(
    covers_dir: &Path,
    source: &Path,
    max_edge: u32,
) -> tauri::http::Response<Vec<u8>> {
    serve_cached_downscale(covers_dir, source, &format!("w{max_edge}|"), max_edge)
}

/// Per-directory answer to [`folder_holds_one_album`], tagged with the
/// directory's modified time so adding or removing a file invalidates it.
/// Retagging a file in place does not touch the directory's mtime, so a retag
/// is picked up after the next file add/remove or an app restart.
static ONE_ALBUM_DIRS: LazyLock<Mutex<HashMap<PathBuf, (SystemTime, bool)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Whether the songs of one folder name at most one album. A folder image
/// (`cover.jpg`) can only be one album's cover, so watched, WebDAV and OneDrive
/// folders all use it only when this holds; in a flat folder shared by several
/// albums it would otherwise paint one cover over all of them.
///
/// `albums` are album tags as written. Case and surrounding whitespace don't
/// tell albums apart, and a blank tag never counts as an album. Stops reading
/// `albums` at the second one.
pub(crate) fn holds_one_album<S: AsRef<str>>(albums: impl IntoIterator<Item = S>) -> bool {
    let mut titles = albums
        .into_iter()
        .map(|album| crate::album_key::album_key(album.as_ref()))
        .filter(|title| !title.is_empty());
    match titles.next() {
        Some(first) => titles.all(|title| title == first),
        None => true,
    }
}

/// Album tag of one audio file; `None` when the file is unreadable or has no
/// album.
fn read_album_tag(path: &Path) -> Option<String> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    tag.album().map(|album| album.into_owned())
}

/// [`holds_one_album`] for the audio files in the local folder `dir`.
fn folder_holds_one_album(dir: &Path) -> bool {
    let mtime = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    if let Some(mtime) = mtime {
        if let Some((cached_at, answer)) = ONE_ALBUM_DIRS.lock().get(dir) {
            if *cached_at == mtime {
                return *answer;
            }
        }
    }

    let one_album = std::fs::read_dir(dir).map_or(true, |entries| {
        holds_one_album(
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|path| crate::collection::is_audio_file(path))
                .filter_map(|path| read_album_tag(&path)),
        )
    });

    if let Some(mtime) = mtime {
        ONE_ALBUM_DIRS
            .lock()
            .insert(dir.to_path_buf(), (mtime, one_album));
    }
    one_album
}

static THUMB_INFLIGHT: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static THUMB_CONDVAR: LazyLock<Condvar> = LazyLock::new(Condvar::new);

struct ThumbGuard(String);
impl Drop for ThumbGuard {
    fn drop(&mut self) {
        THUMB_INFLIGHT.lock().remove(&self.0);
        THUMB_CONDVAR.notify_all();
    }
}

fn find_cached_thumb(thumbs_dir: &Path, key: &str) -> Option<(Vec<u8>, &'static str)> {
    for ext in ["jpg", "png"] {
        let cached = thumbs_dir.join(format!("{key}.{ext}"));
        if let Ok(data) = std::fs::read(&cached) {
            let ext_str = if ext == "png" { "png" } else { "jpg" };
            return Some((data, ext_str));
        }
    }
    None
}

fn write_thumb_file(thumbs_dir: &Path, key: &str, ext: &str, data: &[u8]) {
    let target = thumbs_dir.join(format!("{key}.{ext}"));
    if target.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(thumbs_dir);
    let tmp = thumbs_dir.join(format!("{key}.tmp"));
    if std::fs::write(&tmp, data).is_ok() && std::fs::rename(&tmp, &target).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Pre-generates the standard card-sized thumbnails (384 px and 256 px) from
/// an intermediate image (at most 600 px) in a single pass (#1648).
/// Returns the encoded bytes for `max_edge` if it matches 256 or 384.
fn generate_card_tiers(
    thumbs_dir: &Path,
    img_intermediate: &image::DynamicImage,
    format: image::ImageFormat,
    ext: &str,
    w256_key: &str,
    w384_key: &str,
    max_edge: u32,
) -> Option<Vec<u8>> {
    let img_384 = img_intermediate.resize(384, 384, image::imageops::FilterType::Triangle);
    let bytes_384 = encode_image(&img_384, format);
    if let Some(ref b) = bytes_384 {
        write_thumb_file(thumbs_dir, w384_key, ext, b);
    }

    let img_256 = img_384.resize(256, 256, image::imageops::FilterType::Triangle);
    let bytes_256 = encode_image(&img_256, format);
    if let Some(ref b) = bytes_256 {
        write_thumb_file(thumbs_dir, w256_key, ext, b);
    }

    if max_edge == 256 {
        bytes_256
    } else if max_edge == 384 {
        bytes_384
    } else {
        None
    }
}

/// Serve `source` downscaled to fit `max_edge`, from `covers_dir/thumbs/`
/// when it was made before. Keyed on `tag` + path + mtime + size, so an
/// edited file is redone; folder-art thumbnails use an empty `tag`.
///
/// If a canonical 600 px thumbnail is already cached, card-sized copies are
/// derived directly from it rather than re-reading the original source file (#1648).
/// On cold requests, canonical (600 px) and card-sized (256/384 px) copies are
/// generated in a single decode pass.
fn serve_cached_downscale(
    covers_dir: &Path,
    source: &Path,
    tag: &str,
    max_edge: u32,
) -> tauri::http::Response<Vec<u8>> {
    let Ok(meta) = std::fs::metadata(source) else {
        return empty_response(404);
    };
    if !meta.is_file() {
        return empty_response(404);
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let base_key = fnv1a_hex(&format!(
        "{}|{}|{}",
        source.to_string_lossy(),
        mtime,
        meta.len()
    ));
    let key = fnv1a_hex(&format!(
        "{tag}{}|{}|{}",
        source.to_string_lossy(),
        mtime,
        meta.len()
    ));
    let thumbs_dir = covers_dir.join("thumbs");

    // Fast path: if already cached on disk, return immediately.
    if let Some((data, _ext)) = find_cached_thumb(&thumbs_dir, &key) {
        return image_response(&data);
    }

    // Coalesce concurrent requests for the same source thumbnail: thread contention
    // during fast grid scrolls waits on `base_key` rather than decoding redundantly.
    let _guard = {
        let mut inflight = THUMB_INFLIGHT.lock();
        loop {
            if let Some((data, _ext)) = find_cached_thumb(&thumbs_dir, &key) {
                return image_response(&data);
            }
            if !inflight.contains(&base_key) {
                inflight.insert(base_key.clone());
                break ThumbGuard(base_key.clone());
            }
            THUMB_CONDVAR.wait(&mut inflight);
        }
    };

    let w256_key = fnv1a_hex(&format!(
        "w256|{}|{}|{}",
        source.to_string_lossy(),
        mtime,
        meta.len()
    ));
    let w384_key = fnv1a_hex(&format!(
        "w384|{}|{}|{}",
        source.to_string_lossy(),
        mtime,
        meta.len()
    ));

    let is_inside_covers_dir = source.starts_with(covers_dir);

    // If source is external folder art, check if the 600 px canonical thumbnail is already cached.
    // If so, derive card-sized thumbnails directly from it without re-reading the original (#1648).
    if !is_inside_covers_dir {
        if let Some((data_600, ext_600)) = find_cached_thumb(&thumbs_dir, &base_key) {
            if let Ok(img_600) = image::load_from_memory(&data_600) {
                let format = if img_600.color().has_alpha() {
                    image::ImageFormat::Png
                } else {
                    image::ImageFormat::Jpeg
                };
                if img_600.width() <= max_edge && img_600.height() <= max_edge {
                    write_thumb_file(&thumbs_dir, &key, ext_600, &data_600);
                    return image_response(&data_600);
                }
                if let Some(bytes) = generate_card_tiers(
                    &thumbs_dir,
                    &img_600,
                    format,
                    ext_600,
                    &w256_key,
                    &w384_key,
                    max_edge,
                ) {
                    return image_response(&bytes);
                }
                let img_target =
                    img_600.resize(max_edge, max_edge, image::imageops::FilterType::Triangle);
                if let Some(target_bytes) = encode_image(&img_target, format) {
                    write_thumb_file(&thumbs_dir, &key, ext_600, &target_bytes);
                    return image_response(&target_bytes);
                }
            }
        }
    }

    let Ok(data) = std::fs::read(source) else {
        return empty_response(500);
    };
    let (cleaned, _mime, _source_ext) = detect_image_format_and_clean(&data);
    let Ok(img) = image::load_from_memory(cleaned) else {
        return image_response(cleaned);
    };

    let format = if img.color().has_alpha() {
        image::ImageFormat::Png
    } else {
        image::ImageFormat::Jpeg
    };
    let ext = cache_ext_for(format);

    if !is_inside_covers_dir {
        // Cold folder art: generate 600 px canonical thumbnail and card-sized copies in one pass.
        if img.width() <= CACHE_MAX_EDGE && img.height() <= CACHE_MAX_EDGE {
            write_thumb_file(&thumbs_dir, &base_key, ext, cleaned);
            if img.width() <= max_edge && img.height() <= max_edge {
                write_thumb_file(&thumbs_dir, &key, ext, cleaned);
                return image_response(cleaned);
            }
            let img_target = img.resize(max_edge, max_edge, image::imageops::FilterType::Triangle);
            let target_bytes =
                encode_image(&img_target, format).unwrap_or_else(|| cleaned.to_vec());
            write_thumb_file(&thumbs_dir, &key, ext, &target_bytes);
            return image_response(&target_bytes);
        }

        let img_600 = img.resize(
            CACHE_MAX_EDGE,
            CACHE_MAX_EDGE,
            image::imageops::FilterType::Triangle,
        );
        let bytes_600 = encode_image(&img_600, format);
        if let Some(ref b) = bytes_600 {
            write_thumb_file(&thumbs_dir, &base_key, ext, b);
        }

        if tag.is_empty() {
            return image_response(bytes_600.as_deref().unwrap_or(cleaned));
        }

        if let Some(bytes) = generate_card_tiers(
            &thumbs_dir,
            &img_600,
            format,
            ext,
            &w256_key,
            &w384_key,
            max_edge,
        ) {
            return image_response(&bytes);
        }

        let img_target = img_600.resize(max_edge, max_edge, image::imageops::FilterType::Triangle);
        let target_bytes = encode_image(&img_target, format).unwrap_or_else(|| cleaned.to_vec());
        write_thumb_file(&thumbs_dir, &key, ext, &target_bytes);
        return image_response(&target_bytes);
    }

    // Source is inside covers_dir (already at most 600 px)
    if img.width() <= max_edge && img.height() <= max_edge {
        write_thumb_file(&thumbs_dir, &key, ext, cleaned);
        return image_response(cleaned);
    }

    if let Some(bytes) = generate_card_tiers(
        &thumbs_dir,
        &img,
        format,
        ext,
        &w256_key,
        &w384_key,
        max_edge,
    ) {
        return image_response(&bytes);
    }

    let img_target = img.resize(max_edge, max_edge, image::imageops::FilterType::Triangle);
    let target_bytes = encode_image(&img_target, format).unwrap_or_else(|| cleaned.to_vec());
    write_thumb_file(&thumbs_dir, &key, ext, &target_bytes);
    image_response(&target_bytes)
}

/// Total size of the regular files directly inside `dir`; zero if it's missing.
fn dir_file_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for &byte in input.as_bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3u64);
    }
    format!("{hash:016x}")
}

fn serve_image_file(file_path: &Path) -> tauri::http::Response<Vec<u8>> {
    if file_path.exists() && file_path.is_file() {
        if let Ok(data) = std::fs::read(file_path) {
            image_response(&data)
        } else {
            empty_response(500)
        }
    } else {
        empty_response(404)
    }
}

fn image_response(data: &[u8]) -> tauri::http::Response<Vec<u8>> {
    let (cleaned_data, mime, _) = detect_image_format_and_clean(data);
    tauri::http::Response::builder()
        .status(200)
        .header("content-type", mime)
        .header("access-control-allow-origin", "*")
        .body(cleaned_data.to_vec())
        .unwrap()
}

fn empty_response(status: u16) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("access-control-allow-origin", "*")
        .body(Vec::new())
        .unwrap()
}

/// Build the `luminous-art://embedded/` URI that serves a song's
/// full-resolution embedded picture (#1272): `cache_file` is the downscaled
/// covers-cache copy served instead if the audio file can't be read (moved,
/// drive asleep), and `audio_path` is percent-encoded whole — slashes
/// included — so it stays one path segment after the cache filename.
pub fn embedded_art_uri(cache_file: &str, audio_path: &str) -> String {
    let encoded =
        percent_encoding::utf8_percent_encode(audio_path, percent_encoding::NON_ALPHANUMERIC);
    format!("luminous-art://embedded/{cache_file}/{encoded}")
}

/// Serve the `embedded/<cache file>/<encoded audio path>` form built by
/// `embedded_art_uri`: the audio file's top-ranked embedded picture at full
/// resolution, read on demand rather than cached, falling back to the
/// downscaled cache file.
fn serve_embedded_art(covers_dir: &Path, rest: &str) -> tauri::http::Response<Vec<u8>> {
    let Some((cache_file, encoded_path)) = rest.split_once('/') else {
        return empty_response(404);
    };
    let audio_path = percent_encoding::percent_decode_str(encoded_path)
        .decode_utf8_lossy()
        .into_owned();
    match CoverManager::extract_all_embedded_pictures(Path::new(&audio_path)) {
        Ok(pictures) => {
            if let Some((_category, data)) = pictures.into_iter().min_by_key(|(c, _)| *c) {
                return image_response(&data);
            }
        }
        Err(e) => log::debug!("Full-resolution embedded art unavailable for {audio_path}: {e}"),
    }
    let cache_file = percent_encoding::percent_decode_str(cache_file)
        .decode_utf8_lossy()
        .into_owned();
    // Only a bare cache filename — never let the fallback segment walk out
    // of `covers_dir`.
    if cache_file.contains(['/', '\\']) || cache_file.contains("..") {
        return empty_response(404);
    }
    serve_image_file(&covers_dir.join(cache_file))
}

/// In-flight remote fetch broadcast map keyed by canonical album identity (#1671).
/// The inner watch value is `None` while pending, and `Some(result)` once complete.
type InflightRemoteFetches = Arc<
    parking_lot::Mutex<
        std::collections::HashMap<String, tokio::sync::watch::Receiver<Option<Option<String>>>>,
    >,
>;

/// Embedded art cached while storing a batch of songs, so an album's picture is
/// written once rather than once per track.
#[derive(Default)]
pub struct ArtBatch(std::collections::HashMap<(String, String), String>);

impl ArtBatch {
    /// The cache filename for the embedded picture `data` of `song`'s album.
    pub fn cache(
        &mut self,
        covers: &CoverManager,
        song: &crate::models::Song,
        data: &[u8],
    ) -> Result<String> {
        let filled = |value: &Option<String>| value.clone().filter(|v| !v.trim().is_empty());
        let key = (
            filled(&song.album_artist)
                .or_else(|| song.artist.clone())
                .unwrap_or_default(),
            filled(&song.album)
                .or_else(|| song.title.clone())
                .unwrap_or_default(),
        );
        if let Some(cached) = self.0.get(&key) {
            return Ok(cached.clone());
        }
        let file = covers.cache_art_bytes(&key.0, &key.1, data)?;
        self.0.insert(key, file.clone());
        Ok(file)
    }
}

#[derive(Debug, Clone)]
pub struct CoverManager {
    db: Arc<Database>,
    covers_dir: PathBuf,
    itunes_base_url: String,
    /// Album hash -> cache filename for embedded art already extracted by
    /// this instance. `None` unless `with_per_scan_album_dedup` enabled it:
    /// only a scan's short-lived manager may skip re-extraction, since the
    /// long-lived watcher/app managers must pick up art changed by a retag.
    extracted_albums: Option<Arc<parking_lot::Mutex<std::collections::HashMap<String, String>>>>,
    self_writes: Option<Arc<SelfWriteTracker>>,
    /// Active remote cover fetches keyed by canonical album hash (`get_album_hash`).
    /// Concurrent callers for the same album await the in-flight result instead of
    /// dispatching duplicate network searches and downloads (#1671).
    remote_fetches: InflightRemoteFetches,
    /// Limits concurrent outbound remote cover lookups to prevent network thread
    /// saturation and rate limits (HTTP 429) during large view mounts (#1671).
    remote_fetch_semaphore: Arc<tokio::sync::Semaphore>,
}

/// Inspects raw image bytes to detect magic headers for PNG, JPEG, WEBP, GIF, BMP.
/// If extraneous bytes are prepended before valid magic headers (e.g. JPEG SOI 0xFF 0xD8 0xFF
/// or PNG header \x89PNG\r\n\x1a\n), it trims the slice to start at the valid magic header.
/// Returns `(cleaned_data_slice, mime_type, extension)`.
pub fn detect_image_format_and_clean(data: &[u8]) -> (&[u8], &'static str, &'static str) {
    if data.is_empty() {
        return (data, "image/jpeg", "jpg");
    }

    // 1. Direct magic byte checks
    if data.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return (data, "image/png", "png");
    }
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return (data, "image/jpeg", "jpg");
    }
    if data.starts_with(b"RIFF") && data.len() >= 12 && &data[8..12] == b"WEBP" {
        return (data, "image/webp", "webp");
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return (data, "image/gif", "gif");
    }
    if data.starts_with(b"BM") {
        return (data, "image/bmp", "bmp");
    }

    // 2. Scan for embedded JPEG SOI marker (0xFF, 0xD8, 0xFF) within the first 128KB if prepended with extraneous bytes
    const SCAN_LIMIT: usize = 131072;
    let search_buf = &data[..data.len().min(SCAN_LIMIT)];

    if let Some(pos) = search_buf.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF]) {
        return (&data[pos..], "image/jpeg", "jpg");
    }

    // 3. Scan for embedded PNG header (\x89PNG\r\n\x1a\n)
    const PNG_HEADER: &[u8; 8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if let Some(pos) = search_buf.windows(8).position(|w| w == PNG_HEADER) {
        return (&data[pos..], "image/png", "png");
    }

    // 4. Fallback if no magic bytes found
    (data, "image/jpeg", "jpg")
}

/// Longest edge, in pixels, of cover art written to the covers cache (#1272).
/// Matches the 600x600 the iTunes fallback already downloads; the large
/// "Now Playing" view reads the full-resolution picture straight from the
/// audio file instead (see `get_full_resolution_cover_art_uri`).
pub const CACHE_MAX_EDGE: u32 = 600;
const CACHE_JPEG_QUALITY: u8 = 85;

/// The bytes and extension to write to the covers cache for image `data`:
/// decoded, shrunk to fit `CACHE_MAX_EDGE`, and re-encoded as JPEG (PNG when
/// the image has an alpha channel). Images already within the bound are
/// cached as-is, so no generation loss. Anything the `image` crate can't
/// decode is cached as-is too — a cache entry the webview may still manage
/// to render beats none at all.
pub fn downscale_for_cache(data: &[u8]) -> (Vec<u8>, &'static str) {
    downscale_to_fit(data, CACHE_MAX_EDGE)
}

/// `downscale_for_cache` to any bound, for card-sized copies (#1528).
fn downscale_to_fit(data: &[u8], max_edge: u32) -> (Vec<u8>, &'static str) {
    let (cleaned, _mime, ext) = detect_image_format_and_clean(data);
    let Ok(img) = image::load_from_memory(cleaned) else {
        return (cleaned.to_vec(), ext);
    };
    if img.width() <= max_edge && img.height() <= max_edge {
        return (cleaned.to_vec(), ext);
    }
    let format = if img.color().has_alpha() {
        image::ImageFormat::Png
    } else {
        image::ImageFormat::Jpeg
    };
    match encode_downscaled(&img, format, max_edge) {
        Some(encoded) if encoded.len() < cleaned.len() => (encoded, cache_ext_for(format)),
        _ => (cleaned.to_vec(), ext),
    }
}

fn cache_ext_for(format: image::ImageFormat) -> &'static str {
    if format == image::ImageFormat::Png {
        "png"
    } else {
        "jpg"
    }
}

/// Resize `img` to fit `max_edge` (keeping its aspect ratio) and encode it
/// as `format` — JPEG at `CACHE_JPEG_QUALITY`, or PNG.
fn encode_downscaled(
    img: &image::DynamicImage,
    format: image::ImageFormat,
    max_edge: u32,
) -> Option<Vec<u8>> {
    let resized = img.resize(max_edge, max_edge, image::imageops::FilterType::Triangle);
    encode_image(&resized, format)
}

/// Encode an already-resized `img` as `format` — JPEG at `CACHE_JPEG_QUALITY`, or PNG.
fn encode_image(img: &image::DynamicImage, format: image::ImageFormat) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    if format == image::ImageFormat::Png {
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .ok()?;
    } else {
        let encoder =
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, CACHE_JPEG_QUALITY);
        img.to_rgb8().write_with_encoder(encoder).ok()?;
    }
    Some(out)
}

/// Returns clean JPEG bytes for `data`. If `data` is already JPEG, returns
/// the cleaned bytes directly without re-encoding. If another supported format
/// (PNG/WEBP/GIF/BMP), decodes and encodes as JPEG at quality 90.
pub fn clean_or_encode_to_jpeg(data: &[u8]) -> Vec<u8> {
    let (cleaned, _mime, ext) = detect_image_format_and_clean(data);
    if ext == "jpg" {
        return cleaned.to_vec();
    }
    if let Ok(img) = image::load_from_memory(cleaned) {
        let mut out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
        if img.to_rgb8().write_with_encoder(encoder).is_ok() {
            return out;
        }
    }
    cleaned.to_vec()
}

/// Shrink an existing oversized cache file in place, keeping its filename —
/// and so its format, since the filename is what `songs.art_automatic`
/// stores. Returns the bytes saved, or `None` when the file is already within
/// `CACHE_MAX_EDGE`, isn't a JPEG/PNG, or re-encoding wouldn't make it
/// smaller. Only the image header is read for files that are already small,
/// so sweeping an already-downscaled cache stays cheap.
fn recompress_cache_file(path: &Path) -> Option<u64> {
    let format = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        _ => return None,
    };
    let (width, height) = image::image_dimensions(path).ok()?;
    if width <= CACHE_MAX_EDGE && height <= CACHE_MAX_EDGE {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&data).ok()?;
    let encoded = encode_downscaled(&img, format, CACHE_MAX_EDGE)?;
    if encoded.len() >= data.len() {
        return None;
    }
    // Write-then-rename so a crash mid-write never leaves a truncated cover
    // behind. A leftover `.tmp` is unreferenced, so the next sweep prunes it.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &encoded).ok()?;
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some((data.len() - encoded.len()) as u64)
}

/// Outcome of `CoverManager::sweep_cache`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheSweepResult {
    pub pruned: usize,
    pub recompressed: usize,
    pub bytes_reclaimed: u64,
}

/// Bytes the covers cache occupies on disk, split by what the files are:
/// `album-*` cover art vs. everything else (artist photos, band logos and
/// header banners cached under `artist-*`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CacheUsage {
    pub album_art_bytes: u64,
    pub artist_art_bytes: u64,
    /// `thumbs/` folder-art thumbnails (see `serve_folder_art_thumbnail`).
    pub thumbnail_bytes: u64,
}

struct InflightGuard {
    fetches: InflightRemoteFetches,
    key: String,
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        self.fetches.lock().remove(&self.key);
    }
}

/// Policy governing what happens when an artist sidecar image already exists
/// in one of the artist's folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarOverwritePolicy {
    /// Leave existing local sidecar files untouched (automatic enrichment and
    /// background backfill).
    SkipIfExists,
    /// Replace existing sidecar file(s) for the same artwork kind after user
    /// confirmation. Stale siblings matching the same stems are removed so an
    /// older extension cannot keep shadowing the new file.
    ReplaceExisting,
}

/// Which artist-level sidecar artwork slot to read or write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtistSidecarKind {
    Portrait,
    Logo,
    Banner,
}

impl ArtistSidecarKind {
    fn stems(self) -> &'static [&'static str] {
        match self {
            ArtistSidecarKind::Portrait => ARTIST_PORTRAIT_NAMES,
            ArtistSidecarKind::Logo => BAND_LOGO_NAMES,
            ArtistSidecarKind::Banner => FANART_NAMES,
        }
    }

    fn label(self) -> &'static str {
        match self {
            ArtistSidecarKind::Portrait => "artist portrait",
            ArtistSidecarKind::Logo => "band logo",
            ArtistSidecarKind::Banner => "fanart banner",
        }
    }
}

impl CoverManager {
    pub fn new(db: Arc<Database>, app_data_dir: PathBuf) -> Self {
        crate::test_guard::assert_safe_profile_path(&app_data_dir);
        let covers_dir = app_data_dir.join("covers");
        if !covers_dir.exists() {
            let _ = std::fs::create_dir_all(&covers_dir);
        }
        Self {
            db,
            covers_dir,
            itunes_base_url: "https://itunes.apple.com".to_string(),
            extracted_albums: None,
            self_writes: None,
            remote_fetches: Arc::new(parking_lot::Mutex::new(std::collections::HashMap::new())),
            remote_fetch_semaphore: Arc::new(tokio::sync::Semaphore::new(4)),
        }
    }

    /// Provide a `SelfWriteTracker` so sidecar writes are registered to
    /// suppress watcher echo (#1274).
    pub fn with_self_writes(mut self, self_writes: Arc<SelfWriteTracker>) -> Self {
        self.self_writes = Some(self_writes);
        self
    }

    /// Extract each album's embedded art at most once for this manager's
    /// lifetime, instead of re-reading and re-writing the same cache file for
    /// every track. For managers scoped to a single library scan only.
    pub fn with_per_scan_album_dedup(mut self) -> Self {
        self.extracted_albums = Some(Arc::new(parking_lot::Mutex::new(
            std::collections::HashMap::new(),
        )));
        self
    }

    /// Override the iTunes Search API base URL — used by tests to point
    /// `fetch_remote_cover` at a local mock server instead of the real
    /// network, so the remote-cover-art fallback can be exercised
    /// deterministically and offline (see `tests/cover_art_test.rs`).
    /// Production code never calls this; `new()`'s default is the real API.
    pub fn with_itunes_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.itunes_base_url = base_url.into();
        self
    }

    /// Derive a stable cache filename stem from `album_artist` + `album`
    /// (case-insensitive). Callers pass a song's own title as `album` for
    /// albumless singles (#106) rather than an empty string, so that two
    /// singles by the same artist don't collide onto the same cached file.
    pub fn get_album_hash(&self, album_artist: &str, album: &str) -> String {
        let mut hash = 0xcbf29ce484222325u64;
        let combined = format!("{}:{}", album_artist.to_lowercase(), album.to_lowercase());
        for &byte in combined.as_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3u64);
        }
        format!("{CACHED_ART_PREFIX}{:016x}", hash)
    }

    /// Same FNV-1a hashing as `get_album_hash`, keyed on an artist's
    /// MusicBrainz ID rather than artist/album name, for a fetched artist
    /// image's cache filename stem (#1127). `artist-`-prefixed so it can
    /// never collide with an `album-*` cache filename in the same
    /// `covers_dir`.
    pub fn get_artist_image_hash(&self, artist_mbid: &str) -> String {
        let mut hash = 0xcbf29ce484222325u64;
        for &byte in artist_mbid.to_lowercase().as_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3u64);
        }
        format!("artist-{:016x}", hash)
    }

    /// The on-disk directory cached cover art (and, since #1127, fetched
    /// artist images) is stored under — exposed so other modules can cache
    /// into the same directory the `luminous-art://` protocol handler
    /// resolves non-`local/` filenames against, without duplicating that
    /// directory-resolution logic.
    pub fn covers_dir(&self) -> &Path {
        &self.covers_dir
    }

    /// Check if `album_dir` is eligible for writing a `cover.jpg` sidecar file:
    /// - It is a valid local directory (not remote).
    /// - It contains songs for only this single album (not a shared folder or loose singles).
    pub fn is_eligible_album_dir(&self, album_dir: &Path, album_name: &str) -> bool {
        if album_name.trim().is_empty() || !album_dir.is_dir() {
            return false;
        }
        let dir_str = album_dir.to_string_lossy();
        if dir_str.contains("://") {
            return false;
        }

        let Ok(conn) = self.db.pool.get() else {
            return false;
        };

        let dir_bs = dir_str.replace('/', "\\");
        let dir_fs = dir_str.replace('\\', "/");
        let prefix_bs = format!("{}%", dir_bs.trim_end_matches('\\'));
        let prefix_fs = format!("{}%", dir_fs.trim_end_matches('/'));
        let sql = format!(
            "SELECT album, path FROM songs
             WHERE (path LIKE ?1 OR path LIKE ?2)
               AND (source IN ({}) OR source IS NULL)",
            *crate::models::FILE_SOURCES_SQL
        );
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return false;
        };

        let rows = match stmt.query_map(params![prefix_bs, prefix_fs], |row| {
            Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?))
        }) {
            Ok(r) => r,
            Err(_) => return false,
        };

        let mut seen_albums = std::collections::HashSet::new();
        let mut song_count = 0;
        for row in rows.flatten() {
            let (song_album, song_path_str) = row;
            let p = Path::new(&song_path_str);
            if p.parent()
                .map(|parent| library_paths::same(parent, album_dir))
                .unwrap_or(false)
            {
                song_count += 1;
                match song_album {
                    Some(a) if !a.trim().is_empty() => {
                        seen_albums.insert(a.trim().to_lowercase());
                    }
                    _ => return false,
                }
            }
        }

        if song_count == 0 || seen_albums.len() != 1 {
            return false;
        }

        seen_albums.contains(&album_name.trim().to_lowercase())
    }

    /// Attempt to write a `cover.jpg` sidecar file next to `audio_path`:
    /// Returns `Some(PathBuf)` if written, or `None` if skipped/failed/disabled (#1274).
    pub fn try_save_album_cover_sidecar(
        &self,
        audio_path: &Path,
        album_artist: &str,
        album: &str,
        raw_data: &[u8],
    ) -> Option<PathBuf> {
        let conn = self.db.pool.get().ok()?;
        let prefs = crate::commands::settings::load_ui_preferences(&conn);
        if !prefs.save_artwork_to_folders {
            return None;
        }

        let album_dir = audio_path.parent()?;
        if !self.is_eligible_album_dir(album_dir, album) {
            return None;
        }

        // Never overwrite existing folder art or existing cover.jpg
        if Self::scan_folder_art_static(audio_path).is_some()
            || album_dir.join("cover.jpg").exists()
        {
            return None;
        }

        let cover_path = album_dir.join("cover.jpg");
        if let Err(e) = crate::test_guard::check_library_write_path(&cover_path) {
            log::warn!(
                "Test guard prevented writing sidecar cover to {:?}: {}",
                cover_path,
                e
            );
            return None;
        }
        if let Some(tracker) = &self.self_writes {
            tracker.mark_written([cover_path.clone()]);
        }

        let jpeg_bytes = clean_or_encode_to_jpeg(raw_data);
        if let Err(e) = std::fs::write(&cover_path, &jpeg_bytes) {
            log::warn!("Failed to write sidecar cover to {:?}: {}", cover_path, e);
            return None;
        }

        log::info!("Saved sidecar cover art to: {}", cover_path.display());

        // Drop any cache copy in covers_dir
        let hash_name = self.get_album_hash(album_artist, album);
        let _ = std::fs::remove_file(self.covers_dir.join(format!("{hash_name}.jpg")));
        let _ = std::fs::remove_file(self.covers_dir.join(format!("{hash_name}.png")));

        Some(cover_path)
    }

    fn find_existing_artist_sidecars(folders: &[PathBuf], kind: ArtistSidecarKind) -> Vec<PathBuf> {
        let stems = kind.stems();
        let mut found = Vec::new();
        for dir in folders {
            for stem in stems {
                for ext in IMAGE_EXTENSIONS {
                    let path = dir.join(format!("{stem}.{ext}"));
                    if path.exists() {
                        found.push(path);
                    }
                }
            }
        }
        found
    }

    /// All existing local sidecar files of `kind` across the artist's folders.
    /// Returns empty when `save_artwork_to_folders` is disabled.
    pub fn existing_artist_sidecars(
        &self,
        artist_name: &str,
        kind: ArtistSidecarKind,
    ) -> Vec<PathBuf> {
        let Ok(conn) = self.db.pool.get() else {
            return Vec::new();
        };
        if !crate::commands::settings::load_ui_preferences(&conn).save_artwork_to_folders {
            return Vec::new();
        }
        let Ok(folders) = crate::artist_folder::artist_folders(&conn, artist_name) else {
            return Vec::new();
        };
        Self::find_existing_artist_sidecars(&folders, kind)
    }

    /// Resolves `(target_dir, existing_files)` for writing an artist sidecar
    /// of `kind` under `policy`. Returns `None` when saving to folders is off,
    /// no folder is on disk, or `SkipIfExists` encounters an existing file.
    /// When `ReplaceExisting` sees existing files, it writes into the folder
    /// that already owns the first one rather than creating a duplicate in an
    /// earlier folder.
    fn artist_sidecar_target(
        &self,
        artist_name: &str,
        kind: ArtistSidecarKind,
        policy: SidecarOverwritePolicy,
    ) -> Option<(PathBuf, Vec<PathBuf>)> {
        let conn = self.db.pool.get().ok()?;
        if !crate::commands::settings::load_ui_preferences(&conn).save_artwork_to_folders {
            return None;
        }
        let folders = crate::artist_folder::artist_folders(&conn, artist_name).ok()?;
        let existing = Self::find_existing_artist_sidecars(&folders, kind);
        if !existing.is_empty() {
            if policy == SidecarOverwritePolicy::SkipIfExists {
                return None;
            }
            let target_dir = existing[0]
                .parent()
                .map(Path::to_path_buf)
                .or_else(|| folders.into_iter().find(|dir| dir.is_dir()))?;
            return Some((target_dir, existing));
        }
        let target_dir = folders.into_iter().find(|dir| dir.is_dir())?;
        Some((target_dir, Vec::new()))
    }

    /// Writes an artist-level sidecar image of `kind` into the artist's folder
    /// under `policy`. Returns `Some(PathBuf)` if written, or `None` if
    /// skipped, disabled, or failed (#1274).
    ///
    /// Under `ReplaceExisting`, the new file is written before any stale
    /// matching-stem siblings (e.g. an older `artist.png` replaced by
    /// `artist.jpg`) are removed, so a write failure never destroys existing
    /// artwork. Both written and removed paths are recorded in `self_writes`.
    pub fn save_artist_sidecar(
        &self,
        kind: ArtistSidecarKind,
        artist_name: &str,
        raw_data: &[u8],
        policy: SidecarOverwritePolicy,
    ) -> Option<PathBuf> {
        let (artist_dir, existing) = self.artist_sidecar_target(artist_name, kind, policy)?;
        let (target_path, bytes): (PathBuf, Vec<u8>) = match kind {
            ArtistSidecarKind::Portrait => (
                artist_dir.join("artist.jpg"),
                clean_or_encode_to_jpeg(raw_data),
            ),
            ArtistSidecarKind::Logo => {
                let (cleaned, _mime, ext) = detect_image_format_and_clean(raw_data);
                (artist_dir.join(format!("logo.{ext}")), cleaned.to_vec())
            }
            ArtistSidecarKind::Banner => {
                let (cleaned, _mime, ext) = detect_image_format_and_clean(raw_data);
                (artist_dir.join(format!("banner.{ext}")), cleaned.to_vec())
            }
        };

        if let Err(e) = crate::test_guard::check_library_write_path(&target_path) {
            log::warn!(
                "Test guard prevented writing sidecar {} to {:?}: {}",
                kind.label(),
                target_path,
                e
            );
            return None;
        }
        if let Some(tracker) = &self.self_writes {
            let mut paths = Vec::with_capacity(existing.len() + 1);
            paths.push(target_path.clone());
            paths.extend(existing.iter().cloned());
            tracker.mark_written(paths);
        }

        if let Err(e) = std::fs::write(&target_path, &bytes) {
            log::warn!(
                "Failed to write sidecar {} to {:?}: {}",
                kind.label(),
                target_path,
                e
            );
            return None;
        }

        // Remove stale siblings with matching stems (e.g. artist.png when we
        // just wrote artist.jpg) so they cannot continue shadowing the new file.
        for old_path in existing {
            if old_path != target_path {
                if let Err(e) = std::fs::remove_file(&old_path) {
                    log::warn!(
                        "Failed to remove replaced sidecar {} at {:?}: {}",
                        kind.label(),
                        old_path,
                        e
                    );
                }
            }
        }

        log::info!(
            "Saved sidecar {} to: {}",
            kind.label(),
            target_path.display()
        );
        Some(target_path)
    }

    /// Attempt to write an `artist.jpg` sidecar file into the artist's folder:
    /// Returns `Some(PathBuf)` if written, or `None` if skipped/failed/disabled (#1274).
    pub fn try_save_artist_portrait_sidecar(
        &self,
        artist_name: &str,
        raw_data: &[u8],
    ) -> Option<PathBuf> {
        self.save_artist_sidecar(
            ArtistSidecarKind::Portrait,
            artist_name,
            raw_data,
            SidecarOverwritePolicy::SkipIfExists,
        )
    }

    /// Attempt to write a `logo.png` (or `.jpg`) sidecar file into the artist's folder:
    /// Returns `Some(PathBuf)` if written, or `None` if skipped/failed/disabled (#1274).
    pub fn try_save_band_logo_sidecar(
        &self,
        artist_name: &str,
        raw_data: &[u8],
    ) -> Option<PathBuf> {
        self.save_artist_sidecar(
            ArtistSidecarKind::Logo,
            artist_name,
            raw_data,
            SidecarOverwritePolicy::SkipIfExists,
        )
    }

    /// Attempt to write a `banner.jpg` (or `.png`) sidecar file into the artist's folder:
    /// Returns `Some(PathBuf)` if written, or `None` if skipped/failed/disabled (#1274).
    pub fn try_save_fanart_banner_sidecar(
        &self,
        artist_name: &str,
        raw_data: &[u8],
    ) -> Option<PathBuf> {
        self.save_artist_sidecar(
            ArtistSidecarKind::Banner,
            artist_name,
            raw_data,
            SidecarOverwritePolicy::SkipIfExists,
        )
    }

    /// Save the file's best embedded tag picture (if any) to the covers
    /// cache and return its cache filename. Returns `Ok(None)` — not an
    /// error — when the file has no tag or the tag has no picture; callers
    /// are expected to fall through to `scan_folder_art`/`fetch_remote_cover`
    /// in that case.
    ///
    /// "Best" ranks every picture in every tag by `category_for_picture_type`
    /// and keeps the top-ranked one (Primary Cover first) — not whichever
    /// picture lofty happened to store first, which previously meant a
    /// `CoverFront` image could silently lose to an unrelated `Other`-typed
    /// picture stored earlier in the tag (#98/#757). Callers that need every
    /// embedded picture, not just the winner, should use
    /// `extract_all_embedded_pictures` instead.
    pub fn extract_embedded_art(
        &self,
        audio_path: &Path,
        album_artist: &str,
        album: &str,
    ) -> Result<Option<String>> {
        let hash_name = self.get_album_hash(album_artist, album);
        if let Some(extracted) = &self.extracted_albums {
            if let Some(filename) = extracted.lock().get(&hash_name) {
                return Ok(Some(filename.clone()));
            }
        }

        let pictures = Self::extract_all_embedded_pictures(audio_path)?;
        let Some((_category, raw_data)) = pictures.into_iter().min_by_key(|(c, _)| *c) else {
            return Ok(None);
        };

        if let Some(sidecar_path) =
            self.try_save_album_cover_sidecar(audio_path, album_artist, album, &raw_data)
        {
            let filename = sidecar_path.to_string_lossy().to_string();
            if let Some(extracted) = &self.extracted_albums {
                extracted.lock().insert(hash_name, filename.clone());
            }
            return Ok(Some(filename));
        }

        let (cache_data, ext) = downscale_for_cache(&raw_data);

        let filename = format!("{}.{}", hash_name, ext);
        let dest_path = self.covers_dir.join(&filename);

        std::fs::write(&dest_path, cache_data)
            .context("failed to write cover art file to cache")?;

        log::info!("Extracted embedded cover art to: {}", dest_path.display());
        if let Some(extracted) = &self.extracted_albums {
            extracted.lock().insert(hash_name, filename.clone());
        }
        Ok(Some(filename))
    }

    /// Enumerate every embedded picture across every tag on the file — not
    /// just the first one lofty happened to store — paired with the
    /// `ArtworkCategory` its `PictureType` maps to. Read-only: doesn't write
    /// anything to disk. Used by `extract_embedded_art` to pick the
    /// best-ranked picture, and available directly for consumers that want
    /// the full set (e.g. a later "extended artwork" IPC command).
    pub fn extract_all_embedded_pictures(
        audio_path: &Path,
    ) -> Result<Vec<(ArtworkCategory, Vec<u8>)>> {
        let tagged_file = Probe::open(audio_path)
            .context("failed to open audio file for cover extraction")?
            .read()
            .context("failed to read audio file tags")?;

        let mut pictures = Vec::new();
        for tag in tagged_file.tags() {
            for picture in tag.pictures() {
                let category = category_for_picture_type(picture.pic_type());
                pictures.push((category, picture.data().to_vec()));
            }
        }
        Ok(pictures)
    }

    /// Pick the highest-ranked embedded picture across all tags on an already-parsed
    /// `TaggedFile` (e.g. from a WebDAV byte-range tag probe, #1823), ignoring empty
    /// or unrecognized image buffers.
    pub fn best_embedded_picture(tagged_file: &lofty::file::TaggedFile) -> Option<Vec<u8>> {
        tagged_file
            .tags()
            .iter()
            .flat_map(|tag| tag.pictures())
            .filter(|pic| !pic.data().is_empty() && image::guess_format(pic.data()).is_ok())
            .min_by_key(|pic| category_for_picture_type(pic.pic_type()))
            .map(|pic| pic.data().to_vec())
    }

    /// Look for a same-named-by-convention image file (`cover.jpg`,
    /// `folder.png`, etc.) next to `audio_path` and return its path, or
    /// `None` if no match exists or the folder mixes albums (the image can't
    /// be any one of them's cover; those songs use embedded art instead). Doesn't copy into the covers cache — the returned path is used
    /// directly (see `get_cover_art_path`).
    pub fn scan_folder_art(&self, audio_path: &Path) -> Option<PathBuf> {
        Self::scan_folder_art_static(audio_path)
    }

    /// Resolves folder art for `audio_path` from paths already collected during
    /// `WalkDir` discovery, avoiding `std::fs::read_dir` while still enforcing
    /// the single-album-per-folder rule (#2367).
    pub(crate) fn resolve_discovered_folder_art<'a>(
        audio_path: &Path,
        folder_art_by_dir: &'a HashMap<PathBuf, PathBuf>,
    ) -> Option<&'a PathBuf> {
        let parent_dir = audio_path.parent()?;
        let art_path = folder_art_by_dir.get(parent_dir)?;
        folder_holds_one_album(parent_dir).then_some(art_path)
    }

    /// Same as `scan_folder_art`, callable without a `CoverManager`
    /// instance — used by `organizer.rs` after relocating a file, where no
    /// manager is in scope.
    pub fn scan_folder_art_static(audio_path: &Path) -> Option<PathBuf> {
        Self::folder_cover_in(audio_path.parent()?)
    }

    /// The cover file of the folder `parent_dir`, or `None` if it has none or
    /// mixes albums.
    pub(crate) fn folder_cover_in(parent_dir: &Path) -> Option<PathBuf> {
        if !folder_holds_one_album(parent_dir) {
            return None;
        }

        let files = std::fs::read_dir(parent_dir)
            .ok()?
            .filter_map(|e| e.ok())
            // Deliberately not canonicalized: `parent_dir` is already absolute
            // in the same form as `songs.path`, and on Windows `canonicalize()`
            // rewrites a mapped network drive (`Z:\...`) to
            // `\\?\UNC\server\...`, which stripping `\\?\` left as the
            // relative, unservable `UNC\server\...`.
            .map(|e| e.path())
            .filter(|path| folder_art_rank(path).is_some() && path.is_file());
        best_folder_art(files, |path| path)
    }

    /// Cleans/detects `data`'s image format and caches it under `covers_dir`
    /// keyed by `get_album_hash(album_artist, album)`, exactly like
    /// `extract_embedded_art`'s tail — but for bytes that didn't come from
    /// an embedded tag picture (e.g. a WebDAV folder-art image downloaded
    /// over HTTP, #1082). Returns the cache filename to store in
    /// `songs.art_automatic`.
    pub fn cache_art_bytes(&self, album_artist: &str, album: &str, data: &[u8]) -> Result<String> {
        self.cache_art_as(&self.get_album_hash(album_artist, album), data)
    }

    /// The cache name, without extension, for one version of a remote folder
    /// image as an album's cover (see `remote_folder_art`).
    pub fn folder_art_stem(&self, album_artist: &str, album: &str, image_version: &str) -> String {
        let version = self.get_album_hash(image_version, "");
        format!(
            "{}-{}",
            self.get_album_hash(album_artist, album),
            version.trim_start_matches(CACHED_ART_PREFIX)
        )
    }

    /// [`Self::cache_art_bytes`] under the name `stem`.
    pub fn cache_art_as(&self, stem: &str, data: &[u8]) -> Result<String> {
        let (cache_data, ext) = downscale_for_cache(data);
        let filename = format!("{stem}.{ext}");
        let dest_path = self.covers_dir.join(&filename);

        std::fs::write(&dest_path, cache_data)
            .context("failed to write cover art file to cache")?;

        Ok(filename)
    }

    /// Look up the song's artist/album on the iTunes Search API and cache
    /// the top result's 600x600 artwork. Returns `Ok(None)` — not an error —
    /// both when the song lacks artist/album metadata to search with and
    /// when the API returns no match; either way, the song's `art_unset`
    /// flag is set on a miss so future scans (and the frontend's per-row
    /// retry-on-mount) don't keep re-querying it.
    ///
    /// Concurrent lookups for the same album are automatically coalesced to prevent
    /// redundant network queries and scheduler stalls (#1671).
    pub async fn fetch_remote_cover(&self, song_id: i64) -> Result<Option<String>> {
        let query_info = crate::db::run_blocking(&self.db, move |conn| {
            if !crate::network_policy::is_online_enabled(conn) {
                return Ok(None);
            }
            conn.query_row(
                "SELECT artist, album, album_artist, art_unset, path FROM songs WHERE id = ?1",
                params![song_id],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, bool>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(anyhow::Error::from)
        })
        .await?;

        let Some((artist, album, album_artist, art_unset, song_path)) = query_info else {
            return Ok(None);
        };

        // Already tried and failed (no metadata or no API match) — don't
        // re-hit the network every time a row remounts.
        if art_unset {
            return Ok(None);
        }

        let artist_query = album_artist.as_ref().or(artist.as_ref());
        let (query_artist, query_album) = match (artist_query, album.as_ref()) {
            (Some(art), Some(alb)) => (art.clone(), alb.clone()),
            _ => {
                // No artist/album to search with — mark unset immediately so
                // untagged songs don't get re-queried on every remount.
                crate::db::run_blocking(&self.db, move |conn| {
                    conn.execute(
                        "UPDATE songs SET art_unset = 1 WHERE id = ?1",
                        params![song_id],
                    )?;
                    Ok(())
                })
                .await?;
                return Ok(None);
            }
        };

        // Check metadata blocklist to prevent re-fetching rejected artwork (#1581)
        let is_blocked = crate::db::run_blocking(&self.db, {
            let target_artist = query_artist.clone();
            let target_album = query_album.clone();
            move |conn| {
                let album_key = crate::album_key::album_key_for(
                    &target_album,
                    None,
                    Some(&target_artist),
                    false,
                );
                let album_blocked =
                    crate::metadata_blocklist::MetadataBlocklist::is_provider_rejected(
                        conn,
                        "album",
                        &album_key,
                        "cover_art",
                        "itunes",
                    )?;
                if album_blocked {
                    return Ok(true);
                }
                let song_blocked =
                    crate::metadata_blocklist::MetadataBlocklist::is_provider_rejected(
                        conn,
                        "song",
                        &song_id.to_string(),
                        "cover_art",
                        "itunes",
                    )?;
                Ok(song_blocked)
            }
        })
        .await?;

        if is_blocked {
            return Ok(None);
        }

        let hash_name = self.get_album_hash(&query_artist, &query_album);

        // Fast-path: if the artwork has already been cached on disk by an earlier
        // fetch or scan, avoid network queries entirely (#1671).
        let cached_jpg = self.covers_dir.join(format!("{hash_name}.jpg"));
        let cached_png = self.covers_dir.join(format!("{hash_name}.png"));
        if cached_jpg.exists() || cached_png.exists() {
            let filename = if cached_jpg.exists() {
                format!("{hash_name}.jpg")
            } else {
                format!("{hash_name}.png")
            };
            self.persist_album_cover(song_id, &query_artist, &query_album, Some(filename.clone()))
                .await?;
            return Ok(Some(filename));
        }

        // In-flight coalescing: check if another task is already fetching artwork
        // for this exact album hash (#1671).
        let existing_rx = {
            let fetches = self.remote_fetches.lock();
            fetches.get(&hash_name).cloned()
        };

        if let Some(mut rx) = existing_rx {
            while rx.borrow().is_none() {
                if rx.changed().await.is_err() {
                    break;
                }
            }
            if let Some(res) = rx.borrow().as_ref() {
                return Ok(res.clone());
            }
            return Ok(None);
        }

        // None in outer Option = in progress; Some(None) = miss; Some(Some(name)) = hit.
        let (tx, rx) = tokio::sync::watch::channel(None);
        self.remote_fetches.lock().insert(hash_name.clone(), rx);
        let _guard = InflightGuard {
            fetches: Arc::clone(&self.remote_fetches),
            key: hash_name.clone(),
        };

        // Bound concurrent remote queries to prevent network saturation (#1671).
        let _permit = self.remote_fetch_semaphore.acquire().await.ok();

        log::info!(
            "Fetching remote cover art for: {} - {}",
            query_artist,
            query_album
        );
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;
        let search_url = format!(
            "{}/search?term={}&entity=album&limit=1",
            self.itunes_base_url,
            percent_encoding::utf8_percent_encode(
                &format!("{} {}", query_artist, query_album),
                percent_encoding::NON_ALPHANUMERIC
            )
        );

        let response = client
            .get(&search_url)
            .send()
            .await?
            .json::<serde_json::Value>()
            .await?;
        let results = response.get("results").and_then(|r| r.as_array());

        let mut artwork_filename = None;
        if let Some(results) = results {
            if let Some(first_result) = results.first() {
                // Get 100x100 URL and replace with 600x600 for higher resolution
                if let Some(url_100) = first_result.get("artworkUrl100").and_then(|u| u.as_str()) {
                    let url_600 = url_100.replace("100x100bb.jpg", "600x600bb.jpg");
                    log::info!("Downloading remote cover art from: {}", url_600);

                    let img_bytes = client.get(&url_600).send().await?.bytes().await?;

                    let manager = self.clone();
                    let q_art = query_artist.clone();
                    let q_alb = query_album.clone();
                    let h_name = hash_name.clone();
                    let s_path = song_path.clone();

                    let saved = tokio::task::spawn_blocking(move || -> Result<String> {
                        let sidecar = s_path.as_deref().and_then(|p| {
                            manager.try_save_album_cover_sidecar(
                                Path::new(p),
                                &q_art,
                                &q_alb,
                                &img_bytes,
                            )
                        });

                        if let Some(sidecar_path) = sidecar {
                            Ok(sidecar_path.to_string_lossy().to_string())
                        } else {
                            let (cache_bytes, ext) = downscale_for_cache(&img_bytes);
                            let filename = format!("{}.{}", h_name, ext);
                            let dest_path = manager.covers_dir.join(&filename);

                            std::fs::write(&dest_path, cache_bytes)?;
                            log::info!("Saved remote cover art to: {}", dest_path.display());
                            Ok(filename)
                        }
                    })
                    .await
                    .context("cover processing task panicked")??;

                    artwork_filename = Some(saved);
                }
            }
        }

        self.persist_album_cover(
            song_id,
            &query_artist,
            &query_album,
            artwork_filename.clone(),
        )
        .await?;

        let _ = tx.send(Some(artwork_filename.clone()));
        Ok(artwork_filename)
    }

    /// Persists cover art discovery or miss to SQLite on the blocking thread pool,
    /// updating `song_id` and all sibling tracks on the same album that also lack art (#1671).
    async fn persist_album_cover(
        &self,
        song_id: i64,
        query_artist: &str,
        query_album: &str,
        artwork_filename: Option<String>,
    ) -> Result<()> {
        let q_art = query_artist.to_string();
        let q_alb = query_album.to_string();
        let comp_key = crate::album_key::album_key_for(&q_alb, None, Some(&q_art), false);
        let raw_key = crate::album_key::album_key(&q_alb);
        crate::db::run_blocking(&self.db, move |conn| {
            if let Some(filename) = artwork_filename {
                conn.execute(
                    "UPDATE songs SET art_automatic = ?1, art_unset = 0
                     WHERE id = ?2
                        OR (COALESCE(NULLIF(album_artist, ''), artist) = ?3 COLLATE NOCASE AND (album_key = ?4 OR album_key = ?5) AND art_automatic IS NULL AND art_embedded = 0)",
                    params![filename, song_id, q_art, comp_key, raw_key],
                )?;
            } else {
                conn.execute(
                    "UPDATE songs SET art_unset = 1
                     WHERE id = ?1
                        OR (COALESCE(NULLIF(album_artist, ''), artist) = ?2 COLLATE NOCASE AND (album_key = ?3 OR album_key = ?4) AND art_automatic IS NULL AND art_embedded = 0)",
                    params![song_id, q_art, comp_key, raw_key],
                )?;
            }
            Ok(())
        })
        .await
    }

    /// Resolve the on-disk filesystem path (not a `luminous-art://` URI) for
    /// a song's cover art. For consumers that need a real file rather than a
    /// webview-protocol URL — e.g. the OS "Now Playing" media session (#80),
    /// which loads artwork directly.
    pub fn get_cover_art_path(&self, song_id: i64) -> Result<Option<PathBuf>> {
        let conn = self.db.pool.get()?;
        let (art_automatic, art_manual, art_unset) = conn.query_row(
            "SELECT art_automatic, art_manual, art_unset FROM songs WHERE id = ?1",
            params![song_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            },
        )?;

        if let Some(manual) = art_manual {
            return Ok(Some(self.covers_dir.join(manual)));
        }

        if art_unset {
            // No embedded, folder or iTunes cover: fall back to fanart.tv's.
            let (cover, _) = self.fanart_album_art(song_id)?;
            return Ok(cover.map(|f| self.covers_dir.join(f)));
        }

        if let Some(auto) = art_automatic {
            return Ok(Some(if auto.starts_with(CACHED_ART_PREFIX) {
                self.covers_dir.join(auto)
            } else {
                PathBuf::from(auto)
            }));
        }

        Ok(None)
    }

    /// Same precedence as `get_cover_art_path` (manual > cached automatic >
    /// folder-art path > unset), but returns a `luminous-art://` webview URI
    /// instead of a filesystem path — the form the frontend `<img>` tags use.
    pub fn get_cover_art_uri(&self, song_id: i64) -> Result<Option<String>> {
        self.cover_art_uri(song_id, false)
    }

    /// `original` reads folder art in place (`local/`); otherwise it is served
    /// as a cached thumbnail (`thumb/`).
    fn cover_art_uri(&self, song_id: i64, original: bool) -> Result<Option<String>> {
        let (_art_embedded, art_automatic, art_manual, art_unset) = {
            let conn = self.db.pool.get()?;
            conn.query_row(
                "SELECT art_embedded, art_automatic, art_manual, art_unset FROM songs WHERE id = ?1",
                params![song_id],
                |row| {
                    Ok((
                        row.get::<_, bool>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, bool>(3)?,
                    ))
                },
            )?
        };

        if let Some(ref manual) = art_manual {
            return Ok(Some(format!("luminous-art://{}", manual)));
        }

        if art_unset {
            // No embedded, folder or iTunes cover: fall back to fanart.tv's.
            let (cover, _) = self.fanart_album_art(song_id)?;
            return Ok(cover.map(|f| format!("luminous-art://{f}")));
        }

        if let Some(ref auto) = art_automatic {
            // If it's a cached filename (starts with album-), serve via custom protocol
            if auto.starts_with(CACHED_ART_PREFIX) {
                return Ok(Some(format!("luminous-art://{}", auto)));
            } else {
                // An absolute local path (folder art): a cached thumbnail, or
                // the original in place for large views.
                let form = if original { "local" } else { "thumb" };
                return Ok(Some(format!("luminous-art://{form}/{auto}")));
            }
        }

        Ok(None)
    }

    /// `get_cover_art_uri` for views that show art large (the immersive Now
    /// Playing view, #1272). The covers cache holds only a
    /// `CACHE_MAX_EDGE`-bounded copy, so when that copy came from the song's
    /// own embedded picture this returns an `embedded_art_uri` that reads
    /// the original picture from the audio file on demand. Every other case —
    /// a manual pick, folder art (already served at full size, in place), a
    /// remote cover, a non-local song — gets the same URI as
    /// `get_cover_art_uri`.
    pub fn get_full_resolution_cover_art_uri(&self, song_id: i64) -> Result<Option<String>> {
        let conn = self.db.pool.get()?;
        let sql = format!(
            "SELECT art_embedded, art_automatic, art_manual, art_unset, path,
                    source IN ({files})
             FROM songs WHERE id = ?1",
            files = *crate::models::FILE_SOURCES_SQL
        );
        let (art_embedded, art_automatic, art_manual, art_unset, path, on_disk) =
            conn.query_row(&sql, params![song_id], |row| {
                Ok((
                    row.get::<_, bool>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, bool>(5)?,
                ))
            })?;
        drop(conn);

        if !art_unset && art_manual.is_none() && art_embedded && on_disk {
            if let (Some(auto), Some(path)) = (art_automatic, path) {
                if auto.starts_with(CACHED_ART_PREFIX) && !path.contains("://") {
                    return Ok(Some(embedded_art_uri(&auto, &path)));
                }
            }
        }
        self.cover_art_uri(song_id, true)
    }

    /// Sum the on-disk size of the covers cache for the Folders settings'
    /// Disk Size breakdown. A missing cache dir (nothing cached yet) is zero,
    /// not an error.
    pub fn cache_usage(&self) -> CacheUsage {
        let mut usage = CacheUsage {
            thumbnail_bytes: dir_file_bytes(&self.covers_dir.join("thumbs")),
            ..Default::default()
        };
        let Ok(entries) = std::fs::read_dir(&self.covers_dir) else {
            return usage;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with(CACHED_ART_PREFIX)
            {
                usage.album_art_bytes += meta.len();
            } else {
                usage.artist_art_bytes += meta.len();
            }
        }
        usage
    }

    /// Post-scan covers-cache maintenance (#1272). Deletes `album-*` files no
    /// song references any more (left behind by retags, removed albums, or a
    /// write whose extension changed), and shrinks referenced files cached
    /// before downscaling existed. Unreferenced files younger than
    /// `orphan_grace` are kept: a WebDAV/Subsonic sync or a watcher event may
    /// have just written one and not yet stored its filename on the row.
    /// `artist-*` images and anything else in `covers_dir` are never touched.
    pub fn sweep_cache(&self, orphan_grace: std::time::Duration) -> Result<CacheSweepResult> {
        let referenced: std::collections::HashSet<String> = {
            let conn = self.db.pool.get()?;
            let mut stmt = conn.prepare(
                "SELECT art_automatic FROM songs WHERE art_automatic LIKE 'album-%'
                 UNION
                 SELECT art_manual FROM songs WHERE art_manual LIKE 'album-%'",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        // fanart.tv cover/disc art (#1277) shares the `album-<hash>` stem but
        // is referenced from `album_profiles`, and is a download the user
        // opted into — neither pruned nor re-encoded, like artist images.
        let fanart: std::collections::HashSet<String> = {
            let conn = self.db.pool.get()?;
            let mut stmt = conn.prepare(
                "SELECT fetched_cover_filename FROM album_profiles
                 WHERE fetched_cover_filename IS NOT NULL
                 UNION
                 SELECT fetched_disc_filename FROM album_profiles
                 WHERE fetched_disc_filename IS NOT NULL",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };

        let mut result = CacheSweepResult::default();
        let now = std::time::SystemTime::now();
        for entry in std::fs::read_dir(&self.covers_dir)?.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !name.starts_with(CACHED_ART_PREFIX) || fanart.contains(&name) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let path = entry.path();
            if referenced.contains(&name) {
                if let Some(saved) = recompress_cache_file(&path) {
                    result.recompressed += 1;
                    result.bytes_reclaimed += saved;
                }
                continue;
            }
            let age = meta
                .modified()
                .ok()
                .and_then(|m| now.duration_since(m).ok())
                .unwrap_or_default();
            if age >= orphan_grace && std::fs::remove_file(&path).is_ok() {
                result.pruned += 1;
                result.bytes_reclaimed += meta.len();
            }
        }
        let conn = self.db.pool.get()?;
        let (bytes, files) =
            crate::custom_cover::sweep_orphans(&conn, &self.covers_dir, orphan_grace)?;
        result.pruned += files as usize;
        result.bytes_reclaimed += bytes;
        Ok(result)
    }

    /// Cache filenames of the fanart.tv cover and disc art fetched for this
    /// song's album (#1277), each `None` unless fetched and its type is
    /// enabled in Settings › Integrations › fanart.tv, so unchecking a type
    /// hides what was already fetched.
    ///
    /// The cover is only a fallback: the resolvers above consult it only
    /// once the song is `art_unset` (no embedded or folder art, and iTunes
    /// missed), so it never displaces a cover found any other way.
    pub fn fanart_album_art(&self, song_id: i64) -> Result<(Option<String>, Option<String>)> {
        let conn = self.db.pool.get()?;
        if !crate::network_policy::is_online_enabled(&conn) {
            return Ok((None, None));
        }
        let prefs = crate::commands::settings::load_ui_preferences(&conn);
        if !prefs.fanart_fetch_album_cover && !prefs.fanart_fetch_disc_art {
            return Ok((None, None));
        }
        let fetched = conn
            .query_row(
                "SELECT p.fetched_cover_filename, p.fetched_disc_filename
                 FROM songs s
                 JOIN album_profiles p ON p.album_key = s.album_key
                 WHERE s.id = ?1",
                params![song_id],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .optional()?;
        let (cover, disc) = fetched.unwrap_or_default();
        Ok((
            cover.filter(|_| prefs.fanart_fetch_album_cover),
            disc.filter(|_| prefs.fanart_fetch_disc_art),
        ))
    }
}

/// Resumes any interrupted sidecar artwork sweep in the background when the
/// user has opt-in folder artwork export enabled (#1274).
pub fn resume_pending_sweep(app: &tauri::AppHandle, state: &crate::AppState) {
    use tauri::Emitter;

    let is_save_artwork_enabled = state
        .db
        .pool
        .get()
        .map(|conn| crate::commands::settings::load_ui_preferences(&conn).save_artwork_to_folders)
        .unwrap_or(false);

    if !is_save_artwork_enabled {
        return;
    }

    let db_clone = Arc::clone(&state.db);
    let cover_mgr = Arc::clone(&state.cover_manager);
    let covers_dir = cover_mgr.covers_dir().to_path_buf();
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let has_pending = db_clone
            .pool
            .get()
            .map(|conn| {
                let has_albums = conn
                    .query_row(
                        "SELECT 1 FROM songs
                         WHERE art_automatic LIKE 'album-%'
                           AND (source IN (1, 2) OR source IS NULL)
                           AND album IS NOT NULL AND TRIM(album) != ''
                           AND path IS NOT NULL
                         LIMIT 1",
                        [],
                        |_| Ok(true),
                    )
                    .unwrap_or(false);
                let has_artists = conn
                    .query_row(
                        "SELECT 1 FROM artist_profiles
                         WHERE fetched_image_filename IS NOT NULL
                            OR fetched_logo_filename IS NOT NULL
                            OR fetched_background_filename IS NOT NULL
                         LIMIT 1",
                        [],
                        |_| Ok(true),
                    )
                    .unwrap_or(false);
                has_albums || has_artists
            })
            .unwrap_or(false);

        if has_pending {
            log::info!("Resuming pending artwork sidecar sweep in background...");
            let _ = crate::commands::collection::sweep_artwork_to_folders_core(
                db_clone,
                cover_mgr,
                covers_dir,
                move |payload| {
                    let _ = app_handle.emit("artwork-sweep-progress", payload);
                },
            )
            .await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_album_hash_distinguishes_same_artist_by_second_key() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_covermanager_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let manager = CoverManager::new(db, temp_dir.clone());

        // Loose singles (no album tag) key their cover cache on title instead
        // of an empty album string (#106) — two singles by the same artist
        // must not collide onto the same cached filename.
        let hash_a = manager.get_album_hash("Eric Soltys", "You Wreck Me");
        let hash_b = manager.get_album_hash("Eric Soltys", "Wildflowers");
        assert_ne!(hash_a, hash_b);

        // Same inputs are still stable/idempotent across scans.
        assert_eq!(
            hash_a,
            manager.get_album_hash("Eric Soltys", "You Wreck Me")
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    /// Offline master toggle (#1398): no lookup, and `art_unset` stays clear so
    /// the song is retried once the user is back online.
    #[tokio::test]
    async fn test_fetch_remote_cover_offline_skips_lookup_and_keeps_art_retryable() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_covermanager_offline_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let song_id = {
            let conn = db.pool.get().unwrap();
            crate::collection::upsert_song(
                &conn,
                &crate::models::Song {
                    artist: Some("Artist".to_string()),
                    album: Some("Album".to_string()),
                    title: Some("Title".to_string()),
                    source: crate::models::SongSource::LocalFile,
                    path: Some(r"C:\Music	agged.ogg".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('context_enrichment_enabled', 'false')",
                [],
            )
            .unwrap();
            conn.query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![r"C:\Music	agged.ogg"],
                |r| r.get::<_, i64>(0),
            )
            .unwrap()
        };

        // Unreachable base URL: any request would error rather than return Ok(None).
        let manager = CoverManager::new(db.clone(), temp_dir.clone())
            .with_itunes_base_url("http://127.0.0.1:1");
        assert_eq!(manager.fetch_remote_cover(song_id).await.unwrap(), None);

        let art_unset: bool = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT art_unset FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!art_unset);
    }

    /// Regression test for the #362 follow-up: a song with no artist/album
    /// tags must be marked `art_unset` on the very first remote-fetch
    /// attempt (not left perpetually "not yet tried"), so `CoverArt.svelte`
    /// remounting the row on every navigation doesn't re-trigger this call
    /// forever — and, separately, once `art_unset` is set, a second call
    /// must short-circuit before doing any network I/O.
    #[tokio::test]
    async fn test_fetch_remote_cover_marks_untagged_song_unset_without_network() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_covermanager_untagged_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        {
            let conn = db.pool.get().unwrap();
            crate::collection::upsert_song(
                &conn,
                &crate::models::Song {
                    artist: None,
                    album: None,
                    album_artist: None,
                    title: None,
                    source: crate::models::SongSource::LocalFile,
                    path: Some(r"C:\Music\untagged.ogg".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let song_id: i64 = {
            let conn = db.pool.get().unwrap();
            conn.query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![r"C:\Music\untagged.ogg"],
                |r| r.get(0),
            )
            .unwrap()
        };

        let manager = CoverManager::new(db.clone(), temp_dir.clone());

        let result = manager.fetch_remote_cover(song_id).await.unwrap();
        assert_eq!(result, None);

        let art_unset: bool = {
            let conn = db.pool.get().unwrap();
            conn.query_row(
                "SELECT art_unset FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert!(
            art_unset,
            "untagged song should be marked art_unset after the first fetch attempt"
        );

        // Second call must short-circuit on the art_unset check before ever
        // touching the network — if it didn't, this would hang/fail in a
        // sandboxed test environment with no network access.
        let result2 = manager.fetch_remote_cover(song_id).await.unwrap();
        assert_eq!(result2, None);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    /// Verifies that multiple concurrent `fetch_remote_cover` calls for tracks on
    /// the same album coalesce into a single remote search and image download (#1671).
    #[tokio::test]
    async fn test_fetch_remote_cover_coalesces_concurrent_album_requests() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_covermanager_coalesce_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());

        let (song1_id, song2_id) = {
            let conn = db.pool.get().unwrap();
            crate::collection::upsert_song(
                &conn,
                &crate::models::Song {
                    artist: Some("Coalesce Band".to_string()),
                    album: Some("Coalesce Album".to_string()),
                    title: Some("Track 1".to_string()),
                    source: crate::models::SongSource::LocalFile,
                    path: Some(r"C:\Music\track1.mp3".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
            crate::collection::upsert_song(
                &conn,
                &crate::models::Song {
                    artist: Some("Coalesce Band".to_string()),
                    album: Some("Coalesce Album".to_string()),
                    title: Some("Track 2".to_string()),
                    source: crate::models::SongSource::LocalFile,
                    path: Some(r"C:\Music\track2.mp3".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();

            let id1: i64 = conn
                .query_row(
                    "SELECT id FROM songs WHERE path = ?1",
                    params![r"C:\Music\track1.mp3"],
                    |r| r.get(0),
                )
                .unwrap();
            let id2: i64 = conn
                .query_row(
                    "SELECT id FROM songs WHERE path = ?1",
                    params![r"C:\Music\track2.mp3"],
                    |r| r.get(0),
                )
                .unwrap();
            (id1, id2)
        };

        let mock_server = MockServer::start().await;
        let artwork_url_100 = format!("{}/img/100x100bb.jpg", mock_server.uri());

        // Expect exactly 1 search call across both concurrent song fetches (#1671)
        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "results": [{ "artworkUrl100": artwork_url_100 }]
            })))
            .expect(1)
            .mount(&mock_server)
            .await;

        let mut cover_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
        cover_bytes.extend(std::iter::repeat_n(0u8, 64));

        // Expect exactly 1 image download across both concurrent song fetches (#1671)
        Mock::given(method("GET"))
            .and(path("/img/600x600bb.jpg"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(cover_bytes))
            .expect(1)
            .mount(&mock_server)
            .await;

        let manager =
            CoverManager::new(db.clone(), temp_dir.clone()).with_itunes_base_url(mock_server.uri());

        let (res1, res2) = tokio::join!(
            manager.fetch_remote_cover(song1_id),
            manager.fetch_remote_cover(song2_id)
        );

        let auto1 = res1.unwrap();
        let auto2 = res2.unwrap();
        assert!(auto1.is_some());
        assert_eq!(auto1, auto2);

        // Verify both songs had art_automatic set in DB
        let conn = db.pool.get().unwrap();
        let db_auto1: Option<String> = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE id = ?1",
                params![song1_id],
                |r| r.get(0),
            )
            .unwrap();
        let db_auto2: Option<String> = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE id = ?1",
                params![song2_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(db_auto1, auto1);
        assert_eq!(db_auto2, auto2);

        mock_server.verify().await;
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_detect_image_format_and_clean_png() {
        let raw_png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
        let (data, mime, ext) = detect_image_format_and_clean(raw_png);
        assert_eq!(data, raw_png);
        assert_eq!(mime, "image/png");
        assert_eq!(ext, "png");
    }

    #[test]
    fn test_detect_image_format_and_clean_jpeg() {
        let raw_jpeg = b"\xFF\xD8\xFF\xE0\x00\x10JFIF";
        let (data, mime, ext) = detect_image_format_and_clean(raw_jpeg);
        assert_eq!(data, raw_jpeg);
        assert_eq!(mime, "image/jpeg");
        assert_eq!(ext, "jpg");
    }

    #[test]
    fn test_detect_image_format_and_clean_prepended_extraneous_bytes_jpeg() {
        // Simulated ID3 tag junk or extraneous metadata prepended to a JPEG image
        let mut junk = vec![0x00; 23712];
        let jpeg_data = b"\xFF\xD8\xFF\xE2\x00\x10MPF";
        junk.extend_from_slice(jpeg_data);

        let (cleaned, mime, ext) = detect_image_format_and_clean(&junk);
        assert_eq!(cleaned, jpeg_data);
        assert_eq!(mime, "image/jpeg");
        assert_eq!(ext, "jpg");
    }

    #[test]
    fn test_detect_image_format_and_clean_webp() {
        let raw_webp = b"RIFF\x00\x00\x00\x00WEBPVP8 ";
        let (data, mime, ext) = detect_image_format_and_clean(raw_webp);
        assert_eq!(data, raw_webp);
        assert_eq!(mime, "image/webp");
        assert_eq!(ext, "webp");
    }

    #[test]
    fn test_scan_folder_art_supports_webp() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_cover_webp_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("song.mp3");
        let cover_path = temp_dir.join("cover.webp");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        std::fs::write(&cover_path, b"RIFF....WEBPVP8 ").unwrap();

        let found = CoverManager::scan_folder_art_static(&audio_path);
        assert!(found.is_some());
        assert_eq!(found.unwrap().extension().unwrap(), "webp");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_folder_art_rank_matches_common_names_case_insensitively() {
        let ranked = |name: &str| folder_art_rank(Path::new(name)).is_some();
        assert!(ranked("cover.jpg"));
        assert!(ranked("Album.PNG"));
        assert!(ranked("AlbumArt.jpg"));
        assert!(ranked("folder-art.webp"));
        assert!(!ranked("cover.txt"));
        assert!(!ranked("thumbnail.jpg"));
        assert!(!ranked("AlbumArtSmall.jpg"));
    }

    #[test]
    fn test_every_folder_cover_name_is_a_primary_cover_in_every_format() {
        for stem in COVER_NAMES {
            assert_eq!(
                categorize_album_art_name(stem, None),
                Some(ArtworkCategory::PrimaryCover),
                "{stem}"
            );
            for ext in IMAGE_EXTENSIONS {
                let path = PathBuf::from(format!("{stem}.{ext}"));
                assert!(folder_art_rank(&path).is_some(), "{path:?}");
            }
        }
    }

    #[test]
    fn test_best_ranked_cover_wins_and_leads_the_cover_stack() {
        let temp_dir = tempfile::tempdir().unwrap();
        let audio_path = temp_dir.path().join("song.mp3");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        std::fs::create_dir(temp_dir.path().join("Artwork")).unwrap();
        for name in [
            "Artwork/cover.jpg",
            "album.jpg",
            "albumart.jpg",
            "folder.gif",
        ] {
            std::fs::write(temp_dir.path().join(name), b"image").unwrap();
        }
        let expected = temp_dir.path().join("folder.gif");

        assert_eq!(
            CoverManager::scan_folder_art_static(&audio_path),
            Some(expected.clone())
        );
        let stack = scan_extended_artwork(&audio_path, None).sorted();
        assert_eq!(stack.primary().unwrap().path, expected);
    }

    /// A WebDAV directory's PROPFIND listing has no filesystem to `read_dir`
    /// (#1082 follow-up), so the sync loop downloads a matched folder-art
    /// image's bytes directly and caches them the same way an embedded tag
    /// picture would be.
    #[test]
    fn test_cache_art_bytes_writes_to_covers_dir_keyed_by_album_hash() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_cover_webdav_art_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let manager = CoverManager::new(db, temp_dir.clone());

        let raw_png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
        let filename = manager
            .cache_art_bytes("My NAS Artist", "My NAS Album", raw_png)
            .unwrap();

        assert!(filename.starts_with("album-"));
        assert!(filename.ends_with(".png"));
        assert_eq!(
            filename,
            format!(
                "{}.png",
                manager.get_album_hash("My NAS Artist", "My NAS Album")
            )
        );
        assert!(manager.covers_dir.join(&filename).exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_serve_art_request_resolves_cache_and_local_paths() {
        let temp_dir = tempfile::tempdir().unwrap();
        let covers_dir = temp_dir.path().join("covers");
        std::fs::create_dir_all(&covers_dir).unwrap();
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR";
        std::fs::write(covers_dir.join("album-1.png"), png).unwrap();
        let folder = temp_dir.path().join("Def Leppard").join("Hysteria");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Folder.jpg"), b"\xFF\xD8\xFF\xE0").unwrap();

        let cached = serve_art_request(&covers_dir, "http://luminous-art.localhost/album-1.png");
        assert_eq!(cached.status(), 200);
        assert_eq!(cached.headers()["content-type"], "image/png");
        assert_eq!(cached.body().as_slice(), png);

        let encoded = percent_encoding::utf8_percent_encode(
            &folder.join("Folder.jpg").to_string_lossy(),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string();
        let local = serve_art_request(
            &covers_dir,
            &format!("luminous-art://localhost/local/{encoded}"),
        );
        assert_eq!(local.status(), 200);
        assert_eq!(local.headers()["content-type"], "image/jpeg");

        let missing = serve_art_request(&covers_dir, "luminous-art://album-missing.jpg");
        assert_eq!(missing.status(), 404);
    }

    fn jpeg_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        });
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95)
            .encode_image(&img)
            .unwrap();
        out
    }

    #[test]
    fn test_serve_art_request_thumbnails_folder_art_once_and_refreshes_on_change() {
        let temp_dir = tempfile::tempdir().unwrap();
        let covers_dir = temp_dir.path().join("covers");
        std::fs::create_dir_all(&covers_dir).unwrap();
        let art = temp_dir.path().join("cover.jpg");
        std::fs::write(&art, jpeg_bytes(1200, 800)).unwrap();
        let encoded = percent_encoding::utf8_percent_encode(
            &art.to_string_lossy(),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string();
        let uri = format!("luminous-art://localhost/thumb/{encoded}");

        let first = serve_art_request(&covers_dir, &uri);
        assert_eq!(first.status(), 200);
        let img = image::load_from_memory(first.body()).unwrap();
        assert_eq!((img.width(), img.height()), (CACHE_MAX_EDGE, 400));
        assert_eq!(
            std::fs::read_dir(covers_dir.join("thumbs"))
                .unwrap()
                .count(),
            1
        );

        // Served from the cache even once the original is unreadable as an image.
        let again = serve_art_request(&covers_dir, &uri);
        assert_eq!(again.body(), first.body());
        assert_eq!(
            std::fs::read_dir(covers_dir.join("thumbs"))
                .unwrap()
                .count(),
            1
        );

        // A changed file (new size) gets a fresh thumbnail.
        std::fs::write(&art, jpeg_bytes(1000, 1000)).unwrap();
        let changed = serve_art_request(&covers_dir, &uri);
        let img = image::load_from_memory(changed.body()).unwrap();
        assert_eq!(
            (img.width(), img.height()),
            (CACHE_MAX_EDGE, CACHE_MAX_EDGE)
        );

        let missing = serve_art_request(&covers_dir, "luminous-art://thumb/nope.jpg");
        assert_eq!(missing.status(), 404);
    }

    fn served_size(covers_dir: &Path, uri: &str) -> (u32, u32) {
        let response = serve_art_request(covers_dir, uri);
        assert_eq!(response.status(), 200, "{uri}");
        let img = image::load_from_memory(response.body()).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn test_serve_art_request_serves_card_sized_copies() {
        let temp_dir = tempfile::tempdir().unwrap();
        let covers_dir = temp_dir.path().join("covers");
        std::fs::create_dir_all(&covers_dir).unwrap();
        std::fs::write(covers_dir.join("album-1.jpg"), jpeg_bytes(600, 600)).unwrap();
        let art = temp_dir.path().join("folder.jpg");
        std::fs::write(&art, jpeg_bytes(1200, 800)).unwrap();
        let encoded = percent_encoding::utf8_percent_encode(
            &art.to_string_lossy(),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string();

        // A cached cover, both URI forms the webviews send.
        assert_eq!(
            served_size(&covers_dir, "luminous-art://album-1.jpg?w=256"),
            (256, 256)
        );
        assert_eq!(
            served_size(
                &covers_dir,
                "http://luminous-art.localhost/album-1.jpg?w=384"
            ),
            (384, 384)
        );
        // Folder art, sized from the original.
        assert_eq!(
            served_size(
                &covers_dir,
                &format!("luminous-art://localhost/thumb/{encoded}?w=384")
            ),
            (384, 256)
        );
        let thumbs = || {
            std::fs::read_dir(covers_dir.join("thumbs"))
                .unwrap()
                .count()
        };
        // Multi-tier pre-generation created 2 copies for album-1 (256, 384)
        // and 3 copies for folder art (600, 384, 256).
        assert_eq!(thumbs(), 5);
        // Served from the cache the second time.
        served_size(&covers_dir, "luminous-art://album-1.jpg?w=256");
        assert_eq!(thumbs(), 5);

        // Subsequent requests for the folder art (w=256 and canonical 600) hit the pre-generated cache.
        assert_eq!(
            served_size(
                &covers_dir,
                &format!("luminous-art://localhost/thumb/{encoded}?w=256")
            ),
            (256, 171)
        );
        assert_eq!(
            served_size(
                &covers_dir,
                &format!("luminous-art://localhost/thumb/{encoded}")
            ),
            (600, 400)
        );
        assert_eq!(thumbs(), 5);

        // Out-of-range widths fall back to the regular copy.
        assert_eq!(
            served_size(&covers_dir, "luminous-art://album-1.jpg?w=16"),
            (600, 600)
        );
        assert_eq!(
            served_size(&covers_dir, "luminous-art://album-1.jpg?w=600"),
            (600, 600)
        );
        assert_eq!(thumbs(), 5);
    }

    #[test]
    fn test_serve_art_request_derives_card_size_from_existing_canonical_thumbnail() {
        let temp_dir = tempfile::tempdir().unwrap();
        let covers_dir = temp_dir.path().join("covers");
        std::fs::create_dir_all(&covers_dir).unwrap();
        let art = temp_dir.path().join("folder.jpg");
        std::fs::write(&art, jpeg_bytes(1200, 800)).unwrap();
        let encoded = percent_encoding::utf8_percent_encode(
            &art.to_string_lossy(),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string();

        // 1. Request canonical 600 px thumbnail first
        assert_eq!(
            served_size(
                &covers_dir,
                &format!("luminous-art://localhost/thumb/{encoded}")
            ),
            (600, 400)
        );

        // 2. Lock the original file exclusively on Windows so it cannot be read
        #[cfg(windows)]
        let _exclusive_lock = std::fs::OpenOptions::new().write(true).open(&art).unwrap();

        // 3. Requesting a card-sized copy (w=256) succeeds by deriving from the 600 px cache copy (#1648)
        assert_eq!(
            served_size(
                &covers_dir,
                &format!("luminous-art://localhost/thumb/{encoded}?w=256")
            ),
            (256, 171)
        );
    }

    #[test]
    fn test_split_size_query_keeps_other_question_marks_in_the_path() {
        assert_eq!(split_size_query("thumb/a?b.jpg"), ("thumb/a?b.jpg", None));
        assert_eq!(
            split_size_query("thumb/a?b.jpg?w=256"),
            ("thumb/a?b.jpg", Some(256))
        );
        assert_eq!(split_size_query("album-1.jpg"), ("album-1.jpg", None));
    }

    #[test]
    fn test_split_size_query_drops_the_cover_art_version() {
        assert_eq!(
            split_size_query("album-1.jpg?w=256&v=3"),
            ("album-1.jpg", Some(256))
        );
        assert_eq!(split_size_query("album-1.jpg?v=3"), ("album-1.jpg", None));
        assert_eq!(
            split_size_query("thumb/a?b.jpg?v=2&w=384"),
            ("thumb/a?b.jpg", Some(384))
        );
        // An unknown key means the `?` belongs to the path.
        assert_eq!(
            split_size_query("thumb/a?x=1.jpg"),
            ("thumb/a?x=1.jpg", None)
        );
    }

    #[test]
    fn test_downscale_for_cache_bounds_longest_edge() {
        let (bytes, ext) = downscale_for_cache(&jpeg_bytes(1200, 800));
        assert_eq!(ext, "jpg");
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (CACHE_MAX_EDGE, 400));
    }

    #[test]
    fn test_downscale_for_cache_passes_small_and_undecodable_through() {
        let small = jpeg_bytes(300, 300);
        assert_eq!(downscale_for_cache(&small), (small.clone(), "jpg"));

        let stub = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        assert_eq!(downscale_for_cache(&stub), (stub.clone(), "png"));
    }

    #[test]
    fn test_cache_usage_splits_album_art_from_artist_images() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let manager = CoverManager::new(Arc::clone(&db), temp_dir.path().to_path_buf());
        let covers = manager.covers_dir().to_path_buf();

        std::fs::write(covers.join("album-a.jpg"), [0u8; 100]).unwrap();
        std::fs::write(covers.join("album-b.png"), [0u8; 50]).unwrap();
        std::fs::write(covers.join("artist-x.jpg"), [0u8; 30]).unwrap();
        std::fs::write(covers.join("artist-x-logo.png"), [0u8; 7]).unwrap();
        std::fs::create_dir_all(covers.join("thumbs")).unwrap();
        std::fs::write(covers.join("thumbs").join("0123.jpg"), [0u8; 20]).unwrap();

        assert_eq!(
            manager.cache_usage(),
            CacheUsage {
                album_art_bytes: 150,
                artist_art_bytes: 37,
                thumbnail_bytes: 20,
            }
        );
    }

    #[test]
    fn test_sweep_cache_prunes_orphans_and_shrinks_referenced_files() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let manager = CoverManager::new(Arc::clone(&db), temp_dir.path().to_path_buf());
        let covers = manager.covers_dir().to_path_buf();

        let big = jpeg_bytes(1200, 1200);
        std::fs::write(covers.join("album-kept.jpg"), &big).unwrap();
        std::fs::write(covers.join("album-orphan.jpg"), b"\xFF\xD8\xFF\xE0").unwrap();
        std::fs::write(covers.join("album-stale.tmp"), b"partial").unwrap();
        std::fs::write(covers.join("artist-x.jpg"), b"\xFF\xD8\xFF\xE0").unwrap();
        // fanart.tv art is referenced from album_profiles, not songs (#1277).
        std::fs::write(covers.join("album-kept_fanart_cover.jpg"), &big).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (title, art_automatic) VALUES ('t', 'album-kept.jpg')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO album_profiles (album_key, fetched_cover_filename)
             VALUES ('a', 'album-kept_fanart_cover.jpg')",
            [],
        )
        .unwrap();
        drop(conn);

        // Within the grace period nothing unreferenced is removed.
        let fresh = manager
            .sweep_cache(std::time::Duration::from_secs(600))
            .unwrap();
        assert_eq!(fresh.pruned, 0);
        assert_eq!(fresh.recompressed, 1);
        assert!(covers.join("album-orphan.jpg").exists());

        let swept = manager.sweep_cache(std::time::Duration::ZERO).unwrap();
        assert_eq!(swept.pruned, 2);
        assert_eq!(swept.recompressed, 0, "already-shrunk file is left alone");
        assert!(!covers.join("album-orphan.jpg").exists());
        assert!(!covers.join("album-stale.tmp").exists());
        assert!(covers.join("artist-x.jpg").exists());
        assert_eq!(
            std::fs::read(covers.join("album-kept_fanart_cover.jpg")).unwrap(),
            big,
            "fanart art is neither pruned nor re-encoded"
        );

        let kept = image::open(covers.join("album-kept.jpg")).unwrap();
        assert_eq!(
            (kept.width(), kept.height()),
            (CACHE_MAX_EDGE, CACHE_MAX_EDGE)
        );
    }

    #[test]
    fn test_serve_embedded_art_reads_audio_file_and_falls_back_to_cache() {
        let temp_dir = tempfile::tempdir().unwrap();
        let covers_dir = temp_dir.path().join("covers");
        std::fs::create_dir_all(&covers_dir).unwrap();
        std::fs::write(covers_dir.join("album-1.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let track = temp_dir.path().join("Track #1 & 50%.wav");
        write_wav_with_embedded_art(&track);

        let embedded = serve_art_request(
            &covers_dir,
            &embedded_art_uri("album-1.png", &track.to_string_lossy()),
        );
        assert_eq!(embedded.status(), 200);
        assert_eq!(embedded.body().as_slice(), &[0xFF, 0xD8, 0xFF, 0xE0]);

        let missing_audio = temp_dir.path().join("gone.wav");
        let fallback = serve_art_request(
            &covers_dir,
            &embedded_art_uri("album-1.png", &missing_audio.to_string_lossy()),
        );
        assert_eq!(fallback.status(), 200);
        assert_eq!(fallback.headers()["content-type"], "image/png");

        let traversal = serve_art_request(
            &covers_dir,
            &embedded_art_uri("..\\secret.png", &missing_audio.to_string_lossy()),
        );
        assert_eq!(traversal.status(), 404);
    }

    #[test]
    fn test_full_resolution_uri_only_redirects_local_embedded_art() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());
        let manager = CoverManager::new(Arc::clone(&db), temp_dir.path().to_path_buf());
        let local = crate::models::SongSource::LocalFile as i32;
        let insert = |path: &str, embedded: bool, manual: Option<&str>, source: i32| -> i64 {
            let conn = db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO songs (title, path, source, art_embedded, art_automatic, art_manual)
                 VALUES ('t', ?1, ?2, ?3, 'album-1.jpg', ?4)",
                params![path, source, embedded, manual],
            )
            .unwrap();
            conn.last_insert_rowid()
        };

        let embedded = insert("C:\\Music\\a.flac", true, None, local);
        assert_eq!(
            manager.get_full_resolution_cover_art_uri(embedded).unwrap(),
            Some(embedded_art_uri("album-1.jpg", "C:\\Music\\a.flac"))
        );
        // A file opened from outside the library is still a file on disk (#1842).
        let opened = insert(
            "E:\\Device\\a.flac",
            true,
            None,
            crate::models::SongSource::OPENED_FILE_ID,
        );
        assert_eq!(
            manager.get_full_resolution_cover_art_uri(opened).unwrap(),
            Some(embedded_art_uri("album-1.jpg", "E:\\Device\\a.flac"))
        );

        for id in [
            insert("C:\\Music\\b.flac", false, None, local),
            insert("C:\\Music\\c.flac", true, Some("album-2.jpg"), local),
            insert(
                "C:\\Music\\d.flac",
                true,
                None,
                crate::models::SongSource::SUBSONIC_ID,
            ),
        ] {
            assert_eq!(
                manager.get_full_resolution_cover_art_uri(id).unwrap(),
                manager.get_cover_art_uri(id).unwrap()
            );
        }
    }

    fn write_wav_with_embedded_art(path: &Path) {
        use lofty::{
            config::WriteOptions,
            file::AudioFile,
            picture::{MimeType, Picture},
            tag::Tag,
        };
        let data = [0u8; 1600];
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&8_000u32.to_le_bytes());
        wav.extend_from_slice(&16_000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        std::fs::write(path, wav).unwrap();

        let mut tagged_file = Probe::open(path).unwrap().read().unwrap();
        let mut tag = Tag::new(tagged_file.primary_tag_type());
        tag.push_picture(
            Picture::unchecked(vec![0xFF, 0xD8, 0xFF, 0xE0])
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Jpeg)
                .build(),
        );
        tagged_file.insert_tag(tag);
        tagged_file
            .save_to_path(path, WriteOptions::default())
            .unwrap();
    }

    #[test]
    fn test_per_scan_album_dedup_extracts_each_album_once() {
        let temp_dir = tempfile::tempdir().unwrap();
        let track_1 = temp_dir.path().join("01.wav");
        let track_2 = temp_dir.path().join("02.wav");
        write_wav_with_embedded_art(&track_1);
        write_wav_with_embedded_art(&track_2);
        let db = Arc::new(Database::new(temp_dir.path().to_path_buf()).unwrap());

        let scan_manager = CoverManager::new(Arc::clone(&db), temp_dir.path().to_path_buf())
            .with_per_scan_album_dedup();
        let filename = scan_manager
            .extract_embedded_art(&track_1, "Artist", "Album")
            .unwrap()
            .unwrap();
        let cached = scan_manager.covers_dir().join(&filename);
        std::fs::remove_file(&cached).unwrap();

        // Second track of the same album: same filename, no second write.
        assert_eq!(
            scan_manager
                .extract_embedded_art(&track_2, "Artist", "Album")
                .unwrap(),
            Some(filename.clone())
        );
        assert!(!cached.exists());

        // A long-lived manager (watcher/app) still re-extracts, so a retag
        // is picked up.
        let manager = CoverManager::new(db, temp_dir.path().to_path_buf());
        manager
            .extract_embedded_art(&track_2, "Artist", "Album")
            .unwrap();
        assert!(cached.exists());
    }

    fn unique_temp_dir(label: &str) -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix(&format!("luminous_extended_art_{label}_"))
            .tempdir()
            .unwrap()
    }

    #[test]
    fn test_artwork_category_ordering_matches_hierarchy() {
        // Declaration order drives Ord — this pins the hierarchy priority
        // from #98 so a future variant reorder is caught here, not silently
        // in the UI (which relies on this for the cover-stack thumbnail and
        // "Open Images" target).
        assert!(ArtworkCategory::PrimaryCover < ArtworkCategory::BackCover);
        assert!(ArtworkCategory::BackCover < ArtworkCategory::DiscMedia);
        assert!(ArtworkCategory::DiscMedia < ArtworkCategory::Booklet);
        assert!(ArtworkCategory::Booklet < ArtworkCategory::Matrix);
        assert!(ArtworkCategory::Matrix < ArtworkCategory::ArtistPortrait);
        assert!(ArtworkCategory::ArtistPortrait < ArtworkCategory::BandLogo);
        assert!(ArtworkCategory::BandLogo < ArtworkCategory::FanartBanner);
        assert!(ArtworkCategory::FanartBanner < ArtworkCategory::Subfolder);
    }

    #[test]
    fn test_category_for_picture_type_maps_known_types() {
        assert_eq!(
            category_for_picture_type(PictureType::CoverFront),
            ArtworkCategory::PrimaryCover
        );
        assert_eq!(
            category_for_picture_type(PictureType::CoverBack),
            ArtworkCategory::BackCover
        );
        assert_eq!(
            category_for_picture_type(PictureType::Leaflet),
            ArtworkCategory::Booklet
        );
        assert_eq!(
            category_for_picture_type(PictureType::Media),
            ArtworkCategory::DiscMedia
        );
        assert_eq!(
            category_for_picture_type(PictureType::Artist),
            ArtworkCategory::ArtistPortrait
        );
        assert_eq!(
            category_for_picture_type(PictureType::Band),
            ArtworkCategory::ArtistPortrait
        );
        assert_eq!(
            category_for_picture_type(PictureType::BandLogo),
            ArtworkCategory::BandLogo
        );
        // Unmapped types fall back to the lowest-priority category rather
        // than being dropped.
        assert_eq!(
            category_for_picture_type(PictureType::Other),
            ArtworkCategory::Subfolder
        );
    }

    #[test]
    fn test_artwork_category_scopes() {
        let album_categories = [
            ArtworkCategory::PrimaryCover,
            ArtworkCategory::BackCover,
            ArtworkCategory::DiscMedia,
            ArtworkCategory::Booklet,
            ArtworkCategory::Matrix,
            ArtworkCategory::Subfolder,
        ];
        for cat in &album_categories {
            assert!(cat.is_album_level(), "{cat:?} must be album level");
        }

        let artist_categories = [
            ArtworkCategory::ArtistPortrait,
            ArtworkCategory::BandLogo,
            ArtworkCategory::FanartBanner,
        ];
        for cat in &artist_categories {
            assert!(!cat.is_album_level(), "{cat:?} must not be album level");
        }
    }

    #[test]
    fn test_scan_extended_artwork_categorizes_album_level_hierarchy() {
        let temp_dir_guard = unique_temp_dir("album_hierarchy");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("song.mp3");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        std::fs::write(temp_dir.join("cover.jpg"), b"cover").unwrap();
        std::fs::write(temp_dir.join("back.jpg"), b"back").unwrap();
        std::fs::write(temp_dir.join("booklet.png"), b"booklet").unwrap();
        std::fs::write(temp_dir.join("disc.webp"), b"disc").unwrap();
        std::fs::write(temp_dir.join("tray.jpg"), b"tray").unwrap();
        // Not a recognized name — still counted, just unranked as Subfolder.
        std::fs::write(temp_dir.join("random.jpg"), b"random").unwrap();

        let set = scan_extended_artwork(&audio_path, None).sorted();

        let categories: Vec<ArtworkCategory> = set.entries.iter().map(|e| e.category).collect();
        assert_eq!(
            categories,
            vec![
                ArtworkCategory::PrimaryCover,
                ArtworkCategory::BackCover,
                ArtworkCategory::DiscMedia,
                ArtworkCategory::Booklet,
                ArtworkCategory::Matrix,
                ArtworkCategory::Subfolder,
            ]
        );
        assert_eq!(
            set.primary().unwrap().path.file_name().unwrap(),
            "cover.jpg"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_scan_extended_artwork_matches_exact_album_name() {
        let temp_dir_guard = unique_temp_dir("album_name_match");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("song.mp3");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        std::fs::write(temp_dir.join("Wildflowers.jpg"), b"cover").unwrap();

        let set = scan_extended_artwork(&audio_path, Some("Wildflowers")).sorted();

        assert_eq!(set.entries.len(), 1);
        assert_eq!(set.entries[0].category, ArtworkCategory::PrimaryCover);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_scan_artist_artwork_takes_each_category_from_the_first_folder_with_it() {
        let temp = unique_temp_dir("artist_media");
        let first = temp.path().join("one");
        let second = temp.path().join("two");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(first.join("logo.png"), b"logo").unwrap();
        std::fs::write(second.join("logo.png"), b"other logo").unwrap();
        std::fs::write(second.join("artist.jpg"), b"portrait").unwrap();
        std::fs::write(second.join("fanart.jpg"), b"fanart").unwrap();

        let set = scan_artist_artwork(&[first.clone(), second.clone()]);

        let found: Vec<PathBuf> = set.entries.into_iter().map(|e| e.path).collect();
        assert_eq!(
            found,
            vec![
                second.join("artist.jpg"),
                first.join("logo.png"),
                second.join("fanart.jpg"),
            ]
        );
    }

    #[test]
    fn test_scan_extended_artwork_recurses_named_subfolders() {
        let temp_dir_guard = unique_temp_dir("subfolder");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let artwork_dir = temp_dir.join("Artwork");
        let scans_dir = temp_dir.join("Scans");
        let _ = std::fs::create_dir_all(&artwork_dir);
        let _ = std::fs::create_dir_all(&scans_dir);

        let audio_path = temp_dir.join("song.mp3");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        // Named match inside a subfolder keeps its named category.
        std::fs::write(artwork_dir.join("back.jpg"), b"back").unwrap();
        // Unnamed file inside a subfolder falls back to Subfolder, not
        // dropped.
        std::fs::write(scans_dir.join("scan001.jpg"), b"scan").unwrap();

        let set = scan_extended_artwork(&audio_path, None).sorted();

        let categories: Vec<ArtworkCategory> = set.entries.iter().map(|e| e.category).collect();
        assert_eq!(
            categories,
            vec![ArtworkCategory::BackCover, ArtworkCategory::Subfolder]
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_scan_extended_artwork_counts_compound_named_album_scans() {
        // Regression for #855 review feedback: a real-world reissue booklet
        // scan set (numbered/compound filenames living directly in the album
        // directory, not a named subfolder) was being silently dropped down
        // to only the 2-3 exactly-named files instead of all of them.
        let temp_dir_guard = unique_temp_dir("compound_named_scans");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("song.mp3");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        for name in [
            "Booklet 1.jpg",
            "Booklet 2.jpg",
            "Booklet 3.jpg",
            "Booklet 4.jpg",
            "CD.jpg",
            "Folder.jpg",
            "Front + Inlay.jpg",
            "Front + OBI.jpg",
            "Front.jpg",
            "obi.jpg",
        ] {
            std::fs::write(temp_dir.join(name), b"scan").unwrap();
        }

        let set = scan_extended_artwork(&audio_path, None);

        assert_eq!(set.entries.len(), 10);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    /// #1277: fanart.tv album art is a fallback only, and each type hides
    /// when unchecked in Settings.
    #[test]
    fn test_fanart_album_cover_is_fallback_and_follows_prefs() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_covermanager_fanart_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let song_id: i64 = {
            let conn = db.pool.get().unwrap();
            crate::collection::upsert_song(
                &conn,
                &crate::models::Song {
                    artist: Some("Nightwish".to_string()),
                    album: Some("Oceanborn".to_string()),
                    title: Some("Stargazers".to_string()),
                    source: crate::models::SongSource::LocalFile,
                    path: Some(r"C:\Music\stargazers.flac".to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
            let album_key =
                crate::album_key::album_key_for("Oceanborn", None, Some("Nightwish"), false);
            conn.execute(
                "INSERT INTO album_profiles (album_key, fetched_cover_filename, fetched_disc_filename)
                 VALUES (?1, 'fan_cover.jpg', 'fan_disc.png');",
                params![album_key],
            )
            .unwrap();
            conn.query_row("SELECT id FROM songs", [], |r| r.get(0))
                .unwrap()
        };
        let manager = CoverManager::new(db.clone(), temp_dir.clone());
        let set = |sql: &str| db.pool.get().unwrap().execute_batch(sql).unwrap();

        // Not yet tried remotely: iTunes still gets its turn first.
        assert_eq!(manager.get_cover_art_uri(song_id).unwrap(), None);

        set("UPDATE songs SET art_unset = 1");
        assert_eq!(
            manager.get_cover_art_uri(song_id).unwrap().as_deref(),
            Some("luminous-art://fan_cover.jpg")
        );
        assert_eq!(
            manager.get_cover_art_path(song_id).unwrap(),
            Some(manager.covers_dir().join("fan_cover.jpg"))
        );
        assert_eq!(
            manager.fanart_album_art(song_id).unwrap(),
            (Some("fan_cover.jpg".into()), Some("fan_disc.png".into()))
        );

        set("INSERT INTO app_state VALUES ('fanart_fetch_album_cover', 'false');");
        assert_eq!(manager.get_cover_art_uri(song_id).unwrap(), None);
        assert_eq!(
            manager.fanart_album_art(song_id).unwrap(),
            (None, Some("fan_disc.png".into()))
        );

        // A cover found any other way always wins.
        set(
            "DELETE FROM app_state WHERE key = 'fanart_fetch_album_cover';
             UPDATE songs SET art_unset = 0, art_automatic = 'album-abc.jpg';",
        );
        assert_eq!(
            manager.get_cover_art_uri(song_id).unwrap().as_deref(),
            Some("luminous-art://album-abc.jpg")
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_scan_extended_artwork_skips_wmp_thumbnails() {
        // Windows Media Player leaves resized copies of the cover next to
        // Folder.jpg; they must not be counted as separate images.
        let temp_dir_guard = unique_temp_dir("wmp_thumbnails");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let _ = std::fs::create_dir_all(&temp_dir);

        let audio_path = temp_dir.join("song.mp3");
        std::fs::write(&audio_path, b"fake audio").unwrap();
        for name in [
            "AlbumArt_{F10C7A6B-3B4E-4506-B7EB-53E2A1D4C9F0}_Large.jpg",
            "AlbumArt_{F10C7A6B-3B4E-4506-B7EB-53E2A1D4C9F0}_Small.jpg",
            "AlbumArtSmall.jpg",
            "Folder.jpg",
        ] {
            std::fs::write(temp_dir.join(name), b"scan").unwrap();
        }

        let set = scan_extended_artwork(&audio_path, None).sorted();

        assert_eq!(set.entries.len(), 1);
        assert_eq!(
            set.primary().and_then(|e| e.path.file_name()),
            Some(std::ffi::OsStr::new("Folder.jpg"))
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_is_eligible_album_dir() {
        let temp_dir_guard = unique_temp_dir("eligible_album");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let album_dir = temp_dir.join("Music").join("Band").join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();

        let song1 = album_dir.join("track1.flac");
        let song2 = album_dir.join("track2.flac");
        std::fs::write(&song1, b"test").unwrap();
        std::fs::write(&song2, b"test").unwrap();

        let conn = db.pool.get().unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 1".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song1.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 2".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song2.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let manager = CoverManager::new(db.clone(), temp_dir.clone());
        assert!(manager.is_eligible_album_dir(&album_dir, "Album"));
        assert!(!manager.is_eligible_album_dir(&album_dir, "OtherAlbum"));

        // Add a song from another album to the same folder (loose singles / mixed folder)
        let song3 = album_dir.join("track3.flac");
        std::fs::write(&song3, b"test").unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Different Album".into()),
                title: Some("Track 3".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song3.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        assert!(!manager.is_eligible_album_dir(&album_dir, "Album"));
    }

    #[test]
    fn test_try_save_album_cover_sidecar() {
        let temp_dir_guard = unique_temp_dir("save_cover_sidecar");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let album_dir = temp_dir.join("Music").join("Band").join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();

        let song1 = album_dir.join("track1.flac");
        std::fs::write(&song1, b"test").unwrap();

        let conn = db.pool.get().unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 1".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song1.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let manager = CoverManager::new(db.clone(), temp_dir.clone())
            .with_self_writes(Arc::clone(&self_writes));

        let raw_art =
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00`\x00`\x00\x00\xFF\xDB\x00C\x00";

        // 1. Off by default: returns None, no file written
        assert_eq!(
            manager.try_save_album_cover_sidecar(&song1, "Band", "Album", raw_art),
            None
        );
        assert!(!album_dir.join("cover.jpg").exists());

        // 2. Enable save_artwork_to_folders
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('save_artwork_to_folders', 'true')",
            [],
        )
        .unwrap();

        // Create a fake cache file in covers_dir to ensure it gets removed
        let hash = manager.get_album_hash("Band", "Album");
        let cached_path = manager.covers_dir().join(format!("{hash}.jpg"));
        std::fs::write(&cached_path, b"cached").unwrap();
        assert!(cached_path.exists());

        let written = manager.try_save_album_cover_sidecar(&song1, "Band", "Album", raw_art);
        assert_eq!(written, Some(album_dir.join("cover.jpg")));
        assert!(album_dir.join("cover.jpg").exists());
        assert!(
            !cached_path.exists(),
            "Cache copy should be dropped after sidecar write"
        );

        // 3. Never overwrite existing cover.jpg
        let written_again = manager.try_save_album_cover_sidecar(&song1, "Band", "Album", raw_art);
        assert_eq!(written_again, None);
    }

    #[test]
    fn test_try_save_artist_portrait_sidecar() {
        let temp_dir_guard = unique_temp_dir("save_artist_sidecar");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let artist_dir = temp_dir.join("Music").join("Band");
        let album_dir = artist_dir.join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();

        let song1 = album_dir.join("track1.flac");
        std::fs::write(&song1, b"test").unwrap();

        let conn = db.pool.get().unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 1".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song1.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let manager = CoverManager::new(db.clone(), temp_dir.clone())
            .with_self_writes(Arc::clone(&self_writes));

        let raw_art =
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00`\x00`\x00\x00\xFF\xDB\x00C\x00";

        // 1. Off by default
        assert_eq!(
            manager.try_save_artist_portrait_sidecar("Band", raw_art),
            None
        );
        assert!(!artist_dir.join("artist.jpg").exists());

        // 2. Enable
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('save_artwork_to_folders', 'true')",
            [],
        )
        .unwrap();

        let written = manager.try_save_artist_portrait_sidecar("Band", raw_art);
        assert_eq!(written, Some(artist_dir.join("artist.jpg")));
        assert!(artist_dir.join("artist.jpg").exists());

        // 3. Never overwrite existing portrait
        let written_again = manager.try_save_artist_portrait_sidecar("Band", raw_art);
        assert_eq!(written_again, None);

        // 4. A portrait in any of the artist's folders counts: writing one
        // into an earlier folder would hide it.
        let other_album = temp_dir.join("Other").join("Band").join("Album");
        std::fs::create_dir_all(&other_album).unwrap();
        for name in ["a.flac", "b.flac"] {
            conn.execute(
                "INSERT INTO songs (path, artist, source) VALUES (?1, 'Band', 1)",
                params![other_album.join(name).to_string_lossy().to_string()],
            )
            .unwrap();
        }
        assert_eq!(
            manager.try_save_artist_portrait_sidecar("Band", raw_art),
            None
        );
        assert!(!other_album.with_file_name("artist.jpg").exists());
    }

    #[test]
    fn test_save_artist_sidecar_replace_existing() {
        let temp_dir_guard = unique_temp_dir("replace_artist_sidecar");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let artist_dir = temp_dir.join("Music").join("Band");
        let album_dir = artist_dir.join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();

        let song1 = album_dir.join("track1.flac");
        std::fs::write(&song1, b"test").unwrap();

        let conn = db.pool.get().unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 1".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song1.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let manager = CoverManager::new(db.clone(), temp_dir.clone())
            .with_self_writes(Arc::clone(&self_writes));

        let raw_art =
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00`\x00`\x00\x00\xFF\xDB\x00C\x00";

        // Disabled setting reports no existing sidecars and skips writing.
        std::fs::write(artist_dir.join("artist.png"), b"old-png").unwrap();
        assert!(manager
            .existing_artist_sidecars("Band", ArtistSidecarKind::Portrait)
            .is_empty());

        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('save_artwork_to_folders', 'true')",
            [],
        )
        .unwrap();

        // Enabled setting reports the existing portrait sidecar.
        assert_eq!(
            manager.existing_artist_sidecars("Band", ArtistSidecarKind::Portrait),
            vec![artist_dir.join("artist.png")]
        );

        // SkipIfExists leaves artist.png intact.
        assert_eq!(
            manager.save_artist_sidecar(
                ArtistSidecarKind::Portrait,
                "Band",
                raw_art,
                SidecarOverwritePolicy::SkipIfExists
            ),
            None
        );
        assert!(artist_dir.join("artist.png").exists());

        // ReplaceExisting writes artist.jpg and removes the stale artist.png.
        let replaced = manager.save_artist_sidecar(
            ArtistSidecarKind::Portrait,
            "Band",
            raw_art,
            SidecarOverwritePolicy::ReplaceExisting,
        );
        assert_eq!(replaced, Some(artist_dir.join("artist.jpg")));
        assert!(artist_dir.join("artist.jpg").exists());
        assert!(!artist_dir.join("artist.png").exists());

        // Replacing when the sidecar lives in a second folder updates that
        // owning folder instead of creating a duplicate in the first folder.
        let other_artist_dir = temp_dir.join("Other").join("Band");
        let other_album_dir = other_artist_dir.join("Album2");
        std::fs::create_dir_all(&other_album_dir).unwrap();
        for name in ["a.flac", "b.flac"] {
            conn.execute(
                "INSERT INTO songs (path, artist, source) VALUES (?1, 'Band', 1)",
                params![other_album_dir.join(name).to_string_lossy().to_string()],
            )
            .unwrap();
        }
        std::fs::remove_file(artist_dir.join("artist.jpg")).unwrap();
        std::fs::write(other_artist_dir.join("artist.png"), b"other-png").unwrap();

        let replaced_other = manager.save_artist_sidecar(
            ArtistSidecarKind::Portrait,
            "Band",
            raw_art,
            SidecarOverwritePolicy::ReplaceExisting,
        );
        assert_eq!(replaced_other, Some(other_artist_dir.join("artist.jpg")));
        assert!(other_artist_dir.join("artist.jpg").exists());
        assert!(!other_artist_dir.join("artist.png").exists());
        assert!(!artist_dir.join("artist.jpg").exists());
    }

    #[test]
    fn test_try_save_band_logo_sidecar() {
        let temp_dir_guard = unique_temp_dir("save_logo_sidecar");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let artist_dir = temp_dir.join("Music").join("Band");
        let album_dir = artist_dir.join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();

        let song1 = album_dir.join("track1.flac");
        std::fs::write(&song1, b"test").unwrap();

        let conn = db.pool.get().unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 1".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song1.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let manager = CoverManager::new(db.clone(), temp_dir.clone())
            .with_self_writes(Arc::clone(&self_writes));

        let png_bytes = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00];

        // 1. Off by default
        assert_eq!(manager.try_save_band_logo_sidecar("Band", png_bytes), None);
        assert!(!artist_dir.join("logo.png").exists());

        // 2. Enable
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('save_artwork_to_folders', 'true')",
            [],
        )
        .unwrap();

        let written = manager.try_save_band_logo_sidecar("Band", png_bytes);
        assert_eq!(written, Some(artist_dir.join("logo.png")));
        assert!(artist_dir.join("logo.png").exists());

        // 3. Never overwrite existing logo
        let written_again = manager.try_save_band_logo_sidecar("Band", png_bytes);
        assert_eq!(written_again, None);
    }

    #[test]
    fn test_try_save_fanart_banner_sidecar() {
        let temp_dir_guard = unique_temp_dir("save_banner_sidecar");
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let artist_dir = temp_dir.join("Music").join("Band");
        let album_dir = artist_dir.join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();

        let song1 = album_dir.join("track1.flac");
        std::fs::write(&song1, b"test").unwrap();

        let conn = db.pool.get().unwrap();
        crate::collection::upsert_song(
            &conn,
            &crate::models::Song {
                artist: Some("Band".into()),
                album: Some("Album".into()),
                title: Some("Track 1".into()),
                source: crate::models::SongSource::LocalFile,
                path: Some(song1.to_string_lossy().to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let manager = CoverManager::new(db.clone(), temp_dir.clone())
            .with_self_writes(Arc::clone(&self_writes));

        let raw_art =
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00`\x00`\x00\x00\xFF\xDB\x00C\x00";

        // 1. Off by default
        assert_eq!(
            manager.try_save_fanart_banner_sidecar("Band", raw_art),
            None
        );
        assert!(!artist_dir.join("banner.jpg").exists());

        // 2. Enable
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('save_artwork_to_folders', 'true')",
            [],
        )
        .unwrap();

        let written = manager.try_save_fanart_banner_sidecar("Band", raw_art);
        assert_eq!(written, Some(artist_dir.join("banner.jpg")));
        assert!(artist_dir.join("banner.jpg").exists());

        // 3. Never overwrite existing banner
        let written_again = manager.try_save_fanart_banner_sidecar("Band", raw_art);
        assert_eq!(written_again, None);
    }

    #[test]
    fn classify_art_source_covers_all_variants_and_precedence() {
        // Manual always wins over everything else.
        assert_eq!(
            classify_art_source(Some("manual.jpg"), Some("album-abc.jpg"), true, true),
            CoverArtSource::Manual
        );
        // Unset suppresses automatic art.
        assert_eq!(
            classify_art_source(None, Some("album-abc.jpg"), false, true),
            CoverArtSource::None
        );
        // Cached album-* file splits by art_embedded.
        assert_eq!(
            classify_art_source(None, Some("album-abc.jpg"), true, false),
            CoverArtSource::Embedded
        );
        assert_eq!(
            classify_art_source(None, Some("album-abc.jpg"), false, false),
            CoverArtSource::Remote
        );
        // Non-cached path is folder art.
        assert_eq!(
            classify_art_source(None, Some("/music/cover.jpg"), false, false),
            CoverArtSource::Folder
        );
        // No art at all.
        assert_eq!(
            classify_art_source(None, None, false, false),
            CoverArtSource::None
        );
    }
}
