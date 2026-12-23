//! Tag-based file organizer module.
//!
//! Provides template parsing, dry-run path computation, conflict detection,
//! and batch file relocation with atomic SQLite path updates.

use crate::collection::is_audio_file;
use crate::covermanager::{has_artwork_extension, is_album_art_stem, CoverManager};
use crate::db::Database;
use crate::file_failure::{FileFailure, FileFailureReason};
use crate::models::{self, local_song_where, Song};
use anyhow::{anyhow, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

pub const DEFAULT_ORGANIZE_TEMPLATE: &str =
    "%albumartist/{%year - }{%album/}{%disc-}{%track }%title";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrganizeConfig {
    pub auto_organize: bool,
    pub template: String,
    pub preset: String,
    pub destination_mode: String,
    pub custom_destination_dir: String,
    pub replace_spaces: bool,
    pub ascii_only: bool,
    pub clean_empty_dirs: bool,
    pub move_extra_files: bool,
}

impl Default for OrganizeConfig {
    fn default() -> Self {
        Self {
            auto_organize: false,
            template: DEFAULT_ORGANIZE_TEMPLATE.to_string(),
            preset: "default".to_string(),
            destination_mode: "original".to_string(),
            custom_destination_dir: String::new(),
            replace_spaces: false,
            ascii_only: false,
            clean_empty_dirs: true,
            move_extra_files: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AutoOrganizeResult {
    pub moved_count: usize,
    pub duplicates_count: usize,
    pub errors: Vec<FileFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizeOptions {
    pub destination_dir: Option<String>,
    pub replace_spaces_with_underscores: bool,
    pub ascii_only: bool,
    pub clean_empty_dirs: bool,
    #[serde(default)]
    pub move_extra_files: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OrganizePreviewStatus {
    Ok,
    Unchanged,
    Collision,
    MissingTag,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizePreviewItem {
    pub song_id: i64,
    pub from_path: String,
    pub to_path: String,
    pub status: OrganizePreviewStatus,
    pub error_message: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub missing_fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizeApplyItem {
    pub song_id: i64,
    pub from_path: String,
    pub to_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizeResult {
    pub moved_count: usize,
    pub skipped_count: usize,
    pub errors: Vec<FileFailure>,
}

/// Sanitize a path component by removing or replacing OS-illegal characters.
pub fn sanitize_component(segment: &str, replace_spaces: bool, ascii_only: bool) -> String {
    let mut result = String::with_capacity(segment.len());
    for ch in segment.chars() {
        match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => {
                result.push('_');
            }
            ' ' if replace_spaces => {
                result.push('_');
            }
            c if c.is_control() => {}
            c if ascii_only && !c.is_ascii() => {
                let ascii_char = match c {
                    'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                    'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
                    'è' | 'é' | 'ê' | 'ë' => 'e',
                    'È' | 'É' | 'Ê' | 'Ë' => 'E',
                    'ì' | 'í' | 'î' | 'ï' => 'i',
                    'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
                    'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
                    'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'O',
                    'ù' | 'ú' | 'û' | 'ü' => 'u',
                    'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
                    'ç' | 'Ç' => 'c',
                    'ñ' | 'Ñ' => 'n',
                    'ÿ' => 'y',
                    _ => '_',
                };
                result.push(ascii_char);
            }
            c => result.push(c),
        }
    }
    let trimmed = result.trim_matches(['.', ' ']).to_string();
    if trimmed.is_empty() {
        return "Unknown".to_string();
    }
    // Windows and FAT refuse device names as a file or folder name, with any
    // extension: "CON", "nul.mp3".
    let stem_len = trimmed.find('.').unwrap_or(trimmed.len());
    if is_reserved_device_name(&trimmed[..stem_len]) {
        let mut escaped = trimmed;
        escaped.insert(stem_len, '_');
        return escaped;
    }
    trimmed
}

fn is_reserved_device_name(stem: &str) -> bool {
    let upper = stem.trim_end().to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && matches!(upper.as_bytes()[3], b'1'..=b'9'))
}

/// A `%token` an organize template can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TemplateToken {
    AlbumArtist,
    Artist,
    Album,
    Disc,
    DiscTitle,
    Track,
    Track3,
    RawTrack,
    Title,
    Year,
    Genre,
    Extension,
}

impl TemplateToken {
    /// Every spelling, longest first so `%albumartist` wins over `%album`,
    /// `%disctitle` over `%disc` and `%track3` over `%track`.
    const NAMES: &'static [(&'static str, TemplateToken)] = &[
        ("discsubtitle", TemplateToken::DiscTitle),
        ("albumartist", TemplateToken::AlbumArtist),
        ("extension", TemplateToken::Extension),
        ("disctitle", TemplateToken::DiscTitle),
        ("rawtrack", TemplateToken::RawTrack),
        ("artist", TemplateToken::Artist),
        ("track3", TemplateToken::Track3),
        ("album", TemplateToken::Album),
        ("genre", TemplateToken::Genre),
        ("title", TemplateToken::Title),
        ("track", TemplateToken::Track),
        ("disc", TemplateToken::Disc),
        ("year", TemplateToken::Year),
    ];

    /// The token `rest` (the text after a `%`) starts with, and its length.
    fn parse(rest: &str) -> Option<(TemplateToken, usize)> {
        Self::NAMES
            .iter()
            .find(|(name, _)| rest.starts_with(name))
            .map(|&(name, token)| (token, name.len()))
    }

    /// Whether a conditional block can hinge on this token. `%title` and
    /// `%extension` always expand to something, so they never decide one.
    fn optional(self) -> bool {
        !matches!(self, TemplateToken::Title | TemplateToken::Extension)
    }

    /// The tag a track is held back for when this token sits outside every
    /// conditional block and the track lacks it (see [`required_missing_tags`]).
    /// Title and artist identity are checked separately; a disc subtitle is
    /// never required, since most discs have none.
    fn missing_field(self) -> Option<&'static str> {
        match self {
            TemplateToken::Album => Some("album"),
            TemplateToken::Track | TemplateToken::Track3 | TemplateToken::RawTrack => Some("track"),
            TemplateToken::Disc => Some("disc"),
            TemplateToken::Year => Some("year"),
            TemplateToken::Genre => Some("genre"),
            _ => None,
        }
    }
}

/// One parsed piece of a template.
#[derive(Debug, Clone, PartialEq)]
enum TemplatePiece {
    Text(String),
    Token(TemplateToken),
    /// A conditional `{...}` block. It renders when the song has a value for
    /// at least one optional token directly inside it (not in a nested
    /// block); nested blocks decide for themselves. `{Disc %disc{ - %disctitle}/}`
    /// therefore drops the whole disc folder for a disc-less track and only
    /// the " - " suffix for a disc without a subtitle.
    Block(Vec<TemplatePiece>),
}

/// Parses a template into pieces. Never fails: an unclosed `{` is kept as
/// literal text with its contents always rendered, a stray `}` is text, and
/// so is a `%` that starts no known token.
fn parse_template(template: &str) -> Vec<TemplatePiece> {
    fn parse(rest: &mut &str, nested: bool) -> (Vec<TemplatePiece>, bool) {
        let mut pieces = Vec::new();
        let mut text = String::new();
        let flush = |text: &mut String, pieces: &mut Vec<TemplatePiece>| {
            if !text.is_empty() {
                pieces.push(TemplatePiece::Text(std::mem::take(text)));
            }
        };
        while let Some(c) = rest.chars().next() {
            *rest = &rest[c.len_utf8()..];
            match c {
                '{' => {
                    flush(&mut text, &mut pieces);
                    let (inner, closed) = parse(rest, true);
                    if closed {
                        pieces.push(TemplatePiece::Block(inner));
                    } else {
                        pieces.push(TemplatePiece::Text("{".into()));
                        pieces.extend(inner);
                    }
                }
                '}' if nested => {
                    flush(&mut text, &mut pieces);
                    return (pieces, true);
                }
                '%' => match TemplateToken::parse(rest) {
                    Some((token, len)) => {
                        flush(&mut text, &mut pieces);
                        *rest = &rest[len..];
                        pieces.push(TemplatePiece::Token(token));
                    }
                    None => text.push('%'),
                },
                _ => text.push(c),
            }
        }
        flush(&mut text, &mut pieces);
        (pieces, false)
    }
    let mut rest = template;
    parse(&mut rest, false).0
}

/// A song as template tokens see it.
struct TemplateSong<'a> {
    song: &'a Song,
    ext: &'a str,
}

impl TemplateSong<'_> {
    /// The song's own value for `token`, ready for a path segment, or `None`
    /// when it doesn't carry that tag. %artist/%albumartist/%genre use the
    /// first-listed value of a multi-value tag: a path segment has no slot
    /// for a whole list.
    fn tag(&self, token: TemplateToken) -> Option<String> {
        fn non_blank(v: &Option<String>) -> Option<&str> {
            v.as_deref().filter(|t| !t.trim().is_empty())
        }
        fn primary(v: &Option<String>) -> Option<String> {
            non_blank(v).and_then(|t| models::parse_multi_value(t).into_iter().next())
        }
        let s = self.song;
        let track = s.track.filter(|t| *t > 0);
        let text = match token {
            TemplateToken::AlbumArtist => primary(&s.album_artist),
            TemplateToken::Artist => primary(&s.artist),
            TemplateToken::Genre => primary(&s.genre),
            TemplateToken::Album => non_blank(&s.album).map(str::to_string),
            TemplateToken::Title => non_blank(&s.title).map(str::to_string),
            TemplateToken::DiscTitle => non_blank(&s.disc_subtitle).map(str::to_string),
            TemplateToken::Disc => return s.disc.filter(|d| *d > 0).map(|d| d.to_string()),
            TemplateToken::Year => return s.year.filter(|y| *y > 0).map(|y| y.to_string()),
            TemplateToken::Track => return track.map(|t| format!("{t:02}")),
            TemplateToken::Track3 => return track.map(|t| format!("{t:03}")),
            TemplateToken::RawTrack => return track.map(|t| t.to_string()),
            TemplateToken::Extension => return Some(self.ext.to_string()),
        };
        text.map(|t| sanitize_component(&t, false, false))
    }

    /// What `token` expands to when the song lacks the tag.
    fn fallback(&self, token: TemplateToken) -> String {
        let text = match token {
            TemplateToken::AlbumArtist => {
                return self
                    .tag(TemplateToken::Artist)
                    .unwrap_or_else(|| "Unknown Artist".into())
            }
            TemplateToken::Artist => "Unknown Artist",
            TemplateToken::Album => "Unknown Album",
            TemplateToken::Genre => "Unknown Genre",
            TemplateToken::Title => {
                let stem = self
                    .song
                    .path
                    .as_ref()
                    .map(PathBuf::from)
                    .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()));
                return sanitize_component(
                    stem.as_deref().unwrap_or("Unknown Title"),
                    false,
                    false,
                );
            }
            TemplateToken::Disc => "1",
            TemplateToken::Track => "00",
            TemplateToken::Track3 => "000",
            TemplateToken::RawTrack => "0",
            TemplateToken::DiscTitle | TemplateToken::Year | TemplateToken::Extension => "",
        };
        text.to_string()
    }

    fn render(&self, pieces: &[TemplatePiece], out: &mut String) {
        for piece in pieces {
            match piece {
                TemplatePiece::Text(t) => out.push_str(t),
                TemplatePiece::Token(token) => {
                    out.push_str(&self.tag(*token).unwrap_or_else(|| self.fallback(*token)))
                }
                TemplatePiece::Block(inner) => {
                    let renders = inner.iter().any(|p| match p {
                        TemplatePiece::Token(t) => t.optional() && self.tag(*t).is_some(),
                        _ => false,
                    });
                    if renders {
                        self.render(inner, out);
                    }
                }
            }
        }
    }
}

/// Expands `template` for `song`: substitutes each `%token`, filling in a
/// fallback ("Unknown Artist", disc "1", track "00", the file name for the
/// title) where the song lacks the tag, and keeps a conditional `{...}`
/// block only when the song has a value for one of the block's own tokens
/// (see [`TemplatePiece::Block`]). Blocks may nest.
pub fn expand_template(template: &str, song: &Song, ext: &str) -> String {
    let mut out = String::new();
    TemplateSong { song, ext }.render(&parse_template(template), &mut out);
    out
}

/// The song columns the organizer's templates read, in the order
/// [`organize_song_from_row`] maps them.
const ORGANIZE_SONG_COLS: &str =
    "id, path, title, artist, album, album_artist, track, disc, year, genre, disc_subtitle";

fn organize_song_from_row(row: &rusqlite::Row) -> rusqlite::Result<Song> {
    Ok(Song {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        track: row.get(6)?,
        disc: row.get(7)?,
        year: row.get(8)?,
        genre: row.get(9)?,
        disc_subtitle: row.get(10)?,
        ..Default::default()
    })
}

/// Identifies which metadata fields required by the organize template or core track identity
/// are missing or whitespace-only on the given song, in the order album, track, disc, year,
/// genre after title and artist.
///
/// Only tokens outside conditional blocks are required, so optional parts (such as
/// `{%year - }` or `{%album/}`) never hold a track back, and `%disctitle` never does.
///
/// Core track identity fields (`title`, and `artist` or `albumartist`) are always checked:
/// an audio track must have a title and an artist identity to be ready for file relocation.
/// For `%albumartist` (or core identity), if `song.album_artist` is missing, it falls back to
/// `song.artist`, matching the behavior of `expand_template`.
pub fn required_missing_tags(template: &str, song: &Song) -> Vec<String> {
    let required: Vec<TemplateToken> = parse_template(template)
        .into_iter()
        .filter_map(|p| match p {
            TemplatePiece::Token(token) => Some(token),
            _ => None,
        })
        .collect();
    let tags = TemplateSong { song, ext: "" };
    let has = |token| tags.tag(token).is_some();
    let mut missing = Vec::new();

    if !has(TemplateToken::Title) {
        missing.push("title".to_string());
    }
    // %artist alone is satisfied only by the track artist; otherwise
    // %albumartist (or core identity) falls back to it, as expand_template does.
    let artist_ok = if required.contains(&TemplateToken::Artist) {
        has(TemplateToken::Artist)
    } else {
        has(TemplateToken::AlbumArtist) || has(TemplateToken::Artist)
    };
    if !artist_ok {
        missing.push("artist".to_string());
    }

    for field in ["album", "track", "disc", "year", "genre"] {
        let lacking = required
            .iter()
            .any(|t| t.missing_field() == Some(field) && !has(*t));
        if lacking {
            missing.push(field.to_string());
        }
    }

    missing
}

