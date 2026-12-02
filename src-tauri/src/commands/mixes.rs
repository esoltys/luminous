//! IPC commands for computed mixes (#2295, #2296).

use crate::mixes::{self, BuiltMix, MixSummary};
use crate::models::{Playlist, Song};
use crate::AppState;
use std::collections::HashSet;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

/// Picks up to 4 cover songs with distinct albums where possible so `CoverStack`
/// shows varied artwork on the Mix card.
fn pick_cover_songs(songs: Vec<Song>) -> Vec<Song> {
    let mut seen_albums: HashSet<String> = HashSet::new();
    let mut picked = Vec::with_capacity(4);
    let mut fallback = Vec::new();
    for song in songs {
        let key = song.album.as_deref().unwrap_or("").trim().to_lowercase();
        if !key.is_empty() && seen_albums.insert(key) {
            picked.push(song);
            if picked.len() >= 4 {
                return picked;
            }
        } else {
            fallback.push(song);
        }
    }
    for song in fallback {
        if picked.len() >= 4 {
            break;
        }
        picked.push(song);
    }
    picked
}

/// The mixes on hand; emits `mixes-changed` when a background build replaces them.
async fn current_mixes(state: &AppState, app: AppHandle) -> Result<Vec<BuiltMix>, String> {
    mixes::get_or_build_mixes(&state.db, &state.mixes, &state.similar_artists, move || {
        let _ = app.emit("mixes-changed", ());
    })
    .await
}

/// Returns the current computed mixes (On Repeat, Rewind, and Daily Mixes),
/// omitting any mix without enough listening history or songs.
#[tauri::command]
pub async fn get_mixes(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<MixSummary>, String> {
    let mixes = current_mixes(&state, app).await?;
    if mixes.is_empty() {
        return Ok(Vec::new());
    }

    let db = state.db.clone();
    let summaries = crate::collection::with_collection_scanner(db, move |scanner| {
        let mut out = Vec::with_capacity(mixes.len());
        for mix in mixes {
            let sample_ids: Vec<i64> = mix.song_ids.iter().take(12).copied().collect();
            let sample_songs = scanner.get_songs_by_ids(&sample_ids)?;
            out.push(MixSummary {
                key: mix.key,
                kind: mix.kind,
                seed_artists: mix.seed_artists,
                song_count: mix.song_ids.len(),
                cover_songs: pick_cover_songs(sample_songs),
                updated: mix.updated,
            });
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(summaries)
}

/// Returns the ordered songs for one mix by `mix_key` (`"on_repeat"`, `"rewind"`, `"daily:1"`..).
#[tauri::command]
pub async fn get_mix_songs(
    mix_key: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let mixes = current_mixes(&state, app).await?;
    let Some(mix) = mixes.into_iter().find(|m| m.key == mix_key) else {
        return Ok(Vec::new());
    };
    let song_ids = mix.song_ids;
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_ids(&song_ids)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Saves a computed mix as a normal static playlist with `name`.
#[tauri::command]
pub async fn save_mix_as_playlist(
    mix_key: String,
    name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Playlist, String> {
    let mixes = current_mixes(&state, app).await?;
    let mix = mixes
        .into_iter()
        .find(|m| m.key == mix_key)
        .ok_or_else(|| format!("Mix '{mix_key}' is no longer available"))?;

    let playlists = state.playlists.clone();
    tokio::task::spawn_blocking(move || {
        let mut pm = playlists.blocking_lock();
        let created = pm.create_playlist(&name).map_err(|e| e.to_string())?;
        pm.add_songs_to_playlist(created.id, &mix.song_ids)
            .map_err(|e| e.to_string())?;
        Ok::<Playlist, String>(created)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn edit_daily_mix(
    app: AppHandle,
    state: State<'_, AppState>,
    op: impl FnOnce(&mixes::MixCache, &rusqlite::Connection, i64, i64) -> anyhow::Result<bool>
        + Send
        + 'static,
) -> Result<(), String> {
    let cache = Arc::clone(&state.mixes);
    let day_number = mixes::local_day_number(&crate::clock::local_now());
    let now = crate::clock::unix_now();
    let changed = crate::db::run_blocking(&state.db, move |conn| op(&cache, conn, day_number, now))
        .await
        .map_err(|e| e.to_string())?;
    if changed {
        let _ = app.emit("mixes-changed", ());
    }
    Ok(())
}

/// Removes `song_ids` from a Daily Mix for the current local day and emits
/// `mixes-changed` when the mix changed.
#[tauri::command]
pub async fn remove_mix_songs(
    mix_key: String,
    song_ids: Vec<i64>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    edit_daily_mix(app, state, move |cache, conn, day_number, now| {
        cache.remove_songs(conn, day_number, now, &mix_key, &song_ids)
    })
    .await
}

/// Reorders `song_ids` within a Daily Mix so they appear immediately before
/// `before_song_id` (or at the end when `None`), and emits `mixes-changed`
/// when the order changed.
#[tauri::command]
pub async fn reorder_mix_songs(
    mix_key: String,
    song_ids: Vec<i64>,
    before_song_id: Option<i64>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    edit_daily_mix(app, state, move |cache, conn, day_number, now| {
        cache.reorder_songs(conn, day_number, now, &mix_key, &song_ids, before_song_id)
    })
    .await
}
