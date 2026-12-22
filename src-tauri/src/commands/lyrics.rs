use crate::lyrics::{get_lyrics_for_song, LyricsManager, LyricsPayload};
use crate::AppState;
use tauri::State;

#[tauri::command]
pub async fn get_lyrics(
    state: State<'_, AppState>,
    song_id: i64,
    force_refresh: Option<bool>,
) -> Result<LyricsPayload, String> {
    let force_refresh = force_refresh.unwrap_or(false);
    log::debug!("get_lyrics called for song_id: {song_id}, force_refresh: {force_refresh}");

    let lyrics_manager = LyricsManager::new(crate::APP_USER_AGENT);
    let result = get_lyrics_for_song(&state.db, &lyrics_manager, song_id, force_refresh).await;

    match &result {
        Ok(payload) => log::debug!(
            "get_lyrics resolved (source: {:?}, len: {})",
            payload.source,
            payload.text.len()
        ),
        Err(e) => log::warn!("get_lyrics failed: {e}"),
    }
    result
}

#[tauri::command]
pub async fn save_lyrics(
    state: State<'_, AppState>,
    song_id: i64,
    lyrics: String,
) -> Result<(), String> {
    crate::db::run_blocking(&state.db, move |conn| {
        let (path_str, title, track): (Option<String>, Option<String>, Option<i32>) = conn
            .query_row(
                "SELECT path, title, track FROM songs WHERE id = ?1",
                rusqlite::params![song_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap_or((None, None, None));

        if let Some(ref path_str) = path_str {
            let audio_path = std::path::Path::new(path_str);
            if let Some(lrc_path) =
                crate::lyrics::sidecar_lyrics_save_path(audio_path, title.as_deref(), track)
            {
                let clean_lyrics = if let Some(rest) = lyrics.strip_prefix("[synced:false]\n") {
                    rest
                } else if let Some(rest) = lyrics.strip_prefix("[synced:false]") {
                    rest
                } else {
                    &lyrics
                };
                crate::test_guard::check_library_write_path(&lrc_path)
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                let _ = std::fs::write(&lrc_path, clean_lyrics);
            }
        }

        conn.execute(
            "UPDATE songs SET lyrics = ?1, lyrics_source = 'manual' WHERE id = ?2",
            rusqlite::params![lyrics, song_id],
        )?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_instrumental(
    state: State<'_, AppState>,
    song_id: i64,
    is_instrumental: bool,
) -> Result<(), String> {
    crate::db::run_blocking(&state.db, move |conn| {
        conn.execute(
            "UPDATE songs SET is_instrumental = ?1 WHERE id = ?2",
            rusqlite::params![is_instrumental, song_id],
        )?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut player = state.player.lock().await;
    player.update_song_instrumental(song_id, is_instrumental);
    Ok(())
}

#[tauri::command]
pub async fn get_lyrics_offset(state: State<'_, AppState>, song_id: i64) -> Result<i32, String> {
    crate::db::run_blocking(&state.db, move |conn| {
        let offset: i32 = conn
            .query_row(
                "SELECT offset_ms FROM song_lyrics_offsets WHERE song_id = ?1",
                rusqlite::params![song_id],
                |row| row.get(0),
            )
            .unwrap_or(0);
        Ok(offset)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Fire-and-forget like `set_app_setting` — logs failures backend-side and never rejects.
#[tauri::command]
pub async fn set_lyrics_offset(
    state: State<'_, AppState>,
    song_id: i64,
    offset_ms: i32,
) -> Result<(), String> {
    let result = crate::db::run_blocking(&state.db, move |conn| {
        conn.execute(
            "INSERT INTO song_lyrics_offsets (song_id, offset_ms) VALUES (?1, ?2)
             ON CONFLICT(song_id) DO UPDATE SET offset_ms = ?2",
            rusqlite::params![song_id, offset_ms],
        )?;
        if let Some(sync_key) = crate::sync::resolve_song_sync_key(conn, song_id) {
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetLyricOffset {
                    sync_key,
                    offset_ms: i64::from(offset_ms),
                },
            );
        }
        Ok(())
    })
    .await;
    if let Err(e) = result {
        log::error!("Failed to persist lyrics offset for song {song_id}: {e}");
    }
    Ok(())
}
