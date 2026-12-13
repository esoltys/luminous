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
    state.onedrive.sign_in(&app).await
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
    state.onedrive.sign_out(&app)
}
