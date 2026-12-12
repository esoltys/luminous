use crate::{
    models::{PlayContext, PlaybackState, RepeatMode, ShuffleMode},
    AppState, CoverManager,
};
use luminous_metadata::playlist;
use std::path::{Path, PathBuf};
use tauri::State;

/// Shared tail of every "replace the Queue and start playing" command:
/// swap the Queue's contents for `song_ids`, then hand the fresh items to
/// the player.
pub(crate) async fn replace_queue_and_play_state(
    state: &AppState,
    song_ids: &[i64],
    start_index: usize,
    context: Option<PlayContext>,
) -> Result<(), String> {
    // `with_playlists` runs the synchronous rusqlite work via
    // `block_in_place` (#1097) — see its doc comment in playlist.rs.
    let (queue_id, items) =
        crate::playlist::with_playlists(&state.playlists, |pm| pm.replace_queue(song_ids))
            .await
            .map_err(|e| e.to_string())?;
    let mut player = state.player.lock().await;
    player
        .play_playlist(items, start_index, queue_id, context)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) async fn replace_queue_and_play(
    state: &State<'_, AppState>,
    song_ids: &[i64],
    start_index: usize,
    context: Option<PlayContext>,
) -> Result<(), String> {
    replace_queue_and_play_state(state.inner(), song_ids, start_index, context).await
}

/// Recursively collects audio files under a dropped directory, mirroring the
/// library scanner's walk (`collection::scan_all`) but scoped to this one
/// ad-hoc drop rather than a watched folder. Sorted so a dropped album folder
/// plays back in a stable, predictable track order.
fn collect_dir_audio_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in walkdir::WalkDir::new(dir)
        .follow_links(true)
        .sort_by_file_name()
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.is_file() && crate::collection::is_audio_file(path) {
            out.push(path.to_path_buf());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DroppedItem {
    LocalPath(PathBuf),
    StreamUrl(playlist::ParsedTrack),
}

/// Fewest stream entries a playlist file needs to count as a station list.
/// A one-stream `.pls`/`.m3u` is the "Listen" link radio websites hand out,
/// and opening it means "tune in", so it plays like any other file.
const MIN_STATION_LIST_STREAMS: usize = 2;

/// An opened playlist file made up entirely of internet radio streams (#2279).
/// It is a list of stations to keep, not tracks to play, so the open/drop
/// commands hand it back for the user to import instead of filling the Queue
/// with it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StationListFile {
    /// The playlist file, for `import_playlist`.
    pub path: String,
    /// The name `import_playlist` gives the list: the file's own title, else its stem.
    pub name: String,
    pub station_count: usize,
}

impl StationListFile {
    /// `Some` when every entry of `parsed` is an `http(s)://` stream and
    /// there are at least `MIN_STATION_LIST_STREAMS` of them.
    fn classify(path: &Path, parsed: &playlist::ParsedPlaylist) -> Option<Self> {
        let count = parsed.tracks.len();
        let all_streams = parsed
            .tracks
            .iter()
            .all(|t| playlist::is_http_url(&t.path_or_url));
        if count < MIN_STATION_LIST_STREAMS || !all_streams {
            return None;
        }
        let name = parsed.title.clone().unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        });
        Some(Self {
            path: path.to_string_lossy().to_string(),
            name,
            station_count: count,
        })
    }
}

/// What `resolve_dropped_paths` found in the user's opened/dropped paths.
#[derive(Debug, Default)]
struct ResolvedDrop {
    /// Playable items, in the order the user gave them.
    items: Vec<DroppedItem>,
    /// Every candidate entry considered, so callers can report
    /// `skipped = attempted - played` (station-list entries aren't counted:
    /// they are offered for import, not skipped).
    attempted: usize,
    /// Playlist files set aside as station lists rather than played.
    station_lists: Vec<StationListFile>,
}

/// Expands user-dropped/opened `paths` — audio files, playlist files
/// (M3U/M3U8/PLS/XSPF, including `http(s)://` stream entries), and
/// directories (recursed) — into concrete items. A playlist file that is a
/// station list (see [`StationListFile::classify`]) is set aside instead of
/// expanded. Playable items are further narrowed once DB/tag resolution
/// runs in `resolve_songs_from_dropped_items`.
fn resolve_dropped_paths(paths: Vec<String>) -> ResolvedDrop {
    let mut resolved = Vec::new();
    let mut attempted: usize = 0;
    let mut station_lists = Vec::new();

    for path_str in paths {
        if playlist::is_http_url(&path_str) {
            attempted += 1;
            resolved.push(DroppedItem::StreamUrl(playlist::ParsedTrack {
                path_or_url: path_str.trim().to_string(),
                ..Default::default()
            }));
            continue;
        }

        let path = Path::new(&path_str);
        if !path.exists() {
            attempted += 1;
            continue;
        }

        if path.is_dir() {
            let mut dir_files = Vec::new();
            collect_dir_audio_files(path, &mut dir_files);
            // An empty/non-audio folder still counts as one attempted (and
            // therefore skipped) candidate, rather than silently vanishing.
            attempted += dir_files.len().max(1);
            resolved.extend(dir_files.into_iter().map(DroppedItem::LocalPath));
        } else if path.is_file() {
            if playlist::PlaylistFormat::from_path(path).is_some() {
                // Parse M3U/M3U8/PLS/XSPF playlist file
                let parsed = match playlist::parse_playlist(path) {
                    Ok(parsed) => parsed,
                    Err(e) => {
                        log::warn!("Failed to read playlist file '{}': {}", path_str, e);
                        attempted += 1;
                        continue;
                    }
                };
                if let Some(station_list) = StationListFile::classify(path, &parsed) {
                    station_lists.push(station_list);
                    continue;
                }
                let parent_dir = path.parent();

                for track in parsed.tracks {
                    attempted += 1;
                    let raw_path = track.path_or_url.trim();
                    if playlist::is_http_url(raw_path) {
                        resolved.push(DroppedItem::StreamUrl(track));
                        continue;
                    }
                    let clean_rel = raw_path
                        .trim_start_matches("./")
                        .trim_start_matches(".\\")
                        .trim();
                    let mut item_path = PathBuf::from(clean_rel);
                    if item_path.is_relative() {
                        if let Some(parent) = parent_dir {
                            item_path = parent.join(&item_path);
                        }
                    }

                    if item_path.exists()
                        && item_path.is_file()
                        && crate::collection::is_audio_file(&item_path)
                    {
                        resolved.push(DroppedItem::LocalPath(item_path));
                    } else {
                        log::warn!(
                            "Playlist track path could not be resolved or does not exist: {}",
                            item_path.display()
                        );
                    }
                }
            } else {
                attempted += 1;
                if crate::collection::is_audio_file(path) {
                    resolved.push(DroppedItem::LocalPath(path.to_path_buf()));
                }
            }
        }
    }

    ResolvedDrop {
        items: resolved,
        attempted,
        station_lists,
    }
}

