use crate::{
    biomanager,
    collection::{CollectionScanner, WatcherPauseGuard},
    context::{
        dedupe_official_homepages, is_blacklisted_link_url, normalize_url_for_dedup,
        resolve_homepage_urls, ContextManager,
    },
    models::{
        AlbumItem, AlbumLink, AlbumProfile, ArtistItem, ArtistProfile, ArtistSocialLink, HomeItem,
        LibraryStats, MusicDirectory, PruneResult, Song, Tag, TopAlbumItem,
    },
    AppState,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub async fn add_directory(
    app: AppHandle,
    path: String,
    state: State<'_, AppState>,
) -> Result<MusicDirectory, String> {
    let recorded_path = path.clone();
    let res = crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.add_directory(&path)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Ok(conn) = state.db.pool.get() {
        crate::sync::sources::record_local_folder(&conn, &recorded_path);
    }
    crate::collection::library_folders_changed(app.clone(), &state);
    link_default_library_if_unchosen(app).await;
    Ok(res)
}

/// The Music folder for the welcome screen's "Quick start", when adding it is
/// safe and worthwhile (see [`crate::quick_start::offered_folder`]).
#[tauri::command]
pub async fn quick_start_folder(app: AppHandle) -> Result<Option<String>, String> {
    let music = app.path().audio_dir().ok();
    let home = app.path().home_dir().ok();
    let folder =
        tokio::task::spawn_blocking(move || crate::quick_start::offered_folder(music, home))
            .await
            .map_err(|e| e.to_string())?;
    Ok(folder.map(|path| path.to_string_lossy().into_owned()))
}

/// A lone watched folder becomes the default library unless the user has
/// chosen one (or chosen none) — see `hierarchy_sidecar::ensure_default`.
async fn link_default_library_if_unchosen(app: AppHandle) {
    let _ =
        tokio::task::spawn_blocking(move || crate::hierarchy_sidecar::ensure_default(&app)).await;
}

#[tauri::command]
pub async fn remove_directory(
    app: AppHandle,
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    // Detach first: the removal's reconcile must evict from the local DB
    // only, never from the shared hierarchy file it leaves behind (#1312).
    let detach_app = app.clone();
    let detach_path = path.clone();
    tokio::task::spawn_blocking(move || {
        crate::hierarchy_sidecar::on_directory_removed(&detach_app, &detach_path)
    })
    .await
    .map_err(|e| e.to_string())?;
    let recorded_path = path.clone();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.remove_directory(&path)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Ok(conn) = state.db.pool.get() {
        crate::sync::sources::record_local_folder_removed(&conn, &recorded_path);
    }
    crate::collection::library_folders_changed(app.clone(), &state);
    link_default_library_if_unchosen(app).await;
    Ok(())
}

/// Points watched folder `old_path` at `new_path` — the drive came back under
/// another letter, or the music moved — keeping every song's id, stats and
/// playlist membership (#1403). See `collection::relocate::relocate_root`.
#[tauri::command]
pub async fn relocate_directory(
    app: AppHandle,
    old_path: String,
    new_path: String,
    state: State<'_, AppState>,
) -> Result<crate::collection::relocate::RelocateResult, String> {
    let result = crate::db::run_blocking(&state.db, move |conn| {
        crate::collection::relocate::relocate_root(conn, Path::new(&old_path), Path::new(&new_path))
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(dir) = result.default_library.clone() {
        // Re-attach the hierarchy sidecar at its new location.
        let link_app = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Err(e) = crate::hierarchy_sidecar::set_default_library(&link_app, Some(dir)) {
                log::warn!("Couldn't re-attach the default library after relocating: {e:#}");
            }
        })
        .await;
    }
    crate::collection::library_folders_changed(app.clone(), &state);
    let _ = app.emit("library-changed", ());
    Ok(result)
}

/// Folders of files the user opened from outside the library that could be
/// added to it (#1871). Everything — unplugged drives, watched and dismissed
/// folders — is filtered here, so the UI shows exactly what comes back.
#[tauri::command]
pub async fn get_suggested_library_folders(
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<crate::collection::suggestions::SuggestedFolder>, String> {
    crate::db::run_blocking(&state.db, move |conn| {
        crate::collection::suggestions::suggested_folders(conn, limit)
    })
    .await
    .map_err(|e| e.to_string())
}

/// "Ignore folder" on one suggested folder. Emits `library-folder-suggestions-changed`
/// so every open surface refetches instead of assuming the write landed.
#[tauri::command]
pub async fn dismiss_library_folder_suggestion(
    app: AppHandle,
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::db::run_blocking(&state.db, move |conn| {
        crate::collection::suggestions::dismiss_folder(conn, &path)
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = app.emit("library-folder-suggestions-changed", ());
    Ok(())
}

/// "Reset" in Settings: every folder ignored with "Ignore folder" is offered
/// again. Does not change whether suggestions are on or off.
#[tauri::command]
pub async fn reset_library_folder_suggestion_dismissals(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::db::run_blocking(&state.db, crate::collection::suggestions::reset_dismissed)
        .await
        .map_err(|e| e.to_string())?;
    let _ = app.emit("library-folder-suggestions-changed", ());
    Ok(())
}

/// Whether folder suggestions are turned off (Settings toggle's source of truth).
#[tauri::command]
pub async fn get_library_folder_suggestions_hidden(
    state: State<'_, AppState>,
) -> Result<bool, String> {
    crate::db::run_blocking(&state.db, crate::collection::suggestions::is_hidden)
        .await
        .map_err(|e| e.to_string())
}

/// Turn folder suggestions off ("Hide suggestions") or back on (Settings).
/// Emits `library-folder-suggestions-changed` so the Home card and the
/// Settings row refetch. Per-folder "Ignore folder" dismissals are untouched.
#[tauri::command]
pub async fn set_library_folder_suggestions_hidden(
    app: AppHandle,
    hidden: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::db::run_blocking(&state.db, move |conn| {
        crate::collection::suggestions::set_hidden(conn, hidden)
    })
    .await
    .map_err(|e| e.to_string())?;
    let _ = app.emit("library-folder-suggestions-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn get_directories(state: State<'_, AppState>) -> Result<Vec<MusicDirectory>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), |scanner| {
        scanner.get_directories()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_directory_metadata(
    id: i64,
    nickname: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.update_directory_metadata(id, nickname, icon, color)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Ok(conn) = state.db.pool.get() {
        use rusqlite::OptionalExtension;
        if let Ok(Some(dir_path)) = conn
            .query_row(
                "SELECT path FROM directories WHERE id = ?1",
                rusqlite::params![id],
                |r| r.get::<_, String>(0),
            )
            .optional()
        {
            crate::sync::sources::record_local_folder(&conn, &dir_path);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn scan_directories(
    app: AppHandle,
    force: Option<bool>,
    reason: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let scanner = CollectionScanner::new(state.db.clone());
    scanner
        .scan_all(
            app,
            force.unwrap_or(false),
            false,
            crate::collection::ScanTrigger::from_reason(reason.as_deref()),
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Force re-reads embedded tags from disk for exactly these songs and
/// reconciles the DB to match, bypassing the mtime-skip a normal (non-force)
/// scan uses. Unlike the whole-library `scan_directories`, this is scoped to
/// a specific set of tracks, so a view like the album detail page can offer
/// a fast "resync from disk" action instead of only reloading whatever the
/// DB already has (which a plain library snapshot reload can't distinguish
/// from a genuine on-disk change — see #956). Remote songs (no local file)
/// and CUE-derived songs (tags live in the .cue sheet, not embedded — #78)
/// are skipped, same as the tag editor's other bulk-write paths.
#[tauri::command]
pub async fn rescan_songs(
    app: AppHandle,
    song_ids: Vec<i64>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let scanner = CollectionScanner::new(state.db.clone());
    if let Err(e) = scanner.merge_duplicate_songs() {
        log::warn!("Failed to merge duplicate songs during rescan_songs: {e}");
    }

    let paths: Vec<std::path::PathBuf> = crate::db::run_blocking(&state.db, move |conn| {
        let sql = format!(
            "SELECT {} FROM songs WHERE id = ?1",
            crate::collection::SONG_SELECT_COLS
        );
        Ok(song_ids
            .iter()
            .filter_map(|id| {
                conn.query_row(&sql, [id], crate::collection::row_to_song)
                    .ok()
            })
            .filter(|song| !song.source.is_remote() && song.cue_path.is_none())
            .filter_map(|song| song.path)
            .map(std::path::PathBuf::from)
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?;

    let scanner = CollectionScanner::new(state.db.clone());
    scanner
        .rescan_paths(&app, paths)
        .await
        .map_err(|e| e.to_string())?;

    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn prune_missing_songs(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<PruneResult, String> {
    let force_val = force.unwrap_or(false);
    let result = crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.prune_missing_songs_ext(force_val)
    })
    .await
    .map_err(|e| e.to_string())?;
    if !result.quarantined_incidents.is_empty() {
        let mut registry = state.mass_removal_registry.lock();
        for ctx in &result.quarantined_incidents {
            registry.register(ctx.incident.clone(), ctx.missing_song_ids.clone());
        }
    }
    Ok(result)
}

#[tauri::command]
pub fn get_pending_mass_removals(
    state: State<'_, AppState>,
) -> Vec<crate::models::MassRemovalIncident> {
    state.mass_removal_registry.lock().get_all()
}

#[tauri::command]
pub async fn resolve_mass_removal(
    app: AppHandle,
    state: State<'_, AppState>,
    incident_id: String,
    action: String,
) -> Result<(), String> {
    let ctx_opt = state.mass_removal_registry.lock().remove(&incident_id);
    if action == "keep" {
        log::info!("Mass removal incident {incident_id} dismissed by user; records preserved");
        return Ok(());
    }

    if action == "prune" {
        if let Some(ctx) = ctx_opt {
            let db_clone = state.db.clone();
            if !ctx.missing_song_ids.is_empty() {
                crate::collection::with_collection_scanner(db_clone, move |scanner| {
                    scanner.delete_songs_by_id(&ctx.missing_song_ids)
                })
                .await
                .map_err(|e| e.to_string())?;

                let _ = app.emit("library-changed", ());
            } else {
                crate::collection::with_collection_scanner(db_clone, move |scanner| {
                    scanner.prune_missing_songs_ext(true)
                })
                .await
                .map_err(|e| e.to_string())?;

                let _ = app.emit("library-changed", ());
            }
        } else {
            log::warn!("Mass removal incident {incident_id} not found in registry for prune");
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn get_library_stats(state: State<'_, AppState>) -> Result<LibraryStats, String> {
    let mut stats = crate::collection::with_collection_scanner(state.db.clone(), |scanner| {
        scanner.get_library_stats()
    })
    .await
    .map_err(|e| e.to_string())?;
    let cover_manager = state.cover_manager.clone();
    let usage = tokio::task::spawn_blocking(move || cover_manager.cache_usage())
        .await
        .map_err(|e| e.to_string())?;
    stats.album_art_bytes = usage.album_art_bytes as i64;
    stats.artist_art_bytes = usage.artist_art_bytes as i64;
    stats.thumbnail_bytes = usage.thumbnail_bytes as i64;
    Ok(stats)
}

/// Runs the backend-consistency steps a completed scan requires: persist
/// `last_scan_time`, resync the live playback queue with the DB (a scan can
/// repoint a moved file's path or drop a missing one out from under an
/// already-queued track), and resync auto-playlists (a scan can add new
/// genres/decades or shift which songs qualify). Callers no longer need to
/// remember to fire all three separately.
#[tauri::command]
pub async fn finish_scan(
    last_scan_time: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = state.db.clone();
    if let Err(e) = crate::db::run_blocking(&db, move |conn| {
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('last_scan_time', ?1)",
            [&last_scan_time],
        )?;
        Ok(())
    })
    .await
    {
        log::error!("Failed to persist last_scan_time: {e}");
    }

    if let Err(e) = crate::player::with_player(&state.player, |p| p.resync_queue_with_db()).await {
        log::error!("Failed to resync playback queue after scan: {e}");
    }

    crate::playlist::sync_all_auto_playlists_and_notify(&app)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_songs(
    query: String,
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    // No limit unless the caller asks for one: a capped result silently drops
    // matches of broad queries like `lossless:true` (SQLite: LIMIT -1 = all).
    let limit = limit.unwrap_or(-1);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.search_songs(&query, limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
pub struct LibrarySnapshot {
    pub songs: Vec<Song>,
    pub albums: Vec<AlbumItem>,
    pub artists: Vec<ArtistItem>,
    pub total_songs: i64,
}

/// The Collection view's "give me everything" read — songs, albums, and
/// artists always get refreshed together (initial load, post-scan, on
/// library-changed events), so callers no longer have to remember to fire
/// all three round trips themselves.
///
/// Supports optional `limit` and `offset` for progressive hydration (#1811)
/// to prevent frontend event-loop freeze on large libraries (35K+ tracks).
#[tauri::command]
pub async fn get_library_snapshot(
    limit: Option<i64>,
    offset: Option<i64>,
    state: State<'_, AppState>,
) -> Result<LibrarySnapshot, String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        let lim = limit.unwrap_or(-1);
        let off = offset.unwrap_or(0);
        let songs = scanner.get_songs(lim, off)?;
        let total_songs = if lim >= 0 {
            scanner.get_song_count()?
        } else {
            songs.len() as i64
        };
        Ok(LibrarySnapshot {
            songs,
            albums: scanner.get_albums()?,
            artists: scanner.get_artists()?,
            total_songs,
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// Paginated read for available library songs ordered by the library index (#1811).
#[tauri::command]
pub async fn get_songs(
    limit: i64,
    offset: i64,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs(limit, offset)
    })
    .await
    .map_err(|e| e.to_string())
}

/// The songs `song_ids` name, in that order; ids with no song are left out.
#[tauri::command]
pub async fn get_songs_by_ids(
    song_ids: Vec<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_ids(&song_ids)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_by_album(
    album: String,
    album_key: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_album_with_key(&album, album_key.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_by_artist(
    artist: String,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_artist(&artist)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_compilations_by_artist(
    artist: String,
    state: State<'_, AppState>,
) -> Result<Vec<AlbumItem>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_compilations_by_artist(&artist)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_favourite_songs(state: State<'_, AppState>) -> Result<Vec<Song>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), |scanner| {
        scanner.get_favourite_songs()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_recently_added_songs(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let limit = limit.unwrap_or(50);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_recently_added_songs(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_most_played_songs(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let limit = limit.unwrap_or(50);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_most_played_songs(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_top_artists(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<ArtistItem>, String> {
    let limit = limit.unwrap_or(10);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_top_artists(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_recently_played(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<HomeItem>, String> {
    let limit = limit.unwrap_or(10);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_recently_played(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_recently_played_songs(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let limit = limit.unwrap_or(100);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_recently_played_songs(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_play_history(state: State<'_, AppState>) -> Result<(), String> {
    let result = crate::collection::with_collection_scanner(state.db.clone(), |scanner| {
        scanner.clear_play_history()
    })
    .await
    .map_err(|e| e.to_string());
    if result.is_ok() {
        state.mixes.invalidate(&state.db).await;
    }
    result
}

#[tauri::command]
pub async fn get_recently_added(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<HomeItem>, String> {
    let limit = limit.unwrap_or(10);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_recently_added(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_featured_albums(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<HomeItem>, String> {
    let limit = limit.unwrap_or(10);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_featured_albums(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_top_albums(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<TopAlbumItem>, String> {
    let limit = limit.unwrap_or(10);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_top_albums(limit)
    })
    .await
    .map_err(|e| e.to_string())
}

fn is_generated_tags_section(section: &str) -> bool {
    let trimmed = section.trim();
    if let Some(rest) = trimmed.strip_prefix("## Tags") {
        let lines: Vec<&str> = rest
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        !lines.is_empty() && lines.iter().all(|l| l.starts_with("- "))
    } else {
        false
    }
}

fn is_generated_links_section(section: &str) -> bool {
    let trimmed = section.trim();
    if let Some(rest) = trimmed.strip_prefix("## Links") {
        let lines: Vec<&str> = rest
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        !lines.is_empty() && lines.iter().all(|l| l.starts_with("- "))
    } else {
        false
    }
}

fn strip_trailing_links_section(text: &str) -> &str {
    let trimmed = text.trim_end();
    if let Some(pos) = trimmed.rfind("\n## Links") {
        let section = &trimmed[pos + 1..];
        if is_generated_links_section(section) {
            return trimmed[..pos].trim_end();
        }
    } else if trimmed.starts_with("## Links") && is_generated_links_section(trimmed) {
        return "";
    }
    trimmed
}

fn strip_trailing_tags_section(text: &str) -> &str {
    let trimmed = text.trim_end();
    if let Some(pos) = trimmed.rfind("\n## Tags") {
        let section = &trimmed[pos + 1..];
        if is_generated_tags_section(section) {
            return trimmed[..pos].trim_end();
        }
    } else if trimmed.starts_with("## Tags") && is_generated_tags_section(trimmed) {
        return "";
    }
    trimmed
}

/// Extracts the prose portion of a sidecar file's content.
///
/// In older Luminous versions, sidecars mirrored the whole profile by appending
/// generated `## Tags` and `## Links` sections. To maintain backward compatibility
/// with existing sidecars on disk, any trailing generated `## Links` or `## Tags`
/// section produced by the old writer is stripped on read.
///
/// Unlike the legacy extractor which truncated at the very first `## ` heading,
/// any headings authored by the user (e.g. `## Biography`, `### Discography`)
/// are preserved in full.
fn extract_bio_prose(content: &str) -> Option<String> {
    let without_links = strip_trailing_links_section(content);
    let without_tags = strip_trailing_tags_section(without_links);
    let trimmed = without_tags.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// The bio from the first of `folders` that has `filename`, returning only its
/// prose portion (see `extract_bio_prose`).
fn read_bio_sidecar(folders: &[PathBuf], filename: &str) -> Option<String> {
    folders
        .iter()
        .find_map(|dir| biomanager::read_bio(dir, filename))
        .and_then(|content| extract_bio_prose(&content))
}

/// Where `filename` is, or would be created: the folder that already has one,
/// else the first folder that's on disk.
fn bio_sidecar_path(folders: &[PathBuf], filename: &str) -> Option<PathBuf> {
    let path = |dir: &PathBuf| dir.join(filename);
    folders
        .iter()
        .map(path)
        .find(|p| p.is_file())
        .or_else(|| folders.iter().find(|dir| dir.is_dir()).map(path))
}

/// What saving a profile means for its `.md` sidecar file.
#[derive(Debug, PartialEq, Eq)]
enum SidecarUpdate {
    Write(String),
    /// The save cleared a stored bio.
    Remove,
    /// There was no bio before or after. A file on disk may be hand-written and
    /// not read yet, so it is left alone (#3133).
    Keep,
}

impl SidecarUpdate {
    /// From the sidecar text of the profile as stored before and after a save.
    fn between(before: Option<String>, after: Option<String>) -> Self {
        match (before, after) {
            (_, Some(text)) => Self::Write(text),
            (Some(_), None) => Self::Remove,
            (None, None) => Self::Keep,
        }
    }
}

/// Mirrors a saved bio or description to its sidecar file, so the folder stays
/// portable across Luminous instances (see `biomanager.rs`). `folders` are the
/// artist's or album's, best first. Removing takes the file from every one of
/// them, so a second copy can't bring it back; with no folder, the text stays
/// in the database only. Failures are logged, not propagated — the DB write is
/// what the caller actually depends on.
fn write_bio_sidecar(folders: &[PathBuf], filename: &str, update: &SidecarUpdate, key: &str) {
    let result = match update {
        SidecarUpdate::Write(text) => bio_sidecar_path(folders, filename)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .map_or(Ok(()), |dir| biomanager::write_bio(&dir, filename, text)),
        SidecarUpdate::Remove => folders
            .iter()
            .try_for_each(|dir| biomanager::remove_bio(dir, filename)),
        SidecarUpdate::Keep => return,
    };
    if let Err(e) = result {
        log::warn!("Failed to sync {} for '{}': {}", filename, key, e);
    }
}

/// Returns the trimmed text if non-empty, used to mirror profile bio and
/// description prose verbatim to `artist.md` / `album.md` sidecars.
fn non_empty_trimmed(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Retrieve an artist's customizable profile (#473). If the DB has no bio
/// saved yet, this adopts one from an `artist.md` sidecar file sitting next
/// to the artist's music, if present, persisting it to the DB so subsequent
/// reads don't need to touch the filesystem.
#[tauri::command]
pub async fn get_artist_profile(
    artist: String,
    state: State<'_, AppState>,
) -> Result<ArtistProfile, String> {
    crate::db::run_blocking(&state.db, move |conn| {
        let mut profile = crate::profiles::get_artist_profile(conn, &artist)?;

        // Self-heal a bio value polluted by an earlier bug where the whole
        // sidecar file — including its generated "## Tags"/"## Links" sections —
        // was adopted as the bio text instead of just its prose.
        let cleaned_bio = profile.bio.as_deref().and_then(extract_bio_prose);
        if cleaned_bio != profile.bio {
            profile.bio = cleaned_bio;
            let _ =
                crate::profiles::set_artist_bio(conn, &profile.artist_key, profile.bio.as_deref());
        }

        if profile.bio.is_none() {
            let folders = crate::artist_folder::artist_folders(conn, &artist)?;
            if let Some(bio) = read_bio_sidecar(&folders, biomanager::ARTIST_BIO_FILENAME) {
                profile.bio = Some(bio);
                let _ = crate::profiles::set_artist_bio(
                    conn,
                    &profile.artist_key,
                    profile.bio.as_deref(),
                );
            }
        }

        Ok(profile)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Saves an artist profile and mirrors it to the `artist.md` sidecar, shared
/// by `set_artist_profile` (a user's manual edit) and `retrieve_artist_details`
/// (a MusicBrainz-sourced link merge) so both go through the same
/// persistence path — same convention as `save_album_profile_with_sidecar`.
fn save_artist_profile_with_sidecar(
    conn: &rusqlite::Connection,
    profile: &ArtistProfile,
) -> anyhow::Result<ArtistProfile> {
    let stored = crate::profiles::get_artist_profile(conn, &profile.artist_key)?;
    let saved = crate::profiles::set_artist_profile(conn, profile)?;

    let update = SidecarUpdate::between(
        non_empty_trimmed(stored.bio.as_deref()),
        non_empty_trimmed(saved.bio.as_deref()),
    );
    if update != SidecarUpdate::Keep {
        let folders = crate::artist_folder::artist_folders(conn, &saved.artist_key)?;
        write_bio_sidecar(
            &folders,
            biomanager::ARTIST_BIO_FILENAME,
            &update,
            &saved.artist_key,
        );
    }

    Ok(saved)
}

/// Applies a user's edit to the stored artist profile. The editor only sends
/// the fields it shows, so everything the app fetched itself (MBID, fanart.tv
/// images and their attempted flags, `details_fetched`) is kept from the
/// stored row instead of being reset by the upsert (#1286) — same as
/// `merge_album_profile_edit`.
fn merge_artist_profile_edit(stored: ArtistProfile, edit: ArtistProfile) -> ArtistProfile {
    ArtistProfile {
        artist_key: edit.artist_key,
        website: edit.website,
        tags: edit.tags,
        social_links: edit.social_links,
        bio: edit.bio,
        country: edit.country,
        ..stored
    }
}

/// Merges newly fetched MusicBrainz homepage and social-link relations onto the
/// *latest* stored `ArtistProfile` (re-read under the DB lock after network
/// calls complete), so concurrent external writes to `tags`, `bio`, or image
/// columns are never overwritten by a stale pre-fetch snapshot (#2094).
fn merge_artist_details_retrieval(
    mut stored: ArtistProfile,
    artist: &str,
    artist_mbid: &str,
    official_homepages: &[String],
    mut fetched_links: Vec<ArtistSocialLink>,
    country: Option<&str>,
) -> (ArtistProfile, usize) {
    stored.artist_key = artist.to_string();
    stored.details_fetched = true;
    // A hand-entered country always wins; MusicBrainz only fills a blank (#2095).
    if stored.country.as_deref().is_none_or(str::is_empty) {
        stored.country = crate::profiles::normalize_country_code(country);
    }
    if stored.musicbrainz_artist_id.is_none() {
        stored.musicbrainz_artist_id = Some(artist_mbid.to_string());
    }

    // Re-derive the full set of homepage URLs — the current primary website,
    // any secondary ones already saved as "website" social links, plus
    // whatever's freshly fetched — deduped and with a live homepage
    // preferred over a web.archive.org snapshot (only ever a fallback
    // reference for a site that's gone offline). Recomputing primary vs.
    // secondary from the *whole* known set on every run, rather than only
    // reconciling against what was freshly fetched, means re-running this
    // action heals stale ordering/duplication left by an earlier run
    // instead of layering more on top of it (#1123).
    let mut known_homepage_urls: Vec<String> = stored.website.iter().cloned().collect();
    known_homepage_urls.extend(
        stored
            .social_links
            .iter()
            .filter(|l| l.platform == "website")
            .map(|l| l.handle_or_url.clone()),
    );
    let new_homepages_count = official_homepages
        .iter()
        .filter(|url| !known_homepage_urls.contains(url))
        .count();

    let mut all_homepages = known_homepage_urls;
    for url in official_homepages {
        if !all_homepages.contains(url) {
            all_homepages.push(url.clone());
        }
    }
    let mut all_homepages = resolve_homepage_urls(all_homepages);

    stored.social_links.retain(|l| l.platform != "website");
    stored.website = None;
    if !all_homepages.is_empty() {
        stored.website = Some(all_homepages.remove(0));
    }
    for url in all_homepages {
        fetched_links.push(ArtistSocialLink {
            platform: "website".to_string(),
            handle_or_url: url,
        });
    }

    let mut added_count = new_homepages_count;
    let existing_links =
        dedupe_links_by_platform_and_url(std::mem::take(&mut stored.social_links), |l| {
            (l.platform.as_str(), l.handle_or_url.as_str())
        });
    let (merged_links, links_added) = merge_artist_social_links(existing_links, fetched_links);
    stored.social_links = merged_links;
    added_count += links_added;

    (stored, added_count)
}

/// Image-only delta produced by `retrieve_artist_image` during its async
/// download phase, applied to a freshly re-read `ArtistProfile` under the DB
/// lock so concurrent external writes to `tags`, `bio`, or links are preserved
/// (#2094).
#[derive(Default)]
struct ArtistImageUpdate {
    artist_mbid: String,
    /// `Some((cached_filename_or_none_if_sidecar, source))` when a photo was saved.
    photo: Option<(Option<String>, String)>,
    mark_photo_fetched: bool,
    /// `Some(Some(filename))` if cached, `Some(None)` if saved as sidecar.
    logo_filename: Option<Option<String>>,
    mark_logo_fetched: bool,
    /// `Some(Some(filename))` if cached, `Some(None)` if saved as sidecar or cleared.
    background_filename: Option<Option<String>>,
    mark_background_fetched: bool,
}

fn merge_artist_image_retrieval(
    mut stored: ArtistProfile,
    artist: &str,
    update: ArtistImageUpdate,
) -> ArtistProfile {
    stored.artist_key = artist.to_string();
    if stored.musicbrainz_artist_id.is_none() {
        stored.musicbrainz_artist_id = Some(update.artist_mbid);
    }
    if let Some((filename, source)) = update.photo {
        stored.fetched_image_filename = filename;
        stored.fetched_image_source = Some(source);
    }
    if update.mark_photo_fetched {
        stored.image_fetched = true;
    }
    if let Some(logo_filename) = update.logo_filename {
        stored.fetched_logo_filename = logo_filename;
    }
    if update.mark_logo_fetched {
        stored.logo_fetched = true;
    }
    if let Some(background_filename) = update.background_filename {
        stored.fetched_background_filename = background_filename;
    }
    if update.mark_background_fetched {
        stored.background_fetched = true;
    }
    stored
}

#[tauri::command]
pub async fn set_artist_profile(
    profile: ArtistProfile,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ArtistProfile, String> {
    // The artist.md sidecar write below is app-driven, not an external
    // change — without this, the realtime watcher can pick up the write
    // (or the directory-level change notification it triggers on some
    // platforms) and kick off a redundant full rescan on top of the
    // in-memory update this command's return value already applies (#1123).
    let _watcher_pause_guard = WatcherPauseGuard::new(Arc::clone(&state.watcher_paused));
    let saved = crate::db::run_blocking(&state.db, move |conn| {
        let stored = crate::profiles::get_artist_profile(conn, &profile.artist_key)?;
        save_artist_profile_with_sidecar(conn, &merge_artist_profile_edit(stored, profile))
    })
    .await
    .map_err(|e| e.to_string())?;

    // Smart playlists match on an artist's tags and country, which live on the
    // profile, so an edit can move songs in or out of them. `library-changed`
    // and `song-stats-changed` are the only events that reconcile them, and
    // neither fires for a profile save.
    crate::playlist::reconcile_and_sync(app).await;

    Ok(saved)
}

#[tauri::command]
pub async fn get_all_artist_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<ArtistProfile>, String> {
    crate::db::run_blocking(&state.db, crate::profiles::get_all_artist_profiles)
        .await
        .map_err(|e| e.to_string())
}

/// Retrieve an album's bio profile, adopting one from an `album.md` sidecar
/// file next to the album's songs (same convention as `cover.jpg`) if the DB
/// doesn't have one saved yet.
#[tauri::command]
pub async fn get_album_profile(
    album: String,
    state: State<'_, AppState>,
) -> Result<AlbumProfile, String> {
    let db = state.db.clone();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        let conn = db.pool.get()?;
        let mut profile = crate::profiles::get_album_profile(&conn, &album)?;

        // Self-heal a description value polluted by an earlier bug — see the
        // matching comment in `get_artist_profile`.
        let cleaned_description = profile.description.as_deref().and_then(extract_bio_prose);
        if cleaned_description != profile.description {
            profile.description = cleaned_description;
            if let Ok(saved) = crate::profiles::set_album_profile(&conn, &profile) {
                profile = saved;
            }
        }

        if profile.description.is_none() {
            let folders = scanner.get_album_folders(&album).unwrap_or_default();
            if let Some(description) = read_bio_sidecar(&folders, biomanager::ALBUM_BIO_FILENAME) {
                profile.description = Some(description);
                if let Ok(saved) = crate::profiles::set_album_profile(&conn, &profile) {
                    profile = saved;
                }
            }
        }

        Ok(profile)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Saves an album profile and mirrors it to the `album.md` sidecar, shared
/// by `set_album_profile` (a user's manual edit) and `retrieve_album_details`
/// (a MusicBrainz-sourced link merge) so both go through the same
/// persistence path.
fn save_album_profile_with_sidecar(
    scanner: &CollectionScanner,
    conn: &rusqlite::Connection,
    profile: &AlbumProfile,
) -> anyhow::Result<AlbumProfile> {
    let stored = crate::profiles::get_album_profile(conn, &profile.album_key)?;
    let saved = crate::profiles::set_album_profile(conn, profile)?;

    let update = SidecarUpdate::between(
        non_empty_trimmed(stored.description.as_deref()),
        non_empty_trimmed(saved.description.as_deref()),
    );
    if update != SidecarUpdate::Keep {
        let folders = scanner
            .get_album_folders(&saved.album_key)
            .unwrap_or_default();
        write_bio_sidecar(
            &folders,
            biomanager::ALBUM_BIO_FILENAME,
            &update,
            &saved.album_key,
        );
    }

    Ok(saved)
}

/// Applies a user's edit to the stored album profile. The editor only sends
/// the fields it shows, so everything the app fetched itself (fanart.tv
/// images and their attempted flags, `details_fetched`) is kept from the
/// stored row instead of being reset by the upsert (#1277).
fn merge_album_profile_edit(stored: AlbumProfile, edit: AlbumProfile) -> AlbumProfile {
    AlbumProfile {
        album_key: edit.album_key,
        artist_key: edit.artist_key,
        description: edit.description,
        website: edit.website,
        links: edit.links,
        ..stored
    }
}

#[tauri::command]
pub async fn set_album_profile(
    profile: AlbumProfile,
    state: State<'_, AppState>,
) -> Result<AlbumProfile, String> {
    // See `set_artist_profile`'s matching guard — same reasoning, for
    // `album.md` (#1123).
    let _watcher_pause_guard = WatcherPauseGuard::new(Arc::clone(&state.watcher_paused));
    let db = state.db.clone();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        let conn = db.pool.get()?;
        let stored = crate::profiles::get_album_profile(&conn, &profile.album_key)?;
        save_album_profile_with_sidecar(scanner, &conn, &merge_album_profile_edit(stored, profile))
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_all_album_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<AlbumProfile>, String> {
    crate::db::run_blocking(&state.db, crate::profiles::get_all_album_profiles)
        .await
        .map_err(|e| e.to_string())
}

/// Resolves the path for a bio sidecar file, creating it with
/// `current_content` (or empty if `None`) when it does not exist yet.
/// Performs synchronous filesystem I/O and must run on a blocking thread.
fn ensure_bio_sidecar_file(
    folders: &[PathBuf],
    filename: &str,
    current_content: Option<String>,
    missing_msg: &str,
) -> Result<PathBuf, String> {
    let sidecar_path =
        bio_sidecar_path(folders, filename).ok_or_else(|| missing_msg.to_string())?;

    if !sidecar_path.exists() {
        let dir = sidecar_path
            .parent()
            .ok_or_else(|| missing_msg.to_string())?;
        let content_to_write = current_content.unwrap_or_default();
        biomanager::write_bio(dir, filename, &content_to_write).map_err(|e| e.to_string())?;
    }

    Ok(sidecar_path)
}

/// Ensures the sidecar file exists (on a blocking thread) and opens it in the
/// OS default editor.
async fn open_bio_sidecar(
    app: &AppHandle,
    folders: Vec<PathBuf>,
    filename: &'static str,
    current_content: Option<String>,
    missing_msg: &'static str,
) -> Result<String, String> {
    let sidecar_path = tokio::task::spawn_blocking(move || {
        ensure_bio_sidecar_file(&folders, filename, current_content, missing_msg)
    })
    .await
    .map_err(|e| e.to_string())??;

    let path_str = sidecar_path.to_string_lossy().to_string();
    app.opener()
        .open_path(&path_str, None::<&str>)
        .map_err(|e| e.to_string())?;

    Ok(path_str)
}

/// Reads the first matching bio sidecar file on a blocking thread.
async fn read_bio_sidecar_blocking(
    folders: Vec<PathBuf>,
    filename: &'static str,
) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || read_bio_sidecar(&folders, filename))
        .await
        .map_err(|e| e.to_string())
}

/// Opens an artist's `artist.md` bio sidecar file in the OS default editor.
/// If the file does not exist yet on disk, writes `current_content` first.
#[tauri::command]
pub async fn open_artist_bio_file(
    app: AppHandle,
    artist: String,
    current_content: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let folders = crate::db::run_blocking(&state.db, move |conn| {
        crate::artist_folder::artist_folders(conn, &artist)
    })
    .await
    .map_err(|e| e.to_string())?;

    open_bio_sidecar(
        &app,
        folders,
        biomanager::ARTIST_BIO_FILENAME,
        current_content,
        "No folder on disk belongs to this artist alone.",
    )
    .await
}

/// Reads the current content of an artist's `artist.md` sidecar file from disk.
#[tauri::command]
pub async fn read_artist_bio_file(
    artist: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let folders = crate::db::run_blocking(&state.db, move |conn| {
        crate::artist_folder::artist_folders(conn, &artist)
    })
    .await
    .map_err(|e| e.to_string())?;

    read_bio_sidecar_blocking(folders, biomanager::ARTIST_BIO_FILENAME).await
}

/// Opens an album's `album.md` bio sidecar file in the OS default editor.
/// If the file does not exist yet on disk, writes `current_content` first.
#[tauri::command]
pub async fn open_album_bio_file(
    app: AppHandle,
    album: String,
    current_content: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let folders = crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_album_folders(&album)
    })
    .await
    .map_err(|e| e.to_string())?;

    open_bio_sidecar(
        &app,
        folders,
        biomanager::ALBUM_BIO_FILENAME,
        current_content,
        "No folder on disk for this album.",
    )
    .await
}

/// Reads the current content of an album's `album.md` sidecar file from disk.
#[tauri::command]
pub async fn read_album_bio_file(
    album: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let folders = crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_album_folders(&album)
    })
    .await
    .map_err(|e| e.to_string())?;

    read_bio_sidecar_blocking(folders, biomanager::ALBUM_BIO_FILENAME).await
}

/// Shared domain blacklist for external links (artist social links, album release links).
/// URLs matching these domains are filtered out during metadata retrieval.
/// Maps a MusicBrainz release-group `url-rels` relation type to the album
/// link platform id we render it under. Only the relation types the album
/// details overflow menu's "Retrieve Album Details" action is scoped to
/// (Discogs, AllMusic, Wikidata, lyrics sites, other databases) are
/// recognized — MusicBrainz returns many more relation types (streaming,
/// purchase links, etc.) that are out of scope here and are simply dropped.
/// URLs matching blacklisted domains (such as rateyourmusic.com or x.com/twitter.com)
/// return `None`.
fn platform_for_release_group_rel_type(rel_type: &str, url: &str) -> Option<&'static str> {
    if is_blacklisted_link_url(url) {
        return None;
    }
    match rel_type {
        "discogs" => Some("discogs"),
        "allmusic" => Some("allmusic"),
        "wikidata" => Some("wikidata"),
        "lyrics" => Some("lyrics"),
        "other databases" => Some("other_databases"),
        _ => None,
    }
}

/// Drops any later link that's a same-platform, equivalent-URL (see
/// `normalize_url_for_dedup`) repeat of an earlier one, keeping the first
/// occurrence. `merge_album_links`/`merge_artist_social_links` only guard
/// against a *newly fetched* link duplicating something already saved —
/// they don't touch the pre-existing list itself, so a link list saved by
/// an earlier version of "Retrieve Album/Artist Details" (before this
/// equivalence check existed) could already hold two URL-form variants of
/// the same link side by side. Callers run this over `existing` before
/// merging so re-running the retrieval action heals that stale duplication
/// instead of only preventing new instances of it (#1123).
fn dedupe_links_by_platform_and_url<T>(links: Vec<T>, key: impl Fn(&T) -> (&str, &str)) -> Vec<T> {
    let mut seen = std::collections::HashSet::new();
    links
        .into_iter()
        .filter(|link| {
            let (platform, url) = key(link);
            seen.insert((platform.to_string(), normalize_url_for_dedup(url)))
        })
        .collect()
}

/// Appends `fetched` links onto `existing`, skipping any that are already
/// present (same platform and an equivalent URL, see
/// `normalize_url_for_dedup`) so re-running "Retrieve Album Details" is
/// idempotent rather than piling up duplicates. Multiple links of the
/// same platform (e.g. several lyrics sites) are intentionally allowed to
/// coexist.
fn merge_album_links(
    mut existing: Vec<AlbumLink>,
    fetched: Vec<AlbumLink>,
) -> (Vec<AlbumLink>, usize) {
    let mut added = 0;
    for link in fetched {
        let already_present = existing.iter().any(|l| {
            l.platform == link.platform
                && normalize_url_for_dedup(&l.handle_or_url)
                    == normalize_url_for_dedup(&link.handle_or_url)
        });
        if !already_present {
            existing.push(link);
            added += 1;
        }
    }
    (existing, added)
}

#[derive(Serialize, Clone, Debug)]
pub struct AlbumDetailsRetrievalResult {
    pub profile: AlbumProfile,
    pub added_count: usize,
    /// The album's representative artist's profile, freshly read after this
    /// command's `musicbrainz_artist_id` backfill (#1123) — `None` only when
    /// no representative artist could be resolved for the album. Always
    /// populated (not just when the backfill actually changed something) so
    /// the frontend can refresh its cached artist profile unconditionally
    /// and never show a stale `musicbrainz_artist_id` on the artist page
    /// after running this action, regardless of whether this particular run
    /// was the one that set it.
    pub artist_profile: Option<ArtistProfile>,
}

/// The album detail overflow menu's "Retrieve Album Details" action: looks
/// up the album's representative MusicBrainz release-group MBID, fetches
/// its `url-rels` relations, and merges the ones we recognize (Discogs,
/// AllMusic, Wikidata, lyrics, other databases) into the album's curated
/// link list — the same `album_profiles.links` the manual editor and the
/// derived ListenBrainz link already render (#950).
fn resolve_album_lookup_key(album: &str, album_key: Option<String>) -> String {
    album_key
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| album.to_string())
}

#[tauri::command]
pub async fn retrieve_album_details(
    album: String,
    album_key: Option<String>,
    state: State<'_, AppState>,
) -> Result<AlbumDetailsRetrievalResult, String> {
    // See `set_artist_profile`'s matching guard — same reasoning, for the
    // `album.md`/`artist.md` sidecar writes this command can trigger (#1123).
    let _watcher_pause_guard = WatcherPauseGuard::new(Arc::clone(&state.watcher_paused));
    let enrichment_enabled = crate::db::run_blocking(&state.db, |conn| {
        Ok(crate::network_policy::is_online_enabled(conn))
    })
    .await
    .unwrap_or(true);
    if !enrichment_enabled {
        return Err("Online context enrichment is disabled".to_string());
    }

    let lookup_key = resolve_album_lookup_key(&album, album_key);
    let key_for_lookup = lookup_key.clone();
    let db = state.db.clone();
    let (release_group_id, current_profile) =
        crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
            let release_group_id =
                scanner.get_representative_release_group_id_for_album(&key_for_lookup)?;
            let conn = db.pool.get()?;
            let profile = crate::profiles::get_album_profile(&conn, &key_for_lookup)?;
            Ok((release_group_id, profile))
        })
        .await
        .map_err(|e| e.to_string())?;

    let Some(release_group_id) = release_group_id else {
        return Err(
            "No MusicBrainz release group ID found for this album — tag it with Picard first."
                .to_string(),
        );
    };

    let relations = ContextManager::new()
        .fetch_musicbrainz_release_group_relations(&release_group_id)
        .await
        .map_err(|e| e.to_string())?;

    let fetched_links: Vec<AlbumLink> = relations
        .relations
        .into_iter()
        .filter_map(|(rel_type, url)| {
            platform_for_release_group_rel_type(&rel_type, &url).map(|platform| AlbumLink {
                platform: platform.to_string(),
                handle_or_url: url,
            })
        })
        .collect();

    let mut updated_profile = current_profile;
    updated_profile.album_key = lookup_key.clone();
    updated_profile.details_fetched = true;
    let existing_links =
        dedupe_links_by_platform_and_url(std::mem::take(&mut updated_profile.links), |l| {
            (l.platform.as_str(), l.handle_or_url.as_str())
        });
    let (merged_links, added_count) = merge_album_links(existing_links, fetched_links);
    updated_profile.links = merged_links;

    let db = state.db.clone();
    let profile = crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        let conn = db.pool.get()?;
        save_album_profile_with_sidecar(scanner, &conn, &updated_profile)
    })
    .await
    .map_err(|e| e.to_string())?;

    // Backfill the album's artist's MusicBrainz ID from the release-group's
    // `artist-credit` (#1123) — the same MBID "Retrieve Artist Details"/
    // "Retrieve Artist Image" need, captured here so they work without
    // depending on a song having a usable tagged MBID. Always re-reads (and
    // returns) the artist's profile, backfilled or not, so the frontend can
    // refresh its cached copy — without this, the artist page can keep
    // showing a stale (missing) `musicbrainz_artist_id` until the whole
    // library's profile cache happens to reload. Best-effort: this is a
    // bonus of the album lookup, not the reason it was run, so a failure
    // here doesn't fail the command.
    let artist_credit_id = relations.artist_credit_ids.into_iter().next();
    let key_for_artist_lookup = lookup_key;
    let db = state.db.clone();
    let artist_profile =
        crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
            let Some(artist_key) =
                scanner.get_representative_artist_for_album(&key_for_artist_lookup)?
            else {
                return Ok(None);
            };
            let conn = db.pool.get()?;
            let mut artist_profile = crate::profiles::get_artist_profile(&conn, &artist_key)?;
            if let Some(artist_credit_id) = artist_credit_id {
                if artist_profile.musicbrainz_artist_id.is_none() {
                    crate::profiles::set_artist_mbid(
                        &conn,
                        &artist_profile.artist_key,
                        &artist_credit_id,
                    )?;
                    artist_profile.musicbrainz_artist_id = Some(artist_credit_id);
                }
            }
            Ok(Some(artist_profile))
        })
        .await
        .unwrap_or(None);

    Ok(AlbumDetailsRetrievalResult {
        profile,
        added_count,
        artist_profile,
    })
}

/// Maps a MusicBrainz artist `url-rels` relation type to the artist social
/// link platform id we render it under (#1123). Only the relation types the
/// artist detail overflow menu's "Retrieve Artist Details" action is scoped
/// to (Discogs, AllMusic, Wikidata, IMDb, official homepage, and the common
/// social platforms already in `SOCIAL_PLATFORMS`) are recognized —
/// MusicBrainz returns many more relation types (streaming, purchase links,
/// etc.) that are out of scope here and are simply dropped. MusicBrainz
/// groups most social platforms under one generic "social network" relation
/// type, so those are further disambiguated by the link's own domain.
/// "official homepage" isn't mapped here — it's handled separately, routed
/// into `ArtistProfile.website` rather than the social link list, so it
/// keeps rendering as the artist's primary site instead of one more icon
/// among the social links (#1123).
fn platform_for_artist_rel_type(rel_type: &str, url: &str) -> Option<&'static str> {
    if is_blacklisted_link_url(url) {
        return None;
    }
    match rel_type {
        "discogs" => Some("discogs"),
        "allmusic" => Some("allmusic"),
        "wikidata" => Some("wikidata"),
        "imdb" => Some("imdb"),
        "bandcamp" => Some("bandcamp"),
        "soundcloud" => Some("soundcloud"),
        "youtube" => Some("youtube"),
        "songkick" => Some("songkick"),
        "setlistfm" => Some("setlistfm"),
        "bandsintown" => Some("bandsintown"),
        "social network" => platform_for_social_network_url(url),
        _ => None,
    }
}

/// Disambiguates MusicBrainz's generic "social network" relation type by the
/// link's own domain, so Instagram/Facebook/Bluesky/Threads/TikTok links
/// render with their own icon and label instead of a single generic one.
/// x.com/twitter.com is deliberately excluded (returns `None`, dropped by
/// the caller) rather than mapped to a platform.
fn platform_for_social_network_url(url: &str) -> Option<&'static str> {
    let host = url
        .split("://")
        .nth(1)?
        .split('/')
        .next()?
        .trim_start_matches("www.")
        .to_lowercase();
    match host.as_str() {
        "instagram.com" => Some("instagram"),
        "facebook.com" => Some("facebook"),
        "bsky.app" => Some("bluesky"),
        "threads.net" => Some("threads"),
        "tiktok.com" => Some("tiktok"),
        _ => None,
    }
}

/// Appends `fetched` links onto `existing`, skipping any that are already
/// present (same platform and an equivalent URL, see
/// `normalize_url_for_dedup`) so re-running "Retrieve Artist Details" is
/// idempotent rather than piling up duplicates — same convention as
/// `merge_album_links`.
fn merge_artist_social_links(
    mut existing: Vec<ArtistSocialLink>,
    fetched: Vec<ArtistSocialLink>,
) -> (Vec<ArtistSocialLink>, usize) {
    let mut added = 0;
    for link in fetched {
        let already_present = existing.iter().any(|l| {
            l.platform == link.platform
                && normalize_url_for_dedup(&l.handle_or_url)
                    == normalize_url_for_dedup(&link.handle_or_url)
        });
        if !already_present {
            existing.push(link);
            added += 1;
        }
    }
    (existing, added)
}

#[derive(Serialize, Clone, Debug)]
pub struct ArtistDetailsRetrievalResult {
    pub profile: ArtistProfile,
    pub added_count: usize,
}

/// Resolves an artist's MusicBrainz ID the same way for every "look this
/// artist up on MusicBrainz-linked sources" action (`retrieve_artist_details`,
/// `retrieve_artist_image`): prefers the profile's own `musicbrainz_artist_id`
/// if already captured, otherwise falls back to whichever of the artist's
/// songs has one tagged. Returns the resolved MBID alongside the current
/// profile so callers that also need to update the profile don't have to
/// re-fetch it.
async fn resolve_artist_mbid_and_profile(
    state: &State<'_, AppState>,
    artist: &str,
) -> Result<(Option<String>, ArtistProfile), String> {
    let artist_for_lookup = artist.to_string();
    let db = state.db.clone();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        let conn = db.pool.get()?;
        let profile = crate::profiles::get_artist_profile(&conn, &artist_for_lookup)?;
        let mbid = match &profile.musicbrainz_artist_id {
            Some(id) => Some(id.clone()),
            None => scanner.get_representative_artist_mbid_for_artist(&artist_for_lookup)?,
        };
        Ok((mbid, profile))
    })
    .await
    .map_err(|e| e.to_string())
}

/// The artist detail overflow menu's "Retrieve Artist Details" action
/// (#1123) — the artist-level equivalent of `retrieve_album_details`: looks
/// up the artist's MusicBrainz MBID (the profile's own `musicbrainz_artist_id`
/// if already captured, otherwise falling back to whichever of the artist's
/// songs has one tagged), fetches its `url-rels` relations, backfills the
/// artist's primary website from the first "official homepage" if it's
/// unset (MusicBrainz can list more than one; any further ones become
/// additional "website" links rather than being discarded), and merges the
/// rest of the recognized types (Discogs, AllMusic, Wikidata, IMDb, social
/// platforms) into the artist's curated social link list.
#[tauri::command]
pub async fn retrieve_artist_details(
    artist: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ArtistDetailsRetrievalResult, String> {
    // See `set_artist_profile`'s matching guard — same reasoning, for the
    // `artist.md` sidecar write this command triggers (#1123).
    let _watcher_pause_guard = WatcherPauseGuard::new(Arc::clone(&state.watcher_paused));
    let enrichment_enabled = crate::db::run_blocking(&state.db, |conn| {
        Ok(crate::network_policy::is_online_enabled(conn))
    })
    .await
    .unwrap_or(true);
    if !enrichment_enabled {
        return Err("Online context enrichment is disabled".to_string());
    }

    let (artist_mbid, _) = resolve_artist_mbid_and_profile(&state, &artist).await?;

    let Some(artist_mbid) = artist_mbid else {
        return Err(
            "No MusicBrainz artist ID found for this artist — tag their songs with Picard first, or run Retrieve Album Details on one of their albums."
                .to_string(),
        );
    };

    let lookup = ContextManager::new()
        .fetch_musicbrainz_artist_relations(&artist_mbid)
        .await
        .map_err(|e| e.to_string())?;

    // MusicBrainz can list more than one "official homepage" (e.g. the
    // artist's own site plus a label's page for them) — dedupe by URL, since
    // MB occasionally repeats the same relation exactly.
    let official_homepages = dedupe_official_homepages(&lookup.url_relations);
    let country = lookup.country;

    let fetched_links: Vec<ArtistSocialLink> = lookup
        .url_relations
        .into_iter()
        .filter_map(|(rel_type, url)| {
            platform_for_artist_rel_type(&rel_type, &url).map(|platform| ArtistSocialLink {
                platform: platform.to_string(),
                handle_or_url: url,
            })
        })
        .collect();

    let (profile, added_count) = crate::db::run_blocking(&state.db, move |conn| {
        let stored = crate::profiles::get_artist_profile(conn, &artist)?;
        let (updated_profile, added_count) = merge_artist_details_retrieval(
            stored,
            &artist,
            &artist_mbid,
            &official_homepages,
            fetched_links,
            country.as_deref(),
        );
        let saved = save_artist_profile_with_sidecar(conn, &updated_profile)?;
        Ok((saved, added_count))
    })
    .await
    .map_err(|e| e.to_string())?;

    // A country filled in from MusicBrainz can move songs into a smart
    // playlist, and nothing else announces a profile change (see
    // `set_artist_profile`).
    crate::playlist::reconcile_and_sync(app).await;

    Ok(ArtistDetailsRetrievalResult {
        profile,
        added_count,
    })
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FanartKeyStatus {
    pub has_custom_key: bool,
    pub has_env_key: bool,
    pub has_build_key: bool,
}

#[tauri::command]
pub async fn get_fanart_key_status(state: State<'_, AppState>) -> Result<FanartKeyStatus, String> {
    let stored_custom_key = stored_fanart_api_key(&state).await.is_some();

    let has_env_key = std::env::var("FANART_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .is_some();

    let has_build_key = option_env!("FANART_API_KEY")
        .filter(|v| !v.trim().is_empty())
        .is_some();

    Ok(FanartKeyStatus {
        has_custom_key: stored_custom_key,
        has_env_key,
        has_build_key,
    })
}

#[tauri::command]
pub async fn has_fanart_env_key() -> Result<bool, String> {
    Ok(crate::artist_image::has_fanart_env_key())
}

/// Settings > Integrations' fanart.tv "Validate & Save" button — mirrors the
/// ListenBrainz token field's validate-before-persist flow. The key is only
/// saved into `UiPreferences` by the frontend after this succeeds.
#[tauri::command]
pub async fn validate_fanart_api_key(
    api_key: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if !crate::db::run_blocking(&state.db, |conn| {
        Ok(crate::network_policy::is_online_enabled(conn))
    })
    .await
    .map_err(|e| e.to_string())?
    {
        return Err(crate::commands::context::OFFLINE_ERROR.to_string());
    }
    let client = crate::artist_image::new_http_client().map_err(|e| e.to_string())?;
    crate::artist_image::validate_fanart_api_key(&client, &api_key)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ArtistImageRetrievalResult {
    /// `luminous-art://` URI for the photo fetched this call, or `None` when
    /// neither fanart.tv nor the Wikidata fallback had one (or the photo
    /// wasn't requested) — not an error, just nothing found.
    pub uri: Option<String>,
    /// `"fanart"` or `"wikidata"`, matching `ArtistProfile.fetched_image_source`.
    pub source: Option<String>,
    /// `luminous-art://` URI for a band logo fetched this call (#1276).
    pub logo_uri: Option<String>,
    /// `luminous-art://` URI for a header background fetched this call (#1276).
    pub background_uri: Option<String>,
    /// Existing local sidecar filenames (e.g. `["artist.jpg", "logo.png"]`) that
    /// would be overwritten by a manual retrieve. Non-empty only when the call
    /// stopped early so the UI can ask the user for confirmation before
    /// replacing local artwork — no network fetch or disk write took place.
    #[serde(default)]
    pub conflicting_sidecars: Vec<String>,
    /// The artist's profile as saved by this call (fetched filenames and
    /// attempted flags), so the frontend replaces its cached copy instead of
    /// re-deriving it.
    pub profile: ArtistProfile,
}

/// Reads the settings-stored fanart.tv API key, falling back to the `FANART_API_KEY`
/// environment variable when unset — same precedence AcoustID's API key
/// used before it was removed (#847).
async fn resolve_fanart_api_key(state: &State<'_, AppState>) -> Option<String> {
    stored_fanart_api_key(state)
        .await
        .or_else(crate::artist_image::resolve_fanart_env_or_compile_key)
}

async fn stored_fanart_api_key(state: &State<'_, AppState>) -> Option<String> {
    crate::db::run_blocking(&state.db, |conn| {
        Ok(crate::secrets::read(
            conn,
            crate::secrets::Secret::FanartApiKey,
        ))
    })
    .await
    .ok()
    .flatten()
    .filter(|k| !k.trim().is_empty())
}

/// Downloads one fetched artist image into the covers cache and returns its
/// cache filename.
async fn cache_fetched_artist_image(
    state: &State<'_, AppState>,
    client: &reqwest::Client,
    url: &str,
    filename_stem: &str,
) -> Result<String, String> {
    crate::artist_image::download_and_cache_artist_image(
        client,
        url,
        state.cover_manager.covers_dir(),
        filename_stem,
    )
    .await
    .map_err(|e| e.to_string())
}

/// The artist detail overflow menu's "Retrieve Artist Image" action (#1127),
/// also run by the artist view's automatic enrichment batch: resolves the
/// artist's MusicBrainz MBID (same lookup `retrieve_artist_details` uses),
/// then fetches the artist's images (#1276) — photo, band logo, header
/// background. All three come
/// from one fanart.tv request (if a key is configured — settings or
/// `FANART_API_KEY` env var); the photo alone falls back to Wikidata's `P18`
/// (image) property when there's no key or fanart.tv has no thumbnail. Each
/// winning image is downloaded and cached under `CoverManager`'s
/// `covers_dir` (same directory the `luminous-art://` protocol handler
/// already serves), and its cache filename + an attempted flag per type are
/// persisted onto the artist's profile so it isn't re-fetched on every visit.
///
/// `only_missing` (the automatic batch) fetches only the types enabled in
/// Settings › Integrations › fanart.tv that haven't been attempted yet. The
/// manual action leaves it unset and re-fetches every type regardless of
/// those toggles — they still decide which fetched images are shown. The logo
/// and background are only marked attempted once fanart.tv was actually
/// asked, so adding a key later still fills them in. A failed download
/// leaves that type unattempted (retried next visit) and is returned as the
/// error only when nothing else was saved.
#[tauri::command]
pub async fn retrieve_artist_image(
    artist: String,
    only_missing: Option<bool>,
    overwrite_sidecars: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ArtistImageRetrievalResult, String> {
    let only_missing = only_missing.unwrap_or(false);
    let overwrite_sidecars = overwrite_sidecars.unwrap_or(false);
    let sidecar_policy = if !only_missing && overwrite_sidecars {
        crate::covermanager::SidecarOverwritePolicy::ReplaceExisting
    } else {
        crate::covermanager::SidecarOverwritePolicy::SkipIfExists
    };
    let (enrichment_enabled, prefs) = crate::db::run_blocking(&state.db, |conn| {
        Ok((
            crate::network_policy::is_online_enabled(conn),
            crate::commands::settings::load_ui_preferences(conn),
        ))
    })
    .await
    .map_err(|e| e.to_string())?;
    if !enrichment_enabled {
        return Err("Online context enrichment is disabled".to_string());
    }

    let (artist_mbid, current_profile) = resolve_artist_mbid_and_profile(&state, &artist).await?;
    let fanart_key = resolve_fanart_api_key(&state).await;
    let fanart_asked = fanart_key.is_some();

    let can_upgrade_photo =
        crate::artist_image::can_upgrade_artist_photo(&current_profile, fanart_asked);

    let want_photo = !only_missing || (prefs.fanart_fetch_photo && can_upgrade_photo);
    let want_logo = !only_missing || (prefs.fanart_fetch_logo && !current_profile.logo_fetched);
    let want_background =
        !only_missing || (prefs.fanart_fetch_background && !current_profile.background_fetched);
    if !(want_photo || want_logo || want_background) {
        return Ok(ArtistImageRetrievalResult {
            profile: current_profile,
            ..Default::default()
        });
    }

    let Some(artist_mbid) = artist_mbid else {
        return Err(
            "No MusicBrainz artist ID found for this artist — tag their songs with Picard first, or run Retrieve Album Details on one of their albums."
                .to_string(),
        );
    };

    let client = crate::artist_image::new_http_client().map_err(|e| e.to_string())?;
    if only_missing && !want_photo && !fanart_asked {
        // Only a keyless logo/background is outstanding: nothing to ask,
        // and nothing to mark attempted until a key is added.
        return Ok(ArtistImageRetrievalResult {
            profile: current_profile,
            ..Default::default()
        });
    }

    // Before a manual retrieve touches the network or falls back to a shadowed
    // cache file, check whether existing local sidecar(s) would block or be
    // overwritten by the new artwork. Returning them lets the UI ask for
    // confirmation first instead of silently writing a hidden covers_dir copy.
    if !only_missing && !overwrite_sidecars {
        let mut conflicting_sidecars = Vec::new();
        let kinds = [
            (want_photo, crate::covermanager::ArtistSidecarKind::Portrait),
            (
                want_logo && fanart_asked,
                crate::covermanager::ArtistSidecarKind::Logo,
            ),
            (
                want_background && fanart_asked,
                crate::covermanager::ArtistSidecarKind::Banner,
            ),
        ];
        for (wanted, kind) in kinds {
            if !wanted {
                continue;
            }
            for path in state.cover_manager.existing_artist_sidecars(&artist, kind) {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    let name = name.to_string();
                    if !conflicting_sidecars.contains(&name) {
                        conflicting_sidecars.push(name);
                    }
                }
            }
        }
        if !conflicting_sidecars.is_empty() {
            return Ok(ArtistImageRetrievalResult {
                conflicting_sidecars,
                profile: current_profile,
                ..Default::default()
            });
        }
    }

    let mut fanart = crate::artist_image::FanartArtistImages::default();
    if let Some(ref key) = fanart_key {
        fanart = crate::artist_image::fetch_fanart_artist_images(&client, &artist_mbid, key)
            .await
            .map_err(|e| e.to_string())?;
    }

    let mut photo = None;
    if want_photo {
        if let Some(url) = fanart.photo.take() {
            photo = Some((url, crate::artist_image::ArtistImageSource::Fanart));
        } else if let Some(url) =
            crate::artist_image::fetch_deezer_artist_image_url(&client, &artist)
                .await
                .ok()
                .flatten()
        {
            photo = Some((url, crate::artist_image::ArtistImageSource::Deezer));
        } else if let Some(url) = crate::artist_image::fetch_wikidata_artist_image_url(
            &ContextManager::new(),
            &artist_mbid,
        )
        .await
        .map_err(|e| e.to_string())?
        {
            photo = Some((url, crate::artist_image::ArtistImageSource::Wikidata));
        }
    }

    let stem = state.cover_manager.get_artist_image_hash(&artist_mbid);
    let mut result = ArtistImageRetrievalResult::default();
    let mut download_error = None;
    let mut update = ArtistImageUpdate {
        artist_mbid,
        ..Default::default()
    };

    if want_photo {
        match photo {
            None => update.mark_photo_fetched = true,
            Some((url, source)) => {
                let mut sidecar_written = false;
                if let Ok(resp) = client.get(&url).send().await {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Some(sidecar_path) = state.cover_manager.save_artist_sidecar(
                            crate::covermanager::ArtistSidecarKind::Portrait,
                            &artist,
                            &bytes,
                            sidecar_policy,
                        ) {
                            let local_uri = crate::covermanager::local_artwork_uri(&sidecar_path);
                            result.uri = Some(local_uri);
                            result.source = Some(source.as_str().to_string());
                            update.photo = Some((None, source.as_str().to_string()));
                            update.mark_photo_fetched = true;
                            sidecar_written = true;
                            let _ = std::fs::remove_file(
                                state.cover_manager.covers_dir().join(format!("{stem}.jpg")),
                            );
                            let _ = std::fs::remove_file(
                                state.cover_manager.covers_dir().join(format!("{stem}.png")),
                            );
                        }
                    }
                }
                if !sidecar_written {
                    match cache_fetched_artist_image(&state, &client, &url, &stem).await {
                        Ok(filename) => {
                            result.uri = Some(format!("luminous-art://{filename}"));
                            result.source = Some(source.as_str().to_string());
                            update.photo = Some((Some(filename), source.as_str().to_string()));
                            update.mark_photo_fetched = true;
                        }
                        Err(e) => download_error = Some(e),
                    }
                }
            }
        }
    }
    if want_logo && fanart_asked {
        match fanart.logo {
            None => update.mark_logo_fetched = true,
            Some(url) => {
                let mut sidecar_written = false;
                if let Ok(resp) = client.get(&url).send().await {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Some(sidecar_path) = state.cover_manager.save_artist_sidecar(
                            crate::covermanager::ArtistSidecarKind::Logo,
                            &artist,
                            &bytes,
                            sidecar_policy,
                        ) {
                            let local_uri = crate::covermanager::local_artwork_uri(&sidecar_path);
                            result.logo_uri = Some(local_uri);
                            update.logo_filename = Some(None);
                            update.mark_logo_fetched = true;
                            sidecar_written = true;
                            let _ = std::fs::remove_file(
                                state
                                    .cover_manager
                                    .covers_dir()
                                    .join(format!("{stem}_logo.jpg")),
                            );
                            let _ = std::fs::remove_file(
                                state
                                    .cover_manager
                                    .covers_dir()
                                    .join(format!("{stem}_logo.png")),
                            );
                        }
                    }
                }
                if !sidecar_written {
                    match cache_fetched_artist_image(&state, &client, &url, &format!("{stem}_logo"))
                        .await
                    {
                        Ok(filename) => {
                            result.logo_uri = Some(format!("luminous-art://{filename}"));
                            update.logo_filename = Some(Some(filename));
                            update.mark_logo_fetched = true;
                        }
                        Err(e) => download_error = download_error.or(Some(e)),
                    }
                }
            }
        }
    }
    if want_background && fanart_asked {
        match fanart.background {
            None => {
                // Also drops an image cached before banners replaced 16:9
                // backdrops, which the header can't fit.
                update.background_filename = Some(None);
                update.mark_background_fetched = true;
            }
            Some(url) => {
                let mut sidecar_written = false;
                if let Ok(resp) = client.get(&url).send().await {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Some(sidecar_path) = state.cover_manager.save_artist_sidecar(
                            crate::covermanager::ArtistSidecarKind::Banner,
                            &artist,
                            &bytes,
                            sidecar_policy,
                        ) {
                            let local_uri = crate::covermanager::local_artwork_uri(&sidecar_path);
                            result.background_uri = Some(local_uri);
                            update.background_filename = Some(None);
                            update.mark_background_fetched = true;
                            sidecar_written = true;
                            let _ = std::fs::remove_file(
                                state
                                    .cover_manager
                                    .covers_dir()
                                    .join(format!("{stem}_background.jpg")),
                            );
                            let _ = std::fs::remove_file(
                                state
                                    .cover_manager
                                    .covers_dir()
                                    .join(format!("{stem}_background.png")),
                            );
                        }
                    }
                }
                if !sidecar_written {
                    let stem = format!("{stem}_background");
                    match cache_fetched_artist_image(&state, &client, &url, &stem).await {
                        Ok(filename) => {
                            result.background_uri = Some(format!("luminous-art://{filename}"));
                            update.background_filename = Some(Some(filename));
                            update.mark_background_fetched = true;
                        }
                        Err(e) => download_error = download_error.or(Some(e)),
                    }
                }
            }
        }
    }

    let profile = crate::db::run_blocking(&state.db, move |conn| {
        let stored = crate::profiles::get_artist_profile(conn, &artist)?;
        let merged = merge_artist_image_retrieval(stored, &artist, update);
        save_artist_profile_with_sidecar(conn, &merged)
    })
    .await
    .map_err(|e| e.to_string())?;

    let saved_any =
        result.uri.is_some() || result.logo_uri.is_some() || result.background_uri.is_some();
    if let (Some(e), false) = (download_error, saved_any) {
        return Err(e);
    }
    result.profile = profile;
    Ok(result)
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct AlbumArtRetrievalResult {
    /// `luminous-art://` URI for an album cover fetched this call (#1277).
    pub cover_uri: Option<String>,
    /// `luminous-art://` URI for disc art fetched this call (#1277).
    pub disc_uri: Option<String>,
    /// The album's profile as saved by this call, so the frontend replaces
    /// its cached copy instead of re-deriving it.
    pub profile: AlbumProfile,
}

/// Fetches an album's fanart.tv cover and disc art (#1277) by its
/// representative MusicBrainz release-group MBID, caching each under
/// `covers_dir` and recording the filename and an attempted flag on the
/// album's profile. Run by "Retrieve Album Details" and the album view's
/// automatic enrichment. Needs a fanart.tv key: without one nothing is
/// asked and nothing is marked attempted, so adding a key later still fills
/// them in.
///
/// `only_missing` (the automatic path) fetches only the types enabled in
/// Settings › Integrations › fanart.tv that haven't been attempted yet; the
/// manual action fetches both regardless. The cover is only ever shown as a
/// fallback for an album with no embedded, folder or iTunes cover (see
/// `CoverManager::fanart_album_art`).
#[tauri::command]
pub async fn retrieve_album_art(
    album: String,
    album_key: Option<String>,
    only_missing: Option<bool>,
    state: State<'_, AppState>,
) -> Result<AlbumArtRetrievalResult, String> {
    let only_missing = only_missing.unwrap_or(false);
    let (enrichment_enabled, prefs) = crate::db::run_blocking(&state.db, |conn| {
        Ok((
            crate::network_policy::is_online_enabled(conn),
            crate::commands::settings::load_ui_preferences(conn),
        ))
    })
    .await
    .map_err(|e| e.to_string())?;
    if !enrichment_enabled {
        return Err("Online context enrichment is disabled".to_string());
    }

    let lookup_key = resolve_album_lookup_key(&album, album_key);
    let key_for_lookup = lookup_key.clone();
    let db = state.db.clone();
    let (release_group_id, album_artist, current_profile) =
        crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
            let conn = db.pool.get()?;
            Ok((
                scanner.get_representative_release_group_id_for_album(&key_for_lookup)?,
                scanner.get_representative_artist_for_album(&key_for_lookup)?,
                crate::profiles::get_album_profile(&conn, &key_for_lookup)?,
            ))
        })
        .await
        .map_err(|e| e.to_string())?;

    let want_cover =
        !only_missing || (prefs.fanart_fetch_album_cover && !current_profile.cover_fetched);
    let want_disc = !only_missing || (prefs.fanart_fetch_disc_art && !current_profile.disc_fetched);
    let fanart_key = resolve_fanart_api_key(&state).await;
    let (Some(key), true) = (fanart_key, want_cover || want_disc) else {
        return Ok(AlbumArtRetrievalResult {
            profile: current_profile,
            ..Default::default()
        });
    };
    let Some(release_group_id) = release_group_id else {
        return Err(
            "No MusicBrainz release group ID found for this album — tag it with Picard first."
                .to_string(),
        );
    };

    let client = crate::artist_image::new_http_client().map_err(|e| e.to_string())?;
    let fanart = crate::artist_image::fetch_fanart_album_images(&client, &release_group_id, &key)
        .await
        .map_err(|e| e.to_string())?;

    let stem = state
        .cover_manager
        .get_album_hash(album_artist.as_deref().unwrap_or_default(), &album);
    let mut result = AlbumArtRetrievalResult::default();
    let mut download_error = None;
    let mut profile = current_profile;
    profile.album_key = lookup_key;

    if want_cover {
        match fanart.cover {
            None => profile.cover_fetched = true,
            Some(url) => {
                let stem = format!("{stem}_fanart_cover");
                match cache_fetched_artist_image(&state, &client, &url, &stem).await {
                    Ok(filename) => {
                        result.cover_uri = Some(format!("luminous-art://{filename}"));
                        profile.fetched_cover_filename = Some(filename);
                        profile.cover_fetched = true;
                    }
                    Err(e) => download_error = Some(e),
                }
            }
        }
    }
    if want_disc {
        match fanart.disc {
            None => profile.disc_fetched = true,
            Some(url) => {
                let stem = format!("{stem}_fanart_disc");
                match cache_fetched_artist_image(&state, &client, &url, &stem).await {
                    Ok(filename) => {
                        result.disc_uri = Some(format!("luminous-art://{filename}"));
                        profile.fetched_disc_filename = Some(filename);
                        profile.disc_fetched = true;
                    }
                    Err(e) => download_error = download_error.or(Some(e)),
                }
            }
        }
    }

    let to_save = profile.clone();
    let db = state.db.clone();
    let saved = crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        let conn = db.pool.get()?;
        save_album_profile_with_sidecar(scanner, &conn, &to_save)
    })
    .await
    .map_err(|e| e.to_string())?;

    let saved_any = result.cover_uri.is_some() || result.disc_uri.is_some();
    if let (Some(e), false) = (download_error, saved_any) {
        return Err(e);
    }
    result.profile = saved;
    Ok(result)
}

/// Every artist tag in the library with its song count, for the Genres
/// page's browsable-only "Artist Tags" section (see `get_artist_tag_counts`
/// doc comment for why artist tags don't get a full mergeable/colorable
/// hierarchy entry like genre does).
#[tauri::command]
pub async fn get_artist_tags_overview(state: State<'_, AppState>) -> Result<Vec<Tag>, String> {
    crate::collection::with_collection_scanner(state.db.clone(), |scanner| {
        scanner.get_artist_tag_counts()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Marks (or unmarks) one or more songs "Not included" (#104): excluded from
/// auto/smart-playlist generation and Auto-Play refill, but still fully
/// visible and playable in Album/Artist views. Fires a `song-stats-changed`
/// event per song (the same event ratings/playcounts use to patch cached
/// `Song` rows in place, e.g. `AlbumDetailView`'s badge/context-menu label)
/// so open views update immediately, plus `library-changed` so dynamic
/// playlists reconcile their membership.
#[tauri::command]
pub async fn set_songs_not_included(
    app: AppHandle,
    song_ids: Vec<i64>,
    not_included: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if song_ids.is_empty() {
        return Ok(());
    }
    let song_ids_for_write = song_ids.clone();
    crate::db::run_blocking(&state.db, move |conn| {
        let placeholders = song_ids_for_write
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("UPDATE songs SET not_included = ?1 WHERE id IN ({placeholders})");
        let mut params: Vec<&dyn rusqlite::ToSql> = vec![&not_included];
        params.extend(
            song_ids_for_write
                .iter()
                .map(|id| id as &dyn rusqlite::ToSql),
        );
        conn.execute(&sql, params.as_slice())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    for song_id in &song_ids {
        let _ = app.emit(
            "song-stats-changed",
            serde_json::json!({ "song_id": song_id, "not_included": not_included }),
        );
    }
    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn get_songs_missing_musicbrainz_id(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let limit = limit.unwrap_or(-1);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_missing_musicbrainz_id(limit, crate::models::QueuePopulationMode::All)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_missing_metadata(
    limit: Option<i64>,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let limit = limit.unwrap_or(-1);
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_missing_core_tags(limit, crate::models::QueuePopulationMode::All)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Result summary of `sweep_artwork_to_folders`.
#[derive(Debug, Default, Serialize, Clone, PartialEq, Eq)]
pub struct ArtworkSweepResult {
    pub album_covers_exported: usize,
    pub artist_portraits_exported: usize,
    pub band_logos_exported: usize,
    pub banners_exported: usize,
}

impl ArtworkSweepResult {
    pub fn total(&self) -> usize {
        self.album_covers_exported
            + self.artist_portraits_exported
            + self.band_logos_exported
            + self.banners_exported
    }
}

/// Progress payload emitted as `artwork-sweep-progress` during sidecar sweep (#1274).
#[derive(Debug, Clone, Serialize)]
pub struct ArtworkSweepProgressPayload {
    pub current: usize,
    pub total: usize,
    pub done: bool,
}

pub async fn sweep_artwork_to_folders_core<F>(
    db: Arc<crate::db::Database>,
    cover_manager: Arc<crate::covermanager::CoverManager>,
    covers_dir: std::path::PathBuf,
    on_progress: F,
) -> Result<ArtworkSweepResult, String>
where
    F: Fn(ArtworkSweepProgressPayload) + Send + Sync + 'static,
{
    let on_progress = Arc::new(on_progress);
    crate::db::run_blocking(&db, move |conn| {
        let mut result = ArtworkSweepResult::default();

        // 1. Sweep album covers
        let mut album_stmt = conn.prepare(&format!(
            "SELECT DISTINCT album, COALESCE(NULLIF(album_artist, ''), artist), MIN(path), art_automatic, album_key
             FROM songs
             WHERE art_automatic LIKE '{}%'
               AND (source IN (1, 2) OR source IS NULL)
               AND album IS NOT NULL AND TRIM(album) != ''
               AND path IS NOT NULL
             GROUP BY album_key, art_automatic",
            crate::covermanager::CACHED_ART_PREFIX
        ))?;

        let albums: Vec<(String, String, String, String, Option<String>)> = album_stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })?
            .filter_map(|r| r.ok())
            .collect();
        drop(album_stmt);

        // 2. Sweep artists (portraits, logos, banners)
        struct ArtistSweepEntry {
            artist_key: String,
            photo_fn: Option<String>,
            logo_fn: Option<String>,
            bg_fn: Option<String>,
        }

        let mut artist_stmt = conn.prepare(
            "SELECT artist_key, fetched_image_filename, fetched_logo_filename, fetched_background_filename
             FROM artist_profiles
             WHERE fetched_image_filename IS NOT NULL
                OR fetched_logo_filename IS NOT NULL
                OR fetched_background_filename IS NOT NULL",
        )?;

        let artists: Vec<ArtistSweepEntry> = artist_stmt
            .query_map([], |row| {
                Ok(ArtistSweepEntry {
                    artist_key: row.get::<_, String>(0)?,
                    photo_fn: row.get::<_, Option<String>>(1)?,
                    logo_fn: row.get::<_, Option<String>>(2)?,
                    bg_fn: row.get::<_, Option<String>>(3)?,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        drop(artist_stmt);

        let total = albums.len() + artists.len();
        let mut current = 0usize;
        on_progress(ArtworkSweepProgressPayload {
            current: 0,
            total,
            done: false,
        });

        for (album, artist, song_path_str, cached_filename, album_key) in albums {
            current += 1;
            if current.is_multiple_of(5) || current == total {
                on_progress(ArtworkSweepProgressPayload {
                    current,
                    total,
                    done: false,
                });
            }

            let cached_path = covers_dir.join(&cached_filename);
            if !cached_path.exists() {
                continue;
            }
            let Ok(cached_bytes) = std::fs::read(&cached_path) else {
                continue;
            };

            let audio_path = Path::new(&song_path_str);
            if let Some(sidecar_path) = cover_manager.try_save_album_cover_sidecar(
                audio_path,
                &artist,
                &album,
                &cached_bytes,
            ) {
                let _ = std::fs::remove_file(&cached_path);
                let sidecar_val = sidecar_path.to_string_lossy().to_string();
                if let Some(ref key) = album_key {
                    if let Err(e) = conn.execute(
                        "UPDATE songs SET art_automatic = ?1
                         WHERE album_key = ?2 AND art_automatic = ?3",
                        rusqlite::params![sidecar_val, key, cached_filename],
                    ) {
                        log::warn!("Failed to update songs table during sidecar sweep: {e}");
                    }
                } else if let Err(e) = conn.execute(
                    "UPDATE songs SET art_automatic = ?1
                     WHERE album = ?2
                       AND COALESCE(NULLIF(album_artist, ''), artist) = ?3
                       AND art_automatic = ?4",
                    rusqlite::params![sidecar_val, album, artist, cached_filename],
                ) {
                    log::warn!("Failed to update songs table during sidecar sweep: {e}");
                }
                result.album_covers_exported += 1;
            }
        }

        for entry in artists {
            current += 1;
            if current.is_multiple_of(5) || current == total {
                on_progress(ArtworkSweepProgressPayload {
                    current,
                    total,
                    done: false,
                });
            }

            let mut updated_photo = entry.photo_fn.clone();
            let mut updated_logo = entry.logo_fn.clone();
            let mut updated_bg = entry.bg_fn.clone();

            if let Some(ref filename) = entry.photo_fn {
                let p = covers_dir.join(filename);
                if p.exists() {
                    if let Ok(bytes) = std::fs::read(&p) {
                        if cover_manager
                            .save_artist_sidecar(
                                crate::covermanager::ArtistSidecarKind::Portrait,
                                &entry.artist_key,
                                &bytes,
                                crate::covermanager::SidecarOverwritePolicy::SkipIfExists,
                            )
                            .is_some()
                        {
                            let _ = std::fs::remove_file(&p);
                            updated_photo = None;
                            result.artist_portraits_exported += 1;
                        }
                    }
                }
            }

            if let Some(ref filename) = entry.logo_fn {
                let p = covers_dir.join(filename);
                if p.exists() {
                    if let Ok(bytes) = std::fs::read(&p) {
                        if cover_manager
                            .save_artist_sidecar(
                                crate::covermanager::ArtistSidecarKind::Logo,
                                &entry.artist_key,
                                &bytes,
                                crate::covermanager::SidecarOverwritePolicy::SkipIfExists,
                            )
                            .is_some()
                        {
                            let _ = std::fs::remove_file(&p);
                            updated_logo = None;
                            result.band_logos_exported += 1;
                        }
                    }
                }
            }

            if let Some(ref filename) = entry.bg_fn {
                let p = covers_dir.join(filename);
                if p.exists() {
                    if let Ok(bytes) = std::fs::read(&p) {
                        if cover_manager
                            .save_artist_sidecar(
                                crate::covermanager::ArtistSidecarKind::Banner,
                                &entry.artist_key,
                                &bytes,
                                crate::covermanager::SidecarOverwritePolicy::SkipIfExists,
                            )
                            .is_some()
                        {
                            let _ = std::fs::remove_file(&p);
                            updated_bg = None;
                            result.banners_exported += 1;
                        }
                    }
                }
            }

            if updated_photo != entry.photo_fn || updated_logo != entry.logo_fn || updated_bg != entry.bg_fn {
                let _ = conn.execute(
                    "UPDATE artist_profiles
                     SET fetched_image_filename = ?1,
                         fetched_logo_filename = ?2,
                         fetched_background_filename = ?3
                     WHERE artist_key = ?4",
                    rusqlite::params![updated_photo, updated_logo, updated_bg, entry.artist_key],
                );
            }
        }

        on_progress(ArtworkSweepProgressPayload {
            current: total,
            total,
            done: true,
        });

        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Sweeps existing cached artwork in `covers/` and writes them out into eligible
/// local music folders as standard sidecar files (`cover.jpg`, `artist.jpg`,
/// `logo.png`/`.jpg`, `banner.jpg`/`.png`), updating references and removing
/// redundant cached files (#1274).
#[tauri::command]
pub async fn sweep_artwork_to_folders(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ArtworkSweepResult, String> {
    let covers_dir = state.cover_manager.covers_dir().to_path_buf();
    let app_clone = app.clone();
    sweep_artwork_to_folders_core(
        Arc::clone(&state.db),
        Arc::clone(&state.cover_manager),
        covers_dir,
        move |payload| {
            let _ = app_clone.emit("artwork-sweep-progress", payload);
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AlbumLink, ArtistSocialLink};

    #[test]
    fn test_platform_for_release_group_rel_type_maps_recognized_types() {
        assert_eq!(
            platform_for_release_group_rel_type("discogs", "https://discogs.com/master/1"),
            Some("discogs")
        );
        assert_eq!(
            platform_for_release_group_rel_type("allmusic", "https://allmusic.com/album/mw1"),
            Some("allmusic")
        );
        assert_eq!(
            platform_for_release_group_rel_type("wikidata", "https://wikidata.org/wiki/Q1"),
            Some("wikidata")
        );
        assert_eq!(
            platform_for_release_group_rel_type("lyrics", "https://genius.com/albums/x"),
            Some("lyrics")
        );
        assert_eq!(
            platform_for_release_group_rel_type("other databases", "https://vgmdb.net/album/1"),
            Some("other_databases")
        );
        // rateyourmusic.com, twitter.com, and x.com are blacklisted
        assert_eq!(
            platform_for_release_group_rel_type(
                "other databases",
                "https://rateyourmusic.com/release/album/x"
            ),
            None
        );
        assert_eq!(
            platform_for_release_group_rel_type("other databases", "https://twitter.com/album"),
            None
        );
        assert_eq!(
            platform_for_release_group_rel_type("other databases", "https://x.com/album"),
            None
        );
        assert_eq!(
            platform_for_release_group_rel_type("streaming", "https://spotify.com/x"),
            None
        );
        assert_eq!(
            platform_for_release_group_rel_type("free streaming", "https://youtube.com/x"),
            None
        );
    }

    #[test]
    fn test_merge_album_links_appends_new_and_skips_exact_duplicates() {
        let existing = vec![AlbumLink {
            platform: "discogs".to_string(),
            handle_or_url: "https://discogs.com/master/1".to_string(),
        }];
        let fetched = vec![
            // Exact duplicate of an existing link — should not be re-added.
            AlbumLink {
                platform: "discogs".to_string(),
                handle_or_url: "https://discogs.com/master/1".to_string(),
            },
            // New platform.
            AlbumLink {
                platform: "wikidata".to_string(),
                handle_or_url: "https://www.wikidata.org/wiki/Q1".to_string(),
            },
            // Second link of a platform that can have several (lyrics sites).
            AlbumLink {
                platform: "lyrics".to_string(),
                handle_or_url: "https://genius.com/albums/x".to_string(),
            },
        ];
        let (merged, added) = merge_album_links(existing, fetched);
        assert_eq!(added, 2);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[1].platform, "wikidata");
        assert_eq!(merged[2].platform, "lyrics");
    }

    #[test]
    fn test_normalize_url_for_dedup_treats_scheme_www_and_trailing_slash_as_equivalent() {
        let variants = [
            "https://www.shaniatwain.com",
            "https://shaniatwain.com",
            "http://www.shaniatwain.com/",
            "HTTPS://WWW.SHANIATWAIN.COM",
        ];
        let normalized: Vec<String> = variants
            .iter()
            .map(|u| normalize_url_for_dedup(u))
            .collect();
        assert!(normalized.windows(2).all(|w| w[0] == w[1]));
        assert_eq!(normalized[0], "shaniatwain.com");
    }

    #[test]
    fn test_normalize_url_for_dedup_treats_different_paths_as_distinct() {
        assert_ne!(
            normalize_url_for_dedup("https://instagram.com/shaniatwain"),
            normalize_url_for_dedup("https://instagram.com/shania.twain")
        );
    }

    #[test]
    fn test_dedupe_links_by_platform_and_url_heals_a_stale_www_and_trailing_slash_duplicate() {
        // Reproduces a reported case: a Shania Twain profile saved by an
        // earlier run of "Retrieve Artist Details" already had two
        // URL-form variants of the same Instagram link sitting side by
        // side — re-running the action must heal that, not just prevent
        // new instances of it (#1123).
        let links = vec![
            ArtistSocialLink {
                platform: "instagram".to_string(),
                handle_or_url: "https://instagram.com/shaniatwain".to_string(),
            },
            ArtistSocialLink {
                platform: "instagram".to_string(),
                handle_or_url: "https://instagram.com/shaniatwain/".to_string(),
            },
            ArtistSocialLink {
                platform: "discogs".to_string(),
                handle_or_url: "https://discogs.com/artist/1".to_string(),
            },
        ];
        let deduped = dedupe_links_by_platform_and_url(links, |l| {
            (l.platform.as_str(), l.handle_or_url.as_str())
        });
        assert_eq!(deduped.len(), 2);
        assert_eq!(
            deduped[0].handle_or_url,
            "https://instagram.com/shaniatwain"
        );
        assert_eq!(deduped[1].platform, "discogs");
    }

    #[test]
    fn test_merge_album_links_skips_a_www_and_trailing_slash_variant_of_an_existing_url() {
        // Reproduces a reported case: MusicBrainz relations for "the same"
        // link can differ in exactly these superficial ways between
        // sources, and a raw-string comparison let both through as
        // "distinct" links (#1123).
        let existing = vec![AlbumLink {
            platform: "website".to_string(),
            handle_or_url: "https://www.shaniatwain.com".to_string(),
        }];
        let fetched = vec![AlbumLink {
            platform: "website".to_string(),
            handle_or_url: "https://shaniatwain.com/".to_string(),
        }];
        let (merged, added) = merge_album_links(existing, fetched);
        assert_eq!(added, 0);
        assert_eq!(merged.len(), 1);
    }

    #[test]
    fn test_platform_for_artist_rel_type_maps_recognized_types() {
        // "official homepage" is deliberately not mapped here — it's routed
        // into `ArtistProfile.website` by `retrieve_artist_details` instead.
        assert_eq!(
            platform_for_artist_rel_type("official homepage", "https://artist.com"),
            None
        );
        assert_eq!(
            platform_for_artist_rel_type("discogs", "https://discogs.com/artist/1"),
            Some("discogs")
        );
        assert_eq!(
            platform_for_artist_rel_type("allmusic", "https://allmusic.com/artist/1"),
            Some("allmusic")
        );
        assert_eq!(
            platform_for_artist_rel_type("wikidata", "https://www.wikidata.org/wiki/Q1"),
            Some("wikidata")
        );
        assert_eq!(
            platform_for_artist_rel_type("imdb", "https://www.imdb.com/name/nm1"),
            Some("imdb")
        );
        assert_eq!(
            platform_for_artist_rel_type("bandcamp", "https://artist.bandcamp.com"),
            Some("bandcamp")
        );
        assert_eq!(
            platform_for_artist_rel_type("soundcloud", "https://soundcloud.com/artist"),
            Some("soundcloud")
        );
        assert_eq!(
            platform_for_artist_rel_type("youtube", "https://youtube.com/@artist"),
            Some("youtube")
        );
        assert_eq!(
            platform_for_artist_rel_type("streaming", "https://spotify.com/x"),
            None
        );
        assert_eq!(
            platform_for_artist_rel_type("purchase for download", "https://itunes.apple.com/x"),
            None
        );
    }

    #[test]
    fn test_platform_for_artist_rel_type_disambiguates_social_network_by_domain() {
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://www.instagram.com/artist"),
            Some("instagram")
        );
        // x.com/twitter.com is deliberately filtered out (#1123).
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://x.com/artist"),
            None
        );
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://twitter.com/artist"),
            None
        );
        // rateyourmusic.com is blacklisted
        assert_eq!(
            platform_for_artist_rel_type("discogs", "https://rateyourmusic.com/artist/1"),
            None
        );
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://www.facebook.com/artist"),
            Some("facebook")
        );
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://bsky.app/profile/artist"),
            Some("bluesky")
        );
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://www.threads.net/@artist"),
            Some("threads")
        );
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://www.tiktok.com/@artist"),
            Some("tiktok")
        );
        assert_eq!(
            platform_for_artist_rel_type("social network", "https://myspace.com/artist"),
            None
        );
    }

    #[test]
    fn test_merge_artist_social_links_appends_new_and_skips_exact_duplicates() {
        let existing = vec![ArtistSocialLink {
            platform: "discogs".to_string(),
            handle_or_url: "https://discogs.com/artist/1".to_string(),
        }];
        let fetched = vec![
            // Exact duplicate of an existing link — should not be re-added.
            ArtistSocialLink {
                platform: "discogs".to_string(),
                handle_or_url: "https://discogs.com/artist/1".to_string(),
            },
            // New platform.
            ArtistSocialLink {
                platform: "wikidata".to_string(),
                handle_or_url: "https://www.wikidata.org/wiki/Q1".to_string(),
            },
        ];
        let (merged, added) = merge_artist_social_links(existing, fetched);
        assert_eq!(added, 1);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[1].platform, "wikidata");
    }

    #[test]
    fn test_merge_artist_social_links_skips_a_www_and_trailing_slash_variant_of_an_existing_url() {
        // Reproduces a reported case: Shania Twain's website and Instagram
        // links each showed up twice, because MusicBrainz relations for
        // "the same" link differed only in www./scheme/trailing-slash and a
        // raw-string comparison let both through (#1123).
        let existing = vec![
            ArtistSocialLink {
                platform: "website".to_string(),
                handle_or_url: "https://www.shaniatwain.com".to_string(),
            },
            ArtistSocialLink {
                platform: "instagram".to_string(),
                handle_or_url: "https://instagram.com/shaniatwain/".to_string(),
            },
        ];
        let fetched = vec![
            ArtistSocialLink {
                platform: "website".to_string(),
                handle_or_url: "https://shaniatwain.com".to_string(),
            },
            ArtistSocialLink {
                platform: "instagram".to_string(),
                handle_or_url: "https://www.instagram.com/shaniatwain".to_string(),
            },
        ];
        let (merged, added) = merge_artist_social_links(existing, fetched);
        assert_eq!(added, 0);
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn test_dedupe_official_homepages_keeps_distinct_urls_and_drops_exact_repeats() {
        let relations = vec![
            (
                "official homepage".to_string(),
                "https://massiveattack.com".to_string(),
            ),
            // Exact repeat of the same relation — MB occasionally does this.
            (
                "official homepage".to_string(),
                "https://massiveattack.com".to_string(),
            ),
            // A second, distinct official homepage (e.g. a label's page).
            (
                "official homepage".to_string(),
                "https://virginmusic.com/massive-attack".to_string(),
            ),
            // Not an official homepage — must be ignored entirely.
            (
                "discogs".to_string(),
                "https://discogs.com/artist/1".to_string(),
            ),
        ];
        let homepages = dedupe_official_homepages(&relations);
        assert_eq!(
            homepages,
            vec![
                "https://massiveattack.com".to_string(),
                "https://virginmusic.com/massive-attack".to_string(),
            ]
        );
    }

    #[test]
    fn test_dedupe_official_homepages_empty_when_none_present() {
        let relations = vec![(
            "discogs".to_string(),
            "https://discogs.com/artist/1".to_string(),
        )];
        assert!(dedupe_official_homepages(&relations).is_empty());
    }

    #[test]
    fn test_resolve_homepage_urls_drops_archive_snapshots_once_a_live_site_is_known() {
        // Reproduces the reported case: Massive Attack has a live official
        // site plus two distinct web.archive.org snapshot URLs — once the
        // live site is known, both archive snapshots should be dropped
        // entirely rather than shown as two redundant "Internet Archive"
        // entries alongside the real one.
        let urls = vec![
            "https://web.archive.org/web/19970131155102/http://www.vmg.co.uk/massive/index.html"
                .to_string(),
            "https://massiveattack.co.uk".to_string(),
            "https://web.archive.org/web/20200101000000/http://www.vmg.co.uk/massive/index.html"
                .to_string(),
        ];
        assert_eq!(
            resolve_homepage_urls(urls),
            vec!["https://massiveattack.co.uk".to_string()]
        );
    }

    #[test]
    fn test_resolve_homepage_urls_keeps_only_one_archive_snapshot_when_no_live_site_exists() {
        let urls = vec![
            "https://web.archive.org/web/20200101000000/http://example.com".to_string(),
            "https://web.archive.org/web/19970101000000/http://example.com".to_string(),
        ];
        let resolved = resolve_homepage_urls(urls);
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].contains("web.archive.org"));
    }

    #[test]
    fn test_resolve_homepage_urls_keeps_multiple_distinct_live_homepages() {
        // MusicBrainz can legitimately list more than one live official
        // homepage (e.g. the artist's own site plus a label's page).
        let urls = vec![
            "https://massiveattack.co.uk".to_string(),
            "https://virginmusic.com/massive-attack".to_string(),
        ];
        let resolved = resolve_homepage_urls(urls);
        assert_eq!(
            resolved,
            vec![
                "https://massiveattack.co.uk".to_string(),
                "https://virginmusic.com/massive-attack".to_string(),
            ]
        );
    }

    #[test]
    fn test_resolve_homepage_urls_dedupes_exact_repeats() {
        let urls = vec![
            "https://massiveattack.co.uk".to_string(),
            "https://massiveattack.co.uk".to_string(),
        ];
        assert_eq!(
            resolve_homepage_urls(urls),
            vec!["https://massiveattack.co.uk".to_string()]
        );
    }

    #[test]
    fn test_resolve_homepage_urls_empty_input_stays_empty() {
        assert!(resolve_homepage_urls(Vec::new()).is_empty());
    }

    #[test]
    fn test_extract_bio_prose_none_for_tags_only_content() {
        // Regression: saving tags with no bio wrote "## Tags\n- canadian" to
        // the sidecar file; reading it back must not treat that as the bio.
        assert_eq!(extract_bio_prose("## Tags\n- canadian"), None);
    }

    #[test]
    fn test_extract_bio_prose_strips_trailing_generated_sections() {
        assert_eq!(
            extract_bio_prose(
                "A real bio.\n\n## Tags\n- canadian\n\n## Links\n- [Website](https://example.com)"
            ),
            Some("A real bio.".to_string())
        );
    }

    #[test]
    fn test_extract_bio_prose_returns_plain_prose_unchanged() {
        assert_eq!(
            extract_bio_prose("Just a bio, no sections."),
            Some("Just a bio, no sections.".to_string())
        );
    }

    #[test]
    fn test_extract_bio_prose_multi_paragraph_prose_is_preserved() {
        assert_eq!(
            extract_bio_prose("Paragraph one.\n\nParagraph two.\n\n## Tags\n- rock"),
            Some("Paragraph one.\n\nParagraph two.".to_string())
        );
    }

    #[test]
    fn test_extract_bio_prose_preserves_custom_headings_in_bio() {
        let text = "## Early Years\n\nStarted in Vancouver.\n\n### Solo Career\n\nReleased many albums.\n\n## Tags\n- progressive metal\n\n## Links\n- [Website](https://example.com)";
        assert_eq!(
            extract_bio_prose(text),
            Some("## Early Years\n\nStarted in Vancouver.\n\n### Solo Career\n\nReleased many albums.".to_string())
        );
    }

    #[test]
    fn test_extract_bio_prose_none_for_links_only_content() {
        assert_eq!(
            extract_bio_prose("## Links\n- [Website](https://example.com)"),
            None
        );
    }

    #[test]
    fn test_artist_bio_is_written_once_and_cleared_everywhere() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("one");
        let second = temp.path().join("two");
        let unrelated = temp.path().join("unrelated");
        for dir in [&first, &second, &unrelated] {
            std::fs::create_dir(dir).unwrap();
        }
        std::fs::write(second.join("artist.md"), "Old").unwrap();
        std::fs::write(unrelated.join("artist.md"), "Someone else").unwrap();
        let folders = [first.clone(), second.clone()];

        // The copy that exists is updated, not shadowed by a new one.
        write_bio_sidecar(
            &folders,
            biomanager::ARTIST_BIO_FILENAME,
            &SidecarUpdate::Write("New".into()),
            "Band",
        );
        assert_eq!(
            read_bio_sidecar(&folders, biomanager::ARTIST_BIO_FILENAME).as_deref(),
            Some("New")
        );
        assert!(!first.join("artist.md").exists());

        std::fs::write(first.join("artist.md"), "Second copy").unwrap();
        write_bio_sidecar(
            &folders,
            biomanager::ARTIST_BIO_FILENAME,
            &SidecarUpdate::Remove,
            "Band",
        );
        assert_eq!(
            read_bio_sidecar(&folders, biomanager::ARTIST_BIO_FILENAME),
            None
        );

        // No folder of their own: nothing is written or removed.
        write_bio_sidecar(
            &[],
            biomanager::ARTIST_BIO_FILENAME,
            &SidecarUpdate::Remove,
            "Guest",
        );
        assert!(unrelated.join("artist.md").exists());
    }

    #[test]
    fn test_saving_a_profile_only_removes_a_bio_it_had() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Band");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("artist.md"), "Hand-written").unwrap();
        let db = crate::db::Database::new(temp.path().join("data")).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (path, artist, source) VALUES (?1, 'Band', 1)",
            [folder.join("a.flac").to_string_lossy().to_string()],
        )
        .unwrap();
        let mut profile = crate::profiles::get_artist_profile(&conn, "Band").unwrap();

        // Saving links or images, with no bio ever stored.
        save_artist_profile_with_sidecar(&conn, &profile).unwrap();
        assert!(folder.join("artist.md").exists());

        profile.bio = Some("Edited".into());
        save_artist_profile_with_sidecar(&conn, &profile).unwrap();
        profile.bio = None;
        save_artist_profile_with_sidecar(&conn, &profile).unwrap();
        assert!(!folder.join("artist.md").exists());
    }

    #[test]
    fn test_saving_a_profile_only_removes_a_description_it_had() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Album");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("album.md"), "Hand-written").unwrap();
        let db = std::sync::Arc::new(crate::db::Database::new(temp.path().join("data")).unwrap());
        let conn = db.pool.get().unwrap();
        let key = crate::album_key::album_key_for("Album", None, Some("Band"), false);
        conn.execute(
            "INSERT INTO songs (path, artist, album, album_key, source)
             VALUES (?1, 'Band', 'Album', ?2, 1)",
            rusqlite::params![folder.join("a.flac").to_string_lossy().to_string(), key],
        )
        .unwrap();
        let scanner = CollectionScanner::new(db.clone());
        let mut profile = crate::profiles::get_album_profile(&conn, &key).unwrap();

        // Saving links or fetched art, with no description ever stored.
        profile.details_fetched = true;
        save_album_profile_with_sidecar(&scanner, &conn, &profile).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.join("album.md")).unwrap(),
            "Hand-written"
        );

        profile.description = Some("Edited".into());
        save_album_profile_with_sidecar(&scanner, &conn, &profile).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.join("album.md")).unwrap(),
            "Edited"
        );
        profile.description = None;
        save_album_profile_with_sidecar(&scanner, &conn, &profile).unwrap();
        assert!(!folder.join("album.md").exists());
    }

    #[test]
    fn test_a_multi_disc_album_keeps_album_md_above_its_disc_folders() {
        let temp = tempfile::tempdir().unwrap();
        let album = temp.path().join("Album");
        let discs = [album.join("CD1"), album.join("CD2")];
        let db = std::sync::Arc::new(crate::db::Database::new(temp.path().join("data")).unwrap());
        let conn = db.pool.get().unwrap();
        let key = crate::album_key::album_key_for("Album", None, Some("Band"), false);
        for disc in &discs {
            std::fs::create_dir_all(disc).unwrap();
            conn.execute(
                "INSERT INTO songs (path, artist, album, album_key, source)
                 VALUES (?1, 'Band', 'Album', ?2, 1)",
                rusqlite::params![disc.join("a.flac").to_string_lossy().to_string(), key],
            )
            .unwrap();
        }
        let scanner = CollectionScanner::new(db.clone());
        let read = || {
            let folders = scanner.get_album_folders(&key).unwrap();
            read_bio_sidecar(&folders, biomanager::ALBUM_BIO_FILENAME)
        };
        let mut profile = crate::profiles::get_album_profile(&conn, &key).unwrap();

        // A new file goes above the discs.
        profile.description = Some("New".into());
        save_album_profile_with_sidecar(&scanner, &conn, &profile).unwrap();
        assert!(album.join("album.md").exists());
        assert!(!discs[0].join("album.md").exists());

        // One already in a disc folder is read and updated where it is.
        std::fs::remove_file(album.join("album.md")).unwrap();
        std::fs::write(discs[1].join("album.md"), "On disc two").unwrap();
        assert_eq!(read().as_deref(), Some("On disc two"));
        profile.description = Some("Edited".into());
        save_album_profile_with_sidecar(&scanner, &conn, &profile).unwrap();
        assert_eq!(read().as_deref(), Some("Edited"));
        assert!(!album.join("album.md").exists());

        // Clearing leaves no copy to bring it back.
        std::fs::write(album.join("album.md"), "Another").unwrap();
        profile.description = None;
        save_album_profile_with_sidecar(&scanner, &conn, &profile).unwrap();
        assert_eq!(read(), None);
    }

    #[test]
    fn test_non_empty_trimmed() {
        assert_eq!(non_empty_trimmed(None), None);
        assert_eq!(non_empty_trimmed(Some("")), None);
        assert_eq!(non_empty_trimmed(Some("   \n\t  ")), None);
        assert_eq!(
            non_empty_trimmed(Some("  A short bio.  \n")),
            Some("A short bio.".to_string())
        );
    }

    #[test]
    fn test_ensure_bio_sidecar_file_errors_when_no_folder_exists() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let err = ensure_bio_sidecar_file(
            &[missing],
            biomanager::ARTIST_BIO_FILENAME,
            Some("bio".to_string()),
            "No folder on disk belongs to this artist alone.",
        )
        .unwrap_err();
        assert_eq!(err, "No folder on disk belongs to this artist alone.");
    }

    #[test]
    fn test_ensure_bio_sidecar_file_creates_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = ensure_bio_sidecar_file(
            &[dir.path().to_path_buf()],
            biomanager::ALBUM_BIO_FILENAME,
            Some("Initial notes".to_string()),
            "No folder on disk for this album.",
        )
        .unwrap();
        assert_eq!(path, dir.path().join(biomanager::ALBUM_BIO_FILENAME));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Initial notes");
    }

    #[test]
    fn test_ensure_bio_sidecar_file_creates_empty_file_when_content_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = ensure_bio_sidecar_file(
            &[dir.path().to_path_buf()],
            biomanager::ARTIST_BIO_FILENAME,
            None,
            "missing",
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }

    #[test]
    fn test_ensure_bio_sidecar_file_preserves_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join(biomanager::ARTIST_BIO_FILENAME);
        std::fs::write(&existing, "Existing bio").unwrap();

        let path = ensure_bio_sidecar_file(
            &[dir.path().to_path_buf()],
            biomanager::ARTIST_BIO_FILENAME,
            Some("Should not overwrite".to_string()),
            "missing",
        )
        .unwrap();
        assert_eq!(path, existing);
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "Existing bio");
    }

    #[test]
    fn test_album_profile_edit_keeps_fetched_artwork() {
        let stored = AlbumProfile {
            album_key: "Oceanborn".to_string(),
            description: Some("Old".to_string()),
            details_fetched: true,
            fetched_cover_filename: Some("abc_fanart_cover.jpg".to_string()),
            fetched_disc_filename: Some("abc_fanart_disc.png".to_string()),
            cover_fetched: true,
            disc_fetched: true,
            ..Default::default()
        };
        let edit = AlbumProfile {
            album_key: "Oceanborn".to_string(),
            description: Some("New".to_string()),
            ..Default::default()
        };

        let merged = merge_album_profile_edit(stored.clone(), edit);

        assert_eq!(merged.description.as_deref(), Some("New"));
        assert_eq!(merged.fetched_cover_filename, stored.fetched_cover_filename);
        assert_eq!(merged.fetched_disc_filename, stored.fetched_disc_filename);
        assert!(merged.cover_fetched && merged.disc_fetched && merged.details_fetched);
    }

    #[test]
    fn test_artist_profile_edit_keeps_fetched_data() {
        let stored = ArtistProfile {
            artist_key: "Nightwish".to_string(),
            bio: Some("Old".to_string()),
            musicbrainz_artist_id: Some("00a9f935-ba93-4fc8-a33a-993abe9c936b".to_string()),
            fetched_image_filename: Some("abc_fanart_thumb.jpg".to_string()),
            fetched_image_source: Some("fanart".to_string()),
            fetched_logo_filename: Some("abc_fanart_logo.png".to_string()),
            fetched_background_filename: Some("abc_fanart_background.jpg".to_string()),
            details_fetched: true,
            image_fetched: true,
            logo_fetched: true,
            background_fetched: true,
            ..Default::default()
        };
        let edit = ArtistProfile {
            artist_key: "Nightwish".to_string(),
            website: Some("https://nightwish.com".to_string()),
            tags: vec!["Symphonic Metal".to_string()],
            bio: Some("New".to_string()),
            ..Default::default()
        };

        let merged = merge_artist_profile_edit(stored.clone(), edit.clone());

        assert_eq!(merged.bio, edit.bio);
        assert_eq!(merged.website, edit.website);
        assert_eq!(merged.tags, edit.tags);
        assert_eq!(merged.musicbrainz_artist_id, stored.musicbrainz_artist_id);
        assert_eq!(merged.fetched_image_filename, stored.fetched_image_filename);
        assert_eq!(merged.fetched_image_source, stored.fetched_image_source);
        assert_eq!(merged.fetched_logo_filename, stored.fetched_logo_filename);
        assert_eq!(
            merged.fetched_background_filename,
            stored.fetched_background_filename
        );
        assert!(
            merged.details_fetched
                && merged.image_fetched
                && merged.logo_fetched
                && merged.background_fetched
        );
    }

    #[test]
    fn test_merge_artist_details_retrieval_preserves_external_tags_and_bio() {
        let stored = ArtistProfile {
            artist_key: "Shania Twain".to_string(),
            tags: vec!["Award-Winning".to_string(), "Country".to_string()],
            bio: Some("External bio".to_string()),
            fetched_image_filename: Some("portrait.jpg".to_string()),
            image_fetched: true,
            ..Default::default()
        };

        let (merged, added_count) = merge_artist_details_retrieval(
            stored,
            "Shania Twain",
            "042c0697-3948-4720-bf43-690240aeac43",
            &["https://shaniatwain.com".to_string()],
            vec![ArtistSocialLink {
                platform: "instagram".to_string(),
                handle_or_url: "https://instagram.com/shaniatwain".to_string(),
            }],
            Some("ca"),
        );

        assert_eq!(added_count, 2);
        assert_eq!(merged.country.as_deref(), Some("CA"));
        assert_eq!(merged.tags, vec!["Award-Winning", "Country"]);
        assert_eq!(merged.bio.as_deref(), Some("External bio"));
        assert_eq!(
            merged.fetched_image_filename.as_deref(),
            Some("portrait.jpg")
        );
        assert!(merged.image_fetched);
        assert!(merged.details_fetched);
        assert_eq!(merged.website.as_deref(), Some("https://shaniatwain.com"));
        assert_eq!(merged.social_links.len(), 1);
    }

    #[test]
    fn test_merge_artist_details_retrieval_never_overwrites_manual_country() {
        let with = |country: Option<&str>| ArtistProfile {
            artist_key: "Rush".to_string(),
            country: country.map(str::to_string),
            ..Default::default()
        };
        let merge = |stored, fetched| {
            merge_artist_details_retrieval(stored, "Rush", "mbid", &[], vec![], fetched).0
        };
        assert_eq!(
            merge(with(Some("US")), Some("CA")).country.as_deref(),
            Some("US")
        );
        assert_eq!(
            merge(with(Some("")), Some("CA")).country.as_deref(),
            Some("CA")
        );
        assert_eq!(merge(with(None), None).country, None);
        assert_eq!(merge(with(None), Some("Canada")).country, None);
    }

    #[test]
    fn test_merge_artist_profile_edit_applies_country() {
        let stored = ArtistProfile {
            country: Some("US".to_string()),
            ..Default::default()
        };
        let edit = ArtistProfile {
            country: None,
            ..Default::default()
        };
        assert_eq!(merge_artist_profile_edit(stored, edit).country, None);
    }

    #[test]
    fn test_merge_artist_image_retrieval_preserves_external_tags_and_details() {
        let stored = ArtistProfile {
            artist_key: "Dua Lipa".to_string(),
            website: Some("https://dualipa.com".to_string()),
            tags: vec!["Award-Winning".to_string(), "Pop".to_string()],
            social_links: vec![ArtistSocialLink {
                platform: "youtube".to_string(),
                handle_or_url: "https://youtube.com/@dualipa".to_string(),
            }],
            bio: Some("British-Albanian singer".to_string()),
            details_fetched: true,
            ..Default::default()
        };

        let merged = merge_artist_image_retrieval(
            stored,
            "Dua Lipa",
            ArtistImageUpdate {
                artist_mbid: "6f1a58bf-9b1b-49cf-a44a-6cefad7ae04f".to_string(),
                photo: Some((Some("dua.jpg".to_string()), "fanart".to_string())),
                mark_photo_fetched: true,
                logo_filename: Some(Some("dua_logo.png".to_string())),
                mark_logo_fetched: true,
                background_filename: None,
                mark_background_fetched: false,
            },
        );

        assert_eq!(merged.tags, vec!["Award-Winning", "Pop"]);
        assert_eq!(merged.bio.as_deref(), Some("British-Albanian singer"));
        assert_eq!(merged.website.as_deref(), Some("https://dualipa.com"));
        assert_eq!(merged.social_links.len(), 1);
        assert!(merged.details_fetched);
        assert_eq!(merged.fetched_image_filename.as_deref(), Some("dua.jpg"));
        assert_eq!(merged.fetched_image_source.as_deref(), Some("fanart"));
        assert!(merged.image_fetched);
        assert_eq!(
            merged.fetched_logo_filename.as_deref(),
            Some("dua_logo.png")
        );
        assert!(merged.logo_fetched);
        assert!(!merged.background_fetched);
    }

    #[tokio::test]
    async fn test_sweep_artwork_to_folders() {
        let temp_dir_guard = tempfile::Builder::new()
            .prefix("luminous_sweep_test_")
            .tempdir()
            .unwrap();
        let temp_dir = temp_dir_guard.path().to_path_buf();
        let db = Arc::new(crate::db::Database::new(temp_dir.clone()).unwrap());

        let album_dir = temp_dir.join("Music").join("Band").join("Album");
        std::fs::create_dir_all(&album_dir).unwrap();
        let song_path = album_dir.join("track1.flac");
        std::fs::write(&song_path, b"audio").unwrap();

        let covers_dir = temp_dir.join("covers");
        std::fs::create_dir_all(&covers_dir).unwrap();
        let cached_cover = covers_dir.join("album-1234567890abcdef.jpg");
        std::fs::write(
            &cached_cover,
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00`\x00`\x00\x00\xFF\xDB\x00C\x00",
        )
        .unwrap();

        {
            let conn = db.pool.get().unwrap();
            conn.execute(
                "INSERT INTO app_state (key, value) VALUES ('save_artwork_to_folders', 'true')",
                [],
            )
            .unwrap();
            crate::collection::upsert_song(
                &conn,
                &crate::models::Song {
                    artist: Some("Band".into()),
                    album: Some("Album".into()),
                    title: Some("Track 1".into()),
                    source: crate::models::SongSource::LocalFile,
                    path: Some(song_path.to_string_lossy().to_string()),
                    art_automatic: Some("album-1234567890abcdef.jpg".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let cover_manager = Arc::new(crate::covermanager::CoverManager::new(
            Arc::clone(&db),
            temp_dir.clone(),
        ));

        let progress_events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let progress_events_clone = Arc::clone(&progress_events);
        let result = sweep_artwork_to_folders_core(
            Arc::clone(&db),
            Arc::clone(&cover_manager),
            covers_dir,
            move |p| {
                progress_events_clone.lock().unwrap().push(p);
            },
        )
        .await
        .unwrap();

        let events = progress_events.lock().unwrap().clone();
        assert!(!events.is_empty());
        assert!(events.last().unwrap().done);

        assert_eq!(result.album_covers_exported, 1);
        assert!(album_dir.join("cover.jpg").exists());
        assert!(!cached_cover.exists(), "Cached cover should be removed");

        let updated_art: String = db
            .pool
            .get()
            .unwrap()
            .query_row("SELECT art_automatic FROM songs", [], |r| r.get(0))
            .unwrap();
        assert!(updated_art.ends_with("cover.jpg"));
    }

    #[test]
    fn test_artist_photo_upgrade_qualification() {
        let make_profile = |source: Option<&str>,
                            image_fetched: bool,
                            logo_fetched: bool,
                            background_fetched: bool| ArtistProfile {
            fetched_image_filename: source.map(|s| format!("radiohead_{s}.jpg")),
            fetched_image_source: source.map(str::to_string),
            image_fetched,
            logo_fetched,
            background_fetched,
            ..Default::default()
        };

        // Keyless environment (Deezer is highest available):
        assert!(
            crate::artist_image::can_upgrade_artist_photo(
                &make_profile(Some("wikidata"), true, false, false),
                false
            ),
            "Wikidata photo upgrades to Deezer"
        );
        assert!(
            !crate::artist_image::can_upgrade_artist_photo(
                &make_profile(Some("deezer"), true, false, false),
                false
            ),
            "Deezer photo already at highest keyless tier"
        );
        assert!(
            !crate::artist_image::can_upgrade_artist_photo(
                &make_profile(Some("fanart"), true, true, true),
                false
            ),
            "Fanart photo already exceeds keyless tier"
        );
        assert!(
            crate::artist_image::can_upgrade_artist_photo(
                &make_profile(None, false, false, false),
                false
            ),
            "Unfetched artist qualifies"
        );
        assert!(
            !crate::artist_image::can_upgrade_artist_photo(
                &make_profile(None, true, false, false),
                false
            ),
            "Keyless miss is not retried without key"
        );

        // Key available (Fanart is highest available):
        assert!(
            crate::artist_image::can_upgrade_artist_photo(
                &make_profile(Some("wikidata"), true, false, false),
                true
            ),
            "Wikidata photo upgrades to Fanart"
        );
        assert!(
            crate::artist_image::can_upgrade_artist_photo(
                &make_profile(Some("deezer"), true, false, false),
                true
            ),
            "Deezer photo upgrades to Fanart"
        );
        assert!(
            !crate::artist_image::can_upgrade_artist_photo(
                &make_profile(Some("fanart"), true, true, true),
                true
            ),
            "Fanart photo already at top tier"
        );
        assert!(
            crate::artist_image::can_upgrade_artist_photo(
                &make_profile(None, false, false, false),
                true
            ),
            "Unfetched artist qualifies for Fanart"
        );
        assert!(
            crate::artist_image::can_upgrade_artist_photo(
                &make_profile(None, true, false, false),
                true
            ),
            "Previous keyless miss retries once Fanart key is added"
        );
        assert!(
            !crate::artist_image::can_upgrade_artist_photo(
                &make_profile(None, true, true, true),
                true
            ),
            "True Fanart miss is not retried endlessly"
        );
    }
}