/// Computes a song's target *directory* segments (sanitized, root-to-leaf-parent,
/// i.e. excluding the file name) and file name separately, without joining them
/// into a final path. Used by `compute_preview` so directory casing can be
/// canonicalized across the whole library (see `build_dir_casing_map`) before the
/// path is finalized. `build_target_path` is the simple wrapper that just joins
/// everything together as-is.
fn build_target_path_parts(
    song: &Song,
    template: &str,
    options: &OrganizeOptions,
    library_dirs: &[String],
) -> Result<(PathBuf, Vec<String>, String)> {
    let source_path_str = song
        .path
        .as_ref()
        .ok_or_else(|| anyhow!("Song has no path"))?;
    let source_path = PathBuf::from(source_path_str);

    let ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("flac");

    let root_dir: PathBuf = if let Some(ref dest) = options.destination_dir {
        PathBuf::from(dest)
    } else {
        library_dirs
            .iter()
            .map(PathBuf::from)
            .find(|dir| source_path.starts_with(dir))
            .or_else(|| source_path.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    };

    let expanded = expand_template(template, song, ext);

    let raw_parts: Vec<&str> = expanded
        .split(&['/', '\\'][..])
        .filter(|p| !p.trim().is_empty())
        .collect();

    let mut dir_parts = Vec::with_capacity(raw_parts.len().saturating_sub(1));
    let mut file_name = String::new();
    for (idx, part) in raw_parts.iter().enumerate() {
        let is_last = idx == raw_parts.len() - 1;
        let sanitized = sanitize_component(
            part,
            options.replace_spaces_with_underscores,
            options.ascii_only,
        );
        if is_last {
            file_name = if !sanitized
                .to_lowercase()
                .ends_with(&format!(".{}", ext.to_lowercase()))
            {
                format!("{}.{}", sanitized, ext)
            } else {
                sanitized
            };
        } else {
            dir_parts.push(sanitized);
        }
    }

    Ok((root_dir, dir_parts, file_name))
}

/// Compute target path for a song given a template, options, and base directory.
pub fn build_target_path(
    song: &Song,
    template: &str,
    options: &OrganizeOptions,
    library_dirs: &[String],
) -> Result<PathBuf> {
    let (root_dir, dir_parts, file_name) =
        build_target_path_parts(song, template, options, library_dirs)?;
    let mut relative_path = PathBuf::new();
    for part in &dir_parts {
        relative_path.push(part);
    }
    relative_path.push(&file_name);
    Ok(root_dir.join(relative_path))
}

/// A hierarchical (parent-path, lowercased segment) -> canonical-cased-segment map,
/// built by `build_dir_casing_map` and consumed by `apply_dir_casing_map`.
pub(crate) type DirCasingMap = HashMap<(String, String), String>;

/// Builds a casing map from a set of songs' target directory-segment sequences
/// (as produced by `build_target_path_parts`), so any song's target directory can
/// be rewritten to a consistent casing regardless of which tag(s) the *template*
/// happens to use to build folder names — artist, album, genre, or any other
/// field, in whatever order the template puts them. This deliberately doesn't
/// hardcode "artist" or "album": at each directory depth, songs are bucketed by
/// the case-insensitive path built so far (so e.g. an album is naturally scoped
/// under its artist without special-casing that relationship), and within each
/// bucket the majority-cased spelling of that segment wins (ties broken
/// alphabetically, for determinism).
///
/// Without this, two songs whose tags disagree only in case (e.g. "The War on
/// Drugs" vs "The War On Drugs", or "Lost in the Dream" vs "Lost In The Dream")
/// each compute their own differently-cased target folder, and Apply just flips
/// the real folder's on-disk casing back and forth depending on processing order
/// without ever converging — issue #295.
pub(crate) fn build_dir_casing_map(entries: &[Vec<String>]) -> DirCasingMap {
    let max_depth = entries.iter().map(|e| e.len()).max().unwrap_or(0);
    let mut map = DirCasingMap::new();
    let mut parent_keys: Vec<String> = vec![String::new(); entries.len()];

    for depth in 0..max_depth {
        let mut counts: HashMap<(String, String), HashMap<String, usize>> = HashMap::new();
        for (idx, parts) in entries.iter().enumerate() {
            if let Some(part) = parts.get(depth) {
                let key = (parent_keys[idx].clone(), part.to_lowercase());
                *counts
                    .entry(key)
                    .or_default()
                    .entry(part.clone())
                    .or_insert(0) += 1;
            }
        }

        for (key, casings) in counts {
            if let Some((name, _)) =
                casings
                    .into_iter()
                    .max_by(|(a_name, a_count), (b_name, b_count)| {
                        a_count.cmp(b_count).then_with(|| b_name.cmp(a_name))
                    })
            {
                map.insert(key, name);
            }
        }

        for (idx, parts) in entries.iter().enumerate() {
            if let Some(part) = parts.get(depth) {
                let lower = part.to_lowercase();
                let canon_lower = map
                    .get(&(parent_keys[idx].clone(), lower.clone()))
                    .map(|c| c.to_lowercase())
                    .unwrap_or(lower);
                parent_keys[idx] = format!("{}\u{0}{}", parent_keys[idx], canon_lower);
            }
        }
    }
    map
}

/// Rewrites `parts` (a song's target directory segments, root to leaf-parent) in
/// place to their canonical casing per `map`, walking depth-by-depth so each
/// level's lookup is scoped to its already-canonicalized ancestor chain. See
/// `build_dir_casing_map`.
pub(crate) fn apply_dir_casing_map(parts: &mut [String], map: &DirCasingMap) {
    let mut parent_key = String::new();
    for part in parts.iter_mut() {
        let lower = part.to_lowercase();
        if let Some(canon) = map.get(&(parent_key.clone(), lower.clone())) {
            *part = canon.clone();
        }
        parent_key = format!("{}\u{0}{}", parent_key, part.to_lowercase());
    }
}

/// The folder collision-routing paths (destination and its "Duplicates"
/// subfolder) are computed relative to: the explicit destination dir if
/// set, else whichever library root `source_path` is under, else its own
/// parent directory.
fn resolve_dest_folder(
    source_path: &Path,
    options: &OrganizeOptions,
    library_dirs: &[String],
) -> PathBuf {
    if let Some(ref dest) = options.destination_dir {
        PathBuf::from(dest)
    } else {
        library_dirs
            .iter()
            .map(PathBuf::from)
            .find(|dir| source_path.starts_with(dir))
            .or_else(|| source_path.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

/// Appends a numeric " (N)" suffix to `dup_path`'s file stem, incrementing
/// until it lands on a path that doesn't already exist on disk. If it lands
/// on `source_path` itself, the file is already at its resolved target, so
/// returns `is_unchanged = true` instead of a fresh suffix.
fn resolve_duplicate_path(dup_path: &Path, source_path: &Path) -> (PathBuf, bool) {
    let mut duplicate_counter = 1;
    let mut final_dup_path = dup_path.to_path_buf();

    while final_dup_path.exists() {
        if normalize_path_cmp(&final_dup_path, source_path) || final_dup_path == source_path {
            return (final_dup_path, true);
        }
        if let Some(ext) = dup_path.extension().map(|s| s.to_owned()) {
            if let Some(stem) = dup_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
            {
                final_dup_path = dup_path.with_file_name(format!(
                    "{} ({}).{}",
                    stem,
                    duplicate_counter,
                    ext.to_string_lossy()
                ));
            }
        }
        duplicate_counter += 1;
    }

    (final_dup_path, false)
}

/// Compute dry-run preview items for given song IDs.
pub fn compute_preview(
    db: &Database,
    song_ids: &[i64],
    template: &str,
    options: &OrganizeOptions,
) -> Result<Vec<OrganizePreviewItem>> {
    let conn = db.pool.get()?;

    let mut stmt = conn.prepare("SELECT path FROM directories")?;
    let library_dirs: Vec<String> = stmt
        .query_map([], |row| row.get(0))?
        .filter_map(|r| r.ok())
        .collect();

    let songs: Vec<Song> = if song_ids.is_empty() {
        let sql = format!(
            "SELECT {ORGANIZE_SONG_COLS}
             FROM songs WHERE path IS NOT NULL AND TRIM(path) != '' AND {local_where}",
            local_where = local_song_where("")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], organize_song_from_row)?;
        let items: Vec<Song> = rows.filter_map(|r| r.ok()).collect();
        items
    } else {
        let mut result = Vec::new();
        for chunk in song_ids.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT {ORGANIZE_SONG_COLS}
                 FROM songs WHERE id IN ({}) AND path IS NOT NULL AND TRIM(path) != '' AND {local_where}",
                placeholders,
                local_where = local_song_where("")
            );
            let mut stmt = conn.prepare(&sql)?;
            let params = rusqlite::params_from_iter(chunk.iter());
            let items: Vec<Song> = stmt
                .query_map(params, organize_song_from_row)?
                .filter_map(|r| r.ok())
                .collect();
            result.extend(items);
        }
        result
    };

    // Canonicalization basis: every eligible song's target directory segments,
    // regardless of `song_ids`, so previewing only a subset of an artist's tracks
    // still converges with the folder casing implied by the rest of that artist's
    // library. See `build_dir_casing_map`.
    let casing_basis_songs: Vec<Song> = if song_ids.is_empty() {
        songs.clone()
    } else {
        let sql = format!(
            "SELECT {ORGANIZE_SONG_COLS}
             FROM songs WHERE path IS NOT NULL AND TRIM(path) != '' AND {local_where}",
            local_where = local_song_where("")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], organize_song_from_row)?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let dir_entries: Vec<Vec<String>> = casing_basis_songs
        .iter()
        .filter_map(|s| build_target_path_parts(s, template, options, &library_dirs).ok())
        .map(|(_, dir_parts, _)| dir_parts)
        .collect();
    let dir_casing_map = build_dir_casing_map(&dir_entries);

    let mut preview_items = Vec::with_capacity(songs.len());
    let mut target_paths_map: HashMap<String, Vec<usize>> = HashMap::new();

    for song in &songs {
        let from_path = song.path.clone().unwrap_or_default();

        if from_path.trim().is_empty() {
            preview_items.push(OrganizePreviewItem {
                song_id: song.id,
                from_path: "(No source path)".to_string(),
                to_path: String::new(),
                status: OrganizePreviewStatus::Error,
                error_message: Some("Song record in database has no file path".to_string()),
                title: song.title.clone(),
                artist: song.artist.clone(),
                album: song.album.clone(),
                missing_fields: Vec::new(),
            });
            continue;
        }

        let source_exists = Path::new(&from_path).exists();

        match build_target_path_parts(song, template, options, &library_dirs) {
            Ok((root_dir, mut dir_parts, file_name)) => {
                apply_dir_casing_map(&mut dir_parts, &dir_casing_map);
                let mut relative_path = PathBuf::new();
                for part in &dir_parts {
                    relative_path.push(part);
                }
                relative_path.push(&file_name);
                let to_path = root_dir.join(relative_path).to_string_lossy().to_string();

                let missing_tags = required_missing_tags(template, song);

                let (status, err_msg) = if !source_exists {
                    (
                        OrganizePreviewStatus::Error,
                        Some(format!("File missing on disk: {}", from_path)),
                    )
                } else if from_path == to_path {
                    (OrganizePreviewStatus::Unchanged, None)
                } else if !missing_tags.is_empty() {
                    (
                        OrganizePreviewStatus::MissingTag,
                        Some(format!("Missing {}", missing_tags.join(", "))),
                    )
                } else {
                    (OrganizePreviewStatus::Ok, None)
                };

                let idx = preview_items.len();
                target_paths_map
                    .entry(to_path.clone())
                    .or_default()
                    .push(idx);

                let missing_fields = if status == OrganizePreviewStatus::MissingTag {
                    missing_tags
                } else {
                    Vec::new()
                };

                preview_items.push(OrganizePreviewItem {
                    song_id: song.id,
                    from_path,
                    to_path,
                    status,
                    error_message: err_msg,
                    title: song.title.clone(),
                    artist: song.artist.clone(),
                    album: song.album.clone(),
                    missing_fields,
                });
            }
            Err(e) => {
                preview_items.push(OrganizePreviewItem {
                    song_id: song.id,
                    from_path: from_path.clone(),
                    to_path: String::new(),
                    status: OrganizePreviewStatus::Error,
                    error_message: Some(format!("Template error: {}", e)),
                    title: song.title.clone(),
                    artist: song.artist.clone(),
                    album: song.album.clone(),
                    missing_fields: Vec::new(),
                });
            }
        }
    }

    for (_target_path, indices) in target_paths_map {
        if indices.len() > 1 {
            // Find the canonical item (prefer Unchanged, then Ok)
            let mut canonical_idx = indices[0];
            for &idx in &indices {
                if preview_items[idx].status == OrganizePreviewStatus::Unchanged {
                    canonical_idx = idx;
                    break;
                }
            }
            if preview_items[canonical_idx].status != OrganizePreviewStatus::Unchanged {
                for &idx in &indices {
                    if preview_items[idx].status == OrganizePreviewStatus::Ok {
                        canonical_idx = idx;
                        break;
                    }
                }
            }

            for &idx in &indices {
                if idx == canonical_idx {
                    continue; // Canonical item gets to keep its target, but it might still have an external collision (checked below)
                }

                if preview_items[idx].status == OrganizePreviewStatus::Error
                    || preview_items[idx].status == OrganizePreviewStatus::MissingTag
                {
                    continue;
                }

                // If these are duplicate database records pointing to the exact same physical file
                // (e.g. case-only differences on Windows or CIFS), ignore the collision for this extra record.
                if normalize_path_cmp(
                    Path::new(&preview_items[idx].from_path),
                    Path::new(&preview_items[canonical_idx].from_path),
                ) {
                    preview_items[idx].status = OrganizePreviewStatus::Unchanged;
                    preview_items[idx].to_path = preview_items[idx].from_path.clone();
                    preview_items[idx].error_message = None;
                    continue;
                }
                if let (Ok(canon_curr), Ok(canon_base)) = (
                    Path::new(&preview_items[idx].from_path).canonicalize(),
                    Path::new(&preview_items[canonical_idx].from_path).canonicalize(),
                ) {
                    if canon_curr == canon_base {
                        preview_items[idx].status = OrganizePreviewStatus::Unchanged;
                        preview_items[idx].to_path = preview_items[idx].from_path.clone();
                        preview_items[idx].error_message = None;
                        continue;
                    }
                }

                let original_target = Path::new(&preview_items[idx].to_path);
                let source_path = Path::new(&preview_items[idx].from_path);

                let dest_folder = resolve_dest_folder(source_path, options, &library_dirs);

                let rel_path = original_target
                    .strip_prefix(&dest_folder)
                    .unwrap_or(original_target);

                let mut dup_path = dest_folder.to_path_buf();
                dup_path.push("Duplicates");
                dup_path.push(rel_path);

                let (final_dup_path, is_unchanged) = resolve_duplicate_path(&dup_path, source_path);

                preview_items[idx].to_path = final_dup_path.to_string_lossy().to_string();
                if is_unchanged {
                    preview_items[idx].status = OrganizePreviewStatus::Unchanged;
                    preview_items[idx].error_message = None;
                } else {
                    preview_items[idx].status = OrganizePreviewStatus::Ok;
                    preview_items[idx].error_message = Some(format!(
                        "Routed to Duplicates (collision with {})",
                        preview_items[canonical_idx].from_path
                    ));
                }
            }
        }
    }

    // Second pass: check for external collisions (where the target path already exists on disk)
    for item in preview_items.iter_mut() {
        if item.status == OrganizePreviewStatus::Error
            || item.status == OrganizePreviewStatus::MissingTag
        {
            continue;
        }

        // If it's Unchanged, it means it already exists on disk at to_path because it IS the file at to_path.
        if item.from_path == item.to_path {
            continue;
        }

        let current_target = PathBuf::from(&item.to_path);
        let source_path = Path::new(&item.from_path);

        if current_target.exists() {
            // Check if they are actually the exact same physical file (e.g. a case-only rename on Windows or CIFS)
            if normalize_path_cmp(&current_target, source_path) {
                continue;
            }
            if let (Ok(canon_from), Ok(canon_to)) =
                (source_path.canonicalize(), current_target.canonicalize())
            {
                if canon_from == canon_to {
                    continue;
                }
            }

            let dest_folder = resolve_dest_folder(source_path, options, &library_dirs);

            let rel_path = current_target
                .strip_prefix(&dest_folder)
                .unwrap_or(&current_target);

            let mut dup_path = dest_folder.to_path_buf();
            dup_path.push("Duplicates");
            dup_path.push(rel_path);

            let (final_dup_path, is_unchanged) = resolve_duplicate_path(&dup_path, source_path);

            item.to_path = final_dup_path.to_string_lossy().to_string();
            if is_unchanged {
                item.status = OrganizePreviewStatus::Unchanged;
                item.error_message = None;
            } else {
                item.status = OrganizePreviewStatus::Ok;
                item.error_message =
                    Some("Routed to Duplicates (collision with canonical file)".to_string());
            }
        }
    }

    Ok(preview_items)
}

pub(crate) fn normalize_path_cmp(a: &Path, b: &Path) -> bool {
    let a_s = a
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase();
    let b_s = b
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase();
    a_s == b_s
}

/// Classification of a companion file's domain within the music library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanionScope {
    /// Track-specific sidecar (e.g. *.lrc, *.vtt, *.srt) tied 1:1 to an audio file stem.
    Track,
    /// Artist-level metadata/imagery (e.g. artist.jpg, artist.md, banner.jpg, logo.png, fanart.jpg).
    Artist,
    /// Album-level metadata/imagery (e.g. cover.jpg, folder.jpg, album.md, *.cue, booklet.pdf).
    Album,
    /// General accompanying non-audio file (e.g. *.nfo, *.log, *.txt).
    Other,
}

