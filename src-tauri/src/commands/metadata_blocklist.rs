//! Commands for managing metadata rejections and conflict blocklist (#1581).

use crate::lyrics::{get_lyrics_for_song, LyricsManager, LyricsPayload};
use crate::metadata_blocklist::{MetadataBlocklist, MetadataRejection};
use crate::AppState;
use tauri::{AppHandle, Emitter, State};

/// Rejects the online lyrics currently associated with `song_id`, records
/// the provider in the metadata blocklist, and attempts to resolve alternative
/// lyrics from another online provider (or leaves them empty if none exist).
#[tauri::command]
pub async fn reject_song_lyrics(
    state: State<'_, AppState>,
    song_id: i64,
) -> Result<Option<LyricsPayload>, String> {
    let conn = state.db.pool.get().map_err(|e| e.to_string())?;

    let lyrics_source: Option<String> = conn
        .query_row(
            "SELECT lyrics_source FROM songs WHERE id = ?1",
            rusqlite::params![song_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    if let Some(ref source) = lyrics_source {
        let parsed_source =
            crate::lyrics::LyricsSource::from(source.trim().to_lowercase().as_str());
        // Record blocklist rejection for online providers
        if parsed_source.is_online() {
            MetadataBlocklist::reject(
                &conn,
                "song",
                &song_id.to_string(),
                "lyrics",
                parsed_source.as_str(),
                "*",
            )
            .map_err(|e| e.to_string())?;
        }
    }

    // If there was a sidecar lyrics file created automatically or saved, check if we need to remove sidecar
    // Usually sidecars are user files, so we only clear DB cached lyrics.
    conn.execute(
        "UPDATE songs SET lyrics = NULL, lyrics_source = NULL WHERE id = ?1",
        rusqlite::params![song_id],
    )
    .map_err(|e| e.to_string())?;
    drop(conn);

    // Attempt to resolve lyrics again with the rejected provider excluded
    let lyrics_manager = LyricsManager::new(crate::APP_USER_AGENT);
    match get_lyrics_for_song(&state.db, &lyrics_manager, song_id, true).await {
        Ok(payload) => Ok(Some(payload)),
        Err(_) => Ok(None),
    }
}

#[derive(Default)]
struct SongCoverInfo {
    artist: Option<String>,
    album: Option<String>,
    album_artist: Option<String>,
    album_key: Option<String>,
    art_automatic: Option<String>,
    art_manual: Option<String>,
    art_embedded: bool,
    art_unset: bool,
}

/// Rejects the downloaded remote cover art associated with `song_id`'s album,
/// records the rejection in the blocklist so automated lookups do not re-fetch
/// it, clears the cover from non-embedded sibling tracks of the album, and
/// deletes the cached image file once no song still references it.
///
/// The guard checks the passed `song_id`'s own cover provenance via
/// `covermanager::classify_art_source` (matching the Tag Editor button): if
/// that song does not currently have a remote cover (for example, it has
/// embedded, manual, folder, or no art), the call returns an error. When it
/// succeeds, sibling tracks that carry their own embedded cover art are left
/// untouched.
#[tauri::command]
pub async fn reject_album_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    song_id: i64,
) -> Result<(), String> {
    let conn = state.db.pool.get().map_err(|e| e.to_string())?;

    let song_cover = conn
        .query_row(
            "SELECT artist, album, album_artist, album_key, art_automatic, art_manual,
                    COALESCE(art_embedded, 0), COALESCE(art_unset, 0)
             FROM songs WHERE id = ?1",
            rusqlite::params![song_id],
            |row| {
                Ok(SongCoverInfo {
                    artist: row.get(0)?,
                    album: row.get(1)?,
                    album_artist: row.get(2)?,
                    album_key: row.get(3)?,
                    art_automatic: row.get(4)?,
                    art_manual: row.get(5)?,
                    art_embedded: row.get(6)?,
                    art_unset: row.get(7)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;

    let art_source = crate::covermanager::classify_art_source(
        song_cover.art_manual.as_deref(),
        song_cover.art_automatic.as_deref(),
        song_cover.art_embedded,
        song_cover.art_unset,
    );
    if art_source != crate::covermanager::CoverArtSource::Remote {
        return Err(match art_source {
            crate::covermanager::CoverArtSource::Embedded => {
                "Cannot reject embedded cover art".to_string()
            }
            _ => "No remote cover art to reject".to_string(),
        });
    }

    let key = song_cover.album_key.unwrap_or_else(|| {
        crate::album_key::album_key_for(
            song_cover.album.as_deref().unwrap_or(""),
            song_cover.album_artist.as_deref(),
            song_cover.artist.as_deref(),
            false,
        )
    });

    // Record blocklist entry for the album
    MetadataBlocklist::reject(&conn, "album", &key, "cover_art", "itunes", "*")
        .map_err(|e| e.to_string())?;

    // Also record for this specific song
    MetadataBlocklist::reject(
        &conn,
        "song",
        &song_id.to_string(),
        "cover_art",
        "itunes",
        "*",
    )
    .map_err(|e| e.to_string())?;

    // Clear art_automatic and set art_unset = 1 across sibling songs of this album
    let query_artist = song_cover.artist.unwrap_or_default();
    let query_album = song_cover.album.unwrap_or_default();
    conn.execute(
        "UPDATE songs SET art_automatic = NULL, art_unset = 1
         WHERE (album_key = ?1 OR (artist = ?2 COLLATE NOCASE AND album = ?3 COLLATE NOCASE))
           AND art_embedded = 0",
        rusqlite::params![key, query_artist, query_album],
    )
    .map_err(|e| e.to_string())?;

    if let Some(ref cached_filename) = song_cover.art_automatic {
        if cached_filename.starts_with(crate::covermanager::CACHED_ART_PREFIX) {
            crate::custom_cover::remove_if_unreferenced(
                &conn,
                state.cover_manager.covers_dir(),
                cached_filename,
            );
        }
    }

    let _ = app.emit("library-changed", ());

    Ok(())
}

/// List rejected metadata entries, optionally filtered by `entity_type` or `category`.
#[tauri::command]
pub async fn list_metadata_rejections(
    state: State<'_, AppState>,
    entity_type: Option<String>,
    category: Option<String>,
) -> Result<Vec<MetadataRejection>, String> {
    let conn = state.db.pool.get().map_err(|e| e.to_string())?;
    MetadataBlocklist::list_rejections(&conn, entity_type.as_deref(), None, category.as_deref())
        .map_err(|e| e.to_string())
}

/// Unblock a specific metadata rejection by its entry ID.
#[tauri::command]
pub async fn unblock_metadata_rejection(
    state: State<'_, AppState>,
    rejection_id: i64,
) -> Result<(), String> {
    let conn = state.db.pool.get().map_err(|e| e.to_string())?;
    MetadataBlocklist::unblock(&conn, rejection_id).map_err(|e| e.to_string())
}

/// Clear all rejections for a given entity and category.
#[tauri::command]
pub async fn clear_metadata_rejections(
    state: State<'_, AppState>,
    entity_type: String,
    entity_id: String,
    category: String,
) -> Result<(), String> {
    let conn = state.db.pool.get().map_err(|e| e.to_string())?;
    MetadataBlocklist::clear(&conn, &entity_type, &entity_id, &category).map_err(|e| e.to_string())
}
