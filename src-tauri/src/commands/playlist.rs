use crate::{
    models::{Playlist, PlaylistItem, QueuePopulationMode},
    playlist::PlaylistManager,
    AppState,
};
use tauri::State;

/// Thin `String`-error adapter over [`crate::playlist::with_playlists`] for
/// this module's `#[tauri::command]` handlers, which all return
/// `Result<_, String>` per this project's IPC command convention.
async fn with_playlists<F, R>(state: &State<'_, AppState>, f: F) -> Result<R, String>
where
    F: FnOnce(&mut PlaylistManager) -> anyhow::Result<R>,
{
    crate::playlist::with_playlists(&state.playlists, f)
        .await
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
pub struct PlaylistNameCheck {
    pub valid: bool,
    /// Why the name was rejected ("reserved"), when invalid.
    pub reason: Option<String>,
}

/// Answers "would this playlist name be rejected?" so the frontend can
/// validate before submitting, instead of matching substrings of the
/// create/rename error message after the fact.
#[tauri::command]
pub fn validate_playlist_name(name: String) -> PlaylistNameCheck {
    if crate::playlist::is_reserved_playlist_name(&name) {
        PlaylistNameCheck {
            valid: false,
            reason: Some("reserved".to_string()),
        }
    } else {
        PlaylistNameCheck {
            valid: true,
            reason: None,
        }
    }
}

#[tauri::command]
pub async fn create_playlist(name: String, state: State<'_, AppState>) -> Result<Playlist, String> {
    with_playlists(&state, |pm| pm.create_playlist(&name)).await
}

#[tauri::command]
pub async fn delete_playlist(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    with_playlists(&state, |pm| pm.delete_playlist(id)).await
}

#[tauri::command]
pub async fn rename_playlist(
    id: i64,
    name: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| pm.rename_playlist(id, &name)).await
}

#[tauri::command]
pub async fn reorder_playlists(
    order: Vec<i64>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| pm.reorder_playlists(&order)).await?;
    use tauri::Emitter;
    // Empty ID list: only playlist display order changed, not any playlist's tracks,
    // so subscribers refresh the list without refetching the active playlist's items.
    let _ = app.emit("playlists-changed", Vec::<i64>::new());
    Ok(())
}

#[tauri::command]
pub async fn get_playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, String> {
    with_playlists(&state, |pm| pm.get_playlists()).await
}

