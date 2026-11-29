//! Tauri IPC commands for artist discovery (#2297).

use crate::discover::{self, DiscoverFeedbackInput, DiscoverResponse};
use crate::AppState;
use tauri::State;

/// Returns library-wide daily artist recommendations (or cached results when
/// fresh or offline).
#[tauri::command]
pub async fn get_discover_recommendations(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> Result<DiscoverResponse, String> {
    discover::get_or_refresh(&state.db, force_refresh.unwrap_or(false)).await
}

/// Returns contextual outside-library artist recommendations for a single
/// artist (for the info sidebar).
#[tauri::command]
pub async fn get_artist_discover_recommendations(
    state: State<'_, AppState>,
    artist_name: String,
) -> Result<DiscoverResponse, String> {
    discover::get_artist_discover(&state.db, &artist_name).await
}

/// Records (or clears when `kind` is `None`) user feedback for a recommended
/// artist and returns the updated cached recommendations.
#[tauri::command]
pub async fn set_discover_feedback(
    state: State<'_, AppState>,
    feedback: DiscoverFeedbackInput,
) -> Result<DiscoverResponse, String> {
    discover::record_feedback(&state.db, feedback).await
}
