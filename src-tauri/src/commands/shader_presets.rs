//! IPC for the shader preset folder (#3092). See [`crate::shader_presets`].

use crate::shader_presets;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

/// Documents, where the user can find it and drop files in: Store installs may
/// redirect writes under app data out of Explorer's sight. A profile moved with
/// `LUMINOUS_DATA_DIR` keeps its presets with it.
fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    const NAME: &str = "Visualizer Presets";
    if std::env::var_os("LUMINOUS_DATA_DIR").is_some() {
        return Ok(crate::paths::resolve_app_data_dir(app).join(NAME));
    }
    let documents = app.path().document_dir().map_err(|e| e.to_string())?;
    Ok(documents.join("Luminous").join(NAME))
}

/// Run `work` on the preset folder, creating it first, off the async runtime.
async fn with_folder<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(PathBuf) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let folder = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        shader_presets::ensure_folder(&folder).map_err(|e| e.to_string())?;
        work(folder)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Names of the presets in the folder.
#[tauri::command]
pub async fn list_shader_presets(app: AppHandle) -> Result<Vec<String>, String> {
    with_folder(app, |folder| Ok(shader_presets::list(&folder))).await
}

/// The text of one preset named by `list_shader_presets`.
#[tauri::command]
pub async fn read_shader_preset(app: AppHandle, name: String) -> Result<String, String> {
    with_folder(app, move |folder| shader_presets::read(&folder, &name)).await
}

/// Show the preset folder in the file manager.
#[tauri::command]
pub async fn open_shader_preset_folder(app: AppHandle) -> Result<(), String> {
    let opener = app.clone();
    with_folder(app, move |folder| {
        opener
            .opener()
            .open_path(folder.to_string_lossy(), None::<&str>)
            .map_err(|e| e.to_string())
    })
    .await
}