/// A planned companion file relocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionMove {
    pub src_path: PathBuf,
    pub dst_path: PathBuf,
    pub scope: CompanionScope,
}

const ARTIST_SIDE_STEMS: &[&str] = &[
    "artist",
    "banner",
    "logo",
    "clearlogo",
    "fanart",
    "backdrop",
    "background",
];
const LYRIC_EXTS: &[&str] = &["lrc", "vtt", "srt"];

/// Determines the companion scope of a file based on its filename stem and extension.
pub fn classify_companion_file(path: &Path) -> Option<CompanionScope> {
    if is_audio_file(path) {
        return None;
    }

    let file_name = path.file_name()?.to_str()?;
    let stem = path.file_stem()?.to_str()?.to_lowercase();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // 1. Lyrics / subtitle sidecars
    if LYRIC_EXTS.contains(&ext.as_str()) {
        return Some(CompanionScope::Track);
    }

    // 2. Artist sidecars
    if file_name.eq_ignore_ascii_case("artist.md") {
        return Some(CompanionScope::Artist);
    }
    if has_artwork_extension(path) && ARTIST_SIDE_STEMS.contains(&stem.as_str()) {
        return Some(CompanionScope::Artist);
    }

    // 3. Album sidecars
    if file_name.eq_ignore_ascii_case("album.md") || ext == "cue" || ext == "pdf" {
        return Some(CompanionScope::Album);
    }
    if has_artwork_extension(path) && is_album_art_stem(&stem) {
        return Some(CompanionScope::Album);
    }

    // 4. Other non-audio files (e.g. .nfo, .txt, .log)
    Some(CompanionScope::Other)
}

/// Resolves the artist directory from a destination album folder and the artist name.
pub fn resolve_destination_artist_dir(
    dst_album_dir: &Path,
    artist_name: &str,
    library_dirs: &[String],
) -> Option<PathBuf> {
    let is_lib_dir = |candidate: &Path| -> bool {
        library_dirs
            .iter()
            .any(|lib| normalize_path_cmp(Path::new(lib), candidate))
    };

    let artist_clean = artist_name.trim();
    let artist_lower = artist_clean.to_lowercase();
    let artist_sanitized = sanitize_component(artist_clean, false, false).to_lowercase();

    // Check ancestors starting from dst_album_dir
    for ancestor in dst_album_dir.ancestors() {
        if is_lib_dir(ancestor) || ancestor.parent().is_none() {
            break;
        }
        if let Some(name) = ancestor.file_name().and_then(|n| n.to_str()) {
            let name_lower = name.to_lowercase();
            if !artist_lower.is_empty()
                && (name_lower == artist_lower || name_lower == artist_sanitized)
            {
                return Some(ancestor.to_path_buf());
            }
        }
    }

    // Fallback: If dst_album_dir.parent() exists and is not a library root, use it
    if let Some(parent) = dst_album_dir.parent() {
        if !is_lib_dir(parent) && parent.parent().is_some() {
            return Some(parent.to_path_buf());
        }
    }

    None
}

fn fetch_songs_meta_for_organize(
    conn: &rusqlite::Connection,
    song_ids: &[i64],
) -> HashMap<i64, (String, String)> {
    let mut map = HashMap::new();
    if song_ids.is_empty() {
        return map;
    }
    for chunk in song_ids.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT id, COALESCE(NULLIF(album_artist, ''), artist, ''), COALESCE(album, '') FROM songs WHERE id IN ({})",
            placeholders
        );
        if let Ok(mut stmt) = conn.prepare(&sql) {
            let params_vec: Vec<&dyn rusqlite::ToSql> =
                chunk.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
            if let Ok(rows) = stmt.query_map(&params_vec[..], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            }) {
                for r in rows.flatten() {
                    map.insert(r.0, (r.1, r.2));
                }
            }
        }
    }
    map
}

fn record_companion_move(
    moves: &mut Vec<CompanionMove>,
    planned_srcs: &mut HashSet<PathBuf>,
    src: PathBuf,
    dst: PathBuf,
    scope: CompanionScope,
) {
    if planned_srcs.insert(src.clone()) {
        moves.push(CompanionMove {
            src_path: src,
            dst_path: dst,
            scope,
        });
    }
}