/// Runs the genre, decade, and BPM auto-playlist syncs together — the
/// frontend used to invoke these as three separate round trips in lockstep
/// at every call site.
#[tauri::command]
pub async fn sync_all_auto_playlists(app: tauri::AppHandle) -> Result<(), String> {
    crate::playlist::sync_all_auto_playlists_and_notify(&app)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_by_decade(
    state: State<'_, AppState>,
    decade: String,
    limit: Option<i64>,
    mode: Option<QueuePopulationMode>,
) -> Result<Vec<crate::models::Song>, String> {
    let limit = limit.unwrap_or(50);
    let mode = mode.unwrap_or_default();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_decade(&decade, limit, mode)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_by_bpm(
    state: State<'_, AppState>,
    spec: String,
    limit: Option<i64>,
    mode: Option<QueuePopulationMode>,
) -> Result<Vec<crate::models::Song>, String> {
    let (min, max) = crate::collection::parse_bpm_range_spec(&spec)
        .ok_or_else(|| format!("Invalid BPM range spec: {spec}"))?;
    let limit = limit.unwrap_or(50);
    let mode = mode.unwrap_or_default();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_bpm_range(min, max, limit, mode)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_by_artist_tag(
    state: State<'_, AppState>,
    tag: String,
    limit: Option<i64>,
    mode: Option<QueuePopulationMode>,
) -> Result<Vec<crate::models::Song>, String> {
    let limit = limit.unwrap_or(50);
    let mode = mode.unwrap_or_default();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_artist_tag(&tag, limit, mode)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_songs_by_artist_country(
    state: State<'_, AppState>,
    country: String,
    limit: Option<i64>,
    mode: Option<QueuePopulationMode>,
) -> Result<Vec<crate::models::Song>, String> {
    let limit = limit.unwrap_or(50);
    let mode = mode.unwrap_or_default();
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_artist_country(&country, limit, mode)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_playlists_by_artist(
    artist: String,
    state: State<'_, AppState>,
) -> Result<Vec<Playlist>, String> {
    with_playlists(&state, |pm| pm.get_playlists_by_artist(&artist)).await
}

#[tauri::command]
pub async fn get_playlist_tracks(
    playlist_id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<PlaylistItem>, String> {
    let player = state.player.lock().await;
    if player.current_playlist_id == Some(playlist_id) {
        let items = player.get_playlist_tracks_in_playback_order();
        if !items.is_empty() {
            return Ok(items);
        }
    }
    drop(player);

    with_playlists(&state, |pm| pm.get_playlist_tracks(playlist_id)).await
}

#[tauri::command]
pub async fn add_to_playlist(
    playlist_id: i64,
    song_ids: Vec<i64>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.add_songs_to_playlist(playlist_id, &song_ids)
    })
    .await?;
    sync_playing_order(playlist_id, &app, &state).await
}

#[tauri::command]
pub async fn remove_from_playlist(
    playlist_id: i64,
    uuids: Vec<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| pm.remove_from_playlist(playlist_id, &uuids)).await?;
    sync_playing_order(playlist_id, &app, &state).await
}

/// Removes duplicate items from a playlist (see
/// `PlaylistManager::deduplicate_playlist` for the identity rule). Returns
/// the removed uuids.
#[tauri::command]
pub async fn deduplicate_playlist(
    playlist_id: i64,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let removed_uuids = with_playlists(&state, |pm| pm.deduplicate_playlist(playlist_id)).await?;
    sync_playing_order(playlist_id, &app, &state).await?;
    Ok(removed_uuids)
}

/// "Relink unavailable": relinks a playlist's unavailable items to library
/// songs matched by path or tags (see `PlaylistManager::relink_missing_items`).
/// Returns how many were relinked.
#[tauri::command]
pub async fn relink_missing_playlist_items(
    playlist_id: i64,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    with_playlists(&state, |pm| pm.relink_missing_items(playlist_id)).await
}

/// Every command that edits a playlist's items or order ends here. When
/// `playlist_id` is the playlist being played, the player's loaded copy is
/// brought in line with the saved playlist (see `Player::follow_playlist`)
/// and the new state broadcast; `get_playlist_tracks` serves that loaded
/// copy for the playing playlist, so an edit that skipped this would be
/// saved but not shown.
pub(crate) async fn sync_playing_order(
    playlist_id: i64,
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<(), String> {
    use tauri::Emitter;

    if let Some(playback_state) =
        sync_playing_order_parts(playlist_id, &state.playlists, &state.player).await?
    {
        let _ = app.emit("playback-state", playback_state);
    }
    Ok(())
}

/// Core of [`sync_playing_order`] without the Tauri `AppHandle` wrapper, so
/// command modules and unit tests can sync `Player` against `PlaylistManager`
/// and receive the updated `PlaybackState` when the playing playlist changed.
pub(crate) async fn sync_playing_order_parts(
    playlist_id: i64,
    playlists: &std::sync::Arc<tokio::sync::Mutex<PlaylistManager>>,
    player_lock: &tokio::sync::Mutex<crate::player::Player>,
) -> Result<Option<crate::models::PlaybackState>, String> {
    // Only a shortcut to skip the read below; the check that counts is the
    // one under the player lock, since playback can switch in between.
    if player_lock.lock().await.current_playlist_id != Some(playlist_id) {
        return Ok(None);
    }
    // Read before taking the player lock: the playlists lock must not nest
    // inside it.
    let items =
        crate::playlist::with_playlists(playlists, |pm| pm.get_playlist_tracks(playlist_id))
            .await
            .map_err(|e| e.to_string())?;
    let mut player = player_lock.lock().await;
    if player.current_playlist_id == Some(playlist_id) {
        player.follow_playlist(items);
        return Ok(Some(player.get_state().await));
    }
    Ok(None)
}

/// Sorts a playlist by a `Song` field, or returns it to manual order with
/// `field: None`. Every reader of the playlist — its view, playback, export
/// and device sync — then sees this order. A no-op for the Queue.
#[tauri::command]
pub async fn set_playlist_sort(
    playlist_id: i64,
    field: Option<String>,
    asc: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.set_playlist_sort(playlist_id, field.as_deref(), asc)
    })
    .await?;
    sync_playing_order(playlist_id, &app, &state).await
}

/// Moves items, in their current relative order, to just before
/// `before_uuid` in the playlist's order (`None`: the end). Moving within a
/// sorted playlist keeps the sorted order as the new manual order and
/// switches to manual order — one undo step. See
/// `PlaylistManager::move_playlist_items`.
#[tauri::command]
pub async fn move_playlist_items(
    playlist_id: i64,
    uuids: Vec<String>,
    before_uuid: Option<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.move_playlist_items(playlist_id, &uuids, before_uuid.as_deref())
    })
    .await?;
    sync_playing_order(playlist_id, &app, &state).await
}

