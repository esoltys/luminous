//! IPC commands for Daily Mixes (#2295).

use crate::mixes::{self, DailyMixSummary};
use crate::models::{Playlist, Song};
use crate::AppState;
use std::collections::HashSet;
use tauri::State;

/// Picks up to 4 cover songs with distinct albums where possible so `CoverStack`
/// shows varied artwork on the Daily Mix card.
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

/// Returns today's Daily Mixes (empty when insufficient listening history or songs).
#[tauri::command]
pub async fn get_daily_mixes(state: State<'_, AppState>) -> Result<Vec<DailyMixSummary>, String> {
    let mixes =
        mixes::get_or_build_mixes(&state.db, &state.daily_mixes, &state.similar_artists).await?;
    if mixes.is_empty() {
        return Ok(Vec::new());
    }

    let db = state.db.clone();
    let summaries = crate::collection::with_collection_scanner(db, move |scanner| {
        let mut out = Vec::with_capacity(mixes.len());
        for mix in mixes {
            let sample_ids: Vec<i64> = mix.song_ids.iter().take(12).copied().collect();
            let sample_songs = scanner.get_songs_by_ids(&sample_ids)?;
            out.push(DailyMixSummary {
                id: mix.id,
                seed_artists: mix.seed_artists,
                song_count: mix.song_ids.len(),
                cover_songs: pick_cover_songs(sample_songs),
            });
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(summaries)
}

/// Returns the ordered songs for one Daily Mix (`mix_id` 1..=6).
#[tauri::command]
pub async fn get_daily_mix_songs(
    mix_id: u8,
    state: State<'_, AppState>,
) -> Result<Vec<Song>, String> {
    let mixes =
        mixes::get_or_build_mixes(&state.db, &state.daily_mixes, &state.similar_artists).await?;
    let Some(mix) = mixes.into_iter().find(|m| m.id == mix_id) else {
        return Ok(Vec::new());
    };
    let song_ids = mix.song_ids;
    crate::collection::with_collection_scanner(state.db.clone(), move |scanner| {
        scanner.get_songs_by_ids(&song_ids)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Saves a Daily Mix as a normal static playlist with `name`.
#[tauri::command]
pub async fn save_daily_mix_as_playlist(
    mix_id: u8,
    name: String,
    state: State<'_, AppState>,
) -> Result<Playlist, String> {
    let mixes =
        mixes::get_or_build_mixes(&state.db, &state.daily_mixes, &state.similar_artists).await?;
    let mix = mixes
        .into_iter()
        .find(|m| m.id == mix_id)
        .ok_or_else(|| format!("Daily Mix {mix_id} is no longer available"))?;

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