/// Plans companion relocations for a batch of applied song moves.
///
/// Evaluates track-level companions directly from `items`, and for source directories
/// that have no remaining audio files, routes artist-level and album-level sidecars
/// based on destination directory unambiguity.
pub fn plan_companion_relocations(
    conn: &rusqlite::Connection,
    items: &[OrganizeApplyItem],
    library_dirs: &[String],
) -> Vec<CompanionMove> {
    let mut moves = Vec::new();
    let mut planned_srcs = HashSet::new();

    let song_ids: Vec<i64> = items.iter().map(|i| i.song_id).collect();
    let meta_map = fetch_songs_meta_for_organize(conn, &song_ids);

    // 1. Plan track-level lyric sidecars for every moved audio item
    for item in items {
        if item.from_path == item.to_path {
            continue;
        }
        let src_path = Path::new(&item.from_path);
        let dst_path = Path::new(&item.to_path);
        let Some(src_parent) = src_path.parent() else {
            continue;
        };
        let Some(dst_parent) = dst_path.parent() else {
            continue;
        };
        let Some(src_stem) = src_path.file_stem().map(|s| s.to_string_lossy()) else {
            continue;
        };
        let Some(dst_stem) = dst_path.file_stem().map(|s| s.to_string_lossy()) else {
            continue;
        };

        if let Ok(entries) = fs::read_dir(src_parent) {
            for entry in entries.filter_map(|e| e.ok()) {
                let track_companion_path = entry.path();
                if track_companion_path.is_file() {
                    if let Some(ext) = track_companion_path.extension().and_then(|e| e.to_str()) {
                        let ext_lower = ext.to_lowercase();
                        if LYRIC_EXTS.contains(&ext_lower.as_str()) {
                            if let Some(stem) = track_companion_path
                                .file_stem()
                                .map(|s| s.to_string_lossy())
                            {
                                if stem.eq_ignore_ascii_case(&src_stem) {
                                    let dst_lyric =
                                        dst_parent.join(format!("{}.{}", dst_stem, ext_lower));
                                    record_companion_move(
                                        &mut moves,
                                        &mut planned_srcs,
                                        track_companion_path,
                                        dst_lyric,
                                        CompanionScope::Track,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Group items by source directory
    let mut src_dirs_map: HashMap<PathBuf, Vec<&OrganizeApplyItem>> = HashMap::new();
    for item in items {
        if item.from_path == item.to_path {
            continue;
        }
        if let Some(parent) = Path::new(&item.from_path).parent() {
            src_dirs_map
                .entry(parent.to_path_buf())
                .or_default()
                .push(item);
        }
    }

    for (src_dir, dir_items) in src_dirs_map {
        if !src_dir.exists() || !src_dir.is_dir() {
            continue;
        }

        let entries: Vec<_> = match fs::read_dir(&src_dir) {
            Ok(e) => e.filter_map(|x| x.ok()).collect(),
            Err(_) => continue,
        };

        // If any audio files still exist in the source folder, leave directory-level
        // companion files in place
        let has_audio_left = entries.iter().any(|entry| is_audio_file(&entry.path()));
        if has_audio_left {
            continue;
        }

        // Determine destination album dirs, artist dirs, and album names
        let mut distinct_album_dirs: Vec<PathBuf> = Vec::new();
        let mut distinct_artist_dirs: Vec<PathBuf> = Vec::new();
        let mut album_names: Vec<String> = Vec::new();

        for item in &dir_items {
            let dst_p = Path::new(&item.to_path);
            if let Some(dst_album) = dst_p.parent() {
                if !distinct_album_dirs
                    .iter()
                    .any(|d| normalize_path_cmp(d, dst_album))
                {
                    distinct_album_dirs.push(dst_album.to_path_buf());
                }

                let (artist_name, album_name) =
                    meta_map.get(&item.song_id).cloned().unwrap_or_default();

                if !album_name.trim().is_empty()
                    && !album_names.contains(&album_name.to_lowercase())
                {
                    album_names.push(album_name.to_lowercase());
                }

                if let Some(artist_dir) =
                    resolve_destination_artist_dir(dst_album, &artist_name, library_dirs)
                {
                    if !distinct_artist_dirs
                        .iter()
                        .any(|d| normalize_path_cmp(d, &artist_dir))
                    {
                        distinct_artist_dirs.push(artist_dir);
                    }
                }
            }
        }

        for entry in entries {
            let companion_path = entry.path();
            if !companion_path.is_file()
                || is_audio_file(&companion_path)
                || planned_srcs.contains(&companion_path)
            {
                continue;
            }

            let Some(scope) = classify_companion_file(&companion_path) else {
                continue;
            };
            let Some(file_name) = companion_path.file_name() else {
                continue;
            };

            match scope {
                CompanionScope::Track => {
                    // Handled in step 1; unattached lyric files in multi-track/multi-album
                    // directories remain in place
                }
                CompanionScope::Artist => {
                    if distinct_artist_dirs.len() == 1 {
                        let target_artist = &distinct_artist_dirs[0];
                        if !normalize_path_cmp(&src_dir, target_artist) {
                            let dst_file = target_artist.join(file_name);
                            record_companion_move(
                                &mut moves,
                                &mut planned_srcs,
                                companion_path,
                                dst_file,
                                CompanionScope::Artist,
                            );
                        }
                    }
                }
                CompanionScope::Album | CompanionScope::Other => {
                    let stem = companion_path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_lowercase())
                        .unwrap_or_default();

                    // If image matches a specific album title among the destination albums
                    let matched_album_idx = album_names.iter().position(|a| *a == stem);

                    if let Some(idx) = matched_album_idx {
                        let target_album_name = &album_names[idx];
                        if let Some(target_dir) = dir_items.iter().find_map(|item| {
                            let (_artist, album) = meta_map.get(&item.song_id)?;
                            if album.to_lowercase() == *target_album_name {
                                Path::new(&item.to_path).parent().map(Path::to_path_buf)
                            } else {
                                None
                            }
                        }) {
                            if !normalize_path_cmp(&src_dir, &target_dir) {
                                let dst_file = target_dir.join(file_name);
                                record_companion_move(
                                    &mut moves,
                                    &mut planned_srcs,
                                    companion_path,
                                    dst_file,
                                    CompanionScope::Album,
                                );
                            }
                            continue;
                        }
                    }

                    // Otherwise, route only if destination album is unambiguous
                    if distinct_album_dirs.len() == 1 {
                        let target_album = &distinct_album_dirs[0];
                        if !normalize_path_cmp(&src_dir, target_album) {
                            let dst_file = target_album.join(file_name);
                            record_companion_move(
                                &mut moves,
                                &mut planned_srcs,
                                companion_path,
                                dst_file,
                                scope,
                            );
                        }
                    }
                }
            }
        }
    }

    moves
}

/// Executes planned companion file moves, updating SQLite cover art paths where appropriate.
pub fn execute_companion_moves(
    conn: &rusqlite::Connection,
    moves: &[CompanionMove],
    self_writes: Option<&crate::collection::SelfWriteTracker>,
) -> Vec<FileFailure> {
    let mut errors = Vec::new();

    for companion_move in moves {
        if normalize_path_cmp(&companion_move.src_path, &companion_move.dst_path) {
            continue;
        }

        if let Some(parent) = companion_move.dst_path.parent() {
            if let Err(e) = create_dir_all_case_correct(parent) {
                errors.push(FileFailure::of_io(
                    companion_move.src_path.to_string_lossy(),
                    FileFailureReason::FolderNotCreated,
                    &e,
                ));
                continue;
            }
        }

        if companion_move.dst_path.exists() {
            // Do not overwrite existing files
            continue;
        }

        if let Some(tracker) = self_writes {
            tracker.mark_written([
                companion_move.src_path.clone(),
                companion_move.dst_path.clone(),
            ]);
        }

        // Try direct filesystem rename; fall back to copy-and-remove for cross-volume / cross-mount relocations
        let move_res =
            fs::rename(&companion_move.src_path, &companion_move.dst_path).or_else(|_| {
                fs::copy(&companion_move.src_path, &companion_move.dst_path)
                    .and_then(|_| fs::remove_file(&companion_move.src_path))
            });

        match move_res {
            Ok(_) => {
                if companion_move.scope == CompanionScope::Album {
                    // Folder-level cover art is stored as an absolute
                    // path in art_automatic (see scan_folder_art()) —
                    // update it so moved albums keep their cover art.
                    let _ = conn.execute(
                        "UPDATE songs SET art_automatic = ?1 WHERE art_automatic = ?2",
                        params![
                            companion_move.dst_path.to_string_lossy().to_string(),
                            companion_move.src_path.to_string_lossy().to_string()
                        ],
                    );
                }
            }
            Err(e) => {
                errors.push(FileFailure::of_io(
                    companion_move.src_path.to_string_lossy(),
                    FileFailureReason::Other,
                    &e,
                ));
            }
        }
    }

    errors
}

/// Relocates companion files matching moved songs according to their scope and unambiguity.
pub fn relocate_companion_files(
    conn: &rusqlite::Connection,
    items: &[OrganizeApplyItem],
    library_dirs: &[String],
    self_writes: Option<&crate::collection::SelfWriteTracker>,
) -> Vec<FileFailure> {
    let moves = plan_companion_relocations(conn, items, library_dirs);
    execute_companion_moves(conn, &moves, self_writes)
}

/// Looks for a directory entry in `dir` whose name matches `name` case-insensitively
/// and returns its actual on-disk name (which may differ in case from `name`).
fn find_case_insensitive_entry(dir: &Path, name: &OsStr) -> io::Result<Option<std::ffi::OsString>> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let target = name.to_string_lossy().to_lowercase();
    for entry in fs::read_dir(dir)? {
        let entry_name = entry?.file_name();
        if entry_name.to_string_lossy().to_lowercase() == target {
            return Ok(Some(entry_name));
        }
    }
    Ok(None)
}

/// Renames `old_name` to `new_name` within `parent` via a temporary intermediate name.
/// A direct `fs::rename` between two names that differ only by case is often treated by
/// Windows (and other case-insensitive-but-case-preserving filesystems) as a same-file
/// no-op that returns `Ok` without actually updating the stored casing. Hopping through a
/// distinct temporary name forces the filesystem to register the change.
fn rename_fixing_case(parent: &Path, old_name: &OsStr, new_name: &OsStr) -> io::Result<()> {
    if old_name == new_name {
        return Ok(());
    }
    let old_path = parent.join(old_name);
    let new_path = parent.join(new_name);
    let tmp_path = parent.join(format!(".luminous-case-tmp-{}", std::process::id()));
    fs::rename(&old_path, &tmp_path)?;
    match fs::rename(&tmp_path, &new_path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::rename(&tmp_path, &old_path);
            Err(e)
        }
    }
}

/// Creates all ancestor directories of `dir`, fixing the on-disk casing of any directory
/// that already exists (case-insensitively) under a different case than requested.
/// `fs::create_dir_all` alone treats a case-insensitive match as "already exists" and
/// silently leaves its casing untouched, which is how case-only album/artist folder
/// renames go missing on Windows (see issue #295).
fn create_dir_all_case_correct(dir: &Path) -> io::Result<()> {
    let mut current = PathBuf::new();
    for component in dir.components() {
        match component {
            Component::Normal(name) => {
                // Deliberately resolve the actual on-disk entry name via a directory
                // listing rather than `Path::is_dir()`/`exists()`: those succeed via a
                // case-insensitive lookup on NTFS even when the stored casing differs,
                // which would make this function silently skip the very fix it exists
                // to perform.
                match find_case_insensitive_entry(&current, name)? {
                    Some(actual_name) if actual_name.as_os_str() == name => {}
                    Some(actual_name) => rename_fixing_case(&current, &actual_name, name)?,
                    None => fs::create_dir(current.join(name))?,
                }
                current.push(name);
            }
            _ => current.push(component),
        }
    }
    Ok(())
}

/// Verifies that every path component of `path` matches the on-disk entry name exactly
/// (including case), by walking the directory listing rather than trusting `exists()`,
/// which succeeds on case-insensitive filesystems even when the case is wrong.
fn verify_case_on_disk(path: &Path) -> io::Result<bool> {
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => {
                if !current.is_dir() {
                    return Ok(false);
                }
                let matches = fs::read_dir(&current)?
                    .filter_map(|e| e.ok())
                    .any(|e| e.file_name() == name);
                if !matches {
                    return Ok(false);
                }
                current.push(name);
            }
            _ => current.push(component),
        }
    }
    Ok(true)
}

/// Execute batch file relocation and SQLite path updates.
pub fn execute_apply(
    db: &Database,
    watcher_paused: &Arc<AtomicU32>,
    self_writes: &Arc<crate::collection::SelfWriteTracker>,
    items: &[OrganizeApplyItem],
    clean_empty_dirs: bool,
    move_extra_files: bool,
    cover_manager: Option<&CoverManager>,
) -> Result<OrganizeResult> {
    let _watcher_pause_guard =
        crate::collection::WatcherPauseGuard::new(Arc::clone(watcher_paused));

    // See tageditor's save_song_tags — close the timing race the coarse guard
    // above can't (#514) by tracking both halves of every move: the source
    // path (about to disappear) and the destination path (about to appear).
    self_writes.mark_written(
        items
            .iter()
            .flat_map(|item| [PathBuf::from(&item.from_path), PathBuf::from(&item.to_path)]),
    );

    let mut moved_count = 0;
    let mut skipped_count = 0;
    let mut errors = Vec::new();
    let mut source_parents_to_clean: HashSet<PathBuf> = HashSet::new();
    let mut moved_items: Vec<(i64, String)> = Vec::new();

    let mut conn = db.pool.get()?;
    let tx = conn.transaction()?;

    for item in items {
        if item.from_path == item.to_path {
            skipped_count += 1;
            continue;
        }

        let src = Path::new(&item.from_path);
        let dst = Path::new(&item.to_path);

        if let Some(src_parent) = src.parent() {
            source_parents_to_clean.insert(src_parent.to_path_buf());
        }

        if let Some(dst_parent) = dst.parent() {
            if let Err(e) = create_dir_all_case_correct(dst_parent) {
                errors.push(FileFailure::of_io(
                    &item.from_path,
                    FileFailureReason::FolderNotCreated,
                    &e,
                ));
                skipped_count += 1;
                continue;
            }
        }

        // Fixing an ancestor directory's casing above renames that directory in place,
        // which carries its contents with it (this can also happen from an earlier item
        // in this same batch that shares the ancestor). When that ancestor was the only
        // difference between `src` and `dst`, the file is no longer at the literal `src`
        // path but instead sitting under the now-corrected ancestor with its old filename.
        let relocated_src = dst
            .parent()
            .and_then(|p| src.file_name().map(|name| p.join(name)));
        let effective_src = match (src.exists(), &relocated_src) {
            (true, _) => src,
            (false, Some(candidate)) if candidate.exists() => candidate.as_path(),
            _ => src,
        };

        if !effective_src.exists() {
            errors.push(FileFailure::new(
                &item.from_path,
                FileFailureReason::FileMissing,
                "Source file missing",
            ));
            skipped_count += 1;
            continue;
        }

        let move_res = fs::rename(effective_src, dst)
            .or_else(|_| fs::copy(effective_src, dst).and_then(|_| fs::remove_file(effective_src)));

        let move_res = move_res.and_then(|_| match verify_case_on_disk(dst) {
            Ok(true) => Ok(()),
            Ok(false) => Err(io::Error::other(
                "move reported success but on-disk casing does not match the target path",
            )),
            Err(e) => Err(e),
        });

        match move_res {
            Ok(_) => {
                // Clear any existing row that has this exact path to avoid UNIQUE constraint failure.
                // This can happen if the target path was previously scanned into the DB, but the file
                // was overwritten or replaced by this organize operation. Its playlist
                // items now mean the file this song moves into, so repoint them first;
                // otherwise they'd be orphaned next to a live song at the same path.
                let _ = tx.execute(
                    "UPDATE playlist_items SET song_id = ?2
                     WHERE song_id IN (SELECT id FROM songs WHERE path = ?1 AND id != ?2)",
                    params![item.to_path, item.song_id],
                );
                let _ = tx.execute(
                    "DELETE FROM songs WHERE path = ?1 AND id != ?2",
                    params![item.to_path, item.song_id],
                );

                if let Err(e) = tx.execute(
                    "UPDATE songs SET path = ?1 WHERE id = ?2",
                    params![item.to_path, item.song_id],
                ) {
                    errors.push(FileFailure::new(
                        &item.to_path,
                        FileFailureReason::LibraryNotUpdated,
                        e,
                    ));
                } else {
                    moved_count += 1;
                    moved_items.push((item.song_id, item.to_path.clone()));
                }
            }
            Err(e) => {
                errors.push(FileFailure::of_io(
                    &item.from_path,
                    FileFailureReason::Other,
                    &e,
                ));
                skipped_count += 1;
            }
        }
    }

    if let Err(e) = tx.commit() {
        // Every file that moved is now somewhere the library doesn't know.
        errors.extend(
            moved_items
                .iter()
                .map(|(_, path)| FileFailure::new(path, FileFailureReason::LibraryNotUpdated, &e)),
        );
    }

    if move_extra_files {
        let successful_ids: HashSet<i64> = moved_items.iter().map(|(id, _)| *id).collect();
        let successful_items: Vec<OrganizeApplyItem> = items
            .iter()
            .filter(|i| successful_ids.contains(&i.song_id))
            .cloned()
            .collect();

        let library_dirs: Vec<String> = {
            let mut stmt = conn.prepare("SELECT path FROM directories")?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            rows.filter_map(|r| r.ok()).collect()
        };

        let companion_errors = relocate_companion_files(
            &conn,
            &successful_items,
            &library_dirs,
            Some(self_writes.as_ref()),
        );
        errors.extend(companion_errors);
    }

    if clean_empty_dirs {
        for parent in source_parents_to_clean {
            let _ = remove_empty_dirs_recursive(&parent);
        }
    }

    // Post-relocation cover art refresh for moved tracks
    for (song_id, to_path_str) in moved_items {
        let to_path = Path::new(&to_path_str);
        let mut new_art_auto: Option<String> = None;

        if let Some(folder_art_path) = CoverManager::scan_folder_art_static(to_path) {
            new_art_auto = Some(folder_art_path.to_string_lossy().to_string());
        } else if let Some(cm) = cover_manager {
            if let Ok((artist, album, art_embedded)) = conn.query_row(
                "SELECT COALESCE(NULLIF(album_artist, ''), artist, ''), album, art_embedded FROM songs WHERE id = ?1",
                params![song_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        row.get::<_, bool>(2)?,
                    ))
                },
            ) {
                if art_embedded {
                    if let Ok(Some(cached_fn)) = cm.extract_embedded_art(to_path, &artist, &album) {
                        new_art_auto = Some(cached_fn);
                    }
                }
            }
        }

        if let Some(art_path) = new_art_auto {
            let _ = conn.execute(
                "UPDATE songs SET art_automatic = ?1, art_unset = 0 WHERE id = ?2",
                params![art_path, song_id],
            );
        } else {
            // Check if existing art_automatic points to an unaccessible/non-existent old path,
            // or an external folder art path that does not reside in the song's current directory.
            let current_art: Option<String> = conn
                .query_row(
                    "SELECT art_automatic FROM songs WHERE id = ?1",
                    params![song_id],
                    |row| row.get(0),
                )
                .unwrap_or(None);

            if let Some(ref art) = current_art {
                let art_p = Path::new(art);
                let is_folder_art_path =
                    art_p.is_absolute() || art.contains('/') || art.contains('\\');
                let in_song_dir = to_path
                    .parent()
                    .and_then(|p| art_p.parent().map(|ap| normalize_path_cmp(p, ap)))
                    .unwrap_or(false);

                if is_folder_art_path && (!art_p.exists() || !in_song_dir) {
                    let _ = conn.execute(
                        "UPDATE songs SET art_automatic = NULL WHERE id = ?1",
                        params![song_id],
                    );
                }
            }
        }
    }

    Ok(OrganizeResult {
        moved_count,
        skipped_count,
        errors,
    })
}

/// Clears the readonly bit so a stray junk/leftover file can be deleted.
/// `Permissions::set_readonly(false)` ORs in `0o222` on Unix, which grants
/// write access to *everyone*, not just the owner — grant owner-write only
/// instead to avoid briefly making the file world-writable.
#[cfg(unix)]
fn clear_readonly(perms: &mut fs::Permissions) {
    use std::os::unix::fs::PermissionsExt;
    perms.set_mode(perms.mode() | 0o200);
}

#[cfg(not(unix))]
fn clear_readonly(perms: &mut fs::Permissions) {
    perms.set_readonly(false);
}

fn force_remove_file(path: &Path) -> std::io::Result<()> {
    if let Ok(metadata) = fs::metadata(path) {
        let mut perms = metadata.permissions();
        if perms.readonly() {
            clear_readonly(&mut perms);
            let _ = fs::set_permissions(path, perms);
        }
    }
    fs::remove_file(path)
}

fn force_remove_dir(path: &Path) -> std::io::Result<()> {
    if let Ok(metadata) = fs::metadata(path) {
        let mut perms = metadata.permissions();
        if perms.readonly() {
            clear_readonly(&mut perms);
            let _ = fs::set_permissions(path, perms);
        }
    }
    fs::remove_dir(path)
}

fn clean_if_effectively_empty(dir: &Path) -> std::io::Result<bool> {
    let mut junk_files = Vec::new();

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            return Ok(false); // contains a subdirectory, not empty
        }

        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            let lower = name.to_lowercase();
            let is_junk = lower == ".ds_store"
                || lower == "._.ds_store"
                || lower == "desktop.ini"
                || lower == "thumbs.db"
                || lower == "ehthumbs.db"
                || name.starts_with("._"); // AppleDouble resource forks

            if is_junk {
                junk_files.push(path);
            } else {
                return Ok(false); // Found a real file
            }
        } else {
            return Ok(false); // Unparseable file name
        }
    }

    for junk in junk_files {
        let _ = force_remove_file(&junk);
    }

    Ok(true)
}

/// Removes `dir` if empty, then walks upward removing each newly-emptied
/// ancestor in turn. Returns how many directories were actually removed.
pub(crate) fn remove_empty_dirs_recursive(dir: &Path) -> std::io::Result<usize> {
    if !dir.exists() || !dir.is_dir() {
        return Ok(0);
    }

    if clean_if_effectively_empty(dir).unwrap_or(false) {
        force_remove_dir(dir)?;
        let mut removed = 1;
        if let Some(parent) = dir.parent() {
            removed += remove_empty_dirs_recursive(parent).unwrap_or(0);
        }
        return Ok(removed);
    }

    Ok(0)
}