/// Resolves already-expanded file paths into `Song` rows: matches existing
/// rows by path (normalizing slashes/case), or reads tags and upserts a fresh
/// row for anything unknown — a library song inside a watched folder, an
/// `OpenedFile` outside the library anywhere else. Shared by every
/// command that turns raw filesystem paths into Queue entries, so an
/// unmanaged file dropped or opened from outside the library is always
/// treated identically.
fn resolve_single_local_song(
    conn: &rusqlite::Connection,
    cover_manager: &CoverManager,
    watched: &crate::collection::WatchedFolders,
    item_path: &Path,
) -> Result<Option<crate::models::Song>, String> {
    use rusqlite::params;
    use rusqlite::OptionalExtension;

    let item_path_str = item_path.to_string_lossy().to_string();
    let norm_path_1 = item_path_str.replace('/', "\\");
    let norm_path_2 = item_path_str.replace('\\', "/");

    let existing: Option<crate::models::Song> = conn
        .query_row(
            &format!(
                "SELECT {} FROM songs WHERE path = ?1 OR path = ?2 OR path = ?3 OR LOWER(path) = LOWER(?1)",
                crate::collection::SONG_SELECT_COLS
            ),
            params![item_path_str, norm_path_1, norm_path_2],
            crate::collection::row_to_song,
        )
        .optional()
        .map_err(|e| e.to_string())?;

    if let Some(mut s) = existing {
        if s.unavailable {
            let _ = conn.execute(
                "UPDATE songs SET unavailable = 0 WHERE id = ?1",
                params![s.id],
            );
            s.unavailable = false;
        }
        return Ok(Some(s));
    }

    // Unknown file. Inside a watched folder it's a library song the scan
    // hasn't reached yet; anywhere else it's an opened file, queued,
    // played and counted in history without joining the library (#1842).
    let prepared =
        crate::collection::read_and_prepare_song(cover_manager, item_path).and_then(|mut song| {
            song.source = watched.source_for(item_path);
            crate::collection::upsert_song(conn, &song)
        });
    if let Err(e) = prepared {
        log::warn!("Failed to read tags for '{}': {}", item_path_str, e);
        return Ok(None);
    }

    let inserted: Result<crate::models::Song, _> = conn.query_row(
        &format!(
            "SELECT {} FROM songs WHERE path = ?1",
            crate::collection::SONG_SELECT_COLS
        ),
        params![item_path_str],
        crate::collection::row_to_song,
    );

    match inserted {
        Ok(s) => Ok(Some(s)),
        Err(e) => {
            log::error!("Failed to fetch upserted song {}: {}", item_path_str, e);
            Ok(None)
        }
    }
}

#[cfg(test)]
pub(crate) fn resolve_songs_from_paths(
    conn: &rusqlite::Connection,
    cover_manager: &CoverManager,
    resolved_paths: Vec<PathBuf>,
) -> Result<Vec<crate::models::Song>, String> {
    let mut songs = Vec::with_capacity(resolved_paths.len());
    let watched = crate::collection::WatchedFolders::load(conn).map_err(|e| e.to_string())?;

    for item_path in resolved_paths {
        if let Some(song) = resolve_single_local_song(conn, cover_manager, &watched, &item_path)? {
            songs.push(song);
        }
    }

    Ok(songs)
}

/// Shared tail of every "append these song ids to the Queue" command: appends
/// the DB rows and, when the Queue is the playlist currently playing, brings
/// the live in-memory play order in line via `sync_playing_order`.
async fn append_song_ids_to_queue(
    state: &State<'_, AppState>,
    song_ids: &[i64],
    app: &tauri::AppHandle,
) -> Result<(), String> {
    use tauri::Emitter;

    if let Some(playback_state) =
        append_song_ids_to_queue_parts(&state.playlists, &state.player, song_ids).await?
    {
        let _ = app.emit("playback-state", playback_state);
    }

    Ok(())
}

