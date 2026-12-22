use crate::problem_report::{self, ProblemReport};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

/// Fire-and-forget like `set_app_setting` — logs failures internally and
/// never rejects, so a broken diagnostics path can't itself throw inside
/// the frontend error boundary that calls this.
#[tauri::command]
pub async fn log_frontend_error(
    app: AppHandle,
    message: String,
    stack: Option<String>,
) -> Result<(), String> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    crate::diagnostics::log_frontend_error(&app_data_dir, &message, stack.as_deref());
    Ok(())
}

/// Writes the crash log(s) plus app/OS metadata to `export_path`, which the
/// frontend has already resolved via a native save dialog (same pattern as
/// `export_playlist`).
#[tauri::command]
pub async fn export_diagnostics(
    app: AppHandle,
    state: tauri::State<'_, crate::AppState>,
    export_path: String,
) -> Result<(), String> {
    let app_data_dir = crate::paths::resolve_app_data_dir(&app);
    let version = app.package_info().version.to_string();
    let env = crate::diagnostics::DiagnosticsEnvironment::from_db(&state.db);
    let bundle = crate::diagnostics::build_diagnostics_bundle(&app_data_dir, &version, Some(&env));
    std::fs::write(&export_path, bundle).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DataDirectoryInfo {
    pub path: String,
    pub is_portable: bool,
}

#[tauri::command]
pub fn get_data_directory_info(app: AppHandle) -> DataDirectoryInfo {
    let info = crate::paths::resolve_app_data_dir_info(&app);
    DataDirectoryInfo {
        path: info.path.to_string_lossy().to_string(),
        is_portable: info.is_portable,
    }
}

/// Gets a bug report ready: saves the diagnostics bundle, shows it in the
/// file manager, and returns the technical details for the bug form. `gpu` is
/// the renderer name the webview reports, the one detail the backend can't see.
#[tauri::command]
pub async fn prepare_problem_report(
    app: AppHandle,
    state: tauri::State<'_, crate::AppState>,
    gpu: Option<String>,
) -> Result<ProblemReport, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let data = crate::paths::resolve_app_data_dir_info(&app);
        let version = app.package_info().version.to_string();
        let gpu = problem_report::tidy_gpu(gpu.as_deref());
        let environment = problem_report::environment_line(
            &version,
            option_env!("BUILD_COMMIT_HASH").unwrap_or(""),
            gpu.as_deref(),
        );
        let env = crate::diagnostics::DiagnosticsEnvironment::from_db(&db).with_gpu(gpu);
        let bundle = crate::diagnostics::build_diagnostics_bundle(&data.path, &version, Some(&env));
        let keep_with_data = data.is_portable
            || std::env::var_os("LUMINOUS_DATA_DIR").is_some()
            || std::env::var_os("FLATPAK_ID").is_some();
        let dir =
            problem_report::report_dir(data.path, app.path().download_dir().ok(), keep_with_data);
        problem_report::prepare(environment, &dir, &bundle, |file| {
            Ok(app.opener().reveal_item_in_dir(file)?)
        })
    })
    .await
    .map_err(|e| e.to_string())
}