/// Removes every empty subdirectory under `root` (never the root itself),
/// deepest first, so a folder left empty only after its own empty children
/// are removed still gets cleaned up in the same pass. Used by "Clean Up" to
/// sweep the whole watched library, not just folders tied to a song that was
/// just pruned from the database.
pub(crate) fn remove_empty_dirs_under_root(root: &Path) -> usize {
    if !root.is_dir() {
        return 0;
    }

    let mut removed = 0;
    for entry in walkdir::WalkDir::new(root)
        .min_depth(1)
        .contents_first(true)
        .follow_links(true)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        // Cloud-synced folders (e.g. OneDrive Files On-Demand placeholders)
        // carry a reparse-point attribute, so `entry.file_type()` (which
        // doesn't follow reparse points) reports them as something other
        // than a plain directory even though they are one. Check the
        // resolved path instead so these aren't silently skipped.
        if !entry.path().is_dir() {
            continue;
        }
        let dir = entry.path();
        if clean_if_effectively_empty(dir).unwrap_or(false) && force_remove_dir(dir).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Load the persisted organizer configuration from the `app_state` KV table.
pub fn get_organize_config(db: &Database) -> Result<OrganizeConfig> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT value FROM app_state WHERE key = 'organize_config'")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let val: String = row.get(0)?;
        if let Ok(cfg) = serde_json::from_str(&val) {
            return Ok(cfg);
        }
    }
    Ok(OrganizeConfig::default())
}

/// Persist the organizer configuration into the `app_state` KV table.
///
/// Returns true when this save turned auto-organization on (it was off before). The
/// caller then owes the library a catch-up via [`auto_organize_library`]: the per-song
/// hooks only ever see songs that change after the setting is on (#1689).
pub fn set_organize_config(db: &Database, config: &OrganizeConfig) -> Result<bool> {
    let was_on = get_organize_config(db)?.auto_organize;
    let conn = db.pool.get()?;
    let val = serde_json::to_string(config)?;
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('organize_config', ?1)",
        params![val],
    )?;
    Ok(config.auto_organize && !was_on)
}

/// Automatically organize specific songs in the background if auto-organization is enabled.
///
/// Safety guardrails:
/// - Only applies moves when preview status is `Ok` and source differs from destination.
/// - Songs with `MissingTag` (missing title or artist) are never moved into generic Unknown folders.
/// - Collisions / duplicates are counted and skipped from moving, reported in `AutoOrganizeResult`.
pub fn auto_organize_song_ids(
    db: &Database,
    watcher_paused: &Arc<AtomicU32>,
    self_writes: &Arc<crate::collection::SelfWriteTracker>,
    cover_manager: Option<&CoverManager>,
    song_ids: &[i64],
) -> Result<AutoOrganizeResult> {
    if song_ids.is_empty() {
        return Ok(AutoOrganizeResult::default());
    }
    auto_organize(db, watcher_paused, self_writes, cover_manager, song_ids)
}

/// Auto-organizes every local song in the library, with the same guardrails as
/// [`auto_organize_song_ids`]: the set the Organize view lists as ready to move.
/// A no-op when auto-organization is off or another catch-up is already running.
pub fn auto_organize_library(
    db: &Database,
    watcher_paused: &Arc<AtomicU32>,
    self_writes: &Arc<crate::collection::SelfWriteTracker>,
    cover_manager: Option<&CoverManager>,
) -> Result<AutoOrganizeResult> {
    let Some(_guard) = CatchUpGuard::acquire() else {
        // The catch-up already running re-checks the setting between batches.
        return Ok(AutoOrganizeResult::default());
    };
    // `compute_preview` reads an empty id list as "the whole local library".
    auto_organize(db, watcher_paused, self_writes, cover_manager, &[])
}

fn auto_organize(
    db: &Database,
    watcher_paused: &Arc<AtomicU32>,
    self_writes: &Arc<crate::collection::SelfWriteTracker>,
    cover_manager: Option<&CoverManager>,
    song_ids: &[i64],
) -> Result<AutoOrganizeResult> {
    let config = get_organize_config(db)?;
    if !config.auto_organize {
        return Ok(AutoOrganizeResult::default());
    }

    let destination_dir = if config.destination_mode == "custom"
        && !config.custom_destination_dir.trim().is_empty()
    {
        Some(config.custom_destination_dir.clone())
    } else {
        None
    };

    let options = OrganizeOptions {
        destination_dir,
        replace_spaces_with_underscores: config.replace_spaces,
        ascii_only: config.ascii_only,
        clean_empty_dirs: config.clean_empty_dirs,
        move_extra_files: config.move_extra_files,
    };

    let preview = compute_preview(db, song_ids, &config.template, &options)?;

    let mut duplicates_count = 0;
    let mut items_to_apply = Vec::new();

    for item in preview {
        if item.status == OrganizePreviewStatus::Collision
            || item
                .error_message
                .as_deref()
                .is_some_and(|msg| msg.contains("Routed to Duplicates"))
        {
            duplicates_count += 1;
        }

        if item.status == OrganizePreviewStatus::Ok && item.from_path != item.to_path {
            items_to_apply.push(OrganizeApplyItem {
                song_id: item.song_id,
                from_path: item.from_path,
                to_path: item.to_path,
            });
        }
    }

    let mut result = AutoOrganizeResult {
        moved_count: 0,
        duplicates_count,
        errors: vec![],
    };

    // Moves go in batches, re-reading the setting before each one, so turning
    // auto-organization off stops a long library catch-up within a batch (#1689).
    for (i, batch) in items_to_apply.chunks(AUTO_ORGANIZE_BATCH).enumerate() {
        if i > 0 && !get_organize_config(db)?.auto_organize {
            break;
        }
        let apply_res = execute_apply(
            db,
            watcher_paused,
            self_writes,
            batch,
            config.clean_empty_dirs,
            config.move_extra_files,
            cover_manager,
        )?;
        result.moved_count += apply_res.moved_count;
        result.errors.extend(apply_res.errors);
    }

    Ok(result)
}

/// How many moves auto-organize applies between checks that the setting is still on.
const AUTO_ORGANIZE_BATCH: usize = 25;

/// Set while a whole-library catch-up runs, so toggling the setting off and on
/// again can't start a second one over the same files.
static LIBRARY_CATCH_UP_RUNNING: AtomicBool = AtomicBool::new(false);

struct CatchUpGuard;

impl CatchUpGuard {
    fn acquire() -> Option<Self> {
        LIBRARY_CATCH_UP_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| CatchUpGuard)
    }
}