async fn append_song_ids_to_queue_parts(
    playlists: &std::sync::Arc<tokio::sync::Mutex<crate::playlist::PlaylistManager>>,
    player_lock: &tokio::sync::Mutex<crate::player::Player>,
    song_ids: &[i64],
) -> Result<Option<PlaybackState>, String> {
    if song_ids.is_empty() {
        return Ok(None);
    }
    let sids = song_ids.to_vec();
    let queue_id = crate::playlist::with_playlists(playlists, move |pm| {
        let queue = pm.queue()?;
        pm.add_songs_to_playlist(queue.id, &sids)?;
        Ok(queue.id)
    })
    .await
    .map_err(|e| e.to_string())?;

    crate::commands::playlist::sync_playing_order_parts(queue_id, playlists, player_lock).await
}

#[tauri::command]
pub async fn play_song(song_id: i64, state: State<'_, AppState>) -> Result<(), String> {
    use rusqlite::params;
    // Reject unknown ids up front so the Queue isn't cleared for nothing.
    crate::db::run_blocking(&state.db, move |conn| {
        let sql = format!(
            "SELECT {} FROM songs WHERE id = ?1",
            crate::collection::SONG_SELECT_COLS
        );
        conn.query_row(&sql, params![song_id], crate::collection::row_to_song)
            .map_err(anyhow::Error::from)
    })
    .await
    .map_err(|e| e.to_string())?;

    replace_queue_and_play(&state, &[song_id], 0, Some(PlayContext::Song)).await
}

#[tauri::command]
pub async fn play_songs(
    song_ids: Vec<i64>,
    start_index: usize,
    playlist_id: Option<i64>,
    context: Option<PlayContext>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if song_ids.is_empty() {
        return Ok(());
    }

    // Playing "into" the Queue (explicitly or by default) replaces its
    // contents; playing a real playlist just plays that playlist's rows.
    let target = match playlist_id {
        None => None,
        Some(pid) => {
            let is_queue = crate::playlist::with_playlists(&state.playlists, move |playlists| {
                let queue = playlists.queue()?;
                Ok(pid == queue.id)
            })
            .await
            .map_err(|e| e.to_string())?;

            if is_queue {
                None
            } else {
                Some(pid)
            }
        }
    };

    match target {
        None => replace_queue_and_play(&state, &song_ids, start_index, context).await,
        Some(pid) => {
            let items = crate::playlist::with_playlists(&state.playlists, move |playlists| {
                playlists.get_playlist_tracks(pid)
            })
            .await
            .map_err(|e| e.to_string())?;

            let mut player = state.player.lock().await;
            player
                .play_playlist(items, start_index, pid, context)
                .await
                .map_err(|e| e.to_string())
        }
    }
}

