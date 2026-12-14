use crate::onedrive::backup::{
    self, BackupSnapshotInfo, FolderMapping, OneDriveBackupStatus, RestoreSuggestions,
};
use crate::onedrive::OneDriveAccountStatus;
use crate::AppState;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn onedrive_status(state: State<'_, AppState>) -> OneDriveAccountStatus {
    state.onedrive.status()
}

#[tauri::command]
pub async fn onedrive_sign_in(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<OneDriveAccountStatus, String> {
    let status = state.onedrive.sign_in(&app).await?;
    backup::clear_last_error(&app, &state.db);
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
