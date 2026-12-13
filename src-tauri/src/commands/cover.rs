use crate::covermanager::{
    local_artwork_uri, scan_extended_artwork, ArtworkCategory, ExtendedArtworkSet,
};
use crate::custom_cover::{self, CoverTarget};
use crate::AppState;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

/// Makes the image at `file_path` the custom cover of `target` (#2748),
/// replacing any previous one. The frontend reacts to `cover-art-changed`
/// rather than assuming the result.
#[tauri::command]
pub async fn set_custom_cover_art(
    app: AppHandle,
    state: State<'_, AppState>,
    target: CoverTarget,
    file_path: String,
) -> Result<(), String> {
    change_custom_cover(&app, &state, target, Some(file_path)).await
}

/// Sets (`Some(path)`) or clears (`None`) `target`'s custom cover, then tells
/// the UI. Shared by the Tauri commands and the desktop bridge so the change
/// and the `cover-art-changed` notification can't drift apart.
pub(crate) async fn change_custom_cover(
    app: &AppHandle,
    state: &AppState,
    target: CoverTarget,
    file_path: Option<String>,
) -> Result<(), String> {
    let (db, covers_dir) = (
        state.db.clone(),
        state.cover_manager.covers_dir().to_path_buf(),
    );
    let changed = target.clone();
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get()?;
        match file_path {
            Some(path) => {
                custom_cover::set(&conn, &covers_dir, &target, Path::new(&path)).map(drop)
            }
            None => custom_cover::clear(&conn, &covers_dir, &target),
        }
    })
    .await
    .map_err(|e| format!("Cover art task failed: {e}"))?
    .map_err(|e| format!("{e:#}"))?;
    notify_cover_changed(app, &changed);
    Ok(())
}

/// Removes `target`'s custom cover so its automatic art shows again; a no-op
/// when it has none.
#[tauri::command]
pub async fn clear_custom_cover_art(
    app: AppHandle,
    state: State<'_, AppState>,
    target: CoverTarget,
) -> Result<(), String> {
    change_custom_cover(&app, &state, target, None).await
}

/// Every artist, playlist and radio station custom cover, for the frontend's
/// lookup. Albums are not listed: their custom art arrives on the album item.
#[tauri::command]
pub async fn get_custom_covers(
    state: State<'_, AppState>,
) -> Result<Vec<custom_cover::CustomCover>, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get()?;
        custom_cover::list(&conn)
    })
    .await
    .map_err(|e| format!("Cover art task failed: {e}"))?
    .map_err(|e| format!("{e:#}"))
}

/// The filename of `target`'s custom cover, if it has one. Albums need this
/// (their art travels on the album item, which says nothing about whether it
/// is custom); the other kinds are already in `get_custom_covers`.
#[tauri::command]
pub async fn get_custom_cover_art(
    state: State<'_, AppState>,
    target: CoverTarget,
) -> Result<Option<String>, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get()?;
        custom_cover::current(&conn, &target)
    })
    .await
    .map_err(|e| format!("Cover art task failed: {e}"))?
    .map_err(|e| format!("{e:#}"))
}

/// Album covers live on the songs, so the collection reloads too.
fn notify_cover_changed(app: &AppHandle, target: &CoverTarget) {
    let _ = app.emit("cover-art-changed", target);
    if matches!(target, CoverTarget::Album { .. }) {
        let _ = app.emit("library-changed", ());
    }
}