/// Sets a playlist's size limit in bytes and the device it's measured for
/// (`None`: library files as they are); a `None` limit removes both. A
/// no-op for playlists that can't go on a device. The device's current
/// profile is kept on this computer so the limit can still be measured once
/// it's unplugged.
#[tauri::command]
pub async fn set_playlist_size_limit(
    playlist_id: i64,
    limit_bytes: Option<u64>,
    device_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let stored_device = with_playlists(&state, move |pm| {
        pm.set_playlist_size_limit(playlist_id, limit_bytes, device_id.as_deref())
    })
    .await?;
    if let Some(id) = stored_device {
        let devices = state.devices.clone();
        crate::db::run_blocking(&state.db, move |conn| {
            devices.keep_profile_without_marker(conn, &id, crate::clock::unix_now())
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Which of a playlist's songs fit its size limit, in the playlist's order,
/// counted at their size on the limit's device (see
/// `SizeLimitInput::measure`), or as library files when no device is set
/// or it isn't known here. `None` when the playlist has no limit. Measured
/// off the playlist lock, since the first fit for a device is slow.
#[tauri::command]
pub async fn get_playlist_size_fit(
    playlist_id: i64,
    state: State<'_, AppState>,
) -> Result<Option<crate::playlist::PlaylistSizeFit>, String> {
    let Some(input) = with_playlists(&state, |pm| pm.size_limit_input(playlist_id)).await? else {
        return Ok(None);
    };
    let device = match input.device_id.clone() {
        Some(id) => {
            let devices = state.devices.clone();
            crate::db::run_blocking(&state.db, move |conn| devices.sizing_profile(conn, &id))
                .await
                .map_err(|e| e.to_string())?
        }
        None => None,
    };
    let transcoder = state.transcoder.clone();
    tokio::task::spawn_blocking(move || input.measure(device, &transcoder))
        .await
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Clears a playlist's rows and, only when `playlist_id` is the Queue, also
/// clears the live play queue. `Player::clear_playlist_items` has no target
/// scoping of its own (it just wipes everything), so this check is required
/// to avoid stopping live playback when clearing an unrelated playlist.
#[tauri::command]
pub async fn clear_playlist(
    playlist_id: i64,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    use tauri::Emitter;

    let is_queue = with_playlists(&state, |pm| {
        pm.clear_playlist(playlist_id)?;
        Ok(pm.queue().map(|q| q.id == playlist_id).unwrap_or(false))
    })
    .await?;

    if !is_queue {
        return sync_playing_order(playlist_id, &app, &state).await;
    }
    let mut player = state.player.lock().await;
    player.clear_playlist_items();
    let playback_state = player.get_state().await;
    let _ = app.emit("playback-state", playback_state);
    Ok(())
}

/// Reverts the most recent change to `playlist_id` (history is per playlist,
/// see `PlaylistManager::undo`) and keeps a playing playlist's live order in
/// line. Returns whether a change was undone — `false` means the playlist
/// had nothing to undo, a routine state rather than an error.
#[tauri::command]
pub async fn undo_playlist(
    playlist_id: i64,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    step_history(playlist_id, &app, &state, PlaylistManager::undo).await
}

/// See [`undo_playlist`] — same per-playlist history and `false` contract.
#[tauri::command]
pub async fn redo_playlist(
    playlist_id: i64,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    step_history(playlist_id, &app, &state, PlaylistManager::redo).await
}

/// Applies one undo or redo step to `playlist_id`, then keeps a playing
/// playlist's live order in line with it.
async fn step_history(
    playlist_id: i64,
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
    step: fn(&mut PlaylistManager, i64) -> anyhow::Result<bool>,
) -> Result<bool, String> {
    let changed = with_playlists(state, |pm| step(pm, playlist_id)).await?;
    if changed {
        sync_playing_order(playlist_id, app, state).await?;
    }
    Ok(changed)
}

#[tauri::command]
pub async fn import_playlist(
    file_path: String,
    state: State<'_, AppState>,
) -> Result<Playlist, String> {
    with_playlists(&state, |pm| pm.import_playlist(&file_path)).await
}

#[tauri::command]
pub async fn export_playlist(
    playlist_id: i64,
    export_path: String,
    relative: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.export_playlist(playlist_id, &export_path, relative)
    })
    .await
}

/// Ends a file-backed playlist's conflict by keeping `keep` (`"luminous"` or
/// `"file"`), then announces the playlist as changed (#2280).
#[tauri::command]
pub async fn resolve_playlist_file_conflict(
    playlist_id: i64,
    keep: crate::playlist::file_sync::KeepSide,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let report = with_playlists(&state, |pm| pm.resolve_file_conflict(playlist_id, keep)).await?;
    crate::playlist::file_sync::announce(&app, &report);
    Ok(())
}

#[tauri::command]
pub async fn set_playlist_dynamic_spec(
    playlist_id: i64,
    spec: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.set_playlist_dynamic_spec(playlist_id, &spec)
    })
    .await
}

/// Set a dynamic playlist's population-mode bias and its rule spec together,
/// populating its tracks once. Replaces the frontend's old two-call
/// sequence (set-mode, which repopulated via `set_playlist_population_mode`
/// below, then set-spec, which populated again) that regenerated the
/// playlist's tracks twice per edit.
#[tauri::command]
pub async fn set_playlist_dynamic_config(
    playlist_id: i64,
    mode: QueuePopulationMode,
    spec: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.set_playlist_dynamic_config(playlist_id, mode, &spec)
    })
    .await
}

