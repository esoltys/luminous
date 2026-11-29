//! Tauri IPC commands for ListenBrainz fresh releases (#2298).

use crate::fresh_releases::{self, FreshReleaseResponse};
use crate::AppState;
use tauri::State;

/// Returns undismissed, unowned recent releases for `artist_name` from the
/// daily-cached ListenBrainz fresh-releases feed.
#[tauri::command]
pub async fn get_artist_fresh_releases(
    state: State<'_, AppState>,
    artist_name: String,
    force_refresh: Option<bool>,
) -> Result<FreshReleaseResponse, String> {
    fresh_releases::get_for_artist(&state.db, &artist_name, force_refresh.unwrap_or(false)).await
}

/// Dismisses a fresh release by `release_group_mbid` so it no longer surfaces.
#[tauri::command]
pub async fn dismiss_fresh_release(
    state: State<'_, AppState>,
    release_group_mbid: String,
) -> Result<(), String> {
    fresh_releases::dismiss_release(&state.db, &release_group_mbid).await
}
