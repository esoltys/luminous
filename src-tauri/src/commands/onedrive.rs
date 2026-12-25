use crate::onedrive::backup::{
    self, BackupSnapshotInfo, FolderMapping, OneDriveBackupStatus, RestoreSuggestions,
};
use crate::onedrive::music_source;
use crate::onedrive::sync::{OneDriveSyncStatus, SyncTrigger};
use crate::onedrive::OneDriveAccountStatus;
use crate::AppState;
use luminous_remote::onedrive::{DriveFolder, APP_FOLDER_SCOPE, FILES_READ_SCOPE};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn onedrive_status(state: State<'_, AppState>) -> OneDriveAccountStatus {
    state.onedrive.status()
}

#[tauri::command]
pub async fn onedrive_sign_in(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveAccountStatus, String> {
    let mut extra_scopes = Vec::new();
    let sync_enabled = state.onedrive_sync.status(&state.db).enabled;
    let backup_enabled = state.onedrive_backup.status(&state.db).enabled;
    if sync_enabled || backup_enabled {
        extra_scopes.push(APP_FOLDER_SCOPE);
    }
    let has_music_folders = state.db.pool.get().ok().is_some_and(|conn| {
        !music_source::list_folders(&conn, None)
            .unwrap_or_default()
            .is_empty()
    });
    if has_music_folders {
        extra_scopes.push(FILES_READ_SCOPE);
    }

    let status = state.onedrive.sign_in(&app, &extra_scopes).await?;
    backup::clear_last_error(&app, &state.db);
    state.onedrive_sync.clear_last_error(&app, &state.db);
    // Songs marked unavailable at sign-out come back with the next scan.
    spawn_music_scan(&app, &state);
    if sync_enabled {
        spawn_sync(&app, &state, "Post-sign-in OneDrive sync failed");
    }
    Ok(status)
}

#[tauri::command]
pub async fn onedrive_ensure_scope(
    scope: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveAccountStatus, String> {
    state.onedrive.ensure_scope(&app, &scope).await
}

#[tauri::command]
pub fn onedrive_sign_out(state: State<'_, AppState>, app: AppHandle) -> OneDriveAccountStatus {
    backup::clear_last_error(&app, &state.db);
    state.onedrive_sync.clear_last_error(&app, &state.db);
    // The music source stops: its songs stay in the library, unavailable.
    crate::onedrive::stream::forget_links();
    match state.db.pool.get() {
        Ok(conn) => match music_source::mark_all_unavailable(&conn) {
            Ok(n) if n > 0 => {
                let _ = app.emit("library-changed", ());
            }
            Ok(_) => {}
            Err(e) => log::warn!("Failed to mark OneDrive songs unavailable: {e}"),
        },
        Err(e) => log::warn!("Failed to mark OneDrive songs unavailable: {e}"),
    }
    state.onedrive.sign_out(&app)
}

#[tauri::command]
pub fn onedrive_backup_status(state: State<'_, AppState>) -> OneDriveBackupStatus {
    state.onedrive_backup.status(&state.db)
}

#[tauri::command]
pub async fn onedrive_set_backup_enabled(
    enabled: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveBackupStatus, String> {
    state
        .onedrive_backup
        .set_enabled(&app, &state.db, &state.onedrive, enabled)
        .await
}

#[tauri::command]
pub async fn onedrive_backup_now(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveBackupStatus, String> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    state
        .onedrive_backup
        .backup_now(&app, &state.db, &state.onedrive, &app_data_dir)
        .await
}

#[tauri::command]
pub async fn onedrive_list_backups(
    interactive: Option<bool>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<BackupSnapshotInfo>, String> {
    state
        .onedrive_backup
        .list_backups(&app, &state.onedrive, interactive.unwrap_or(true))
        .await
}

#[tauri::command]
pub async fn onedrive_restore_backup(
    item_id: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<RestoreSuggestions, String> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    state
        .onedrive_backup
        .restore_backup(&app, &app_data_dir, &state.onedrive, &item_id)
        .await
}

#[tauri::command]
pub fn onedrive_get_restore_suggestions(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Option<RestoreSuggestions> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    backup::load_pending_suggestions_for_db(&state.db, &app_data_dir)
}

#[tauri::command]
pub async fn onedrive_apply_restore_suggestions(
    folders: Vec<String>,
    mappings: Option<Vec<FolderMapping>>,
    default_library_path: Option<String>,
    audio_output_backend: Option<String>,
    audio_output_device_id: Option<String>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    let mappings = mappings.unwrap_or_default();
    let has_folder_changes = !folders.is_empty() || !mappings.is_empty();
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        backup::apply_restore_suggestions(
            &db,
            &app_data_dir,
            &folders,
            &mappings,
            audio_output_backend.as_deref(),
            audio_output_device_id.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Failed to apply restore suggestions: {e}"))??;
    if let Some(default_path) = default_library_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        let link_app = app.clone();
        let link_path = default_path.clone();
        match tokio::task::spawn_blocking(move || {
            crate::hierarchy_sidecar::set_default_library(&link_app, Some(link_path))
        })
        .await
        {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                log::warn!("Failed to link restored default library {default_path}: {e:#}");
            }
            Err(e) => {
                log::warn!("Failed to join default library link task for {default_path}: {e}");
            }
        }
    }
    if has_folder_changes {
        crate::collection::library_folders_changed(app, &state);
    }
    Ok(())
}

#[tauri::command]
pub fn onedrive_dismiss_restore_suggestions(app: AppHandle) {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    backup::clear_pending_suggestions(&app_data_dir);
}

#[tauri::command]
pub fn onedrive_set_machine_nickname(
    nickname: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveBackupStatus, String> {
    backup::set_machine_nickname(&app, &state.db, &nickname)
}

// --- OneDrive music source (#2824) ---

/// The picked OneDrive music folders, with how many available songs each holds.
#[tauri::command]
pub async fn onedrive_music_folders(
    state: State<'_, AppState>,
) -> Result<Vec<music_source::OneDriveMusicFolder>, String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        music_source::list_folders(&conn, None).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The folders inside `folder_id` of the user's drive (the root when `None`).
/// Needs `Files.Read`: the UI asks for it with `onedrive_ensure_scope` first.
#[tauri::command]
pub async fn onedrive_browse_folders(
    folder_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<DriveFolder>, String> {
    state
        .onedrive
        .graph()
        .list_child_folders(folder_id.as_deref())
        .await
        .map_err(|e| crate::onedrive::format_graph_error(&e))
}

/// Picks a folder of the user's drive as a music source and scans it. Asks
/// for `Files.Read` if it hasn't been granted yet.
#[tauri::command]
pub async fn onedrive_add_music_folder(
    item_id: String,
    name: String,
    path: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    state.onedrive.ensure_scope(&app, FILES_READ_SCOPE).await?;
    let drive_id = state
        .onedrive
        .graph()
        .my_drive_id()
        .await
        .map_err(|e| crate::onedrive::format_graph_error(&e))?;
    {
        let conn = state.db.pool.get().map_err(|e| e.to_string())?;
        music_source::add_folder(&conn, &drive_id, &item_id, &name, &path)
            .map_err(|e| e.to_string())?;
    }
    let _ = app.emit(MUSIC_FOLDERS_EVENT, ());
    spawn_music_scan(&app, &state);
    Ok(())
}

/// Which picked folder each OneDrive audio file belongs to, by item id.
#[tauri::command]
pub async fn onedrive_item_folders(
    state: State<'_, AppState>,
) -> Result<std::collections::HashMap<String, i64>, String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        music_source::item_folders(&conn).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Sets a picked folder's nickname, badge icon and colour.
#[tauri::command]
pub async fn onedrive_update_music_folder(
    id: i64,
    nickname: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        music_source::set_folder_appearance(
            &conn,
            id,
            nickname.as_deref(),
            icon.as_deref(),
            color.as_deref(),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit(MUSIC_FOLDERS_EVENT, ());
    Ok(())
}

/// Stops using a picked folder; its songs leave the library.
#[tauri::command]
pub async fn onedrive_remove_music_folder(
    id: i64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        music_source::remove_folder(&conn, id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit(MUSIC_FOLDERS_EVENT, ());
    let _ = app.emit("library-changed", ());
    Ok(())
}

/// Rescans the picked folders now; progress arrives as
/// `onedrive-music-sync-progress` events.
#[tauri::command]
pub async fn onedrive_sync_music(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<music_source::MusicSyncProgress, String> {
    let result =
        music_source::sync_and_notify(&app, &state.db, &state.onedrive, &state.cover_manager).await;
    let _ = app.emit(MUSIC_FOLDERS_EVENT, ());
    result
}

/// Whether a music-source scan is running.
#[tauri::command]
pub fn onedrive_music_syncing() -> bool {
    music_source::is_syncing()
}

#[tauri::command]
pub fn onedrive_sync_status(state: State<'_, AppState>) -> OneDriveSyncStatus {
    state.onedrive_sync.status(&state.db)
}

#[tauri::command]
pub async fn onedrive_set_sync_enabled(
    enabled: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveSyncStatus, String> {
    let status = state
        .onedrive_sync
        .set_enabled(&app, &state.db, &state.onedrive, enabled)
        .await?;
    if enabled && state.onedrive.status().signed_in {
        spawn_sync(&app, &state, "Initial OneDrive library sync failed");
    }
    Ok(status)
}

#[tauri::command]
pub async fn onedrive_sync_now(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveSyncStatus, String> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    state
        .onedrive_sync
        .sync_now(
            Some(&app),
            &state.db,
            &state.onedrive,
            &app_data_dir,
            SyncTrigger::Manual,
        )
        .await
}

/// Emitted when the picked folders or their song counts change.
const MUSIC_FOLDERS_EVENT: &str = "onedrive-music-folders-changed";

fn spawn_sync(app: &AppHandle, state: &AppState, error_context: &'static str) {
    let app = app.clone();
    let db = std::sync::Arc::clone(&state.db);
    let onedrive = std::sync::Arc::clone(&state.onedrive);
    let coordinator = std::sync::Arc::clone(&state.onedrive_sync);
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    tauri::async_runtime::spawn(async move {
        if let Err(e) = coordinator
            .sync_now(
                Some(&app),
                &db,
                &onedrive,
                &app_data_dir,
                SyncTrigger::Scheduled,
            )
            .await
        {
            log::warn!("{error_context}: {e}");
        }
    });
}

fn spawn_music_scan(app: &AppHandle, state: &AppState) {
    let app = app.clone();
    let db = std::sync::Arc::clone(&state.db);
    let onedrive = std::sync::Arc::clone(&state.onedrive);
    let covers = std::sync::Arc::clone(&state.cover_manager);
    tauri::async_runtime::spawn(async move {
        if let Err(e) = music_source::sync_and_notify(&app, &db, &onedrive, &covers).await {
            log::warn!("OneDrive music scan failed: {e}");
        }
        let _ = app.emit(MUSIC_FOLDERS_EVENT, ());
    });
}

/// Lists non-dismissed local folder suggestions received via library sync (#2968).
#[tauri::command]
pub async fn sync_list_suggested_folders(
    state: State<'_, AppState>,
) -> Result<Vec<crate::sync::sources::SyncedFolderSuggestion>, String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        crate::sync::sources::list_suggested_folders(&conn).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Dismisses a local folder suggestion received via library sync (#2968).
#[tauri::command]
pub async fn sync_dismiss_suggested_folder(
    source_key: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        crate::sync::sources::dismiss_suggested_folder(&conn, &source_key)
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Reads the snapshot used by the second-PC OneDrive library sync walkthrough (#2971).
#[tauri::command]
pub async fn onedrive_sync_setup_summary(
    state: State<'_, AppState>,
) -> Result<crate::sync::setup::SyncSetupSummary, String> {
    let db = std::sync::Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        crate::sync::setup::read_setup_summary(&conn).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Persists whether the user dismissed or finished the sync setup walkthrough (#2971).
/// Fire-and-forget persistence: logs failures and never rejects.
#[tauri::command]
pub async fn onedrive_set_sync_walkthrough_dismissed(
    dismissed: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let db = std::sync::Arc::clone(&state.db);
    if let Err(e) = tokio::task::spawn_blocking(move || {
        let conn = db.pool.get().map_err(|e| e.to_string())?;
        crate::sync::setup::set_walkthrough_dismissed(&conn, dismissed).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r)
    {
        log::warn!("Failed to persist sync walkthrough dismissal: {e}");
    }
    Ok(())
}