/// Persist the `population_mode` bias (All/Favourites/Familiar/Discover/Deep
/// Cuts, see #120) for a playlist, and immediately regenerate its tracks so
/// the change takes effect right away rather than waiting for the next
/// scheduled/manual refresh. Announces `playlists-changed`: the mode is part
/// of the playlist's display name, so pins and open views must pick it up.
#[tauri::command]
pub async fn set_playlist_population_mode(
    playlist_id: i64,
    mode: QueuePopulationMode,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| {
        pm.set_playlist_population_mode(playlist_id, mode)?;
        pm.refresh_auto_playlist(playlist_id)
    })
    .await?;
    let _ = tauri::Emitter::emit(&app, "playlists-changed", vec![playlist_id]);
    Ok(())
}

/// Force-regenerates one auto-playlist's tracks from the library (e.g. when
/// the user clicks the "Refresh" button in a single auto-playlist's header).
#[tauri::command]
pub async fn refresh_auto_playlist(
    playlist_id: i64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    with_playlists(&state, |pm| pm.refresh_auto_playlist(playlist_id)).await
}

/// Force-regenerates every dynamic/auto playlist's tracks from the library
/// (e.g. when the user clicks the "Refresh All" button) — one call in place
/// of the frontend's old per-playlist fan-out.
#[tauri::command]
pub async fn refresh_all_auto_playlists(state: State<'_, AppState>) -> Result<(), String> {
    with_playlists(&state, |pm| pm.refresh_all_dynamic_playlists()).await
}

/// Populates the Queue with radio songs derived from `seed` and begins playback.
#[tauri::command]
pub async fn start_radio(
    seed: crate::radio::RadioSeed,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::radio::RadioResult, String> {
    crate::radio::start_radio_impl(
        state.inner(),
        seed,
        limit.unwrap_or(crate::radio::DEFAULT_RADIO_LIMIT),
    )
    .await
}

/// Generates a curated list of radio songs for `seed` without starting playback.
#[tauri::command]
pub async fn get_radio_songs(
    seed: crate::radio::RadioSeed,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::radio::RadioResult, String> {
    crate::radio::generate_radio_songs(
        state.inner(),
        seed,
        limit.unwrap_or(crate::radio::DEFAULT_RADIO_LIMIT),
    )
    .await
}