#[tauri::command]
pub async fn get_cover_art_uri(
    state: State<'_, AppState>,
    song_id: i64,
    full_resolution: Option<bool>,
) -> Result<Option<String>, String> {
    let manager = state.cover_manager.clone();
    let full = full_resolution.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        if full {
            manager.get_full_resolution_cover_art_uri(song_id)
        } else {
            manager.get_cover_art_uri(song_id)
        }
    })
    .await
    .map_err(|e| format!("Cover art task failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_remote_cover(
    state: State<'_, AppState>,
    song_id: i64,
) -> Result<Option<String>, String> {
    state
        .cover_manager
        .fetch_remote_cover(song_id)
        .await
        .map_err(|e| e.to_string())
}

/// One discovered artwork file, categorized and mapped to a
/// `luminous-art://` URI the frontend can drop straight into an `<img>` tag.
#[derive(Debug, Clone, Serialize)]
pub struct ExtendedArtworkItem {
    pub category: &'static str,
    pub uri: String,
}

/// Response shape for `get_extended_artwork_for_song`/`_for_artist` (#758):
/// `items` carries every discovered file in hierarchy order, and the
/// `*_uri` fields pull out the ones the UI needs directly without having to
/// scan `items` itself — `primary_uri` for the album cover-stack thumbnail
/// and "Open Images" target (#760), the artist fields for `ArtistDetailView`
/// (#761).
#[derive(Debug, Clone, Serialize, Default)]
pub struct ExtendedArtworkResponse {
    pub count: usize,
    pub primary_uri: Option<String>,
    pub artist_portrait_uri: Option<String>,
    pub band_logo_uri: Option<String>,
    pub fanart_uri: Option<String>,
    pub items: Vec<ExtendedArtworkItem>,
}

fn build_extended_artwork_response(set: ExtendedArtworkSet) -> ExtendedArtworkResponse {
    let mut response = ExtendedArtworkResponse {
        count: set.entries.len(),
        primary_uri: set.primary().map(|e| local_artwork_uri(&e.path)),
        ..Default::default()
    };

    for entry in &set.entries {
        let uri = local_artwork_uri(&entry.path);
        match entry.category {
            ArtworkCategory::ArtistPortrait if response.artist_portrait_uri.is_none() => {
                // Portraits are only ever displayed, so serve the cached thumbnail.
                response.artist_portrait_uri =
                    Some(uri.replacen("luminous-art://local/", "luminous-art://thumb/", 1));
            }
            ArtworkCategory::BandLogo if response.band_logo_uri.is_none() => {
                response.band_logo_uri = Some(uri.clone());
            }
            ArtworkCategory::FanartBanner if response.fanart_uri.is_none() => {
                response.fanart_uri = Some(uri.clone());
            }
            _ => {}
        }
        response.items.push(ExtendedArtworkItem {
            category: entry.category.as_str(),
            uri,
        });
    }

    response
}

/// Runs [`scan_extended_artwork`] on the blocking pool: it lists and stats
/// directories, and the artist grid requests one per visible card, so on a
/// Tokio worker a burst of them stalls every async command. Kept apart from
/// the DB lookup so no pooled connection is held during the disk I/O.
async fn scan_extended_artwork_blocking(
    path: String,
    album: Option<String>,
) -> Result<ExtendedArtworkSet, String> {
    tokio::task::spawn_blocking(move || scan_extended_artwork(Path::new(&path), album.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

/// Keeps only album-level entries (dropping artist portrait/logo/fanart from
/// the parent directory) in hierarchy order.
fn album_level_artwork(set: ExtendedArtworkSet) -> ExtendedArtworkSet {
    ExtendedArtworkSet {
        entries: set
            .entries
            .into_iter()
            .filter(|e| e.category.is_album_level())
            .collect(),
    }
    .sorted()
}

/// Album-level slice of the hierarchical scan (#98/#757/#760) for one song's
/// album directory, exposed over IPC. Artist-level categories (portrait,
/// band logo, fanart banner) and media residing in parent directories are
/// excluded here so that the cover stack badge and "Open Images" count
/// represent only images belonging to the album (#855). There's no dedicated
/// "album" row in the schema — an album is just a group of songs sharing an
/// `album` value — so this is keyed on any one representative song from the
/// album rather than a synthetic album id; the frontend already has a
/// song's id in hand wherever it renders album art.
///
/// Computed on demand rather than cached: this is called from low-frequency
/// detail views (album hero, cover-stack hover), not per row of a
/// virtualized list, so a filesystem scan per call is cheap enough — no
/// schema/cache table added here. Revisit if a future caller needs this at
/// list-row frequency.
///
/// Only files that exist in the album folder are returned, so every counted
/// image is one "Open Images" can open. The fanart.tv disc art (#1277) lives
/// in the app's cover cache and is deliberately not included.
#[tauri::command]
pub async fn get_extended_artwork_for_song(
    state: State<'_, AppState>,
    song_id: i64,
) -> Result<ExtendedArtworkResponse, String> {
    let (path, album) = crate::db::run_blocking(&state.db, move |conn| {
        conn.query_row(
            "SELECT path, album FROM songs WHERE id = ?1",
            params![song_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                ))
            },
        )
        .map_err(anyhow::Error::from)
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(path) = path else {
        return Ok(ExtendedArtworkResponse::default());
    };

    let set = scan_extended_artwork_blocking(path, album).await?;
    Ok(build_extended_artwork_response(album_level_artwork(set)))
}

/// Artist-level slice of the same hierarchical scan (portrait, band logo,
/// fanart/backdrop banner only — album-level categories are excluded here
/// since they're not meaningful without a specific album in context).
/// Resolved via any one song credited to the artist (as `album_artist` or
/// `artist`), same rationale as `get_extended_artwork_for_song`.
#[tauri::command]
pub async fn get_extended_artwork_for_artist(
    state: State<'_, AppState>,
    artist: String,
) -> Result<ExtendedArtworkResponse, String> {
    let path = crate::db::run_blocking(&state.db, move |conn| {
        Ok(conn
            .query_row(
                "SELECT path FROM songs
                 WHERE (album_artist = ?1 COLLATE NOCASE OR artist = ?1 COLLATE NOCASE)
                   AND path IS NOT NULL
                 LIMIT 1",
                params![artist],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(path) = path else {
        return Ok(ExtendedArtworkResponse::default());
    };

    let set = scan_extended_artwork_blocking(path, None).await?;
    let artist_only = ExtendedArtworkSet {
        entries: set
            .entries
            .into_iter()
            .filter(|e| e.category.is_artist_level())
            .collect(),
    }
    .sorted();

    Ok(build_extended_artwork_response(artist_only))
}

/// Open a discovered artwork path with the OS's default image viewer, for
/// the cover-stack's "Open Images" hover action (#760). `path` is a real
/// filesystem path (not a `luminous-art://` URI) — the frontend resolves it
/// from an `ExtendedArtworkItem.uri`'s `local/` form before calling this.
#[tauri::command]
pub async fn open_artwork_path(app: tauri::AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::covermanager::ArtworkEntry;
    use std::path::PathBuf;

    #[test]
    fn test_build_extended_artwork_response_empty_set_has_no_uris() {
        let response = build_extended_artwork_response(ExtendedArtworkSet::default());
        assert_eq!(response.count, 0);
        assert_eq!(response.primary_uri, None);
        assert_eq!(response.artist_portrait_uri, None);
        assert_eq!(response.band_logo_uri, None);
        assert_eq!(response.fanart_uri, None);
        assert!(response.items.is_empty());
    }

    #[test]
    fn test_build_extended_artwork_response_primary_uri_is_top_ranked_entry() {
        let set = ExtendedArtworkSet {
            entries: vec![
                ArtworkEntry {
                    category: ArtworkCategory::PrimaryCover,
                    path: PathBuf::from("/music/Artist/Album/cover.jpg"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::BackCover,
                    path: PathBuf::from("/music/Artist/Album/back.jpg"),
                },
            ],
        };

        let response = build_extended_artwork_response(set);

        assert_eq!(response.count, 2);
        assert_eq!(
            response.primary_uri.as_deref(),
            Some("luminous-art://local//music/Artist/Album/cover.jpg")
        );
        assert_eq!(response.items[0].category, "primary_cover");
        assert_eq!(response.items[1].category, "back_cover");
    }

    #[test]
    fn test_build_extended_artwork_response_picks_first_match_per_artist_field() {
        // Two fanart-category files (e.g. `fanart.jpg` and a subfolder find
        // that also mapped to FanartBanner) — the response should surface
        // only the first one as `fanart_uri`, not overwrite it with the
        // second.
        let set = ExtendedArtworkSet {
            entries: vec![
                ArtworkEntry {
                    category: ArtworkCategory::ArtistPortrait,
                    path: PathBuf::from("/music/Artist/artist.jpg"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::BandLogo,
                    path: PathBuf::from("/music/Artist/logo.png"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::FanartBanner,
                    path: PathBuf::from("/music/Artist/fanart.jpg"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::FanartBanner,
                    path: PathBuf::from("/music/Artist/backdrop.jpg"),
                },
            ],
        };

        let response = build_extended_artwork_response(set);

        assert_eq!(
            response.artist_portrait_uri.as_deref(),
            Some("luminous-art://thumb//music/Artist/artist.jpg")
        );
        assert_eq!(
            response.band_logo_uri.as_deref(),
            Some("luminous-art://local//music/Artist/logo.png")
        );
        assert_eq!(
            response.fanart_uri.as_deref(),
            Some("luminous-art://local//music/Artist/fanart.jpg")
        );
        assert_eq!(response.count, 4);
    }

    #[test]
    fn test_album_scoped_filtering_excludes_parent_artist_folder_media() {
        let set = ExtendedArtworkSet {
            entries: vec![
                ArtworkEntry {
                    category: ArtworkCategory::PrimaryCover,
                    path: PathBuf::from("/music/Artist/Album/cover.jpg"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::BackCover,
                    path: PathBuf::from("/music/Artist/Album/back.jpg"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::ArtistPortrait,
                    path: PathBuf::from("/music/Artist/artist.jpg"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::BandLogo,
                    path: PathBuf::from("/music/Artist/logo.png"),
                },
                ArtworkEntry {
                    category: ArtworkCategory::FanartBanner,
                    path: PathBuf::from("/music/Artist/fanart.jpg"),
                },
            ],
        };

        let album_only = album_level_artwork(set);

        let response = build_extended_artwork_response(album_only);

        assert_eq!(response.count, 2);
        assert_eq!(
            response.primary_uri.as_deref(),
            Some("luminous-art://local//music/Artist/Album/cover.jpg")
        );
        assert_eq!(response.artist_portrait_uri, None);
        assert_eq!(response.band_logo_uri, None);
        assert_eq!(response.fanart_uri, None);
        assert_eq!(response.items.len(), 2);
        assert_eq!(response.items[0].category, "primary_cover");
        assert_eq!(response.items[1].category, "back_cover");
    }
}