#[tauri::command]
pub async fn play_playlist_item(
    playlist_id: i64,
    item_index: usize,
    context: Option<PlayContext>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let items = crate::playlist::with_playlists(&state.playlists, move |playlists| {
        playlists.get_playlist_tracks(playlist_id)
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut player = state.player.lock().await;
    player
        .play_playlist(items, item_index, playlist_id, context)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn play_playlist_item_by_uuid(
    playlist_id: i64,
    uuid: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let mut player = state.player.lock().await;
    let has_item = player.has_playlist_item(playlist_id, &uuid);

    let fresh_items = if !has_item {
        drop(player);
        let items = crate::playlist::with_playlists(&state.playlists, move |pm| {
            pm.get_playlist_tracks(playlist_id)
        })
        .await
        .map_err(|e| e.to_string())?;
        player = state.player.lock().await;
        Some(items)
    } else {
        None
    };

    player
        .play_item_by_uuid(playlist_id, &uuid, fresh_items)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pause(state: State<'_, AppState>) -> Result<(), String> {
    state
        .player
        .lock()
        .await
        .pause()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn resume(state: State<'_, AppState>) -> Result<(), String> {
    state
        .player
        .lock()
        .await
        .resume()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop(state: State<'_, AppState>) -> Result<(), String> {
    state
        .player
        .lock()
        .await
        .stop()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn next_track(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri::Emitter;
    let mut player = state.player.lock().await;
    if let Some(stats) = player.note_manual_skip() {
        let _ = app.emit("song-stats-changed", stats);
    }
    player.next_track().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn previous_track(state: State<'_, AppState>) -> Result<(), String> {
    state
        .player
        .lock()
        .await
        .previous_track()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn seek_to(
    position_nanosec: i64,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let player = state.player.lock().await;
    player
        .seek_to(position_nanosec as u64)
        .await
        .map_err(|e| e.to_string())?;
    let playback_state = player.get_state().await;
    crate::media_session::mirror_state(&app, &playback_state).await;
    Ok(())
}

/// Returns the volume applied, which the safety ceiling (#1890) may have
/// lowered from `volume`.
#[tauri::command]
pub async fn set_volume(volume: f32, state: State<'_, AppState>) -> Result<f32, String> {
    let mut player = state.player.lock().await;
    player.set_volume(volume).await.map_err(|e| e.to_string())?;
    Ok(player.volume)
}

/// Play at `speed` times normal without changing pitch (#2142). The engine
/// clamps to 0.25-3.0 in 0.05 steps; the result, as applied, arrives as
/// `playback-state` and is returned here.
#[tauri::command]
pub async fn set_playback_speed(
    speed: f32,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<f32, String> {
    use tauri::Emitter;
    let mut player = state.player.lock().await;
    player
        .set_playback_speed(speed)
        .await
        .map_err(|e| e.to_string())?;
    let playback_state = player.get_state().await;
    crate::media_session::mirror_state(&app, &playback_state).await;
    let _ = app.emit("playback-state", playback_state);
    Ok(player.playback_speed)
}

/// Turn the volume safety ceiling (#1890) on or off and set its level; the
/// result, including any volume it lowered, arrives as `playback-state`.
#[tauri::command]
pub async fn set_volume_safety(
    enabled: bool,
    ceiling: f32,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    use tauri::Emitter;
    let mut player = state.player.lock().await;
    player.set_volume_safety(enabled, ceiling).await;
    let playback_state = player.get_state().await;
    crate::media_session::mirror_state(&app, &playback_state).await;
    let _ = app.emit("playback-state", playback_state);
    Ok(())
}

#[tauri::command]
pub async fn get_playback_state(state: State<'_, AppState>) -> Result<PlaybackState, String> {
    Ok(state.player.lock().await.get_state().await)
}

/// Re-syncs the active playback queue (and current song) with the database.
/// Call after a library rescan so a track that was already queued before a
/// move/deletion picks up its corrected path (or gets marked unavailable)
/// without requiring the queue to be rebuilt or the app restarted.
#[tauri::command]
pub async fn refresh_playback_queue(state: State<'_, AppState>) -> Result<PlaybackState, String> {
    let mut player = state.player.lock().await;
    player.resync_queue_with_db().map_err(|e| e.to_string())?;
    Ok(player.get_state().await)
}

#[tauri::command]
pub async fn set_shuffle_mode(mode: ShuffleMode, state: State<'_, AppState>) -> Result<(), String> {
    state.player.lock().await.set_shuffle_mode(mode);
    // A primed gapless next track may no longer match the new order — drop it
    // and let the engine re-request a preload.
    let _ = state.audio.lock().await.clear_preload();
    Ok(())
}

#[tauri::command]
pub async fn set_repeat_mode(
    mode: RepeatMode,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let due = crate::player::with_player(&state.player, |p| {
        p.set_repeat_mode(mode);
        p.auto_continue_seed().is_some()
    })
    .await;
    let _ = state.audio.lock().await.clear_preload();
    // Turning Repeat off near the end of the Queue: Auto Continue can top
    // up now rather than waiting for the next track to start.
    if due {
        tauri::async_runtime::spawn(crate::continue_mix::maybe_extend(app));
    }
    Ok(())
}

/// Turns Auto Continue (#1235) on or off. Persisted and fire-and-forget;
/// switching it on with the Queue already near its end tops it up at once.
#[tauri::command]
pub async fn set_auto_continue(
    enabled: bool,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    use tauri::Emitter;
    let (snapshot, due) = {
        let mut p = state.player.lock().await;
        tokio::task::block_in_place(|| p.set_auto_continue(enabled));
        (p.get_state().await, p.auto_continue_seed().is_some())
    };
    let _ = app.emit("playback-state", snapshot);
    if due {
        tauri::async_runtime::spawn(crate::continue_mix::maybe_extend(app));
    }
    Ok(())
}

/// What actually happened to the files the user opened. Unplayable inputs
/// are an outcome to report (the store shows a toast), not an error to
/// throw — a Result::Err here would escape as an unhandled rejection.
/// Station-list playlist files are neither played nor skipped: they come back
/// in `station_lists` for the frontend to offer as an import (#2279).
#[derive(serde::Serialize)]
pub struct OpenAndPlayOutcome {
    pub played: usize,
    pub skipped: usize,
    pub station_lists: Vec<StationListFile>,
}

/// What actually happened to the files the user dropped/added to the Queue.
/// Same shape as `OpenAndPlayOutcome` conceptually, but `added` (not
/// `played`) since these tracks were appended, not started playing.
#[derive(serde::Serialize)]
pub struct AddPathsOutcome {
    pub added: usize,
    pub skipped: usize,
    pub station_lists: Vec<StationListFile>,
}

/// Resolves opened/dropped `paths` into playable `Song` rows, plus the
/// station-list files set aside for import. Returns
/// `(songs, attempted, station_lists)`.
async fn resolve_opened_paths(
    state: &State<'_, AppState>,
    paths: Vec<String>,
) -> Result<(Vec<crate::models::Song>, usize, Vec<StationListFile>), String> {
    let ResolvedDrop {
        items,
        attempted,
        station_lists,
    } = resolve_dropped_paths(paths);
    if items.is_empty() {
        return Ok((Vec::new(), attempted, station_lists));
    }
    let cover_manager = state.cover_manager.clone();
    let songs = crate::db::run_blocking(&state.db, move |conn| {
        resolve_songs_from_dropped_items(conn, &cover_manager, items).map_err(anyhow::Error::msg)
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok((songs, attempted, station_lists))
}

fn resolve_songs_from_dropped_items(
    conn: &rusqlite::Connection,
    cover_manager: &CoverManager,
    items: Vec<DroppedItem>,
) -> Result<Vec<crate::models::Song>, String> {
    let mut songs = Vec::with_capacity(items.len());
    let watched = crate::collection::WatchedFolders::load(conn).map_err(|e| e.to_string())?;
    for item in items {
        match item {
            DroppedItem::LocalPath(path) => {
                if let Some(song) = resolve_single_local_song(conn, cover_manager, &watched, &path)?
                {
                    songs.push(song);
                }
            }
            DroppedItem::StreamUrl(track) => {
                match crate::radio_directory::upsert_stream_station(
                    conn,
                    &track.path_or_url,
                    track.title.as_deref(),
                    None,
                ) {
                    Ok(song) => songs.push(song),
                    Err(e) => {
                        log::warn!("Failed to resolve stream '{}': {}", track.path_or_url, e);
                    }
                }
            }
        }
    }
    Ok(songs)
}

#[tauri::command]
pub async fn open_and_play(
    paths: Vec<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<OpenAndPlayOutcome, String> {
    use tauri::Emitter;

    let (songs, attempted, station_lists) = resolve_opened_paths(&state, paths).await?;

    if songs.is_empty() {
        // Nothing decodable — leave the current Queue untouched.
        return Ok(OpenAndPlayOutcome {
            played: 0,
            skipped: attempted,
            station_lists,
        });
    }

    let song_ids: Vec<i64> = songs.iter().map(|s| s.id).collect();

    replace_queue_and_play(&state, &song_ids, 0, Some(PlayContext::Song)).await?;
    let _ = app.emit("library-changed", ());
    Ok(OpenAndPlayOutcome {
        played: songs.len(),
        skipped: attempted.saturating_sub(songs.len()),
        station_lists,
    })
}

/// Drag-and-dropped (or otherwise opened) paths, resolved and appended to the
/// end of the Queue instead of replacing it — the "hold Shift to append"
/// counterpart to `open_and_play`. Playback is left untouched.
#[tauri::command]
pub async fn add_paths_to_queue(
    paths: Vec<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<AddPathsOutcome, String> {
    let (songs, attempted, station_lists) = resolve_opened_paths(&state, paths).await?;

    if songs.is_empty() {
        return Ok(AddPathsOutcome {
            added: 0,
            skipped: attempted,
            station_lists,
        });
    }

    let song_ids: Vec<i64> = songs.iter().map(|s| s.id).collect();
    append_song_ids_to_queue(&state, &song_ids, &app).await?;

    Ok(AddPathsOutcome {
        added: songs.len(),
        skipped: attempted.saturating_sub(songs.len()),
        station_lists,
    })
}

/// Whether Shift is physically held right now, queried from the OS rather
/// than the DOM. A native OS file drag doesn't give the target window
/// keyboard focus while hovering, so the frontend's keydown/keyup listeners
/// never fire during a drag-and-drop — this is the only reliable way to tell
/// a plain drop (replace Queue) apart from a Shift-drop (append to Queue).
#[tauri::command]
pub fn is_shift_key_held() -> bool {
    platform_is_shift_key_held()
}

#[cfg(windows)]
fn platform_is_shift_key_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};

    // High bit set means the key is currently down. Safe to call from any
    // thread; doesn't require window focus.
    (unsafe { GetAsyncKeyState(VK_SHIFT as i32) } as u16 & 0x8000) != 0
}

// No X11/Wayland key-state API is wired up on Linux, so this degrades to
// "not held" rather than pulling in an X11 dependency for a minor
// drag-and-drop modifier — Shift-drop just isn't available there yet.
#[cfg(not(windows))]
fn platform_is_shift_key_held() -> bool {
    false
}

#[tauri::command]
pub async fn get_startup_file(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let mut lock = state.startup_file.lock().await;
    Ok(lock.take())
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SupportedExtensions {
    pub audio: &'static [&'static str],
    pub playlists: &'static [&'static str],
    pub images: &'static [&'static str],
}

/// Authoritative audio and playlist file extensions for the frontend file-open
/// dialog, derived from `collection::AUDIO_EXTENSIONS` and `PlaylistFormat::EXTENSIONS`.
#[tauri::command]
pub fn get_supported_extensions() -> SupportedExtensions {
    SupportedExtensions {
        audio: crate::collection::AUDIO_EXTENSIONS,
        playlists: playlist::PlaylistFormat::EXTENSIONS,
        images: crate::custom_cover::IMAGE_EXTENSIONS,
    }
}

/// Add songs to the built-in Queue: appends the DB rows and, when the Queue
/// is the playlist currently playing, updates the live in-memory play order
/// so the two stay in sync in one call.
#[tauri::command]
pub async fn add_songs_to_queue(
    song_ids: Vec<i64>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    append_song_ids_to_queue(&state, &song_ids, &app).await
}

/// Snapshots the active audio pipeline configuration for the current track (#1041).
#[tauri::command]
pub async fn get_audio_pipeline_info(
    state: State<'_, AppState>,
) -> Result<Option<crate::models::AudioPipelineInfo>, String> {
    let player = state.player.lock().await;
    let audio = state.audio.lock().await;
    Ok(player.get_pipeline_info(&audio))
}

/// An output device as Settings lists it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct OutputDevice {
    #[serde(flatten)]
    pub info: luminous_audio::AudioDeviceInfo,
    /// False for the chosen device while it's unplugged: it stays listed (and
    /// chosen) under its last known name.
    pub connected: bool,
}

/// Every connected output device across the supported backends, plus the
/// chosen device when it isn't connected, so Settings never silently shows
/// another device in its place.
#[tauri::command]
pub async fn get_audio_output_devices(
    state: State<'_, AppState>,
) -> Result<Vec<OutputDevice>, String> {
    let connected = tokio::task::spawn_blocking(luminous_audio::enumerate_output_devices)
        .await
        .map_err(|e| e.to_string())?;
    let config = state.audio.lock().await.output_config();
    let last_seen: Option<SeenDevice> = crate::db::run_blocking(&state.db, |conn| {
        Ok(conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'audio_output_device_seen'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok())
    })
    .await
    .ok()
    .flatten()
    .and_then(|json| serde_json::from_str(&json).ok());

    let (devices, seen) = list_with_chosen_device(connected, &config, last_seen);
    if let Some(json) = seen.and_then(|seen| serde_json::to_string(&seen).ok()) {
        let _ = crate::db::run_blocking(&state.db, move |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('audio_output_device_seen', ?1)",
                rusqlite::params![json],
            )?;
            Ok(())
        })
        .await;
    }
    Ok(devices)
}

/// The chosen output device as it was last seen connected.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct SeenDevice {
    id: String,
    name: String,
}

/// Lists `connected`, adding the device `config` chooses if it isn't among
/// them, under its name in `last_seen` when that is the same device, or else
/// its id. Also returns the chosen device to remember when it is connected
/// and differs from `last_seen`.
fn list_with_chosen_device(
    connected: Vec<luminous_audio::AudioDeviceInfo>,
    config: &luminous_audio::AudioOutputConfig,
    last_seen: Option<SeenDevice>,
) -> (Vec<OutputDevice>, Option<SeenDevice>) {
    let chosen = config.device_id.as_deref();
    let present = connected
        .iter()
        .find(|d| d.backend == config.backend && Some(d.id.as_str()) == chosen);
    let seen = present
        .map(|d| SeenDevice {
            id: d.id.clone(),
            name: d.name.clone(),
        })
        .filter(|seen| last_seen.as_ref() != Some(seen));
    let missing = chosen.filter(|_| present.is_none()).map(|id| OutputDevice {
        info: luminous_audio::AudioDeviceInfo {
            id: id.to_string(),
            name: last_seen
                .filter(|seen| seen.id == id)
                .map_or_else(|| id.to_string(), |seen| seen.name),
            backend: config.backend,
            is_default: false,
        },
        connected: false,
    });
    let devices = connected
        .into_iter()
        .map(|info| OutputDevice {
            info,
            connected: true,
        })
        .chain(missing)
        .collect();
    (devices, seen)
}

/// Returns the current active audio output settings (backend and selected device).
#[tauri::command]
pub async fn get_audio_output_settings(
    state: State<'_, AppState>,
) -> Result<luminous_audio::AudioOutputConfig, String> {
    let audio = state.audio.lock().await;
    Ok(audio.output_config())
}

/// Applies audio output backend/device settings and persists them to app_state.
#[tauri::command]
pub async fn set_audio_output_settings(
    state: State<'_, AppState>,
    settings: luminous_audio::AudioOutputConfig,
) -> Result<(), String> {
    {
        let audio = state.audio.lock().await;
        let _ = audio.set_output_config(settings.clone());
    }

    let backend_str = audio_backend_key(settings.backend);
    let dev_id = settings.device_id.unwrap_or_default();

    let _ = crate::db::run_blocking(&state.db, move |conn| {
        let pairs = [
            ("audio_output_backend", backend_str),
            ("audio_output_device_id", dev_id),
        ];
        for (k, v) in pairs {
            if let Err(e) = conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![k, v],
            ) {
                log::error!("Failed to persist audio output setting '{k}': {e}");
            }
        }
        Ok(())
    })
    .await;

    Ok(())
}

/// The `app_state` value an output backend is persisted as: its serialized
/// name, so the setting, the IPC payload and the stored value agree.
fn audio_backend_key(backend: luminous_audio::AudioBackendKind) -> String {
    serde_json::to_value(backend)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Reads a persisted backend back; unknown values mean the shared default.
pub(crate) fn parse_audio_backend(key: String) -> luminous_audio::AudioBackendKind {
    serde_json::from_value(serde_json::Value::String(key)).unwrap_or_default()
}

/// Opens the native ASIO control panel for the active driver or specified device.
#[tauri::command]
pub async fn open_asio_control_panel(
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    let dev = match device_id.filter(|s| !s.is_empty()) {
        Some(id) => Some(id),
        None => {
            let audio = state.audio.lock().await;
            audio.output_config().device_id
        }
    };
    tokio::task::spawn_blocking(move || {
        luminous_audio::asio::open_asio_control_panel_by_clsid(dev.as_deref().unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> luminous_audio::AudioDeviceInfo {
        luminous_audio::AudioDeviceInfo {
            id: id.into(),
            name: name.into(),
            backend: luminous_audio::AudioBackendKind::Alsa,
            is_default: false,
        }
    }

    fn alsa_choosing(id: Option<&str>) -> luminous_audio::AudioOutputConfig {
        luminous_audio::AudioOutputConfig {
            backend: luminous_audio::AudioBackendKind::Alsa,
            device_id: id.map(str::to_owned),
        }
    }

    #[test]
    fn an_unplugged_chosen_device_stays_listed_under_its_last_name() {
        let pch = device("hw:CARD=PCH,DEV=0", "HDA Intel PCH");
        let earpods_seen = SeenDevice {
            id: "hw:CARD=EarPods,DEV=0".into(),
            name: "EarPods — USB Audio".into(),
        };
        let (devices, to_store) = list_with_chosen_device(
            vec![pch.clone()],
            &alsa_choosing(Some("hw:CARD=EarPods,DEV=0")),
            Some(earpods_seen.clone()),
        );
        assert_eq!(to_store, None);
        assert_eq!(devices.len(), 2);
        assert!(devices[0].connected);
        assert_eq!(devices[1].info.name, "EarPods — USB Audio");
        assert!(!devices[1].connected);

        // Never seen by name, or the name seen is another device's: its id
        // stands in.
        for last_seen in [None, Some(earpods_seen)] {
            let (devices, _) = list_with_chosen_device(
                vec![pch.clone()],
                &alsa_choosing(Some("hw:CARD=Scarlett,DEV=0")),
                last_seen,
            );
            assert_eq!(devices[1].info.name, "hw:CARD=Scarlett,DEV=0");
        }
    }

    #[test]
    fn a_connected_chosen_device_is_listed_once_and_its_name_remembered() {
        let earpods = device("hw:CARD=EarPods,DEV=0", "EarPods — USB Audio");
        let config = alsa_choosing(Some("hw:CARD=EarPods,DEV=0"));
        let (devices, to_store) = list_with_chosen_device(vec![earpods.clone()], &config, None);
        assert_eq!(devices.len(), 1);
        assert!(devices[0].connected);
        let seen = to_store.expect("remembered");
        assert_eq!(seen.name, "EarPods — USB Audio");

        let (_, to_store) = list_with_chosen_device(vec![earpods], &config, Some(seen));
        assert_eq!(to_store, None, "already remembered");
    }

    #[test]
    fn no_chosen_device_adds_nothing() {
        let (devices, to_store) = list_with_chosen_device(
            vec![device("hw:CARD=PCH,DEV=0", "PCH")],
            &alsa_choosing(None),
            None,
        );
        assert_eq!(devices.len(), 1);
        assert_eq!(to_store, None);
    }

    #[test]
    fn audio_backends_round_trip_through_their_persisted_key() {
        use luminous_audio::AudioBackendKind as K;
        for backend in [K::Cpal, K::Asio, K::WasapiExclusive, K::Alsa] {
            assert_eq!(parse_audio_backend(audio_backend_key(backend)), backend);
        }
        // Values written before exclusive mode existed still restore.
        assert_eq!(parse_audio_backend("asio".into()), K::Asio);
        assert_eq!(parse_audio_backend("cpal".into()), K::Cpal);
        assert_eq!(parse_audio_backend("bogus".into()), K::Cpal);
    }
    use std::fs;

    #[test]
    fn resolve_dropped_paths_expands_a_directory_recursively_and_sorted() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("disc2")).unwrap();
        fs::write(dir.path().join("b.mp3"), b"").unwrap();
        fs::write(dir.path().join("a.flac"), b"").unwrap();
        fs::write(dir.path().join("notes.txt"), b"").unwrap();
        fs::write(dir.path().join("disc2/c.wav"), b"").unwrap();

        let ResolvedDrop {
            items: resolved,
            attempted,
            ..
        } = resolve_dropped_paths(vec![dir.path().to_string_lossy().to_string()]);

        assert_eq!(attempted, 3);
        let names: Vec<String> = resolved
            .iter()
            .map(|item| match item {
                DroppedItem::LocalPath(p) => p.file_name().unwrap().to_string_lossy().to_string(),
                DroppedItem::StreamUrl(t) => t.path_or_url.clone(),
            })
            .collect();
        assert_eq!(names, vec!["a.flac", "b.mp3", "c.wav"]);
    }

    #[test]
    fn resolve_dropped_paths_counts_an_empty_directory_as_one_skipped_candidate() {
        let dir = tempfile::tempdir().unwrap();

        let ResolvedDrop {
            items: resolved,
            attempted,
            ..
        } = resolve_dropped_paths(vec![dir.path().to_string_lossy().to_string()]);

        assert!(resolved.is_empty());
        assert_eq!(attempted, 1);
    }

    #[test]
    fn resolve_dropped_paths_accepts_a_single_audio_file() {
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("song.mp3");
        fs::write(&file_path, b"").unwrap();

        let ResolvedDrop {
            items: resolved,
            attempted,
            ..
        } = resolve_dropped_paths(vec![file_path.to_string_lossy().to_string()]);

        assert_eq!(attempted, 1);
        assert_eq!(resolved, vec![DroppedItem::LocalPath(file_path)]);
    }

    #[test]
    fn resolve_dropped_paths_accepts_http_streams_from_pls_file() {
        let dir = tempfile::tempdir().unwrap();
        let pls_path = dir.path().join("station.pls");
        fs::write(
            &pls_path,
            "[playlist]\nNumberOfEntries=1\nFile1=https://stream.example.com/live%201\nTitle1=Example FM\nLength1=-1\n",
        )
        .unwrap();

        let ResolvedDrop {
            items: resolved,
            attempted,
            ..
        } = resolve_dropped_paths(vec![pls_path.to_string_lossy().to_string()]);

        assert_eq!(attempted, 1);
        assert_eq!(
            resolved,
            vec![DroppedItem::StreamUrl(playlist::ParsedTrack {
                path_or_url: "https://stream.example.com/live%201".to_string(),
                title: Some("Example FM".to_string()),
                artist: None,
                album: None,
                duration_sec: None,
            })]
        );
    }

    #[test]
    fn resolve_dropped_paths_sets_aside_an_all_stream_playlist_as_a_station_list() {
        let dir = tempfile::tempdir().unwrap();
        let m3u_path = dir.path().join("soma_fm.m3u");
        // Shaped like the SomaFM channel list: comment header, no #EXTM3U, CRLF.
        fs::write(
            &m3u_path,
            "# SomaFM channels\r\n#\r\n#EXTINF:0,SomaFM: Groove Salad: Ambient beats\r\nhttp://ice5.somafm.com/groovesalad-128-mp3\r\n#EXTINF:0,SomaFM: Drone Zone: Atmospheric textures\r\nhttp://ice5.somafm.com/dronezone-128-mp3\r\n#EXTINF:0,SomaFM: Lush: Sensuous vocals\r\nhttp://ice5.somafm.com/lush-128-mp3\r\n",
        )
        .unwrap();
        let audio_path = dir.path().join("song.mp3");
        fs::write(&audio_path, b"").unwrap();

        let drop = resolve_dropped_paths(vec![
            m3u_path.to_string_lossy().to_string(),
            audio_path.to_string_lossy().to_string(),
        ]);

        assert_eq!(drop.items, vec![DroppedItem::LocalPath(audio_path)]);
        assert_eq!(
            drop.attempted, 1,
            "station entries are not skipped candidates"
        );
        assert_eq!(
            drop.station_lists,
            vec![StationListFile {
                path: m3u_path.to_string_lossy().to_string(),
                name: "soma_fm".to_string(),
                station_count: 3,
            }]
        );
    }

    #[test]
    fn resolve_dropped_paths_plays_a_playlist_mixing_streams_and_local_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("song.mp3"), b"").unwrap();
        let m3u_path = dir.path().join("mixed.m3u");
        fs::write(
            &m3u_path,
            "#EXTM3U\nhttp://a.example.com/live\nhttp://b.example.com/live\nsong.mp3\n",
        )
        .unwrap();

        let drop = resolve_dropped_paths(vec![m3u_path.to_string_lossy().to_string()]);

        assert!(drop.station_lists.is_empty());
        assert_eq!(drop.items.len(), 3);
        assert_eq!(drop.attempted, 3);
    }

    #[test]
    fn resolve_dropped_paths_skips_non_audio_files_and_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let text_path = dir.path().join("readme.txt");
        fs::write(&text_path, b"").unwrap();
        let missing_path = dir.path().join("missing.mp3");

        let ResolvedDrop {
            items: resolved,
            attempted,
            ..
        } = resolve_dropped_paths(vec![
            text_path.to_string_lossy().to_string(),
            missing_path.to_string_lossy().to_string(),
        ]);

        assert!(resolved.is_empty());
        assert_eq!(attempted, 2);
    }

    #[test]
    fn is_shift_key_held_does_not_panic() {
        // On Windows the actual boolean depends on real input state and
        // isn't something a unit test can control; just assert it returns.
        // On every other platform it's a fixed `false` (see
        // `platform_is_shift_key_held`).
        #[cfg(not(windows))]
        assert!(!is_shift_key_held());
        #[cfg(windows)]
        let _ = is_shift_key_held();
    }

    #[test]
    fn get_supported_extensions_returns_authoritative_lists() {
        let exts = get_supported_extensions();
        assert_eq!(exts.audio, crate::collection::AUDIO_EXTENSIONS);
        assert_eq!(exts.playlists, playlist::PlaylistFormat::EXTENSIONS);
        assert!(!exts.audio.is_empty());
        assert!(!exts.playlists.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn append_song_ids_to_queue_leaves_other_playing_playlist_untouched() {
        use std::sync::Arc;
        use tokio::sync::Mutex;

        let temp_dir = tempfile::Builder::new()
            .prefix("luminous_cmd_player_test_")
            .tempdir()
            .unwrap();
        let db = Arc::new(crate::db::Database::new(temp_dir.path().to_path_buf()).unwrap());
        {
            let conn = db.pool.get().unwrap();
            for id in 1..=4i64 {
                conn.execute(
                    "INSERT INTO songs (id, path, title, artist, album, length_nanosec) \
                     VALUES (?1, ?2, ?3, 'Artist', 'Album', 180000000000)",
                    rusqlite::params![id, format!("/fake/path{id}.mp3"), format!("Track {id}")],
                )
                .unwrap();
            }
        }

        let mut manager = crate::playlist::PlaylistManager::new(db.clone()).unwrap();
        let queue = manager.queue().unwrap();
        let custom = manager.create_playlist("Custom").unwrap();
        manager.add_songs_to_playlist(custom.id, &[1, 2]).unwrap();
        let custom_items = manager.get_playlist_tracks(custom.id).unwrap();

        let audio = Arc::new(Mutex::new(crate::audio::AudioEngine::new()));
        let mut player = crate::player::Player::new(db.clone(), audio);
        player
            .play_playlist(custom_items, 0, custom.id, None)
            .await
            .unwrap();

        let playlists = Arc::new(Mutex::new(manager));
        let player_lock = Arc::new(Mutex::new(player));

        // Appending to the Queue while a custom playlist plays must update the
        // Queue in DB without touching the playing playlist's loaded order.
        let emitted = append_song_ids_to_queue_parts(&playlists, &player_lock, &[3, 4])
            .await
            .unwrap();
        assert!(emitted.is_none());

        {
            let player = player_lock.lock().await;
            assert_eq!(player.current_playlist_id, Some(custom.id));
            let live_ids: Vec<i64> = player
                .get_playlist_tracks_in_playback_order()
                .into_iter()
                .map(|i| i.song.unwrap().id)
                .collect();
            assert_eq!(live_ids, vec![1, 2]);
        }
        {
            let pm = playlists.lock().await;
            let queue_ids: Vec<i64> = pm
                .get_playlist_tracks(queue.id)
                .unwrap()
                .into_iter()
                .map(|i| i.song.unwrap().id)
                .collect();
            assert_eq!(queue_ids, vec![3, 4]);
        }

        // When the Queue itself is playing, appending to it updates the live order.
        let queue_items = playlists
            .lock()
            .await
            .get_playlist_tracks(queue.id)
            .unwrap();
        player_lock
            .lock()
            .await
            .play_playlist(queue_items, 0, queue.id, None)
            .await
            .unwrap();

        let emitted = append_song_ids_to_queue_parts(&playlists, &player_lock, &[2])
            .await
            .unwrap();
        assert!(emitted.is_some());

        let live_ids: Vec<i64> = player_lock
            .lock()
            .await
            .get_playlist_tracks_in_playback_order()
            .into_iter()
            .map(|i| i.song.unwrap().id)
            .collect();
        assert_eq!(live_ids, vec![3, 4, 2]);
    }
}