impl Drop for CatchUpGuard {
    fn drop(&mut self) {
        LIBRARY_CATCH_UP_RUNNING.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_audio_file_matches_collection_scanner() {
        // Regression test: organizer used to keep its own AUDIO_EXTENSIONS list, which drifted
        // from collection.rs's list — a file the scanner indexed could then be silently skipped
        // by the organizer. Both now share crate::collection::is_audio_file.
        for ext in crate::collection::AUDIO_EXTENSIONS {
            let filename = format!("song.{ext}");
            assert!(
                is_audio_file(Path::new(&filename)),
                "organizer should recognize .{ext}"
            );
        }
    }

    #[test]
    fn test_template_expansion_default_pattern() {
        let song = Song {
            id: 1,
            title: Some("Tokyo".to_string()),
            artist: Some("Imagine Dragons".to_string()),
            album: Some("Night Visions".to_string()),
            album_artist: Some("Imagine Dragons".to_string()),
            disc: Some(2),
            track: Some(11),
            ..Default::default()
        };

        let template = "%albumartist/%album/%disc-%track %title";
        let expanded = expand_template(template, &song, "flac");
        assert_eq!(expanded, "Imagine Dragons/Night Visions/2-11 Tokyo");
    }

    #[test]
    fn test_template_expansion_artist_uses_primary_artist() {
        let song = Song {
            id: 1,
            title: Some("Tokyo".to_string()),
            artist: Some("Artist A; Artist B".to_string()),
            album_artist: Some("Album Artist A; Album Artist B".to_string()),
            ..Default::default()
        };

        // %artist/%albumartist have no way to represent a full multi-value
        // list in a single path segment, so they fall back to the
        // first-listed ("primary") value, same convention as %genre.
        assert_eq!(
            expand_template("%albumartist/%artist/%title", &song, "flac"),
            "Album Artist A/Artist A/Tokyo"
        );
    }

    #[test]
    fn test_template_expansion_album_artist_falls_back_to_primary_artist() {
        let song = Song {
            id: 1,
            title: Some("Tokyo".to_string()),
            artist: Some("Artist A; Artist B".to_string()),
            album_artist: None,
            ..Default::default()
        };

        // With no album artist tagged, %albumartist falls back to the
        // primary (first-listed) artist rather than the raw multi-value
        // artist string.
        assert_eq!(
            expand_template("%albumartist/%title", &song, "flac"),
            "Artist A/Tokyo"
        );
    }

    #[test]
    fn test_template_expansion_genre_uses_primary_genre() {
        let song = Song {
            id: 1,
            title: Some("Tokyo".to_string()),
            artist: Some("Artist".to_string()),
            genre: Some("Rock; Jazz Fusion; Live".to_string()),
            ..Default::default()
        };

        // %genre has no way to represent a full multi-genre list in a
        // single path segment, so it falls back to the first-listed
        // ("primary") genre.
        assert_eq!(
            expand_template("%genre/%title", &song, "flac"),
            "Rock/Tokyo"
        );
    }

    #[test]
    fn test_template_expansion_genre_missing_falls_back_to_unknown() {
        let song = Song {
            id: 1,
            title: Some("Tokyo".to_string()),
            genre: None,
            ..Default::default()
        };

        assert_eq!(
            expand_template("%genre/%title", &song, "flac"),
            "Unknown Genre/Tokyo"
        );
    }

    #[test]
    fn test_template_expansion_conditional_disc() {
        let song_with_disc = Song {
            id: 1,
            title: Some("Track 1".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            disc: Some(2),
            track: Some(1),
            ..Default::default()
        };

        let song_no_disc = Song {
            id: 2,
            title: Some("Track 1".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            disc: None,
            track: Some(1),
            ..Default::default()
        };

        let template = "%albumartist/%album/{Disc %disc/}%track %title";
        assert_eq!(
            expand_template(template, &song_with_disc, "flac"),
            "Artist/Album/Disc 2/01 Track 1"
        );
        assert_eq!(
            expand_template(template, &song_no_disc, "flac"),
            "Artist/Album/01 Track 1"
        );
    }

    /// A nested `{ - %disctitle}` drops only its own suffix when a disc has
    /// no subtitle, and the outer disc folder vanishes without a disc (#1940).
    #[test]
    fn test_template_expansion_nested_disc_subtitle() {
        let song = |disc: Option<i32>, subtitle: Option<&str>| Song {
            title: Some("Song".into()),
            album_artist: Some("Artist".into()),
            album: Some("Box".into()),
            track: Some(3),
            disc,
            disc_subtitle: subtitle.map(String::from),
            ..Default::default()
        };
        let template = "%albumartist/%album/{Disc %disc{ - %disctitle}/}%track %title";

        assert_eq!(
            expand_template(template, &song(Some(2), Some("Live: Marquee")), "flac"),
            "Artist/Box/Disc 2 - Live_ Marquee/03 Song"
        );
        assert_eq!(
            expand_template(template, &song(Some(2), Some("   ")), "flac"),
            "Artist/Box/Disc 2/03 Song"
        );
        assert_eq!(
            expand_template(template, &song(None, None), "flac"),
            "Artist/Box/03 Song"
        );
        // %discsubtitle is an alias, and neither prefix-matches as %disc.
        assert_eq!(
            expand_template(
                "{%discsubtitle}|%disctitle|%disc",
                &song(Some(1), Some("A")),
                "flac"
            ),
            "A|A|1"
        );
    }

    #[test]
    fn test_template_parser_keeps_unbalanced_braces_and_unknown_tokens_literal() {
        let song = Song {
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            year: Some(1999),
            ..Default::default()
        };
        assert_eq!(
            expand_template("{%year /%title", &song, "mp3"),
            "{1999 /Song"
        );
        assert_eq!(
            expand_template("%title}%bogus", &song, "mp3"),
            "Song}%bogus"
        );
        assert_eq!(
            expand_template("%title.%extension", &song, "mp3"),
            "Song.mp3"
        );
    }

    #[test]
    fn test_required_missing_tags_never_requires_disc_subtitle() {
        let song = Song {
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            disc: Some(1),
            ..Default::default()
        };
        assert!(required_missing_tags("%artist/Disc %disc - %disctitle/%title", &song).is_empty());
    }

    #[test]
    fn test_template_expansion_optional_album() {
        let song_with_album = Song {
            id: 1,
            title: Some("Single Track".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Greatest Hits".to_string()),
            track: Some(1),
            ..Default::default()
        };

        let song_no_album = Song {
            id: 2,
            title: Some("Single Track".to_string()),
            artist: Some("Artist".to_string()),
            album: None,
            track: Some(1),
            ..Default::default()
        };

        let template = "%albumartist/{%album/}{%disc-}%track %title";
        assert_eq!(
            expand_template(template, &song_with_album, "flac"),
            "Artist/Greatest Hits/01 Single Track"
        );
        assert_eq!(
            expand_template(template, &song_no_album, "flac"),
            "Artist/01 Single Track"
        );
    }

    #[test]
    fn test_template_expansion_optional_track() {
        let song_with_track = Song {
            id: 1,
            title: Some("Single Track".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            year: Some(1997),
            disc: Some(1),
            track: Some(3),
            ..Default::default()
        };

        let song_no_track = Song {
            id: 2,
            title: Some("Single Track".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            year: Some(1997),
            disc: Some(1),
            track: None,
            ..Default::default()
        };

        // Default preset pattern: {%track }
        let template_default = "%albumartist/{%album/}{%disc-}{%track }%title";
        assert_eq!(
            expand_template(template_default, &song_with_track, "flac"),
            "Artist/Album/1-03 Single Track"
        );
        assert_eq!(
            expand_template(template_default, &song_no_track, "flac"),
            "Artist/Album/1-Single Track"
        );

        // Alternative preset pattern: {%track-}
        let template_alt = "%artist/%album (%year)/{CD %disc/}{%track-}%artist-%title";
        assert_eq!(
            expand_template(template_alt, &song_with_track, "flac"),
            "Artist/Album (1997)/CD 1/03-Artist-Single Track"
        );
        assert_eq!(
            expand_template(template_alt, &song_no_track, "flac"),
            "Artist/Album (1997)/CD 1/Artist-Single Track"
        );

        // Dot-separated track pattern: {%track. }
        let template_dot = "%albumartist/%album/{%track. }%title";
        assert_eq!(
            expand_template(template_dot, &song_with_track, "flac"),
            "Artist/Album/03. Single Track"
        );
        assert_eq!(
            expand_template(template_dot, &song_no_track, "flac"),
            "Artist/Album/Single Track"
        );

        // 3-digit and raw unpadded alternatives with hyphens
        let template_track3 = "{%track3-}%title";
        assert_eq!(
            expand_template(template_track3, &song_with_track, "flac"),
            "003-Single Track"
        );
        assert_eq!(
            expand_template(template_track3, &song_no_track, "flac"),
            "Single Track"
        );

        let template_raw = "{%rawtrack-}%title";
        assert_eq!(
            expand_template(template_raw, &song_with_track, "flac"),
            "3-Single Track"
        );
        assert_eq!(
            expand_template(template_raw, &song_no_track, "flac"),
            "Single Track"
        );
    }

    #[test]
    fn test_required_missing_tags_default_template_complete_tags() {
        let song = Song {
            title: Some("Paranoid Android".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            year: Some(1997),
            track: Some(2),
            ..Default::default()
        };
        let missing = required_missing_tags(DEFAULT_ORGANIZE_TEMPLATE, &song);
        assert!(
            missing.is_empty(),
            "Complete song must have no missing tags: {:?}",
            missing
        );
    }

    #[test]
    fn test_required_missing_tags_whitespace_treated_as_missing() {
        let song = Song {
            title: Some("   ".to_string()),
            artist: Some("\t\n".to_string()),
            album: Some("OK Computer".to_string()),
            ..Default::default()
        };
        let missing = required_missing_tags(DEFAULT_ORGANIZE_TEMPLATE, &song);
        assert_eq!(missing, vec!["title".to_string(), "artist".to_string()]);
    }

    #[test]
    fn test_required_missing_tags_album_artist_fallback() {
        // Song has artist but no album_artist: %albumartist falls back to artist, so not missing
        let song = Song {
            title: Some("Karma Police".to_string()),
            artist: Some("Radiohead".to_string()),
            album_artist: None,
            ..Default::default()
        };
        let missing = required_missing_tags(DEFAULT_ORGANIZE_TEMPLATE, &song);
        assert!(
            missing.is_empty(),
            "Fallback to artist should satisfy %albumartist"
        );

        // Song has album_artist but no artist: %albumartist is satisfied
        let song_album_artist_only = Song {
            title: Some("Karma Police".to_string()),
            artist: None,
            album_artist: Some("Radiohead".to_string()),
            ..Default::default()
        };
        let missing2 = required_missing_tags(DEFAULT_ORGANIZE_TEMPLATE, &song_album_artist_only);
        assert!(
            missing2.is_empty(),
            "album_artist should satisfy %albumartist"
        );

        // Song has neither artist nor album_artist: artist is missing
        let song_neither = Song {
            title: Some("Karma Police".to_string()),
            artist: None,
            album_artist: None,
            ..Default::default()
        };
        let missing3 = required_missing_tags(DEFAULT_ORGANIZE_TEMPLATE, &song_neither);
        assert_eq!(missing3, vec!["artist".to_string()]);
    }

    #[test]
    fn test_required_missing_tags_strips_conditional_blocks() {
        // DEFAULT_ORGANIZE_TEMPLATE contains {%year - }{%album/}{%disc-}{%track }
        // All of those should be ignored if missing on the song
        let song_minimal = Song {
            title: Some("Track One".to_string()),
            artist: Some("Artist".to_string()),
            album: None,
            year: None,
            track: None,
            disc: None,
            ..Default::default()
        };
        let missing = required_missing_tags(DEFAULT_ORGANIZE_TEMPLATE, &song_minimal);
        assert!(
            missing.is_empty(),
            "Conditional fields must not trigger missing tags: {:?}",
            missing
        );
    }

    #[test]
    fn test_required_missing_tags_custom_template_strict_fields() {
        // When template has %album and %year outside conditional blocks
        let template = "%artist/%album/%year/%track - %title";
        let song = Song {
            title: Some("Track One".to_string()),
            artist: Some("Artist".to_string()),
            album: None,
            year: None,
            track: None,
            ..Default::default()
        };
        let missing = required_missing_tags(template, &song);
        assert_eq!(
            missing,
            vec!["album".to_string(), "track".to_string(), "year".to_string()]
        );
    }

    #[test]
    fn test_compute_preview_populates_metadata_and_missing_tags() {
        use crate::collection::upsert_song;
        use crate::models::{FileType, SongSource};

        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_preview_test_")
            .tempdir()
            .unwrap();
        let base = temp_dir_guard.path().to_path_buf();
        let src_dir = base.join("music");
        fs::create_dir_all(&src_dir).unwrap();

        let db = Database::new(base.join("appdata")).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![src_dir.to_string_lossy().to_string()],
        )
        .unwrap();

        // 1. Ready song
        let file1 = src_dir.join("track1.mp3");
        fs::write(&file1, b"audio 1").unwrap();
        let song1 = Song {
            path: Some(file1.to_string_lossy().to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song1).unwrap();
        let id1: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song1.path],
                |r| r.get(0),
            )
            .unwrap();

        // 2. Missing title and artist
        let file2 = src_dir.join("track2.mp3");
        fs::write(&file2, b"audio 2").unwrap();
        let song2 = Song {
            path: Some(file2.to_string_lossy().to_string()),
            title: Some("   ".to_string()),
            artist: None,
            album: Some("Unknown".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song2).unwrap();
        let id2: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song2.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let options = OrganizeOptions {
            destination_dir: None,
            replace_spaces_with_underscores: false,
            ascii_only: false,
            clean_empty_dirs: false,
            move_extra_files: false,
        };

        let preview =
            compute_preview(&db, &[id1, id2], DEFAULT_ORGANIZE_TEMPLATE, &options).unwrap();
        assert_eq!(preview.len(), 2);

        let item1 = preview.iter().find(|i| i.song_id == id1).unwrap();
        assert_eq!(item1.status, OrganizePreviewStatus::Ok);
        assert_eq!(item1.title.as_deref(), Some("Airbag"));
        assert_eq!(item1.artist.as_deref(), Some("Radiohead"));
        assert_eq!(item1.album.as_deref(), Some("OK Computer"));
        assert!(item1.missing_fields.is_empty());
        assert!(item1.error_message.is_none());

        let item2 = preview.iter().find(|i| i.song_id == id2).unwrap();
        assert_eq!(item2.status, OrganizePreviewStatus::MissingTag);
        assert_eq!(item2.title.as_deref(), Some("   "));
        assert_eq!(item2.artist, None);
        assert_eq!(item2.album.as_deref(), Some("Unknown"));
        assert_eq!(
            item2.missing_fields,
            vec!["title".to_string(), "artist".to_string()]
        );
        assert_eq!(
            item2.error_message.as_deref(),
            Some("Missing title, artist")
        );
    }

    #[test]
    fn test_sanitization_and_options() {
        let name = "AC/DC: Highway to Hell?";
        assert_eq!(
            sanitize_component(name, false, false),
            "AC_DC_ Highway to Hell_"
        );
        assert_eq!(
            sanitize_component(name, true, false),
            "AC_DC__Highway_to_Hell_"
        );

        let unicode_name = "Céline Dion — Café";
        assert_eq!(
            sanitize_component(unicode_name, false, true),
            "Celine Dion _ Cafe"
        );
    }

    #[test]
    fn sanitization_escapes_device_names_and_drops_control_characters() {
        assert_eq!(sanitize_component("CON", false, false), "CON_");
        assert_eq!(sanitize_component("nul.live", false, false), "nul_.live");
        assert_eq!(sanitize_component("Com1", false, false), "Com1_");
        assert_eq!(sanitize_component("COM0", false, false), "COM0");
        assert_eq!(sanitize_component("Console", false, false), "Console");
        assert_eq!(
            sanitize_component("Tab\there\u{7}", false, false),
            "Tabhere"
        );
    }

    /// `build_dir_casing_map`/`apply_dir_casing_map` are field-agnostic: they
    /// operate on whatever directory segments a template happens to produce, not
    /// on hardcoded "artist"/"album" concepts. This proves convergence for a
    /// genre-led template shape ("%genre/%artist/%album"), including that album
    /// casing correctly stays scoped per-artist rather than merging globally.
    #[test]
    fn test_dir_casing_map_generalizes_to_arbitrary_template_fields() {
        let entries = vec![
            // 3 songs use "Rock" for genre, 1 uses "rock" -> majority wins.
            vec![
                "Rock".to_string(),
                "The War On Drugs".to_string(),
                "Lost In The Dream".to_string(),
            ],
            vec![
                "Rock".to_string(),
                "The War on Drugs".to_string(),
                "Lost in the Dream".to_string(),
            ],
            vec![
                "Rock".to_string(),
                "The War On Drugs".to_string(),
                "Lost In The Dream".to_string(),
            ],
            vec![
                "rock".to_string(),
                "The War On Drugs".to_string(),
                "Lost In The Dream".to_string(),
            ],
            // A different artist's "Greatest Hits" must not be merged with
            // some other artist's differently-cased "greatest hits".
            vec![
                "Pop".to_string(),
                "Artist One".to_string(),
                "Greatest Hits".to_string(),
            ],
            vec![
                "Pop".to_string(),
                "Artist Two".to_string(),
                "greatest hits".to_string(),
            ],
        ];
        let map = build_dir_casing_map(&entries);

        let mut variant = vec![
            "rock".to_string(),
            "the war on drugs".to_string(),
            "lost in the dream".to_string(),
        ];
        // None of these raw values are in `entries` verbatim, but a case-insensitive
        // lookup within the right ancestor scope must still resolve them.
        apply_dir_casing_map(&mut variant, &map);
        assert_eq!(
            variant,
            vec!["Rock", "The War On Drugs", "Lost In The Dream"]
        );

        let mut artist_one_album = vec![
            "Pop".to_string(),
            "Artist One".to_string(),
            "greatest hits".to_string(),
        ];
        apply_dir_casing_map(&mut artist_one_album, &map);
        assert_eq!(artist_one_album[2], "Greatest Hits");

        let mut artist_two_album = vec![
            "Pop".to_string(),
            "Artist Two".to_string(),
            "GREATEST HITS".to_string(),
        ];
        apply_dir_casing_map(&mut artist_two_album, &map);
        assert_eq!(artist_two_album[2], "greatest hits");
    }

    #[test]
    fn test_compute_preview_excludes_unavailable_songs() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};
        use std::sync::Arc;

        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_organizer_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        let available = Song {
            path: Some("/music/available.mp3".to_string()),
            title: Some("Available Track".to_string()),
            artist: Some("Artist".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            unavailable: false,
            ..Default::default()
        };
        upsert_song(&conn, &available).unwrap();

        // Simulates a song whose file was deleted and then pruned via
        // "Clean Up Missing Songs" — upsert_song() always writes a fresh
        // row as available (unavailable=0 on conflict), since it's only
        // ever called for files the scanner just found on disk. Marking a
        // song unavailable only ever happens via prune_missing_songs()'s
        // direct UPDATE, so replicate that here rather than going through
        // upsert_song(), which has no way to insert one pre-pruned.
        let pruned = Song {
            path: Some("/music/deleted-folder/gone.mp3".to_string()),
            title: Some("Gone Track".to_string()),
            artist: Some("Artist".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &pruned).unwrap();
        conn.execute(
            "UPDATE songs SET unavailable = 1 WHERE path = ?1",
            rusqlite::params![pruned.path],
        )
        .unwrap();
        drop(conn);

        let options = OrganizeOptions {
            destination_dir: None,
            replace_spaces_with_underscores: false,
            ascii_only: false,
            clean_empty_dirs: false,
            move_extra_files: false,
        };

        let items = compute_preview(&db, &[], "%artist/%title", &options).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].from_path, "/music/available.mp3");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_execute_apply_relocates_folder_art_and_updates_db() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_organizer_apply_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let src_dir = base.join("src_album");
        let dst_dir = base.join("dst_album");
        fs::create_dir_all(&src_dir).unwrap();

        let src_song_path = src_dir.join("track.mp3");
        let src_cover_path = src_dir.join("cover.jpg");
        fs::write(&src_song_path, b"fake audio").unwrap();
        fs::write(&src_cover_path, b"fake cover").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let song = Song {
            path: Some(src_song_path.to_string_lossy().to_string()),
            title: Some("Track".to_string()),
            artist: Some("Artist".to_string()),
            art_automatic: Some(src_cover_path.to_string_lossy().to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song).unwrap();
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let dst_song_path = dst_dir.join("track.mp3");
        let items = vec![OrganizeApplyItem {
            song_id,
            from_path: src_song_path.to_string_lossy().to_string(),
            to_path: dst_song_path.to_string_lossy().to_string(),
        }];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result =
            execute_apply(&db, &watcher_paused, &self_writes, &items, true, true, None).unwrap();
        assert_eq!(result.moved_count, 1);
        assert!(result.errors.is_empty());

        // The companion cover file should have followed the track to its new folder...
        let dst_cover_path = dst_dir.join("cover.jpg");
        assert!(dst_cover_path.exists());
        assert!(!src_cover_path.exists());

        // ...and the song's art_automatic reference should point at the new location,
        // not the now-nonexistent source path.
        let conn = db.pool.get().unwrap();
        let art_automatic: Option<String> = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            art_automatic,
            Some(dst_cover_path.to_string_lossy().to_string())
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    /// #1870: a stale row already at the target path is replaced by the moved
    /// song, and its playlist items follow the moved song rather than being
    /// orphaned next to it.
    #[test]
    fn test_execute_apply_repoints_playlist_items_of_the_row_it_replaces() {
        use crate::db::Database;

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_organizer_repoint_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        fs::create_dir_all(base.join("src")).unwrap();
        let src = base.join("src").join("track.mp3");
        let dst = base.join("dst").join("track.mp3");
        fs::write(&src, b"fake audio").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (id, path, title, source) VALUES (1, ?1, 'Track', 2), (2, ?2, 'Track', 2)",
            params![src.to_string_lossy(), dst.to_string_lossy()],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO playlists (id, name, dynamic_enabled) VALUES (1, 'Mine', 0);
             INSERT INTO playlist_items (playlist_id, song_id, position, uuid) VALUES (1, 2, 0, 'stale');",
        )
        .unwrap();
        drop(conn);

        let items = vec![OrganizeApplyItem {
            song_id: 1,
            from_path: src.to_string_lossy().to_string(),
            to_path: dst.to_string_lossy().to_string(),
        }];
        let result = execute_apply(
            &db,
            &Arc::new(AtomicU32::new(0)),
            &Arc::new(crate::collection::SelfWriteTracker::new()),
            &items,
            true,
            true,
            None,
        )
        .unwrap();
        assert_eq!(result.moved_count, 1, "{:?}", result.errors);

        let conn = db.pool.get().unwrap();
        let (song_id, meta): (Option<i64>, Option<String>) = conn
            .query_row(
                "SELECT song_id, additional_metadata FROM playlist_items WHERE uuid = 'stale'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(song_id, Some(1));
        assert_eq!(meta, None, "repointed before the delete, so no snapshot");
    }

    /// Regression test for #295: a rename where the only difference is the casing of an
    /// ancestor directory (e.g. `Hero` -> `HERO`) must actually update the on-disk casing,
    /// not silently no-op while the DB is updated to the new casing anyway.
    #[test]
    fn test_execute_apply_fixes_case_only_ancestor_directory() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_organizer_case_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let src_dir = base.join("Hero");
        fs::create_dir_all(&src_dir).unwrap();

        let src_song_path = src_dir.join("track.mp3");
        fs::write(&src_song_path, b"fake audio").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let song = Song {
            path: Some(src_song_path.to_string_lossy().to_string()),
            title: Some("Track".to_string()),
            artist: Some("Artist".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song).unwrap();
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        // Same directory, only the casing differs: Hero -> HERO.
        let dst_dir = base.join("HERO");
        let dst_song_path = dst_dir.join("track.mp3");
        let items = vec![OrganizeApplyItem {
            song_id,
            from_path: src_song_path.to_string_lossy().to_string(),
            to_path: dst_song_path.to_string_lossy().to_string(),
        }];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result = execute_apply(
            &db,
            &watcher_paused,
            &self_writes,
            &items,
            false,
            false,
            None,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        assert_eq!(result.moved_count, 1);

        // The directory entry itself must now carry the corrected casing on disk.
        let actual_name = fs::read_dir(&base)
            .unwrap()
            .filter_map(|e| e.ok())
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("hero"))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(actual_name, "HERO");

        let conn = db.pool.get().unwrap();
        let db_path: String = conn
            .query_row(
                "SELECT path FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(db_path, dst_song_path.to_string_lossy().to_string());

        let _ = std::fs::remove_dir_all(&base);
    }

    /// Regression test for #295: songs tagged with two casing variants of the same
    /// artist ("The War on Drugs" / "The War On Drugs") AND two casing variants of
    /// the same album ("Lost in the Dream" / "Lost In The Dream") must converge on
    /// a single target folder casing at *every* level of the template, so
    /// re-running preview after Apply doesn't show them as needing organization
    /// again.
    #[test]
    fn test_compute_preview_by_ids_skips_remote_songs() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};
        use std::sync::Arc;

        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_organizer_remote_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(Database::new(temp_dir.clone()).unwrap());
        let conn = db.pool.get().unwrap();

        for (path, source) in [
            ("/music/local.mp3", SongSource::LocalFile),
            ("subsonic://1/tr-1", SongSource::Subsonic),
        ] {
            let song = Song {
                path: Some(path.to_string()),
                title: Some("Track".to_string()),
                artist: Some("Artist".to_string()),
                source,
                filetype: FileType::Mp3,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
        }
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM songs ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        drop(conn);

        let options = OrganizeOptions {
            destination_dir: None,
            replace_spaces_with_underscores: false,
            ascii_only: false,
            clean_empty_dirs: false,
            move_extra_files: false,
        };

        // An explicit selection that includes a synced OpenSubsonic song
        // must never try to move its `subsonic://` path on disk (#916).
        let items = compute_preview(&db, &ids, "%artist/%title", &options).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].from_path, "/music/local.mp3");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_compute_preview_and_apply_converge_on_majority_artist_and_album_casing() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_organizer_casing_convergence_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        // On-disk folders start out lowercase ("on"/"in the"), while the majority
        // of tags use the differently-cased forms.
        let src_dir = base.join("The War on Drugs").join("Lost in the Dream");
        fs::create_dir_all(&src_dir).unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let tag_casings = [
            ("The War On Drugs", "Lost In The Dream"),
            ("The War On Drugs", "Lost In The Dream"),
            ("The War on Drugs", "Lost in the Dream"),
        ];
        let mut song_ids = Vec::new();
        for (i, (artist, album)) in tag_casings.iter().enumerate() {
            let path = src_dir.join(format!("track{}.mp3", i + 1));
            fs::write(&path, b"fake audio").unwrap();
            let song = Song {
                path: Some(path.to_string_lossy().to_string()),
                title: Some(format!("Track {}", i + 1)),
                artist: Some(artist.to_string()),
                album: Some(album.to_string()),
                source: SongSource::LocalFile,
                filetype: FileType::Mp3,
                ..Default::default()
            };
            upsert_song(&conn, &song).unwrap();
            let song_id: i64 = conn
                .query_row(
                    "SELECT id FROM songs WHERE path = ?1",
                    params![song.path],
                    |r| r.get(0),
                )
                .unwrap();
            song_ids.push(song_id);
        }
        drop(conn);

        let options = OrganizeOptions {
            destination_dir: Some(base.to_string_lossy().to_string()),
            replace_spaces_with_underscores: false,
            ascii_only: false,
            clean_empty_dirs: false,
            move_extra_files: false,
        };

        let preview = compute_preview(&db, &song_ids, "%artist/%album/%title", &options).unwrap();

        // Every song must compute the exact same (majority) target directory at
        // both the artist and album level, regardless of its own tags' casing.
        let target_dirs: std::collections::HashSet<String> = preview
            .iter()
            .map(|item| {
                Path::new(&item.to_path)
                    .parent()
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        assert_eq!(
            target_dirs.len(),
            1,
            "preview items disagree on target dir: {:?}",
            preview
        );
        let target_dir = target_dirs.into_iter().next().unwrap();
        assert_eq!(
            target_dir,
            base.join("The War On Drugs")
                .join("Lost In The Dream")
                .to_string_lossy()
        );

        let apply_items: Vec<OrganizeApplyItem> = preview
            .iter()
            .zip(song_ids.iter())
            .filter(|(item, _)| item.status != OrganizePreviewStatus::Unchanged)
            .map(|(item, &song_id)| OrganizeApplyItem {
                song_id,
                from_path: item.from_path.clone(),
                to_path: item.to_path.clone(),
            })
            .collect();

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result = execute_apply(
            &db,
            &watcher_paused,
            &self_writes,
            &apply_items,
            false,
            false,
            None,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        // Re-running preview after Apply must show every song as Unchanged now —
        // this is the "keeps showing up in Refresh Preview" symptom from #295.
        let second_preview =
            compute_preview(&db, &song_ids, "%artist/%album/%title", &options).unwrap();
        for item in &second_preview {
            assert_eq!(
                item.status,
                OrganizePreviewStatus::Unchanged,
                "item still needs organizing after apply: {:?}",
                item
            );
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_organize_config_persistence() {
        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_organize_cfg_test_")
            .tempdir()
            .unwrap();
        let db = Database::new(temp_dir.path().to_path_buf()).unwrap();

        // 1. Initially returns default config
        let initial_cfg = get_organize_config(&db).unwrap();
        assert_eq!(initial_cfg, OrganizeConfig::default());
        assert!(!initial_cfg.auto_organize);

        // 2. Persist modified config
        let mut custom_cfg = initial_cfg.clone();
        custom_cfg.auto_organize = true;
        custom_cfg.preset = "custom".to_string();
        custom_cfg.template = "%artist/%title".to_string();
        custom_cfg.replace_spaces = true;
        assert!(
            set_organize_config(&db, &custom_cfg).unwrap(),
            "off -> on reports that auto-organize was just turned on"
        );

        // 3. Reload and verify persistence
        let loaded_cfg = get_organize_config(&db).unwrap();
        assert_eq!(loaded_cfg, custom_cfg);
        assert!(loaded_cfg.auto_organize);
        assert_eq!(loaded_cfg.template, "%artist/%title");

        // 4. Saving again with it already on (e.g. a template edit) is not a turn-on,
        //    and neither is turning it off.
        custom_cfg.template = "%album/%title".to_string();
        assert!(!set_organize_config(&db, &custom_cfg).unwrap());
        custom_cfg.auto_organize = false;
        assert!(!set_organize_config(&db, &custom_cfg).unwrap());
    }

    #[test]
    fn test_auto_organize_library_catches_up_songs_indexed_before_enabling() {
        use crate::collection::upsert_song;
        use crate::models::{FileType, SongSource};

        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_auto_org_lib_test_")
            .tempdir()
            .unwrap();
        let src_dir = temp_dir.path().join("music");
        fs::create_dir_all(&src_dir).unwrap();

        let db = Database::new(temp_dir.path().join("appdata")).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![src_dir.to_string_lossy().to_string()],
        )
        .unwrap();

        // Two songs already in the library, waiting to be organized.
        let mut files = Vec::new();
        for (name, title) in [("a.mp3", "Song A"), ("b.mp3", "Song B")] {
            let file = src_dir.join(name);
            fs::write(&file, b"audio").unwrap();
            upsert_song(
                &conn,
                &Song {
                    path: Some(file.to_string_lossy().to_string()),
                    title: Some(title.to_string()),
                    artist: Some("Artist Beta".to_string()),
                    album: Some("Album Two".to_string()),
                    source: SongSource::LocalFile,
                    filetype: FileType::Mp3,
                    ..Default::default()
                },
            )
            .unwrap();
            files.push(file);
        }

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());

        // Off: nothing moves.
        let res_off = auto_organize_library(&db, &watcher_paused, &self_writes, None).unwrap();
        assert_eq!(res_off.moved_count, 0);
        assert!(files.iter().all(|f| f.exists()));

        // Turning it on reports the transition; the catch-up moves both songs.
        let cfg = OrganizeConfig {
            auto_organize: true,
            template: "%artist/%album/%title".to_string(),
            ..OrganizeConfig::default()
        };
        assert!(set_organize_config(&db, &cfg).unwrap());

        // A catch-up already running blocks a second one from starting.
        {
            let _running = CatchUpGuard::acquire().unwrap();
            let res_busy = auto_organize_library(&db, &watcher_paused, &self_writes, None).unwrap();
            assert_eq!(res_busy.moved_count, 0);
            assert!(files.iter().all(|f| f.exists()));
        }

        let res_on = auto_organize_library(&db, &watcher_paused, &self_writes, None).unwrap();
        assert_eq!(res_on.moved_count, 2);
        assert!(res_on.errors.is_empty());

        let album_dir = src_dir.join("Artist Beta").join("Album Two");
        assert!(album_dir.join("Song A.mp3").exists());
        assert!(album_dir.join("Song B.mp3").exists());
        assert!(files.iter().all(|f| !f.exists()));
    }

    #[test]
    fn test_auto_organize_song_ids_moves_eligible_and_protects_missing_tags() {
        use crate::collection::upsert_song;
        use crate::models::{FileType, SongSource};

        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_auto_org_test_")
            .tempdir()
            .unwrap();
        let base = temp_dir.path().to_path_buf();
        let src_dir = base.join("music");
        fs::create_dir_all(&src_dir).unwrap();

        let db = Database::new(base.join("appdata")).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![src_dir.to_string_lossy().to_string()],
        )
        .unwrap();

        // Song 1: Complete tags (eligible to move)
        let file1 = src_dir.join("track1.mp3");
        fs::write(&file1, b"audio 1").unwrap();
        let song1 = Song {
            path: Some(file1.to_string_lossy().to_string()),
            title: Some("Song One".to_string()),
            artist: Some("Artist Alpha".to_string()),
            album: Some("Album One".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song1).unwrap();
        let id1: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song1.path],
                |row| row.get(0),
            )
            .unwrap();

        // Song 2: Missing title tag (MissingTag guardrail must protect it)
        let file2 = src_dir.join("track2.mp3");
        fs::write(&file2, b"audio 2").unwrap();
        let song2 = Song {
            path: Some(file2.to_string_lossy().to_string()),
            title: None,
            artist: Some("Artist Alpha".to_string()),
            album: Some("Album One".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song2).unwrap();
        let id2: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song2.path],
                |row| row.get(0),
            )
            .unwrap();

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());

        // A. When auto_organize is false, auto_organize_song_ids does nothing
        let res_off =
            auto_organize_song_ids(&db, &watcher_paused, &self_writes, None, &[id1, id2]).unwrap();
        assert_eq!(res_off.moved_count, 0);
        assert!(file1.exists());
        assert!(file2.exists());

        // B. Enable auto_organize
        let cfg = OrganizeConfig {
            auto_organize: true,
            template: "%artist/%album/%title".to_string(),
            ..OrganizeConfig::default()
        };
        set_organize_config(&db, &cfg).unwrap();

        // C. Run auto_organize_song_ids: song1 moves, song2 is protected and stays
        let res_on =
            auto_organize_song_ids(&db, &watcher_paused, &self_writes, None, &[id1, id2]).unwrap();
        assert_eq!(res_on.moved_count, 1);
        assert_eq!(res_on.duplicates_count, 0);
        assert!(res_on.errors.is_empty());

        let expected_dst = src_dir
            .join("Artist Alpha")
            .join("Album One")
            .join("Song One.mp3");
        assert!(
            expected_dst.exists(),
            "song 1 should be moved to {:?}",
            expected_dst
        );
        assert!(
            file2.exists(),
            "song 2 (missing tag) must remain in original place"
        );
    }

    #[test]
    fn test_classify_companion_file() {
        assert_eq!(classify_companion_file(Path::new("song.mp3")), None);
        assert_eq!(classify_companion_file(Path::new("song.flac")), None);

        // Track-level lyrics / subtitles
        assert_eq!(
            classify_companion_file(Path::new("01 Track.lrc")),
            Some(CompanionScope::Track)
        );
        assert_eq!(
            classify_companion_file(Path::new("01 Track.LRC")),
            Some(CompanionScope::Track)
        );
        assert_eq!(
            classify_companion_file(Path::new("01 Track.vtt")),
            Some(CompanionScope::Track)
        );
        assert_eq!(
            classify_companion_file(Path::new("01 Track.srt")),
            Some(CompanionScope::Track)
        );

        // Artist-level sidecars
        assert_eq!(
            classify_companion_file(Path::new("artist.jpg")),
            Some(CompanionScope::Artist)
        );
        assert_eq!(
            classify_companion_file(Path::new("artist.png")),
            Some(CompanionScope::Artist)
        );
        assert_eq!(
            classify_companion_file(Path::new("artist.webp")),
            Some(CompanionScope::Artist)
        );
        assert_eq!(
            classify_companion_file(Path::new("artist.md")),
            Some(CompanionScope::Artist)
        );
        assert_eq!(
            classify_companion_file(Path::new("banner.jpg")),
            Some(CompanionScope::Artist)
        );
        assert_eq!(
            classify_companion_file(Path::new("logo.png")),
            Some(CompanionScope::Artist)
        );
        assert_eq!(
            classify_companion_file(Path::new("fanart.jpg")),
            Some(CompanionScope::Artist)
        );

        // Album-level sidecars
        assert_eq!(
            classify_companion_file(Path::new("cover.jpg")),
            Some(CompanionScope::Album)
        );
        assert_eq!(
            classify_companion_file(Path::new("folder.png")),
            Some(CompanionScope::Album)
        );
        assert_eq!(
            classify_companion_file(Path::new("front.jpeg")),
            Some(CompanionScope::Album)
        );
        assert_eq!(
            classify_companion_file(Path::new("back.jpg")),
            Some(CompanionScope::Album)
        );
        assert_eq!(
            classify_companion_file(Path::new("album.md")),
            Some(CompanionScope::Album)
        );
        assert_eq!(
            classify_companion_file(Path::new("disc1.cue")),
            Some(CompanionScope::Album)
        );
        assert_eq!(
            classify_companion_file(Path::new("booklet.pdf")),
            Some(CompanionScope::Album)
        );

        // Every accepted cover name and format moves with its album
        for name in [
            "artwork.jpg",
            "Cover-Art.gif",
            "AlbumArt.bmp",
            "folder-art.webp",
        ] {
            assert_eq!(
                classify_companion_file(Path::new(name)),
                Some(CompanionScope::Album),
                "{name}"
            );
        }

        // Other non-audio files
        assert_eq!(
            classify_companion_file(Path::new("release.nfo")),
            Some(CompanionScope::Other)
        );
        assert_eq!(
            classify_companion_file(Path::new("info.txt")),
            Some(CompanionScope::Other)
        );
    }

    #[test]
    fn test_resolve_destination_artist_dir() {
        let library_dirs = vec!["/music".to_string(), "C:\\Library".to_string()];

        // Standard Artist/Album structure
        let album_dir = Path::new("/music/Radiohead/OK Computer");
        assert_eq!(
            resolve_destination_artist_dir(album_dir, "Radiohead", &library_dirs),
            Some(PathBuf::from("/music/Radiohead"))
        );

        // Deeper Genre/Artist/Album structure
        let deeper_dir = Path::new("/music/Rock/Radiohead/OK Computer");
        assert_eq!(
            resolve_destination_artist_dir(deeper_dir, "Radiohead", &library_dirs),
            Some(PathBuf::from("/music/Rock/Radiohead"))
        );

        // Shallow single-folder structure (Album dir IS the Artist dir)
        let shallow_dir = Path::new("/music/Radiohead");
        assert_eq!(
            resolve_destination_artist_dir(shallow_dir, "Radiohead", &library_dirs),
            Some(PathBuf::from("/music/Radiohead"))
        );

        // Guardrail: Parent is library root itself -> must not return library root as artist dir
        let root_child = Path::new("/music/OK Computer");
        assert_eq!(
            resolve_destination_artist_dir(root_child, "Radiohead", &library_dirs),
            None
        );
    }

    #[test]
    fn test_organize_artist_sidecars_remain_at_artist_root() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_artist_root_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let artist_dir = base.join("Radiohead");
        fs::create_dir_all(&artist_dir).unwrap();

        // Audio tracks sitting directly in artist root
        let track1_src = artist_dir.join("track1.mp3");
        let track2_src = artist_dir.join("track2.mp3");
        fs::write(&track1_src, b"audio 1").unwrap();
        fs::write(&track2_src, b"audio 2").unwrap();

        // Artist-level sidecars sitting directly in artist root
        let artist_jpg = artist_dir.join("artist.jpg");
        let artist_md = artist_dir.join("artist.md");
        let banner_jpg = artist_dir.join("banner.jpg");
        let logo_png = artist_dir.join("logo.png");
        fs::write(&artist_jpg, b"portrait").unwrap();
        fs::write(&artist_md, b"# Bio").unwrap();
        fs::write(&banner_jpg, b"banner").unwrap();
        fs::write(&logo_png, b"logo").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let song1 = Song {
            path: Some(track1_src.to_string_lossy().to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song1).unwrap();
        let id1: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song1.path],
                |r| r.get(0),
            )
            .unwrap();

        let song2 = Song {
            path: Some(track2_src.to_string_lossy().to_string()),
            title: Some("2+2=5".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("Hail to the Thief".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song2).unwrap();
        let id2: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song2.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let album1_dir = artist_dir.join("OK Computer");
        let album2_dir = artist_dir.join("Hail to the Thief");
        let items = vec![
            OrganizeApplyItem {
                song_id: id1,
                from_path: track1_src.to_string_lossy().to_string(),
                to_path: album1_dir
                    .join("01 Airbag.mp3")
                    .to_string_lossy()
                    .to_string(),
            },
            OrganizeApplyItem {
                song_id: id2,
                from_path: track2_src.to_string_lossy().to_string(),
                to_path: album2_dir
                    .join("01 2+2=5.mp3")
                    .to_string_lossy()
                    .to_string(),
            },
        ];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result =
            execute_apply(&db, &watcher_paused, &self_writes, &items, true, true, None).unwrap();
        assert_eq!(result.moved_count, 2);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        // Artist sidecars MUST remain at the artist root
        assert!(artist_jpg.exists(), "artist.jpg must remain at artist root");
        assert!(artist_md.exists(), "artist.md must remain at artist root");
        assert!(banner_jpg.exists(), "banner.jpg must remain at artist root");
        assert!(logo_png.exists(), "logo.png must remain at artist root");

        // They must NOT have been moved into either album subfolder
        assert!(!album1_dir.join("artist.jpg").exists());
        assert!(!album1_dir.join("artist.md").exists());
        assert!(!album1_dir.join("banner.jpg").exists());
        assert!(!album1_dir.join("logo.png").exists());
        assert!(!album2_dir.join("artist.jpg").exists());
        assert!(!album2_dir.join("artist.md").exists());

        // Artist directory must not have been removed by clean_empty_dirs
        assert!(artist_dir.exists(), "artist directory must be preserved");
    }

    #[test]
    fn test_organize_artist_sidecars_move_from_external_dir_to_artist_root() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_artist_external_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let ext_dir = base.join("downloads").join("Radiohead_Unorganized");
        let dest_music_dir = base.join("music");
        fs::create_dir_all(&ext_dir).unwrap();
        fs::create_dir_all(&dest_music_dir).unwrap();

        let track_src = ext_dir.join("track1.mp3");
        let artist_src = ext_dir.join("artist.jpg");
        let bio_src = ext_dir.join("artist.md");
        fs::write(&track_src, b"audio").unwrap();
        fs::write(&artist_src, b"portrait").unwrap();
        fs::write(&bio_src, b"bio").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO directories (path) VALUES (?1)",
            params![dest_music_dir.to_string_lossy().to_string()],
        )
        .unwrap();

        let song = Song {
            path: Some(track_src.to_string_lossy().to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song).unwrap();
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let dest_artist_dir = dest_music_dir.join("Radiohead");
        let dest_album_dir = dest_artist_dir.join("OK Computer");
        let items = vec![OrganizeApplyItem {
            song_id,
            from_path: track_src.to_string_lossy().to_string(),
            to_path: dest_album_dir
                .join("01 Airbag.mp3")
                .to_string_lossy()
                .to_string(),
        }];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result =
            execute_apply(&db, &watcher_paused, &self_writes, &items, true, true, None).unwrap();
        assert_eq!(result.moved_count, 1);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        // Artist sidecars must have moved to dest_artist_dir, NOT to dest_album_dir
        assert!(dest_artist_dir.join("artist.jpg").exists());
        assert!(dest_artist_dir.join("artist.md").exists());
        assert!(!dest_album_dir.join("artist.jpg").exists());
        assert!(!dest_album_dir.join("artist.md").exists());
        assert!(!artist_src.exists());
        assert!(!bio_src.exists());

        // Empty source folder was cleaned up
        assert!(!ext_dir.exists());
    }

    #[test]
    fn test_organize_track_lyrics_move_and_rename_to_match_audio_stem() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_lyric_rename_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let src_dir = base.join("src");
        let dst_dir = base.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let track_src = src_dir.join("01 - Airbag.mp3");
        let lrc_src = src_dir.join("01 - Airbag.lrc");
        let srt_src = src_dir.join("01 - Airbag.srt");
        fs::write(&track_src, b"audio").unwrap();
        fs::write(&lrc_src, b"[00:01.00] In the next world war").unwrap();
        fs::write(&srt_src, b"1\n00:00:01,000 --> 00:00:05,000\nSub").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let song = Song {
            path: Some(track_src.to_string_lossy().to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song).unwrap();
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let track_dst = dst_dir.join("01 Airbag.flac");
        let items = vec![OrganizeApplyItem {
            song_id,
            from_path: track_src.to_string_lossy().to_string(),
            to_path: track_dst.to_string_lossy().to_string(),
        }];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result =
            execute_apply(&db, &watcher_paused, &self_writes, &items, true, true, None).unwrap();
        assert_eq!(result.moved_count, 1);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        // Lyrics must follow and match destination audio file stem
        let expected_lrc = dst_dir.join("01 Airbag.lrc");
        let expected_srt = dst_dir.join("01 Airbag.srt");
        assert!(expected_lrc.exists(), "01 Airbag.lrc must exist");
        assert!(expected_srt.exists(), "01 Airbag.srt must exist");
        assert!(!lrc_src.exists(), "source .lrc must be moved");
        assert!(!srt_src.exists(), "source .srt must be moved");
    }

    #[test]
    fn test_organize_multi_album_generic_cover_remains_in_place_and_clears_art() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_multi_album_cover_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let flat_dir = base.join("Radiohead_Flat");
        fs::create_dir_all(&flat_dir).unwrap();

        let track1_src = flat_dir.join("airbag.mp3");
        let track2_src = flat_dir.join("planet_telex.mp3");
        let generic_cover = flat_dir.join("cover.jpg");
        fs::write(&track1_src, b"audio 1").unwrap();
        fs::write(&track2_src, b"audio 2").unwrap();
        fs::write(&generic_cover, b"ambiguous cover").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let song1 = Song {
            path: Some(track1_src.to_string_lossy().to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            art_automatic: Some(generic_cover.to_string_lossy().to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song1).unwrap();
        let id1: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song1.path],
                |r| r.get(0),
            )
            .unwrap();

        let song2 = Song {
            path: Some(track2_src.to_string_lossy().to_string()),
            title: Some("Planet Telex".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("The Bends".to_string()),
            art_automatic: Some(generic_cover.to_string_lossy().to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song2).unwrap();
        let id2: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song2.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let album1_dir = flat_dir.join("OK Computer");
        let album2_dir = flat_dir.join("The Bends");
        let items = vec![
            OrganizeApplyItem {
                song_id: id1,
                from_path: track1_src.to_string_lossy().to_string(),
                to_path: album1_dir
                    .join("01 Airbag.mp3")
                    .to_string_lossy()
                    .to_string(),
            },
            OrganizeApplyItem {
                song_id: id2,
                from_path: track2_src.to_string_lossy().to_string(),
                to_path: album2_dir
                    .join("01 Planet Telex.mp3")
                    .to_string_lossy()
                    .to_string(),
            },
        ];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result =
            execute_apply(&db, &watcher_paused, &self_writes, &items, true, true, None).unwrap();
        assert_eq!(result.moved_count, 2);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        // Ambiguous generic cover.jpg in multi-album folder remains in place
        assert!(
            generic_cover.exists(),
            "generic cover.jpg must remain in place"
        );
        assert!(!album1_dir.join("cover.jpg").exists());
        assert!(!album2_dir.join("cover.jpg").exists());

        // In DB, moved songs must disassociate from parent cover art (NULL, not wrong album)
        let conn = db.pool.get().unwrap();
        let art1: Option<String> = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE id = ?1",
                params![id1],
                |r| r.get(0),
            )
            .unwrap();
        let art2: Option<String> = conn
            .query_row(
                "SELECT art_automatic FROM songs WHERE id = ?1",
                params![id2],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            art1, None,
            "song 1 must not retain parent folder's cover art"
        );
        assert_eq!(
            art2, None,
            "song 2 must not retain parent folder's cover art"
        );
    }

    #[test]
    fn test_organize_multi_album_named_cover_moves_to_matching_album() {
        use crate::collection::upsert_song;
        use crate::db::Database;
        use crate::models::{FileType, SongSource};

        let base_guard = tempfile::Builder::new()
            .prefix("luminous_named_cover_test_")
            .tempdir()
            .unwrap();
        let base = base_guard.path().to_path_buf();
        let src_dir = base.join("mixed");
        fs::create_dir_all(&src_dir).unwrap();

        let track1_src = src_dir.join("track1.mp3");
        let track2_src = src_dir.join("track2.mp3");
        let ok_cover = src_dir.join("OK Computer.jpg");
        let generic_cover = src_dir.join("cover.jpg");
        fs::write(&track1_src, b"audio 1").unwrap();
        fs::write(&track2_src, b"audio 2").unwrap();
        fs::write(&ok_cover, b"ok computer cover").unwrap();
        fs::write(&generic_cover, b"generic cover").unwrap();

        let db = Arc::new(Database::new(base.join("appdata")).unwrap());
        let conn = db.pool.get().unwrap();

        let song1 = Song {
            path: Some(track1_src.to_string_lossy().to_string()),
            title: Some("Airbag".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("OK Computer".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song1).unwrap();
        let id1: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song1.path],
                |r| r.get(0),
            )
            .unwrap();

        let song2 = Song {
            path: Some(track2_src.to_string_lossy().to_string()),
            title: Some("Planet Telex".to_string()),
            artist: Some("Radiohead".to_string()),
            album: Some("The Bends".to_string()),
            source: SongSource::LocalFile,
            filetype: FileType::Mp3,
            ..Default::default()
        };
        upsert_song(&conn, &song2).unwrap();
        let id2: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![song2.path],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);

        let album1_dir = base.join("Radiohead").join("OK Computer");
        let album2_dir = base.join("Radiohead").join("The Bends");
        let items = vec![
            OrganizeApplyItem {
                song_id: id1,
                from_path: track1_src.to_string_lossy().to_string(),
                to_path: album1_dir
                    .join("01 Airbag.mp3")
                    .to_string_lossy()
                    .to_string(),
            },
            OrganizeApplyItem {
                song_id: id2,
                from_path: track2_src.to_string_lossy().to_string(),
                to_path: album2_dir
                    .join("01 Planet Telex.mp3")
                    .to_string_lossy()
                    .to_string(),
            },
        ];

        let watcher_paused = Arc::new(AtomicU32::new(0));
        let self_writes = Arc::new(crate::collection::SelfWriteTracker::new());
        let result =
            execute_apply(&db, &watcher_paused, &self_writes, &items, true, true, None).unwrap();
        assert_eq!(result.moved_count, 2);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        // Named album cover moves to matching destination album directory
        assert!(
            album1_dir.join("OK Computer.jpg").exists(),
            "OK Computer.jpg must move to album folder"
        );
        assert!(!ok_cover.exists());

        // Generic cover remains in place because multiple albums were organized
        assert!(
            generic_cover.exists(),
            "generic cover.jpg must remain in place"
        );
    }
}
