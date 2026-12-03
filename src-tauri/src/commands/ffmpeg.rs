use crate::ffmpeg::{self, FfmpegStatus};
use crate::AppState;
use tauri::State;

/// Resolves the FFmpeg executable's availability, path, and version (#2568).
#[tauri::command]
pub async fn get_ffmpeg_status(state: State<'_, AppState>) -> Result<FfmpegStatus, String> {
    let conn = state.db.pool.get().map_err(|e| e.to_string())?;
    Ok(ffmpeg::get_ffmpeg_status(&conn))
}
