use crate::curation::{
    compute_curation_overview, AudioIssueKey, CorruptSongItem, CurationOverview,
    DuplicateTrackGroup, FixAudioIssuesReport, SongIntegrityIssue, TrashAudioIssuesResult,
};
use crate::AppState;
use tauri::{AppHandle, Emitter, State};

/// Retrieves the comprehensive collection curation overview across local library files.
#[tauri::command]
pub async fn get_curation_overview(state: State<'_, AppState>) -> Result<CurationOverview, String> {
    crate::db::run_blocking(&state.db, compute_curation_overview)
        .await
        .map_err(|e| e.to_string())
}

/// Retrieves the list of currently detected corrupt or unreadable local library tracks (#1938).
#[tauri::command]
pub async fn get_corrupt_tracks(
    state: State<'_, AppState>,
) -> Result<Vec<CorruptSongItem>, String> {
    crate::db::run_blocking(&state.db, crate::curation::query_corrupt_songs)
        .await
        .map_err(|e| e.to_string())
}

/// Retrieves a fresh integrity warning or corruption record for a single song, or `None` if healthy/unverified.
#[tauri::command]
pub async fn get_song_integrity(
    state: State<'_, AppState>,
    song_id: i64,
) -> Result<Option<SongIntegrityIssue>, String> {
    crate::db::run_blocking(&state.db, move |conn| {
        crate::curation::query_song_integrity(conn, song_id)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Triggers integrity verification across unverified local library files (#1938).
#[tauri::command]
pub async fn verify_library_integrity(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let app_handle = app.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || crate::curation::verify_library_integrity(&app_handle, &db))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Retrieves clusters of duplicate candidate tracks detected across local library files (#1678).
#[tauri::command]
pub async fn get_duplicate_track_groups(
    state: State<'_, AppState>,
) -> Result<Vec<DuplicateTrackGroup>, String> {
    crate::db::run_blocking(&state.db, crate::curation::query_duplicate_track_groups)
        .await
        .map_err(|e| e.to_string())
}

/// Resolves a duplicate track cluster by merging history, rating, loved status, tags, and playlist spots
/// from retired copies into the preserved copy, optionally deleting redundant physical files (#1678).
#[tauri::command]
pub async fn resolve_duplicate_group(
    app: AppHandle,
    state: State<'_, AppState>,
    keep_song_id: i64,
    remove_song_ids: Vec<i64>,
    delete_files_from_disk: bool,
) -> Result<(), String> {
    crate::db::run_blocking(&state.db, move |conn| {
        crate::curation::resolve_duplicate_group_in_db(
            conn,
            keep_song_id,
            &remove_song_ids,
            delete_files_from_disk,
        )
    })
    .await
    .map_err(|e| e.to_string())?;

    crate::playlist::reconcile_and_sync(app.clone()).await;

    let _ = app.emit("library-changed", ());
    let _ = app.emit("song-stats-changed", ());

    Ok(())
}

/// Persists dismissals for audio integrity or provenance issues keyed on each track's current
/// `mtime` and `filesize` (#2560).
#[tauri::command]
pub async fn dismiss_audio_issues(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<AudioIssueKey>,
) -> Result<usize, String> {
    let count = crate::db::run_blocking(&state.db, move |conn| {
        crate::curation::dismiss_audio_issues(conn, &items)
    })
    .await
    .map_err(|e| e.to_string())?;

    if count > 0 {
        let _ = app.emit("library-changed", ());
    }
    Ok(count)
}

/// Removes persisted dismissals for audio integrity or provenance issues (#2560).
#[tauri::command]
pub async fn undismiss_audio_issues(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<AudioIssueKey>,
) -> Result<usize, String> {
    let count = crate::db::run_blocking(&state.db, move |conn| {
        crate::curation::undismiss_audio_issues(conn, &items)
    })
    .await
    .map_err(|e| e.to_string())?;

    if count > 0 {
        let _ = app.emit("library-changed", ());
    }
    Ok(count)
}

/// Re-runs integrity verification (and provenance analysis for lossless tracks) for the given
/// `song_ids` (#2560).
#[tauri::command]
pub async fn reverify_audio_issues(
    app: AppHandle,
    state: State<'_, AppState>,
    song_ids: Vec<i64>,
) -> Result<usize, String> {
    let app_handle = app.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        crate::curation::reverify_audio_issues(&app_handle, &db, &song_ids)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Safely repairs fixable audio integrity and provenance issues, updating file metadata and
/// `song_integrity` / `song_provenance` while suppressing self-write watcher noise (#2562, #2568).
#[tauri::command]
pub async fn fix_audio_issues(
    app: AppHandle,
    state: State<'_, AppState>,
    song_ids: Vec<i64>,
) -> Result<FixAudioIssuesReport, String> {
    let app_handle = app.clone();
    let db = state.db.clone();
    let self_writes = std::sync::Arc::clone(&state.self_writes);
    let watcher_paused = std::sync::Arc::clone(&state.watcher_paused);
    tokio::task::spawn_blocking(move || {
        let _watcher_pause_guard = crate::collection::WatcherPauseGuard::new(watcher_paused);
        crate::curation::fix_audio_issues(&app_handle, &db, Some(&self_writes), &song_ids)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Moves flagged local audio files to the OS Trash, removes their library records, and reconciles
/// playlists and the queue (#2561).
#[tauri::command]
pub async fn trash_audio_issue_files(
    app: AppHandle,
    state: State<'_, AppState>,
    song_ids: Vec<i64>,
) -> Result<TrashAudioIssuesResult, String> {
    let result = crate::db::run_blocking(&state.db, move |conn| {
        crate::curation::trash_audio_issue_files_in_db(conn, &song_ids)
    })
    .await
    .map_err(|e| e.to_string())?;

    if result.trashed_count > 0 {
        crate::playlist::reconcile_and_sync(app.clone()).await;
        let _ = app.emit("library-changed", ());
        let _ = app.emit("song-stats-changed", ());
    }

    Ok(result)
}
