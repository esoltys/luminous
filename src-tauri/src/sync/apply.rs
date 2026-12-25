//! Applies merged remote [`LocalChange`]s to the local SQLite database (#2801).
//!
//! Every write runs under [`SyncSuppressGuard`] through the owning domain
//! modules (`stats`, `profiles`, `pins`, `eq_store`, `radio_directory`, etc.)
//! so existing invariants hold, nothing is echoed back into `sync_pending_ops`,
//! and remote plays/ratings never trigger Last.fm, ListenBrainz, or Subsonic
//! scrobbling.

use super::{settings_allowlist::is_syncable_setting_key, u8_to_rating, SyncSuppressGuard};
use crate::db::{run_blocking, Database};
use crate::models::library_song_where;
use anyhow::Result;
use luminous_sync::{
    station_key_id, AlbumProfileField, ArtistProfileField, EqPresetSnapshot, LocalChange,
    PlaylistSnapshot, RadioStationSnapshot, SmartPlaylistSnapshot,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::path::Path;
use std::sync::Arc;
use tauri::{Emitter, Manager};

/// Default number of remote changes applied per SQLite `run_blocking` batch.
pub const DEFAULT_APPLY_BATCH_SIZE: usize = 100;

/// Coalesced summary of changes applied to local SQLite and the Tauri events
/// that should be emitted to keep open views and dynamic playlists in sync.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyReport {
    pub applied: usize,
    pub queued_for_missing_song: usize,
    pub skipped: usize,
    pub changed_song_ids: Vec<i64>,
    pub changed_playlist_ids: Vec<i64>,
    pub changed_artist_profiles: Vec<String>,
    pub changed_cover_targets: Vec<crate::custom_cover::CoverTarget>,
    pub emit_library_changed: bool,
    pub emit_tags_changed: bool,
    pub emit_artist_tags_changed: bool,
    pub emit_pinned_changed: bool,
    pub emit_stats_exclusions_changed: bool,
    pub emit_eq_changed: bool,
    pub emit_settings_changed: bool,
    pub emit_themes_changed: bool,
    pub emit_loudness_changed: bool,
    pub emit_sources_changed: bool,
}

impl ApplyReport {
    /// Merges `other` into `self`, deduplicating IDs and artist keys so event
    /// emissions stay coalesced across batches.
    pub fn merge(&mut self, other: ApplyReport) {
        self.applied += other.applied;
        self.queued_for_missing_song += other.queued_for_missing_song;
        self.skipped += other.skipped;
        self.emit_library_changed |= other.emit_library_changed;
        self.emit_tags_changed |= other.emit_tags_changed;
        self.emit_artist_tags_changed |= other.emit_artist_tags_changed;
        self.emit_pinned_changed |= other.emit_pinned_changed;
        self.emit_stats_exclusions_changed |= other.emit_stats_exclusions_changed;
        self.emit_eq_changed |= other.emit_eq_changed;
        self.emit_settings_changed |= other.emit_settings_changed;
        self.emit_themes_changed |= other.emit_themes_changed;
        self.emit_loudness_changed |= other.emit_loudness_changed;
        self.emit_sources_changed |= other.emit_sources_changed;

        for id in other.changed_song_ids {
            if !self.changed_song_ids.contains(&id) {
                self.changed_song_ids.push(id);
            }
        }
        for id in other.changed_playlist_ids {
            if !self.changed_playlist_ids.contains(&id) {
                self.changed_playlist_ids.push(id);
            }
        }
        for key in other.changed_artist_profiles {
            if !self
                .changed_artist_profiles
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&key))
            {
                self.changed_artist_profiles.push(key);
            }
        }
        for target in other.changed_cover_targets {
            if !self.changed_cover_targets.contains(&target) {
                self.changed_cover_targets.push(target);
            }
        }
    }

    fn push_cover_target(&mut self, target: crate::custom_cover::CoverTarget) {
        if !self.changed_cover_targets.contains(&target) {
            self.changed_cover_targets.push(target);
        }
    }

    fn push_song_id(&mut self, id: i64) {
        if !self.changed_song_ids.contains(&id) {
            self.changed_song_ids.push(id);
        }
    }

    fn push_playlist_id(&mut self, id: i64) {
        if !self.changed_playlist_ids.contains(&id) {
            self.changed_playlist_ids.push(id);
        }
    }

    fn push_artist_profile(&mut self, key: String) {
        if !self
            .changed_artist_profiles
            .iter()
            .any(|k| k.eq_ignore_ascii_case(&key))
        {
            self.changed_artist_profiles.push(key);
        }
    }
}

/// Applies `changes` on `conn` without echoing them back to the local
/// pending-op queue.
///
/// Song-keyed changes for songs not yet in the library are deferred and applied
/// automatically when those songs are scanned later.
pub fn apply_changes_on_conn(conn: &Connection, changes: &[LocalChange]) -> Result<ApplyReport> {
    apply_changes_on_conn_with_covers(conn, changes, None)
}

/// Variant of [`apply_changes_on_conn`] that also applies synced custom cover
/// bindings when `covers_dir` is provided.
pub fn apply_changes_on_conn_with_covers(
    conn: &Connection,
    changes: &[LocalChange],
    covers_dir: Option<&Path>,
) -> Result<ApplyReport> {
    let _suppress = SyncSuppressGuard::enter();
    let mut report = ApplyReport::default();
    let mut pending_pinned_order: Option<&[(String, String)]> = None;

    for change in changes {
        // Defer SetPinnedOrder until every SetPinnedItem in this batch has run:
        // a multi-file pull can deliver the order before a newly pinned item,
        // and applying SetPinnedItem afterwards would prepend it at position 0.
        // If a batch mixes a legacy order (recorded before pin() published
        // SetPinnedOrder) with a newer SetPinnedItem, the missing item lands at
        // the end until any updated client pins or reorders again.
        if let LocalChange::SetPinnedOrder { order } = change {
            pending_pinned_order = Some(order.as_slice());
            continue;
        }
        if let Err(e) = apply_one(conn, change, &mut report, true, covers_dir) {
            log::warn!("sync::apply failed for {change:?}: {e}");
            report.skipped += 1;
        }
    }

    if let Some(order) = pending_pinned_order {
        if let Err(e) = apply_pinned_order(conn, order, &mut report) {
            log::warn!("sync::apply failed for SetPinnedOrder: {e}");
            report.skipped += 1;
        }
    }

    Ok(report)
}

/// Replays any deferred remote changes and playlist memberships waiting for
/// `sync_key` once a song with that `sync_key` appears in `songs`.
pub fn apply_pending_for_sync_key(conn: &Connection, sync_key: &str) -> Result<ApplyReport> {
    if sync_key.is_empty() {
        return Ok(ApplyReport::default());
    }
    let _suppress = SyncSuppressGuard::enter();
    let mut report = ApplyReport::default();

    // Verify the song exists (and isn't a colliding tag: key) before draining.
    let song_ids = resolve_song_ids_for_sync_key(conn, sync_key)?;
    if song_ids.is_empty() {
        return Ok(report);
    }

    let pending: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, payload_json
             FROM sync_unapplied_changes
             WHERE sync_key = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![sync_key], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    for (row_id, payload_json) in pending {
        match serde_json::from_str::<LocalChange>(&payload_json) {
            Ok(change) => {
                if let Err(e) = apply_one(conn, &change, &mut report, false, None) {
                    log::warn!("sync::apply_pending failed for {sync_key}: {e}");
                    report.skipped += 1;
                } else {
                    conn.execute(
                        "DELETE FROM sync_unapplied_changes WHERE id = ?1",
                        params![row_id],
                    )?;
                }
            }
            Err(e) => {
                log::warn!("sync::apply_pending corrupt payload id={row_id}: {e}");
                conn.execute(
                    "DELETE FROM sync_unapplied_changes WHERE id = ?1",
                    params![row_id],
                )?;
                report.skipped += 1;
            }
        }
    }

    // Reconcile any playlists waiting on this sync_key.
    let waiting_playlists: Vec<(String, String)> = {
        let mut stmt = conn.prepare(
            "SELECT playlist_sync_id, song_keys_json
             FROM sync_unapplied_playlist_songs
             WHERE song_keys_json LIKE '%' || ?1 || '%'",
        )?;
        let rows = stmt.query_map(params![sync_key], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    for (playlist_sync_id, song_keys_json) in waiting_playlists {
        let Ok(song_keys) = serde_json::from_str::<Vec<String>>(&song_keys_json) else {
            continue;
        };
        if !song_keys.iter().any(|k| k == sync_key) {
            continue;
        }
        let local_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM playlists WHERE sync_id = ?1",
                params![playlist_sync_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(playlist_id) = local_id else {
            super::delete_unapplied_playlist_songs(conn, &playlist_sync_id)?;
            continue;
        };

        let missing = rebuild_playlist_items(conn, playlist_id, &song_keys)?;
        if missing == 0 {
            super::delete_unapplied_playlist_songs(conn, &playlist_sync_id)?;
        }
        report.applied += 1;
        report.push_playlist_id(playlist_id);
        report.emit_library_changed = true;
    }

    Ok(report)
}

/// Applies `changes` in bounded background batches using
/// [`DEFAULT_APPLY_BATCH_SIZE`] so playback and UI queries remain responsive,
/// and emits coalesced Tauri events when done.
pub async fn apply_changes_batched(
    db: &Arc<Database>,
    app: Option<&tauri::AppHandle>,
    changes: Vec<LocalChange>,
) -> Result<ApplyReport> {
    apply_changes_batched_inner(db, app, changes, DEFAULT_APPLY_BATCH_SIZE, None).await
}

/// Variant of [`apply_changes_batched`] that also applies synced custom cover
/// bindings using `covers_dir`.
pub async fn apply_changes_batched_with_covers(
    db: &Arc<Database>,
    app: Option<&tauri::AppHandle>,
    changes: Vec<LocalChange>,
    covers_dir: &Path,
) -> Result<ApplyReport> {
    apply_changes_batched_inner(
        db,
        app,
        changes,
        DEFAULT_APPLY_BATCH_SIZE,
        Some(covers_dir.to_path_buf()),
    )
    .await
}

/// Variant of [`apply_changes_batched`] with an explicit batch size (primarily
/// for testing).
pub async fn apply_changes_batched_with_size(
    db: &Arc<Database>,
    app: Option<&tauri::AppHandle>,
    changes: Vec<LocalChange>,
    batch_size: usize,
) -> Result<ApplyReport> {
    apply_changes_batched_inner(db, app, changes, batch_size, None).await
}

async fn apply_changes_batched_inner(
    db: &Arc<Database>,
    app: Option<&tauri::AppHandle>,
    changes: Vec<LocalChange>,
    batch_size: usize,
    covers_dir: Option<std::path::PathBuf>,
) -> Result<ApplyReport> {
    if changes.is_empty() {
        return Ok(ApplyReport::default());
    }
    // Each refused write would only be logged and skipped below, and the change lost.
    anyhow::ensure!(
        db.access.is_full(),
        "this library can only be read by this version of Luminous"
    );

    // Keep the final SetPinnedOrder until after every chunk so a pin added in a
    // later batch is already present when positions are assigned. Skip copying
    // when no SetPinnedOrder is present (e.g. large play-history catch-ups).
    let ordered_changes = if changes
        .iter()
        .any(|c| matches!(c, LocalChange::SetPinnedOrder { .. }))
    {
        let mut out = Vec::with_capacity(changes.len());
        let mut deferred_pinned_order: Option<LocalChange> = None;
        for change in changes {
            if matches!(change, LocalChange::SetPinnedOrder { .. }) {
                deferred_pinned_order = Some(change);
            } else {
                out.push(change);
            }
        }
        if let Some(order_change) = deferred_pinned_order {
            out.push(order_change);
        }
        out
    } else {
        changes
    };

    let chunk_size = batch_size.max(1);
    let mut combined = ApplyReport::default();
    let total = ordered_changes.len();
    let mut offset = 0;

    while offset < total {
        let end = (offset + chunk_size).min(total);
        let chunk: Vec<LocalChange> = ordered_changes[offset..end].to_vec();
        let covers = covers_dir.clone();
        let batch_report = run_blocking(db, move |conn| {
            // One commit per chunk, taking the write lock up front so a
            // read-then-write inside it can't fail on a stale snapshot.
            let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
            let report = apply_changes_on_conn_with_covers(&tx, &chunk, covers.as_deref())?;
            tx.commit()?;
            Ok(report)
        })
        .await
        .map_err(|e| anyhow::anyhow!("sync apply batch failed: {e}"))?;
        combined.merge(batch_report);
        offset = end;

        if offset < total {
            tokio::task::yield_now().await;
        }
    }

    if let Some(app_handle) = app {
        emit_apply_events(app_handle, db, &combined).await;
    }

    Ok(combined)
}

/// Emits coalesced Tauri events for an [`ApplyReport`] so the frontend and
/// dynamic-playlist reconciler react as if the user made the changes locally.
pub async fn emit_apply_events(app: &tauri::AppHandle, db: &Arc<Database>, report: &ApplyReport) {
    if !report.changed_song_ids.is_empty() {
        let song_ids = report.changed_song_ids.clone();
        if let Ok(payloads) = run_blocking(db, move |conn| {
            let mut out = Vec::with_capacity(song_ids.len());
            for id in song_ids {
                out.push(crate::stats::stats_payload(conn, id));
            }
            Ok(out)
        })
        .await
        {
            for payload in payloads {
                let _ = app.emit("song-stats-changed", payload);
            }
        }
    }

    if !report.changed_playlist_ids.is_empty() {
        let _ = app.emit("playlists-changed", report.changed_playlist_ids.clone());
    }

    for artist_key in &report.changed_artist_profiles {
        let _ = app.emit("artist-profile-changed", artist_key.clone());
    }
    for target in &report.changed_cover_targets {
        let _ = app.emit("cover-art-changed", target);
    }

    if report.emit_tags_changed {
        let _ = app.emit("tags-changed", ());
    }
    if report.emit_artist_tags_changed {
        let _ = app.emit("artist-tags-changed", ());
    }
    if report.emit_pinned_changed {
        let _ = app.emit("pinned-items-changed", ());
    }
    if report.emit_stats_exclusions_changed {
        let _ = app.emit("stats-exclusions-changed", ());
    }
    if report.emit_eq_changed {
        let _ = app.emit("equalizer-state-changed", ());
    }
    if report.emit_settings_changed {
        let _ = app.emit("settings-changed", ());
    }
    if report.emit_themes_changed {
        let _ = app.emit("themes-changed", ());
    }
    if report.emit_loudness_changed {
        if let Some(state) = app.try_state::<crate::AppState>() {
            state.player.lock().await.refresh_loudness_gain().await;
        }
        let _ = app.emit("loudness-changed", ());
    }
    if report.emit_sources_changed {
        let _ = app.emit("music-sources-changed", ());
    }
    if report.emit_library_changed {
        let _ = app.emit("library-changed", ());
    }
}

fn apply_one(
    conn: &Connection,
    change: &LocalChange,
    report: &mut ApplyReport,
    defer_if_missing: bool,
    covers_dir: Option<&Path>,
) -> Result<()> {
    match change {
        LocalChange::SetSongRating { sync_key, rating } => {
            let target = u8_to_rating(*rating);
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "song_rating",
                change,
                DeferPolicy::ReplaceLatest,
                report,
                defer_if_missing,
                |song_id, rep| {
                    crate::stats::set_rating(conn, song_id, target)?;
                    rep.push_song_id(song_id);
                    Ok(())
                },
            )?;
        }
        LocalChange::SetAlbumRating { album_key, rating } => {
            let target = u8_to_rating(*rating);
            crate::stats::set_album_rating(conn, album_key, target)?;
            report.applied += 1;
            report.emit_library_changed = true;
        }
        LocalChange::SetTotalPlayCount {
            sync_key,
            total_plays,
        } => {
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "total_play_count",
                change,
                DeferPolicy::ReplaceLatest,
                report,
                defer_if_missing,
                |song_id, rep| {
                    if crate::stats::apply_synced_play_count(conn, song_id, *total_plays)? {
                        rep.push_song_id(song_id);
                    }
                    Ok(())
                },
            )?;
        }
        LocalChange::AddPlays { sync_key, delta } => {
            if *delta == 0 {
                return Ok(());
            }
            let delta_i64 = i64::try_from(*delta).unwrap_or(i64::MAX);
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "add_plays",
                change,
                DeferPolicy::AppendAlways,
                report,
                defer_if_missing,
                |song_id, rep| {
                    conn.execute(
                        "UPDATE songs SET playcount = playcount + ?1 WHERE id = ?2",
                        params![delta_i64, song_id],
                    )?;
                    rep.push_song_id(song_id);
                    Ok(())
                },
            )?;
        }
        LocalChange::SetTotalSkipCount {
            sync_key,
            total_skips,
        } => {
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "total_skip_count",
                change,
                DeferPolicy::ReplaceLatest,
                report,
                defer_if_missing,
                |song_id, rep| {
                    if crate::stats::apply_synced_skip_count(conn, song_id, *total_skips)? {
                        rep.push_song_id(song_id);
                    }
                    Ok(())
                },
            )?;
        }
        LocalChange::AddSkips { sync_key, delta } => {
            if *delta == 0 {
                return Ok(());
            }
            let delta_i64 = i64::try_from(*delta).unwrap_or(i64::MAX);
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "add_skips",
                change,
                DeferPolicy::AppendAlways,
                report,
                defer_if_missing,
                |song_id, rep| {
                    conn.execute(
                        "UPDATE songs SET skipcount = skipcount + ?1 WHERE id = ?2",
                        params![delta_i64, song_id],
                    )?;
                    rep.push_song_id(song_id);
                    Ok(())
                },
            )?;
        }
        LocalChange::SetLastPlayed {
            sync_key,
            played_at_ms,
        } => {
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "last_played",
                change,
                DeferPolicy::ReplaceLatest,
                report,
                defer_if_missing,
                |song_id, rep| {
                    if crate::stats::apply_synced_last_played(conn, song_id, *played_at_ms)? {
                        rep.push_song_id(song_id);
                    }
                    Ok(())
                },
            )?;
        }
        LocalChange::AddPlayHistory {
            sync_key,
            played_at_ms,
            duration_played_ms,
        } => {
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "play_history",
                change,
                DeferPolicy::AppendUnique,
                report,
                defer_if_missing,
                |song_id, _| {
                    crate::stats::apply_synced_play_history(
                        conn,
                        song_id,
                        *played_at_ms,
                        *duration_played_ms,
                    )?;
                    Ok(())
                },
            )?;
        }
        LocalChange::PutPlaylist {
            playlist_id,
            snapshot,
        } => {
            if apply_put_playlist(conn, playlist_id, snapshot, report, covers_dir)? {
                report.applied += 1;
            }
        }
        LocalChange::DeletePlaylist { playlist_id }
        | LocalChange::DeleteSmartPlaylist { playlist_id } => {
            if apply_delete_playlist(conn, playlist_id, report)? {
                report.applied += 1;
            }
        }
        LocalChange::PutSmartPlaylist {
            playlist_id,
            snapshot,
        } => {
            if apply_put_smart_playlist(conn, playlist_id, snapshot, report, covers_dir)? {
                report.applied += 1;
            }
        }
        LocalChange::SetSongTag { .. } => {
            // Song user tags (#224) are not yet present in the local schema;
            // treat as a forward-compatible no-op.
            report.skipped += 1;
        }
        LocalChange::SetArtistTag {
            artist_key,
            tag,
            present,
        } => {
            let mut profile = crate::profiles::get_artist_profile(conn, artist_key)?;
            let changed = if *present {
                if profile.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    false
                } else {
                    profile.tags.push(tag.clone());
                    true
                }
            } else {
                let before = profile.tags.len();
                profile.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
                profile.tags.len() != before
            };
            if changed {
                let saved = crate::profiles::set_artist_profile(conn, &profile)?;
                report.push_artist_profile(saved.artist_key);
                report.emit_artist_tags_changed = true;
                report.emit_library_changed = true;
            }
            report.applied += 1;
        }
        LocalChange::SetArtistProfileField {
            artist_key,
            field,
            value,
        } => {
            apply_artist_profile_field(
                conn,
                artist_key,
                field,
                value.as_deref(),
                covers_dir,
                report,
            )?;
            report.applied += 1;
        }
        LocalChange::SetAlbumProfileField {
            album_key,
            field,
            value,
        } => {
            apply_album_profile_field(
                conn,
                album_key,
                field,
                value.as_deref(),
                covers_dir,
                report,
            )?;
            report.applied += 1;
        }
        LocalChange::SetPinnedItem {
            kind,
            item_key,
            pinned,
        } => {
            let local_keys = resolve_pinned_local_keys(conn, kind, item_key)?;
            if !local_keys.is_empty() {
                for local_key in &local_keys {
                    if *pinned {
                        crate::pins::pin(conn, kind, local_key)?;
                    } else {
                        crate::pins::unpin(conn, kind, local_key)?;
                    }
                }
                report.emit_pinned_changed = true;
                report.applied += 1;
            }
        }
        LocalChange::SetPinnedOrder { order } => {
            apply_pinned_order(conn, order, report)?;
        }
        LocalChange::SetCustomTheme { theme_id, theme } => {
            crate::sync::apply_custom_theme_change(conn, theme_id, theme.as_ref())?;
            report.emit_themes_changed = true;
            report.applied += 1;
        }
        LocalChange::SetLoudnessSettings { settings } => {
            let local = crate::models::LoudnessSettings {
                enabled: settings.enabled,
                target_lufs: settings.target_lufs,
                mode: crate::models::LoudnessMode::from(settings.mode.as_str()),
                fallback_gain_db: settings.fallback_gain_db,
            }
            .clamped();
            crate::loudness::save_settings_on_conn(conn, &local)?;
            report.emit_loudness_changed = true;
            report.applied += 1;
        }
        LocalChange::SetEqPreset { preset_id, preset } => {
            apply_eq_preset(conn, preset_id, preset.as_ref())?;
            report.emit_eq_changed = true;
            report.applied += 1;
        }
        LocalChange::SetRadioStation {
            station_uuid,
            station,
        } => {
            apply_radio_station(conn, station_uuid, station.as_ref(), covers_dir, report)?;
            report.emit_library_changed = true;
            report.applied += 1;
        }
        LocalChange::SetMusicSource { source_key, source } => {
            if super::sources::apply_music_source(conn, source_key, source.as_ref())? {
                report.emit_sources_changed = true;
                report.emit_library_changed |= source.is_none();
                report.applied += 1;
            }
        }
        LocalChange::SetLyricOffset {
            sync_key,
            offset_ms,
        } => {
            let offset = i32::try_from(*offset_ms).unwrap_or(0);
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "lyric_offset",
                change,
                DeferPolicy::ReplaceLatest,
                report,
                defer_if_missing,
                |song_id, _| {
                    conn.execute(
                        "INSERT INTO song_lyrics_offsets (song_id, offset_ms) VALUES (?1, ?2)
                         ON CONFLICT(song_id) DO UPDATE SET offset_ms = excluded.offset_ms",
                        params![song_id, offset],
                    )?;
                    Ok(())
                },
            )?;
        }
        LocalChange::SetStatsExclusion { sync_key, excluded } => {
            apply_to_songs_or_defer(
                conn,
                sync_key,
                "stats_exclusion",
                change,
                DeferPolicy::ReplaceLatest,
                report,
                defer_if_missing,
                |song_id, rep| {
                    crate::stats::set_stats_excluded(
                        conn,
                        "song",
                        &song_id.to_string(),
                        *excluded,
                    )?;
                    rep.emit_stats_exclusions_changed = true;
                    Ok(())
                },
            )?;
        }
        LocalChange::SetDismissal {
            dismissal_key,
            dismissed,
        } => {
            apply_dismissal(conn, dismissal_key, *dismissed)?;
            report.applied += 1;
        }
        LocalChange::SetSetting { key, value } => {
            if !is_syncable_setting_key(key) {
                report.skipped += 1;
                return Ok(());
            }
            let val_str = match value {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                params![key, val_str],
            )?;
            if key == "crossfade_auto_enabled" {
                apply_legacy_crossfade_switch(conn, val_str == "true")?;
            }
            if matches!(
                key.as_str(),
                "active_theme_id" | "color_scheme_mode" | "active_overlay_addon_id"
            ) {
                report.emit_themes_changed = true;
            }
            report.emit_settings_changed = true;
            report.applied += 1;
        }
    }
    Ok(())
}

/// An older peer only knows crossfade on or off, so carry that switch into the stored
/// mode, which otherwise wins over it. Turning on keeps Automix; with no stored mode the
/// switch itself is still what's read.
fn apply_legacy_crossfade_switch(conn: &Connection, enabled: bool) -> Result<()> {
    let sql = if enabled {
        "UPDATE app_state SET value = 'crossfade'
         WHERE key = 'crossfade_auto_mode' AND value = 'off'"
    } else {
        "UPDATE app_state SET value = 'off' WHERE key = 'crossfade_auto_mode'"
    };
    conn.execute(sql, [])?;
    Ok(())
}

fn apply_pinned_order(
    conn: &Connection,
    order: &[(String, String)],
    report: &mut ApplyReport,
) -> Result<()> {
    let current = crate::pins::pinned_refs(conn)?;
    let mut final_order: Vec<(String, String)> = Vec::with_capacity(current.len());
    for (kind, item_key) in order {
        for local_key in resolve_pinned_local_keys(conn, kind, item_key)? {
            let matched = if kind == "album" {
                let target = crate::album_key::fold_key(&local_key);
                current.iter().find(|(t, k)| {
                    t == "album" && !target.is_empty() && crate::album_key::fold_key(k) == target
                })
            } else {
                current.iter().find(|(t, k)| t == kind && k == &local_key)
            };
            if let Some(pair) = matched {
                if !final_order.contains(pair) {
                    final_order.push(pair.clone());
                }
            }
        }
    }
    for pair in current {
        if !final_order.contains(&pair) {
            final_order.push(pair);
        }
    }
    crate::pins::reorder(conn, &final_order)?;
    report.emit_pinned_changed = true;
    report.applied += 1;
    Ok(())
}

fn resolve_pinned_local_keys(conn: &Connection, kind: &str, item_key: &str) -> Result<Vec<String>> {
    Ok(match kind {
        "playlist" => {
            // Playlist pin sync keys are always `playlists.sync_id` UUIDs;
            // pre-release builds emitted local numeric ids, which we ignore.
            if item_key.is_empty() || item_key.bytes().all(|b| b.is_ascii_digit()) {
                return Ok(Vec::new());
            }
            let local_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM playlists WHERE sync_id = ?1",
                    params![item_key],
                    |r| r.get(0),
                )
                .optional()?;
            local_id.map(|id| vec![id.to_string()]).unwrap_or_default()
        }
        "song" => resolve_song_ids_for_sync_key(conn, item_key)?
            .into_iter()
            .map(|id| id.to_string())
            .collect(),
        _ => vec![item_key.to_string()],
    })
}

#[derive(Copy, Clone)]
enum DeferPolicy {
    ReplaceLatest,
    AppendUnique,
    AppendAlways,
}

#[allow(clippy::too_many_arguments)]
fn apply_to_songs_or_defer(
    conn: &Connection,
    sync_key: &str,
    change_kind: &str,
    change: &LocalChange,
    policy: DeferPolicy,
    report: &mut ApplyReport,
    defer_if_missing: bool,
    mut apply_song: impl FnMut(i64, &mut ApplyReport) -> Result<()>,
) -> Result<()> {
    let song_ids = resolve_song_ids_for_sync_key(conn, sync_key)?;
    if song_ids.is_empty() {
        if defer_if_missing {
            queue_unapplied_change(conn, sync_key, change_kind, change, policy)?;
            report.queued_for_missing_song += 1;
        }
        return Ok(());
    }
    for song_id in song_ids {
        apply_song(song_id, report)?;
    }
    report.applied += 1;
    Ok(())
}

/// Resolves local `songs.id`s for a playlist entry key (`station:<id>` or a
/// song `sync_key`). Returns empty when the song or station is not yet present
/// locally or when a `tag:` key collides across multiple songs.
pub(crate) fn resolve_playlist_key_ids(conn: &Connection, key: &str) -> Result<Vec<i64>> {
    match station_key_id(key) {
        Some(station_id) => Ok(conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1 LIMIT 1",
                params![crate::radio_directory::station_uri(station_id)],
                |r| r.get(0),
            )
            .optional()?
            .into_iter()
            .collect()),
        None => resolve_song_ids_for_sync_key(conn, key),
    }
}

/// Resolves all non-colliding library `songs.id`s matching `sync_key`.
fn resolve_song_ids_for_sync_key(conn: &Connection, sync_key: &str) -> Result<Vec<i64>> {
    let sql = format!(
        "SELECT s.id FROM songs s WHERE {} AND s.sync_key = ?1",
        library_song_where("s")
    );
    let mut stmt = conn.prepare(&sql)?;
    let ids: Vec<i64> = stmt
        .query_map(params![sync_key], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if sync_key.starts_with("tag:") && ids.len() > 1 {
        log::warn!("Skipping remote apply for colliding tag sync_key {sync_key}");
        return Ok(Vec::new());
    }
    Ok(ids)
}

fn queue_unapplied_change(
    conn: &Connection,
    sync_key: &str,
    change_kind: &str,
    change: &LocalChange,
    policy: DeferPolicy,
) -> Result<()> {
    let payload_json = serde_json::to_string(change)?;
    let now = crate::clock::unix_now();
    match policy {
        DeferPolicy::ReplaceLatest => {
            conn.execute(
                "DELETE FROM sync_unapplied_changes WHERE sync_key = ?1 AND change_kind = ?2",
                params![sync_key, change_kind],
            )?;
        }
        DeferPolicy::AppendUnique => {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(
                     SELECT 1 FROM sync_unapplied_changes
                     WHERE sync_key = ?1 AND change_kind = ?2 AND payload_json = ?3
                 )",
                params![sync_key, change_kind, payload_json],
                |r| r.get(0),
            )?;
            if exists {
                return Ok(());
            }
        }
        DeferPolicy::AppendAlways => {}
    }
    conn.execute(
        "INSERT INTO sync_unapplied_changes (sync_key, change_kind, payload_json, updated_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![sync_key, change_kind, payload_json, now],
    )?;
    Ok(())
}

fn apply_cover_if_configured(
    conn: &Connection,
    covers_dir: Option<&Path>,
    target: crate::custom_cover::CoverTarget,
    hash: Option<&str>,
    report: &mut ApplyReport,
) -> Result<()> {
    let Some(dir) = covers_dir else {
        return Ok(());
    };
    if crate::custom_cover::apply_synced(conn, dir, &target, hash)? {
        report.push_cover_target(target);
    }
    Ok(())
}

fn apply_put_playlist(
    conn: &Connection,
    sync_id: &str,
    snapshot: &PlaylistSnapshot,
    report: &mut ApplyReport,
    covers_dir: Option<&Path>,
) -> Result<bool> {
    if crate::models::Playlist::is_queue_row(&snapshot.name, false) {
        report.skipped += 1;
        return Ok(false);
    }

    let now = crate::clock::unix_now();
    let existing: Option<i64> = conn
        .query_row(
            &format!(
                "SELECT id FROM playlists WHERE sync_id = ?1 AND {}",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![sync_id],
            |r| r.get(0),
        )
        .optional()?;

    for (station_id, station) in snapshot.stations.iter().flatten() {
        crate::radio_directory::ensure_synced_station(conn, station_id, station)?;
        apply_cover_if_configured(
            conn,
            covers_dir,
            crate::custom_cover::CoverTarget::RadioStation {
                uuid: station_id.clone(),
            },
            station.custom_cover_hash.as_deref(),
            report,
        )?;
    }

    let mut song_keys = snapshot.song_keys.clone();
    let mut spec = snapshot.spec.clone();
    if let Some(id) = existing {
        if let Some(kept) = stations_to_keep(conn, id, snapshot)? {
            spec = kept.spec;
            let added: Vec<String> = kept
                .station_keys
                .into_iter()
                .filter(|k| !song_keys.contains(k))
                .collect();
            song_keys.extend(added);
        }
    }

    let local_id = if let Some(id) = existing {
        conn.execute(
            "UPDATE playlists
             SET name = ?1, dynamic_enabled = 0, dynamic_spec = ?2, updated = ?3
             WHERE id = ?4",
            params![snapshot.name, spec, now, id],
        )?;
        id
    } else {
        conn.execute(
            "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, created, updated, sync_id)
             VALUES (?1, 0, ?4, ?2, ?2, ?3)",
            params![snapshot.name, now, sync_id, spec],
        )?;
        conn.last_insert_rowid()
    };

    let missing_count = rebuild_playlist_items(conn, local_id, &song_keys)?;
    if missing_count > 0 {
        super::upsert_unapplied_playlist_songs(conn, sync_id, &song_keys, now)?;
    } else {
        super::delete_unapplied_playlist_songs(conn, sync_id)?;
    }

    if snapshot.is_pinned {
        crate::pins::pin(conn, "playlist", &local_id.to_string())?;
    } else {
        crate::pins::unpin(conn, "playlist", &local_id.to_string())?;
    }
    apply_cover_if_configured(
        conn,
        covers_dir,
        crate::custom_cover::CoverTarget::Playlist { id: local_id },
        snapshot.custom_cover_hash.as_deref(),
        report,
    )?;
    report.emit_pinned_changed = true;
    report.push_playlist_id(local_id);
    report.emit_library_changed = true;
    Ok(true)
}

/// What a playlist keeps of its own when a snapshot replaces it.
struct KeptStations {
    spec: Option<String>,
    station_keys: Vec<String>,
}

/// `Some` when `snapshot` does not know what stations the playlist holds: it
/// was written before station sync, or from a copy that an older version had
/// stripped of being a station list. A station list's own writers always send
/// its spec, even when they have emptied it.
fn stations_to_keep(
    conn: &Connection,
    playlist_id: i64,
    snapshot: &PlaylistSnapshot,
) -> Result<Option<KeptStations>> {
    let spec: Option<String> = conn.query_row(
        "SELECT CASE WHEN dynamic_enabled = 0 THEN dynamic_spec END
         FROM playlists WHERE id = ?1",
        params![playlist_id],
        |r| r.get(0),
    )?;
    let is_station_list = spec
        .as_deref()
        .is_some_and(|s| s.starts_with(crate::models::RADIO_SPEC_PREFIX));
    if snapshot.stations.is_some() && (snapshot.spec.is_some() || !is_station_list) {
        return Ok(None);
    }

    let station_keys = crate::sync::station_keys(conn, playlist_id)?;
    // The rebuild needs a `songs` row for each, which an item may have
    // outlived.
    for station_id in station_keys.iter().filter_map(|k| station_key_id(k)) {
        if let Some(station) = crate::radio_directory::station_snapshot(conn, station_id)? {
            crate::radio_directory::ensure_synced_station(conn, station_id, &station)?;
        }
    }
    Ok(Some(KeptStations { spec, station_keys }))
}

fn rebuild_playlist_items(
    conn: &Connection,
    playlist_id: i64,
    song_keys: &[String],
) -> Result<usize> {
    conn.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1",
        params![playlist_id],
    )?;

    let mut missing = 0usize;
    let mut pos = 0i64;
    let mut stmt = conn.prepare(
        "INSERT INTO playlist_items (playlist_id, song_id, position, uuid)
         VALUES (?1, ?2, ?3, ?4)",
    )?;

    for key in song_keys {
        let ids = resolve_playlist_key_ids(conn, key)?;
        if let Some(&song_id) = ids.first() {
            let item_uuid = uuid::Uuid::new_v4().to_string();
            stmt.execute(params![playlist_id, song_id, pos, item_uuid])?;
            pos += 1;
        } else {
            missing += 1;
        }
    }
    Ok(missing)
}

/// Finds an existing syncable dynamic playlist matching `sync_id`, or falls back
/// to one with identical `name` and `rules_json` (created independently before
/// syncing). Returns `(id, canonical_sync_id)`.
fn find_smart_playlist_for_sync(
    conn: &Connection,
    sync_id: &str,
    name: &str,
    rules_json: &str,
) -> Result<Option<(i64, String)>> {
    let by_sync_id: Option<i64> = conn
        .query_row(
            &format!(
                "SELECT id FROM playlists WHERE sync_id = ?1 AND {}",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![sync_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = by_sync_id {
        return Ok(Some((id, sync_id.to_string())));
    }

    let by_identity: Option<(i64, Option<String>)> = conn
        .query_row(
            &format!(
                "SELECT id, sync_id FROM playlists
                 WHERE dynamic_enabled = 1
                   AND name = ?1
                   AND dynamic_spec = ?2
                   AND {}
                 ORDER BY
                   CASE WHEN sync_id IS NULL OR sync_id = '' THEN 1 ELSE 0 END ASC,
                   sync_id ASC,
                   id ASC
                 LIMIT 1",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![name, rules_json],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    Ok(by_identity.map(|(id, existing_sync_id)| {
        // When both PCs already assigned different sync_ids, keep the
        // lexicographically smaller one so both converge instead of flipping.
        let canonical = match existing_sync_id.filter(|s| !s.is_empty()) {
            Some(local) if local.as_str() < sync_id => local,
            _ => sync_id.to_string(),
        };
        (id, canonical)
    }))
}

fn apply_put_smart_playlist(
    conn: &Connection,
    sync_id: &str,
    snapshot: &SmartPlaylistSnapshot,
    report: &mut ApplyReport,
    covers_dir: Option<&Path>,
) -> Result<bool> {
    // Reject any system auto-playlist spec (e.g. ops already written to
    // OneDrive by an older client before #2950 excluded `is_system = 1`). A
    // smart playlist is never the Queue, whatever it is called.
    if crate::models::Playlist::is_system_auto_spec(&snapshot.rules_json) {
        report.skipped += 1;
        return Ok(false);
    }
    let now = crate::clock::unix_now();
    let existing =
        find_smart_playlist_for_sync(conn, sync_id, &snapshot.name, &snapshot.rules_json)?;

    let local_id = if let Some((id, canonical_sync_id)) = existing {
        conn.execute(
            "UPDATE playlists
             SET name = ?1, dynamic_enabled = 1, dynamic_spec = ?2, updated = ?3, sync_id = ?4
             WHERE id = ?5",
            params![
                snapshot.name,
                snapshot.rules_json,
                now,
                canonical_sync_id,
                id
            ],
        )?;
        id
    } else {
        conn.execute(
            "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, created, updated, sync_id)
             VALUES (?1, 1, ?2, ?3, ?3, ?4)",
            params![snapshot.name, snapshot.rules_json, now, sync_id],
        )?;
        conn.last_insert_rowid()
    };

    apply_cover_if_configured(
        conn,
        covers_dir,
        crate::custom_cover::CoverTarget::Playlist { id: local_id },
        snapshot.custom_cover_hash.as_deref(),
        report,
    )?;

    report.push_playlist_id(local_id);
    report.emit_library_changed = true;
    Ok(true)
}

fn apply_delete_playlist(
    conn: &Connection,
    sync_id: &str,
    report: &mut ApplyReport,
) -> Result<bool> {
    let existing: Option<i64> = conn
        .query_row(
            &format!(
                "SELECT id FROM playlists WHERE sync_id = ?1 AND {}",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ),
            params![sync_id],
            |r| r.get(0),
        )
        .optional()?;

    super::delete_unapplied_playlist_songs(conn, sync_id)?;

    let Some(local_id) = existing else {
        return Ok(false);
    };

    conn.execute("DELETE FROM playlists WHERE id = ?1", params![local_id])?;
    let _ = crate::pins::unpin(conn, "playlist", &local_id.to_string());
    report.emit_pinned_changed = true;
    report.push_playlist_id(local_id);
    report.emit_library_changed = true;
    Ok(true)
}

fn apply_artist_profile_field(
    conn: &Connection,
    artist_key: &str,
    field: &ArtistProfileField,
    value: Option<&str>,
    covers_dir: Option<&Path>,
    report: &mut ApplyReport,
) -> Result<()> {
    match field {
        ArtistProfileField::Bio => {
            crate::profiles::set_artist_bio(conn, artist_key, value)?;
            report.push_artist_profile(artist_key.to_string());
        }
        ArtistProfileField::MusicBrainzId => {
            if let Some(mbid) = value.filter(|s| !s.trim().is_empty()) {
                crate::profiles::set_artist_mbid(conn, artist_key, mbid)?;
                report.push_artist_profile(artist_key.to_string());
            } else {
                let mut profile = crate::profiles::get_artist_profile(conn, artist_key)?;
                profile.musicbrainz_artist_id = None;
                let saved = crate::profiles::set_artist_profile(conn, &profile)?;
                report.push_artist_profile(saved.artist_key);
            }
        }
        ArtistProfileField::Country => {
            let mut profile = crate::profiles::get_artist_profile(conn, artist_key)?;
            profile.country = value.map(str::to_string);
            let saved = crate::profiles::set_artist_profile(conn, &profile)?;
            report.push_artist_profile(saved.artist_key);
            report.emit_library_changed = true;
        }
        ArtistProfileField::CustomCoverHash => {
            let Some(covers_dir) = covers_dir else {
                return Ok(());
            };
            let target = crate::custom_cover::CoverTarget::Artist {
                key: artist_key.to_string(),
            };
            if crate::custom_cover::apply_synced(conn, covers_dir, &target, value)? {
                report.push_cover_target(target);
                report.push_artist_profile(artist_key.to_string());
            }
        }
    }
    Ok(())
}

fn apply_album_profile_field(
    conn: &Connection,
    album_key: &str,
    field: &AlbumProfileField,
    value: Option<&str>,
    covers_dir: Option<&Path>,
    report: &mut ApplyReport,
) -> Result<()> {
    match field {
        AlbumProfileField::Notes => {
            let mut profile = crate::profiles::get_album_profile(conn, album_key)?;
            profile.description = value.map(str::to_string);
            crate::profiles::set_album_profile(conn, &profile)?;
            report.emit_library_changed = true;
        }
        AlbumProfileField::MusicBrainzId => {
            // No local column in v1.
        }
        AlbumProfileField::CustomCoverHash => {
            let Some(covers_dir) = covers_dir else {
                return Ok(());
            };
            let target = crate::custom_cover::CoverTarget::Album {
                album_key: album_key.to_string(),
            };
            if crate::custom_cover::apply_synced(conn, covers_dir, &target, value)? {
                report.push_cover_target(target);
                report.emit_library_changed = true;
            }
        }
    }
    Ok(())
}

fn apply_eq_preset(
    conn: &Connection,
    sync_id: &str,
    preset: Option<&EqPresetSnapshot>,
) -> Result<()> {
    match preset {
        Some(snap) => {
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM eq_user_presets WHERE sync_id = ?1",
                    params![sync_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                conn.execute(
                    "UPDATE eq_user_presets SET name = ?1, bands = ?2, preamp = ?3 WHERE id = ?4",
                    params![snap.name, snap.bands_json, f64::from(snap.preamp_db), id],
                )?;
            } else {
                // If a local preset already shares this case-insensitive name without
                // this sync_id, adopt it rather than failing on UNIQUE(name).
                let by_name: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM eq_user_presets WHERE name = ?1 COLLATE NOCASE",
                        params![snap.name],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(id) = by_name {
                    conn.execute(
                        "UPDATE eq_user_presets
                         SET name = ?1, bands = ?2, preamp = ?3, sync_id = ?4
                         WHERE id = ?5",
                        params![
                            snap.name,
                            snap.bands_json,
                            f64::from(snap.preamp_db),
                            sync_id,
                            id
                        ],
                    )?;
                } else {
                    conn.execute(
                        "INSERT INTO eq_user_presets (name, bands, preamp, sync_id)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![
                            snap.name,
                            snap.bands_json,
                            f64::from(snap.preamp_db),
                            sync_id
                        ],
                    )?;
                }
            }
        }
        None => {
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM eq_user_presets WHERE sync_id = ?1",
                    params![sync_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                crate::eq_store::delete(conn, id).map_err(|e| anyhow::anyhow!(e))?;
            }
        }
    }
    Ok(())
}

fn apply_radio_station(
    conn: &Connection,
    station_uuid: &str,
    station: Option<&RadioStationSnapshot>,
    covers_dir: Option<&Path>,
    report: &mut ApplyReport,
) -> Result<()> {
    let uuid = station_uuid.trim();
    if uuid.is_empty() {
        return Ok(());
    }
    match station {
        Some(snap) => {
            crate::radio_directory::upsert_synced_saved_station(conn, uuid, snap)?;
            crate::radio_directory::insert_saved_station(conn, uuid)?;
            apply_cover_if_configured(
                conn,
                covers_dir,
                crate::custom_cover::CoverTarget::RadioStation {
                    uuid: uuid.to_string(),
                },
                snap.custom_cover_hash.as_deref(),
                report,
            )?;
        }
        None => {
            crate::radio_directory::unsave_station(conn, uuid)?;
        }
    }
    Ok(())
}

fn apply_dismissal(conn: &Connection, dismissal_key: &str, dismissed: bool) -> Result<()> {
    if let Some(mbid) = dismissal_key.strip_prefix("fresh:") {
        let norm = mbid.trim().to_lowercase();
        if norm.is_empty() {
            return Ok(());
        }
        if dismissed {
            let now = crate::clock::unix_now();
            conn.execute(
                "INSERT OR IGNORE INTO fresh_releases_dismissed (release_group_mbid, dismissed_at)
                 VALUES (?1, ?2)",
                params![norm, now],
            )?;
        } else {
            conn.execute(
                "DELETE FROM fresh_releases_dismissed WHERE release_group_mbid = ?1",
                params![norm],
            )?;
        }
    } else if let Some(artist_key) = dismissal_key.strip_prefix("discover:") {
        let key = artist_key.trim().to_lowercase();
        if key.is_empty() {
            return Ok(());
        }
        if dismissed {
            let now = crate::clock::unix_now();
            let ttl: i64 = 180 * 86_400;
            conn.execute(
                "INSERT INTO discover_feedback (artist_key, artist_name, musicbrainz_artist_id, kind, created_at, expires_at)
                 VALUES (?1, ?2, NULL, 'not_interested', ?3, ?4)
                 ON CONFLICT(artist_key) DO UPDATE SET
                    kind = 'not_interested',
                    created_at = excluded.created_at,
                    expires_at = excluded.expires_at",
                params![key, artist_key.trim(), now, now + ttl],
            )?;
        } else {
            conn.execute(
                "DELETE FROM discover_feedback WHERE artist_key = ?1 COLLATE NOCASE",
                params![key],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ArtistProfile;
    use crate::sync::{pending_count, set_enabled};

    fn test_db() -> (tempfile::TempDir, Arc<Database>) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
        let conn = db.pool.get().unwrap();
        set_enabled(&conn, true).unwrap();
        drop(conn);
        (dir, db)
    }

    fn insert_song(conn: &Connection, path: &str, title: &str, sync_key: Option<&str>) -> i64 {
        conn.execute(
            "INSERT INTO songs (path, title, artist, album, source, unavailable, sync_key)
             VALUES (?1, ?2, 'Test Artist', 'Test Album', 1, 0, ?3)",
            params![path, title, sync_key],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn remote_play_updates_counts_and_history_without_scrobble_or_echo() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let song_id = insert_song(&conn, "/music/a.flac", "Song A", Some("aud:song_a"));

        let changes = vec![
            LocalChange::SetTotalPlayCount {
                sync_key: "aud:song_a".into(),
                total_plays: 5,
            },
            LocalChange::SetLastPlayed {
                sync_key: "aud:song_a".into(),
                played_at_ms: 1_700_000_000_000,
            },
            LocalChange::AddPlayHistory {
                sync_key: "aud:song_a".into(),
                played_at_ms: 1_700_000_000_000,
                duration_played_ms: Some(180_000),
            },
        ];

        let report = apply_changes_on_conn(&conn, &changes).unwrap();
        assert_eq!(report.applied, 3);
        assert_eq!(report.changed_song_ids, vec![song_id]);

        let (playcount, lastplayed): (i64, Option<i64>) = conn
            .query_row(
                "SELECT playcount, lastplayed FROM songs WHERE id = ?1",
                params![song_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(playcount, 5);
        assert_eq!(lastplayed, Some(1_700_000_000));

        let history_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM play_history WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(history_count, 1);

        // Must never scrobble to ListenBrainz/Last.fm or Subsonic.
        let scrobble_cache_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM scrobble_cache", [], |r| r.get(0))
            .unwrap();
        let subsonic_scrobble_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM subsonic_scrobble_queue", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(scrobble_cache_count, 0);
        assert_eq!(subsonic_scrobble_count, 0);

        // Must never echo remote changes back to sync_pending_ops.
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn remote_rating_and_artist_tag_emit_expected_signals_and_no_echo() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let song_id = insert_song(&conn, "/music/b.flac", "Song B", Some("aud:song_b"));

        // Seed an artist profile with different casing to verify COLLATE NOCASE.
        crate::profiles::set_artist_profile(
            &conn,
            &ArtistProfile {
                artist_key: "The War on Drugs".into(),
                ..Default::default()
            },
        )
        .unwrap();
        conn.execute("DELETE FROM sync_pending_ops", []).unwrap();

        let changes = vec![
            LocalChange::SetSongRating {
                sync_key: "aud:song_b".into(),
                rating: Some(9), // 4.5 stars
            },
            LocalChange::SetArtistTag {
                artist_key: "the war on drugs".into(),
                tag: "Indie Rock".into(),
                present: true,
            },
            LocalChange::SetArtistProfileField {
                artist_key: "the war on drugs".into(),
                field: ArtistProfileField::Bio,
                value: Some("Synced bio".into()),
            },
        ];

        let report = apply_changes_on_conn(&conn, &changes).unwrap();
        assert_eq!(report.changed_song_ids, vec![song_id]);
        assert!(report.emit_artist_tags_changed);
        assert!(report.emit_library_changed);
        assert_eq!(report.changed_artist_profiles.len(), 1);

        let rating: f32 = conn
            .query_row(
                "SELECT rating FROM songs WHERE id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!((rating - 4.5).abs() < f32::EPSILON);

        let profile = crate::profiles::get_artist_profile(&conn, "The War On Drugs").unwrap();
        assert_eq!(profile.bio.as_deref(), Some("Synced bio"));
        assert!(profile.tags.iter().any(|t| t == "Indie Rock"));
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn dynamic_playlist_reconciles_after_remote_rating_change() {
        let (_dir, db) = test_db();
        let mut mgr = crate::playlist::PlaylistManager::new(Arc::clone(&db)).unwrap();
        let conn = db.pool.get().unwrap();
        let song_id = insert_song(&conn, "/music/c.flac", "Song C", Some("aud:song_c"));

        let pl = mgr.create_playlist("Top Rated").unwrap();
        mgr.set_playlist_dynamic_spec(pl.id, "rating:>=4").unwrap();
        mgr.reconcile_dynamic_playlists().unwrap();
        assert!(mgr.get_playlist_tracks(pl.id).unwrap().is_empty());
        conn.execute("DELETE FROM sync_pending_ops", []).unwrap();

        // Apply remote rating = 5.0 (10 half-stars) under SyncSuppressGuard.
        apply_changes_on_conn(
            &conn,
            &[LocalChange::SetSongRating {
                sync_key: "aud:song_c".into(),
                rating: Some(10),
            }],
        )
        .unwrap();

        let deltas = mgr.reconcile_dynamic_playlists().unwrap();
        assert_eq!(deltas.len(), 1);
        assert_eq!(deltas[0].added.len(), 1);
        let tracks = mgr.get_playlist_tracks(pl.id).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].song.as_ref().map(|s| s.id), Some(song_id));
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn missing_song_ops_and_playlist_membership_apply_when_song_appears_later() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        // Song "aud:later" does not exist yet on this PC.
        let changes = vec![
            LocalChange::SetSongRating {
                sync_key: "aud:later".into(),
                rating: Some(8), // 4.0 stars
            },
            LocalChange::SetTotalPlayCount {
                sync_key: "aud:later".into(),
                total_plays: 7,
            },
            LocalChange::AddPlayHistory {
                sync_key: "aud:later".into(),
                played_at_ms: 1_700_000_123_000,
                duration_played_ms: Some(210_000),
            },
            LocalChange::SetLyricOffset {
                sync_key: "aud:later".into(),
                offset_ms: -450,
            },
            LocalChange::SetStatsExclusion {
                sync_key: "aud:later".into(),
                excluded: true,
            },
            LocalChange::PutPlaylist {
                playlist_id: "pl-sync-1".into(),
                snapshot: PlaylistSnapshot {
                    name: "Roadtrip".into(),
                    description: None,
                    song_keys: vec!["aud:later".into()],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            },
        ];

        let first_report = apply_changes_on_conn(&conn, &changes).unwrap();
        assert_eq!(first_report.queued_for_missing_song, 5);
        assert_eq!(first_report.applied, 1); // PutPlaylist created the empty playlist

        // Now the song is scanned locally and gets its sync_key.
        let song_id = insert_song(&conn, "/music/later.flac", "Later Song", Some("aud:later"));
        let replay = apply_pending_for_sync_key(&conn, "aud:later").unwrap();
        assert_eq!(replay.applied, 6); // 5 song ops + 1 playlist rebuild
        assert_eq!(replay.changed_song_ids, vec![song_id]);

        let (rating, playcount): (f32, i64) = conn
            .query_row(
                "SELECT rating, playcount FROM songs WHERE id = ?1",
                params![song_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!((rating - 4.0).abs() < f32::EPSILON);
        assert_eq!(playcount, 7);

        let offset: i32 = conn
            .query_row(
                "SELECT offset_ms FROM song_lyrics_offsets WHERE song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(offset, -450);

        let excluded: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stats_exclusions WHERE entity_type = 'song' AND entity_key = ?1",
                params![song_id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(excluded, 1);

        let playlist_tracks: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_items pi
                 JOIN playlists p ON p.id = pi.playlist_id
                 WHERE p.sync_id = 'pl-sync-1' AND pi.song_id = ?1",
                params![song_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(playlist_tracks, 1);

        // Unapplied tables must be drained cleanly and nothing echoed.
        let remaining: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_unapplied_changes", [], |r| {
                r.get(0)
            })
            .unwrap();
        let remaining_pl: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_unapplied_playlist_songs",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 0);
        assert_eq!(remaining_pl, 0);
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn settings_allowlist_is_enforced_on_remote_apply() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        let report = apply_changes_on_conn(
            &conn,
            &[
                LocalChange::SetSetting {
                    key: "active_theme_id".into(),
                    value: serde_json::json!("midnight"),
                },
                LocalChange::SetSetting {
                    key: "lastfm_session_key".into(),
                    value: serde_json::json!("attacker-injected"),
                },
            ],
        )
        .unwrap();
        assert_eq!(report.applied, 1);
        assert_eq!(report.skipped, 1);

        let theme: String = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'active_theme_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(theme, "midnight");
        let leaked: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'lastfm_session_key'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert!(leaked.is_none());
    }

    #[tokio::test]
    async fn batched_catchup_applies_in_chunks_and_coalesces_events() {
        let (_dir, db) = test_db();
        {
            let conn = db.pool.get().unwrap();
            for i in 0..50 {
                insert_song(
                    &conn,
                    &format!("/music/batch_{i}.flac"),
                    &format!("Batch {i}"),
                    Some(&format!("aud:batch_{i}")),
                );
            }
        }

        // 250 changes touching 50 songs (5 changes per song).
        let mut changes = Vec::new();
        for round in 1..=5u64 {
            for i in 0..50 {
                changes.push(LocalChange::SetTotalPlayCount {
                    sync_key: format!("aud:batch_{i}"),
                    total_plays: round,
                });
            }
        }

        let report = apply_changes_batched_with_size(&db, None, changes, 50)
            .await
            .unwrap();
        assert_eq!(report.applied, 250);
        // Coalesced to the 50 unique songs rather than 250 duplicate entries.
        assert_eq!(report.changed_song_ids.len(), 50);

        let conn = db.pool.get().unwrap();
        let max_plays: i64 = conn
            .query_row(
                "SELECT MIN(playcount) FROM songs WHERE sync_key LIKE 'aud:batch_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(max_plays, 5);
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[tokio::test]
    async fn pinned_playlist_syncs_by_sync_id_not_local_row_id() {
        let (_dir_a, db_a) = test_db();
        let (_dir_b, db_b) = test_db();

        let shared_sync_id = "playlist-uuid-bandcamp";
        {
            let conn_a = db_a.pool.get().unwrap();
            conn_a
                .execute(
                    "INSERT INTO playlists (id, sync_id, name, created, updated) VALUES (42, ?1, 'Bandcamp', 0, 0)",
                    params![shared_sync_id],
                )
                .unwrap();
            crate::pins::pin(&conn_a, "playlist", "42").unwrap();
        }

        let exported = crate::sync::pending_ops(&db_a.pool.get().unwrap(), 10).unwrap();
        assert_eq!(exported.len(), 2);
        match &exported[0].1.payload {
            luminous_sync::SyncPayload::SetPinnedItem {
                kind,
                item_key,
                pinned,
            } => {
                assert_eq!(kind, "playlist");
                assert_eq!(item_key, shared_sync_id);
                assert!(*pinned);
            }
            other => panic!("expected SetPinnedItem, got {other:?}"),
        }
        match &exported[1].1.payload {
            luminous_sync::SyncPayload::SetPinnedOrder { order } => {
                assert_eq!(
                    order,
                    &vec![("playlist".to_string(), shared_sync_id.to_string())]
                );
            }
            other => panic!("expected SetPinnedOrder, got {other:?}"),
        }

        {
            let conn_b = db_b.pool.get().unwrap();
            conn_b
                .execute(
                    "INSERT INTO playlists (id, sync_id, name, created, updated) VALUES (42, 'other-uuid', 'Netherlands', 0, 0)",
                    [],
                )
                .unwrap();
            conn_b
                .execute(
                    "INSERT INTO playlists (id, sync_id, name, created, updated) VALUES (99, ?1, 'Bandcamp', 0, 0)",
                    params![shared_sync_id],
                )
                .unwrap();
        }

        let changes = vec![LocalChange::SetPinnedItem {
            kind: "playlist".to_string(),
            item_key: shared_sync_id.to_string(),
            pinned: true,
        }];
        let report = apply_changes_batched_with_size(&db_b, None, changes, 50)
            .await
            .unwrap();
        assert_eq!(report.applied, 1);

        let conn_b = db_b.pool.get().unwrap();
        let refs = crate::pins::pinned_refs(&conn_b).unwrap();
        assert_eq!(refs, vec![("playlist".to_string(), "99".to_string())]);
    }

    #[test]
    fn an_older_peers_crossfade_switch_reaches_the_stored_mode() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let stored = || -> String {
            conn.query_row(
                "SELECT value FROM app_state WHERE key = 'crossfade_auto_mode'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('crossfade_auto_mode', 'automix')",
            [],
        )
        .unwrap();

        apply_legacy_crossfade_switch(&conn, true).unwrap();
        assert_eq!(stored(), "automix");
        apply_legacy_crossfade_switch(&conn, false).unwrap();
        assert_eq!(stored(), "off");
        apply_legacy_crossfade_switch(&conn, true).unwrap();
        assert_eq!(stored(), "crossfade");
    }

    #[test]
    fn apply_pinned_order_custom_themes_loudness_and_settings_flags() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO playlists (id, sync_id, name, created, updated) VALUES (10, 'pl-uuid-10', 'Mix', 0, 0)",
            [],
        )
        .unwrap();
        crate::pins::pin(&conn, "auto_playlist", "favourites").unwrap();
        crate::pins::pin(&conn, "playlist", "10").unwrap();
        crate::pins::pin(&conn, "album", "local-only-album").unwrap();

        let mut colors = std::collections::BTreeMap::new();
        colors.insert("bg-main".to_string(), "#121212".to_string());
        let theme_a = luminous_sync::ThemeSnapshot {
            id: "custom-a".into(),
            name: "Theme A".into(),
            colors: colors.clone(),
            is_custom: Some(true),
        };
        let theme_b = luminous_sync::ThemeSnapshot {
            id: "custom-b".into(),
            name: "Theme B".into(),
            colors,
            is_custom: Some(true),
        };

        let changes = vec![
            LocalChange::SetPinnedOrder {
                order: vec![
                    ("auto_playlist".into(), "favourites".into()),
                    ("song".into(), "missing-song-key".into()),
                    ("playlist".into(), "pl-uuid-10".into()),
                ],
            },
            LocalChange::SetCustomTheme {
                theme_id: "custom-a".into(),
                theme: Some(theme_a.clone()),
            },
            LocalChange::SetCustomTheme {
                theme_id: "custom-b".into(),
                theme: Some(theme_b.clone()),
            },
            LocalChange::SetCustomTheme {
                theme_id: "custom-a".into(),
                theme: None,
            },
            LocalChange::SetLoudnessSettings {
                settings: luminous_sync::LoudnessSettingsSnapshot {
                    enabled: true,
                    target_lufs: -14.0,
                    mode: "album".into(),
                    fallback_gain_db: -3.0,
                },
            },
            LocalChange::SetSetting {
                key: "active_theme_id".into(),
                value: serde_json::json!("custom-b"),
            },
            LocalChange::SetSetting {
                key: "fanart_api_key".into(),
                value: serde_json::json!("secret-must-not-sync"),
            },
        ];

        let report = apply_changes_on_conn(&conn, &changes).unwrap();
        assert!(report.emit_pinned_changed);
        assert!(report.emit_themes_changed);
        assert!(report.emit_settings_changed);
        assert!(report.emit_loudness_changed);
        assert_eq!(report.skipped, 1);

        let refs = crate::pins::pinned_refs(&conn).unwrap();
        assert_eq!(
            refs,
            vec![
                ("auto_playlist".to_string(), "favourites".to_string()),
                ("playlist".to_string(), "10".to_string()),
                ("album".to_string(), "local-only-album".to_string()),
            ]
        );

        let themes_raw: String = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'custom_themes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let parsed = crate::sync::parse_custom_themes(&themes_raw);
        assert_eq!(parsed, vec![theme_b]);

        let loudness = crate::loudness::get_settings(&db).unwrap();
        assert!(loudness.enabled);
        assert!((loudness.target_lufs - (-14.0)).abs() < f32::EPSILON);
        assert_eq!(loudness.mode, crate::models::LoudnessMode::Album);

        let secret: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'fanart_api_key'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        assert_eq!(secret, None);
    }

    #[test]
    fn persist_and_record_setting_diffs_custom_themes_and_filters_allowlist() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::sync::set_enabled(&conn, true).unwrap();

        let mut colors = std::collections::BTreeMap::new();
        colors.insert("bg-main".to_string(), "#191918".to_string());
        let t1 = luminous_sync::ThemeSnapshot {
            id: "t1".into(),
            name: "One".into(),
            colors: colors.clone(),
            is_custom: Some(true),
        };
        let t2 = luminous_sync::ThemeSnapshot {
            id: "t2".into(),
            name: "Two".into(),
            colors,
            is_custom: Some(true),
        };

        crate::sync::persist_and_record_setting(
            &conn,
            "custom_themes",
            &serde_json::to_string(&vec![t1.clone(), t2.clone()]).unwrap(),
        )
        .unwrap();
        crate::sync::persist_and_record_setting(
            &conn,
            "custom_themes",
            &serde_json::to_string(&vec![t2]).unwrap(),
        )
        .unwrap();
        crate::sync::persist_and_record_setting(&conn, "fade_pause_enabled", "false").unwrap();
        crate::sync::persist_and_record_setting(&conn, "minimize_to_tray", "true").unwrap();

        let pending = crate::sync::pending_ops(&conn, 20).unwrap();
        assert!(pending.iter().any(|(_, op)| matches!(
            &op.payload,
            luminous_sync::SyncPayload::SetCustomTheme { theme_id, theme: Some(_) } if theme_id == "t1"
        )));
        assert!(pending.iter().any(|(_, op)| matches!(
            &op.payload,
            luminous_sync::SyncPayload::SetCustomTheme { theme_id, theme: None } if theme_id == "t1"
        )));
        assert!(pending.iter().any(|(_, op)| matches!(
            &op.payload,
            luminous_sync::SyncPayload::SetSetting { key, .. } if key == "fade_pause_enabled"
        )));
        assert!(!pending.iter().any(|(_, op)| matches!(
            &op.payload,
            luminous_sync::SyncPayload::SetSetting { key, .. } if key == "minimize_to_tray"
        )));
    }

    #[test]
    fn system_auto_playlists_are_excluded_from_export_snapshot_delete_and_apply() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::sync::set_enabled(&conn, true).unwrap();

        conn.execute_batch(
            "INSERT INTO playlists (id, name, dynamic_enabled, dynamic_spec, is_system, sync_id) VALUES
                 (101, 'Rock', 1, 'tag:Rock', 1, 'sys-rock'),
                 (102, '1990s', 1, 'decade:1990s', 1, 'sys-1990s'),
                 (103, 'Missing Metadata', 1, 'missingmeta', 1, 'sys-missingmeta'),
                 (104, 'My Smart Mix', 1, 'genre:rock; rating:>=4', 0, 'user-smart'),
                 (105, 'Roadtrip', 0, NULL, 0, 'user-custom');",
        )
        .unwrap();

        // 1. InitialExportDomain::Playlists only exports non-system, non-queue playlists.
        crate::sync::export::export_domain_batch(
            &conn,
            crate::sync::export::InitialExportDomain::Playlists,
            0,
            100,
            &std::collections::HashSet::new(),
        )
        .unwrap();
        let exported_ids: Vec<String> = crate::sync::pending_ops(&conn, 20)
            .unwrap()
            .into_iter()
            .filter_map(|(_, op)| match op.payload {
                luminous_sync::SyncPayload::PutPlaylist { playlist_id, .. }
                | luminous_sync::SyncPayload::PutSmartPlaylist { playlist_id, .. } => {
                    Some(playlist_id)
                }
                _ => None,
            })
            .collect();
        assert_eq!(exported_ids, vec!["user-smart", "user-custom"]);
        conn.execute("DELETE FROM sync_pending_ops", []).unwrap();

        // 2. record_playlist_snapshot ignores system auto-playlists.
        crate::sync::record_playlist_snapshot(&conn, 101);
        assert!(crate::sync::pending_ops(&conn, 20).unwrap().is_empty());

        crate::sync::record_playlist_snapshot(&conn, 104);
        assert_eq!(crate::sync::pending_ops(&conn, 20).unwrap().len(), 1);
        conn.execute("DELETE FROM sync_pending_ops", []).unwrap();

        // 3. PlaylistManager::delete_playlist does not record deletion for is_system = 1.
        let pm = crate::playlist::PlaylistManager::new(db.clone()).unwrap();
        pm.delete_playlist(101).unwrap();
        assert!(crate::sync::pending_ops(&conn, 20).unwrap().is_empty());

        // 4. apply_put_smart_playlist skips system auto-playlist specs from tainted logs
        //    while still applying user Smart Playlists.
        let mut report = ApplyReport::default();
        let skipped = apply_put_smart_playlist(
            &conn,
            "remote-sys-tag",
            &SmartPlaylistSnapshot {
                name: "Jazz".into(),
                rules_json: "tag:Jazz".into(),
                sort_by: None,
                sort_dir: None,
                limit: None,
                custom_cover_hash: None,
            },
            &mut report,
            None,
        )
        .unwrap();
        assert!(!skipped);
        assert_eq!(report.skipped, 1);

        let applied = apply_put_smart_playlist(
            &conn,
            "remote-user-smart",
            &SmartPlaylistSnapshot {
                name: "Late Night Jazz".into(),
                rules_json: "tag:Jazz; rating:>=4".into(),
                sort_by: None,
                sort_dir: None,
                limit: None,
                custom_cover_hash: None,
            },
            &mut report,
            None,
        )
        .unwrap();
        assert!(applied);

        let names: Vec<String> = conn
            .prepare("SELECT name FROM playlists WHERE is_system = 0 AND LOWER(TRIM(name)) != 'queue' ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(names, vec!["My Smart Mix", "Roadtrip", "Late Night Jazz"]);
    }

    #[test]
    fn snapshot_of_partly_resolved_playlist_preserves_unresolved_keys_and_order() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::sync::set_meta(&conn, "sync_enabled", "1").unwrap();

        insert_song(&conn, "/music/k1.flac", "K1", Some("aud:k1"));
        insert_song(&conn, "/music/k2.flac", "K2", Some("aud:k2"));

        apply_changes_on_conn(
            &conn,
            &[LocalChange::PutPlaylist {
                playlist_id: "pl-partial-1".into(),
                snapshot: PlaylistSnapshot {
                    name: "Mix".into(),
                    description: None,
                    song_keys: vec![
                        "aud:k1".into(),
                        "aud:u1".into(),
                        "aud:k2".into(),
                        "aud:u2".into(),
                    ],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            }],
        )
        .unwrap();

        let pl_id: i64 = conn
            .query_row(
                "SELECT id FROM playlists WHERE sync_id = 'pl-partial-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Simulate a rename on the partly resolved PC.
        conn.execute(
            "UPDATE playlists SET name = 'Mix Renamed' WHERE id = ?1",
            params![pl_id],
        )
        .unwrap();
        crate::sync::record_playlist_snapshot(&conn, pl_id);

        let payload_json: String = conn
            .query_row(
                "SELECT payload_json FROM sync_pending_ops ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let recorded: luminous_sync::SyncPayload = serde_json::from_str(&payload_json).unwrap();
        let luminous_sync::SyncPayload::PutPlaylist { snapshot, .. } = recorded else {
            panic!("expected PutPlaylist in sync_outbox");
        };
        assert_eq!(snapshot.name, "Mix Renamed");
        assert_eq!(
            snapshot.song_keys,
            vec!["aud:k1", "aud:u1", "aud:k2", "aud:u2"]
        );
    }

    #[test]
    fn adding_song_to_partly_resolved_playlist_preserves_both_when_pending_resolves() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::sync::set_meta(&conn, "sync_enabled", "1").unwrap();

        insert_song(&conn, "/music/k1.flac", "K1", Some("aud:k1"));
        insert_song(&conn, "/music/k2.flac", "K2", Some("aud:k2"));
        let k3_id = insert_song(&conn, "/music/k3.flac", "K3", Some("aud:k3"));

        apply_changes_on_conn(
            &conn,
            &[LocalChange::PutPlaylist {
                playlist_id: "pl-partial-2".into(),
                snapshot: PlaylistSnapshot {
                    name: "Mix".into(),
                    description: None,
                    song_keys: vec!["aud:k1".into(), "aud:u1".into(), "aud:k2".into()],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            }],
        )
        .unwrap();

        let pl_id: i64 = conn
            .query_row(
                "SELECT id FROM playlists WHERE sync_id = 'pl-partial-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        conn.execute(
            "INSERT INTO playlist_items (playlist_id, song_id, position, uuid)
             VALUES (?1, ?2, 2, 'added-k3')",
            params![pl_id, k3_id],
        )
        .unwrap();
        crate::sync::record_playlist_snapshot(&conn, pl_id);

        let snap = crate::sync::build_playlist_snapshot(&conn, pl_id, "Mix".into(), None).unwrap();
        assert_eq!(snap.song_keys, vec!["aud:k1", "aud:u1", "aud:k2", "aud:k3"]);

        // Now the missing song finishes hashing locally and replays.
        insert_song(&conn, "/music/u1.flac", "U1", Some("aud:u1"));
        apply_pending_for_sync_key(&conn, "aud:u1").unwrap();

        let resolved_keys: Vec<String> = conn
            .prepare(
                "SELECT s.sync_key
                 FROM playlist_items pi
                 JOIN songs s ON s.id = pi.song_id
                 WHERE pi.playlist_id = ?1
                 ORDER BY pi.position ASC",
            )
            .unwrap()
            .query_map(params![pl_id], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(resolved_keys, vec!["aud:k1", "aud:u1", "aud:k2", "aud:k3"]);

        let remaining_pending: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_unapplied_playlist_songs WHERE playlist_sync_id = 'pl-partial-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining_pending, 0);
    }

    #[test]
    fn removing_resolved_song_from_partly_resolved_playlist_drops_it_everywhere() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::sync::set_meta(&conn, "sync_enabled", "1").unwrap();

        let k1_id = insert_song(&conn, "/music/k1.flac", "K1", Some("aud:k1"));
        insert_song(&conn, "/music/k2.flac", "K2", Some("aud:k2"));

        apply_changes_on_conn(
            &conn,
            &[LocalChange::PutPlaylist {
                playlist_id: "pl-partial-3".into(),
                snapshot: PlaylistSnapshot {
                    name: "Mix".into(),
                    description: None,
                    song_keys: vec!["aud:k1".into(), "aud:u1".into(), "aud:k2".into()],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            }],
        )
        .unwrap();

        let pl_id: i64 = conn
            .query_row(
                "SELECT id FROM playlists WHERE sync_id = 'pl-partial-3'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        conn.execute(
            "DELETE FROM playlist_items WHERE playlist_id = ?1 AND song_id = ?2",
            params![pl_id, k1_id],
        )
        .unwrap();
        crate::sync::record_playlist_snapshot(&conn, pl_id);

        let snap = crate::sync::build_playlist_snapshot(&conn, pl_id, "Mix".into(), None).unwrap();
        assert_eq!(snap.song_keys, vec!["aud:u1", "aud:k2"]);

        insert_song(&conn, "/music/u1.flac", "U1", Some("aud:u1"));
        apply_pending_for_sync_key(&conn, "aud:u1").unwrap();

        let resolved_keys: Vec<String> = conn
            .prepare(
                "SELECT s.sync_key
                 FROM playlist_items pi
                 JOIN songs s ON s.id = pi.song_id
                 WHERE pi.playlist_id = ?1
                 ORDER BY pi.position ASC",
            )
            .unwrap()
            .query_map(params![pl_id], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(resolved_keys, vec!["aud:u1", "aud:k2"]);
    }

    #[test]
    fn reordering_resolved_songs_keeps_new_order_and_unresolved_keys() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        let k1_id = insert_song(&conn, "/music/k1.flac", "K1", Some("aud:k1"));
        let k2_id = insert_song(&conn, "/music/k2.flac", "K2", Some("aud:k2"));

        apply_changes_on_conn(
            &conn,
            &[LocalChange::PutPlaylist {
                playlist_id: "pl-partial-4".into(),
                snapshot: PlaylistSnapshot {
                    name: "Mix".into(),
                    description: None,
                    song_keys: vec![
                        "aud:k1".into(),
                        "aud:u1".into(),
                        "aud:k2".into(),
                        "aud:u2".into(),
                    ],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            }],
        )
        .unwrap();

        let pl_id: i64 = conn
            .query_row(
                "SELECT id FROM playlists WHERE sync_id = 'pl-partial-4'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // Reorder locally: K2 before K1.
        conn.execute(
            "UPDATE playlist_items SET position = 0 WHERE playlist_id = ?1 AND song_id = ?2",
            params![pl_id, k2_id],
        )
        .unwrap();
        conn.execute(
            "UPDATE playlist_items SET position = 1 WHERE playlist_id = ?1 AND song_id = ?2",
            params![pl_id, k1_id],
        )
        .unwrap();

        let snap = crate::sync::build_playlist_snapshot(&conn, pl_id, "Mix".into(), None).unwrap();
        assert_eq!(snap.song_keys, vec!["aud:k2", "aud:u2", "aud:k1", "aud:u1"]);
    }

    #[test]
    fn apply_put_smart_playlist_adopts_null_sync_id_and_converges_on_min_sync_id() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let jazz_snapshot = || SmartPlaylistSnapshot {
            name: "Jazz Radio".into(),
            rules_json: "radio:tag=jazz".into(),
            sort_by: None,
            sort_dir: None,
            limit: None,
            custom_cover_hash: None,
        };

        // 1. Local station list with NULL sync_id is adopted by incoming sync_id.
        conn.execute(
            "INSERT INTO playlists (name, dynamic_enabled, dynamic_spec, created, updated, sync_id)
             VALUES ('Jazz Radio', 1, 'radio:tag=jazz', 1, 1, NULL)",
            [],
        )
        .unwrap();

        let mut report = ApplyReport::default();
        let applied =
            apply_put_smart_playlist(&conn, "sync-b", &jazz_snapshot(), &mut report, None).unwrap();
        assert!(applied);

        let rows: Vec<Option<String>> = conn
            .prepare("SELECT sync_id FROM playlists WHERE name = 'Jazz Radio'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(rows, vec![Some("sync-b".to_string())]);

        // 2. Incoming larger sync_id does NOT replace smaller local sync_id.
        apply_put_smart_playlist(&conn, "sync-z", &jazz_snapshot(), &mut report, None).unwrap();
        let sync_id: String = conn
            .query_row(
                "SELECT sync_id FROM playlists WHERE name = 'Jazz Radio'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sync_id, "sync-b");

        // 3. Incoming smaller sync_id DOES replace larger local sync_id.
        apply_put_smart_playlist(&conn, "sync-a", &jazz_snapshot(), &mut report, None).unwrap();
        let sync_id: String = conn
            .query_row(
                "SELECT sync_id FROM playlists WHERE name = 'Jazz Radio'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sync_id, "sync-a");

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE name = 'Jazz Radio'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn resolve_pinned_local_keys_ignores_numeric_playlist_keys() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        // Even if a row somehow stored a numeric string as sync_id, ignore it.
        conn.execute(
            "INSERT INTO playlists (id, name, dynamic_enabled, created, updated, sync_id)
             VALUES (7, 'Legacy', 0, 1, 1, '7')",
            [],
        )
        .unwrap();

        assert!(resolve_pinned_local_keys(&conn, "playlist", "7")
            .unwrap()
            .is_empty());
        assert!(resolve_pinned_local_keys(&conn, "playlist", "")
            .unwrap()
            .is_empty());

        let report = apply_changes_on_conn(
            &conn,
            &[LocalChange::SetPinnedItem {
                kind: "playlist".into(),
                item_key: "7".into(),
                pinned: true,
            }],
        )
        .unwrap();
        assert_eq!(report.applied, 0);
        assert!(crate::pins::pinned_refs(&conn).unwrap().is_empty());
    }

    #[test]
    fn two_profile_pinned_album_order_converges_via_snapshot_and_follow_up_pin() {
        let (_dir_a, db_a) = test_db();
        let (_dir_b, db_b) = test_db();
        let conn_a = db_a.pool.get().unwrap();
        let conn_b = db_b.pool.get().unwrap();
        crate::sync::set_enabled(&conn_a, true).unwrap();

        // Non-alphabetical pin order on Profile A: Zeta -> Alpha -> Middle.
        // Because pin() prepends at position 0, final order is [Middle, Alpha, Zeta].
        crate::pins::pin(&conn_a, "album", "Zeta").unwrap();
        crate::pins::pin(&conn_a, "album", "Alpha").unwrap();
        crate::pins::pin(&conn_a, "album", "Middle").unwrap();

        let expected_a = vec![
            ("album".to_string(), "Middle".to_string()),
            ("album".to_string(), "Alpha".to_string()),
            ("album".to_string(), "Zeta".to_string()),
        ];
        assert_eq!(crate::pins::pinned_refs(&conn_a).unwrap(), expected_a);

        let drain_ops = |conn: &Connection| -> Vec<luminous_sync::SyncOp> {
            let rows = crate::sync::pending_ops(conn, 100).unwrap();
            if let Some((last_seq, _)) = rows.last() {
                crate::sync::clear_pending_through(conn, *last_seq).unwrap();
            }
            rows.into_iter().map(|(_, op)| op).collect()
        };

        let ops_a = drain_ops(&conn_a);
        assert!(
            ops_a
                .iter()
                .any(|op| matches!(&op.payload, luminous_sync::SyncPayload::SetPinnedOrder { order } if *order == expected_a)),
            "pinning albums must record SetPinnedOrder matching Profile A's display order"
        );

        let state_a = luminous_sync::merge(
            &luminous_sync::SyncedState::default(),
            &ops_a,
            crate::sync::BUILD,
        )
        .state;
        // Apply as a full snapshot (the BTreeMap path that previously reversed alphabetical order).
        let snap_outcome = luminous_sync::merge_snapshot(
            &luminous_sync::SyncedState::default(),
            &state_a,
            &ops_a[0].device_id,
        );
        apply_changes_on_conn(&conn_b, &snap_outcome.changes).unwrap();
        assert_eq!(crate::pins::pinned_refs(&conn_b).unwrap(), expected_a);

        // Pinning another album on Profile A after initial sync must move it to position 0 on Profile B.
        crate::pins::pin(&conn_a, "album", "Beta").unwrap();
        let expected_after = vec![
            ("album".to_string(), "Beta".to_string()),
            ("album".to_string(), "Middle".to_string()),
            ("album".to_string(), "Alpha".to_string()),
            ("album".to_string(), "Zeta".to_string()),
        ];
        assert_eq!(crate::pins::pinned_refs(&conn_a).unwrap(), expected_after);

        let ops_a2 = drain_ops(&conn_a);
        let outcome_2 = luminous_sync::merge(&state_a, &ops_a2, crate::sync::BUILD);
        apply_changes_on_conn(&conn_b, &outcome_2.changes).unwrap();
        assert_eq!(crate::pins::pinned_refs(&conn_b).unwrap(), expected_after);
    }

    #[tokio::test]
    async fn set_pinned_order_applies_after_set_pinned_item_even_across_batches() {
        let (_dir, db) = test_db();
        let changes = vec![
            LocalChange::SetPinnedOrder {
                order: vec![
                    ("album".into(), "Album B".into()),
                    ("album".into(), "Album A".into()),
                    ("album".into(), "Album C".into()),
                ],
            },
            LocalChange::SetPinnedItem {
                kind: "album".into(),
                item_key: "Album C".into(),
                pinned: true,
            },
            LocalChange::SetPinnedItem {
                kind: "album".into(),
                item_key: "Album B".into(),
                pinned: true,
            },
            LocalChange::SetPinnedItem {
                kind: "album".into(),
                item_key: "Album A".into(),
                pinned: true,
            },
        ];

        // batch_size = 1 forces SetPinnedOrder into a separate chunk before the SetPinnedItem ops.
        apply_changes_batched_with_size(&db, None, changes.clone(), 1)
            .await
            .unwrap();
        let expected = vec![
            ("album".to_string(), "Album B".to_string()),
            ("album".to_string(), "Album A".to_string()),
            ("album".to_string(), "Album C".to_string()),
        ];
        {
            let conn = db.pool.get().unwrap();
            assert_eq!(crate::pins::pinned_refs(&conn).unwrap(), expected);
        }

        // Direct single-connection apply must also defer SetPinnedOrder past SetPinnedItem.
        let (_dir2, db2) = test_db();
        let conn2 = db2.pool.get().unwrap();
        apply_changes_on_conn(&conn2, &changes).unwrap();
        assert_eq!(crate::pins::pinned_refs(&conn2).unwrap(), expected);
    }

    #[test]
    fn set_pinned_order_matches_album_keys_case_and_whitespace_insensitively() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::pins::pin(&conn, "album", "Golden Hour").unwrap();
        crate::pins::pin(&conn, "album", "OK Computer").unwrap();

        apply_changes_on_conn(
            &conn,
            &[LocalChange::SetPinnedOrder {
                order: vec![
                    ("album".into(), "  golden hour  ".into()),
                    ("album".into(), "ok computer".into()),
                ],
            }],
        )
        .unwrap();

        // Local ref_key spellings are preserved verbatim in the synced position order.
        assert_eq!(
            crate::pins::pinned_refs(&conn).unwrap(),
            vec![
                ("album".to_string(), "Golden Hour".to_string()),
                ("album".to_string(), "OK Computer".to_string()),
            ]
        );
    }

    #[test]
    fn apply_radio_station_routes_custom_to_songs_materializes_directory_and_prepends_position() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();

        let dir_uuid = "dir-groove-salad";
        let custom_uuid = format!(
            "{}my-stream",
            crate::radio_directory::CUSTOM_STATION_UUID_PREFIX
        );
        apply_changes_on_conn(
            &conn,
            &[
                LocalChange::SetRadioStation {
                    station_uuid: dir_uuid.to_string(),
                    station: Some(RadioStationSnapshot {
                        name: "SomaFM Groove Salad".to_string(),
                        stream_url: "https://ice1.somafm.com/groovesalad-128-mp3".to_string(),
                        homepage: Some("https://somafm.com/groovesalad/".to_string()),
                        favicon: None,
                        country: Some("US".to_string()),
                        tags: vec!["ambient".to_string(), "downtempo".to_string()],
                        custom_cover_hash: None,
                    }),
                },
                LocalChange::SetRadioStation {
                    station_uuid: custom_uuid.clone(),
                    station: Some(RadioStationSnapshot {
                        name: "My Custom Radio".to_string(),
                        stream_url: "https://example.com/stream.mp3".to_string(),
                        homepage: None,
                        favicon: None,
                        country: None,
                        tags: vec!["indie".to_string()],
                        custom_cover_hash: None,
                    }),
                },
            ],
        )
        .unwrap();

        // Directory station exists in both radio_directory and songs (materialized fallback).
        let dir_in_directory: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM radio_directory WHERE stationuuid = ?1)",
                params![dir_uuid],
                |r| r.get(0),
            )
            .unwrap();
        let dir_in_songs: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM songs WHERE path = ?1)",
                params![format!("radio://{dir_uuid}")],
                |r| r.get(0),
            )
            .unwrap();
        assert!(dir_in_directory);
        assert!(dir_in_songs);

        // Custom station lives in songs, not radio_directory.
        let custom_in_directory: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM radio_directory WHERE stationuuid = ?1)",
                params![custom_uuid],
                |r| r.get(0),
            )
            .unwrap();
        let custom_in_songs: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM songs WHERE path = ?1 AND source = ?2)",
                params![
                    format!("radio://{custom_uuid}"),
                    crate::models::SongSource::STREAM_ID
                ],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!custom_in_directory);
        assert!(custom_in_songs);

        // Newly applied stations are prepended to the front of radio_saved order.
        let saved: Vec<String> = conn
            .prepare("SELECT stationuuid FROM radio_saved ORDER BY position ASC")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(saved, vec![custom_uuid, dir_uuid.to_string()]);
    }

    #[test]
    fn initial_export_radio_stations_includes_custom_and_materialized_only_stations() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        crate::sync::set_enabled(&conn, true).unwrap();

        let custom = crate::radio_directory::add_custom_station(
            &conn,
            "Custom Export",
            "https://example.com/custom.mp3",
            "jazz",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO radio_directory (stationuuid, name, url_resolved, tags, updated_at)
             VALUES ('pruned-dir', 'SomaFM Groove Salad', 'https://ice1.somafm.com/groovesalad-128-mp3', 'ambient', 1000)",
            [],
        )
        .unwrap();
        crate::radio_directory::save_station(&conn, "pruned-dir").unwrap();
        // Simulate directory prune leaving only the materialized songs row behind.
        conn.execute(
            "DELETE FROM radio_directory WHERE stationuuid = 'pruned-dir'",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM sync_pending_ops", []).unwrap();

        let (count, has_more, skipped) = crate::sync::export::export_domain_batch(
            &conn,
            crate::sync::export::InitialExportDomain::RadioStations,
            0,
            10,
            &std::collections::HashSet::new(),
        )
        .unwrap();
        assert_eq!((count, has_more, skipped), (2, false, 0));

        let exported_uuids: Vec<String> = crate::sync::pending_ops(&conn, 10)
            .unwrap()
            .into_iter()
            .filter_map(|(_, op)| match op.payload {
                luminous_sync::SyncPayload::SetRadioStation {
                    station_uuid,
                    station: Some(snap),
                } if !snap.stream_url.is_empty() => Some(station_uuid),
                _ => None,
            })
            .collect();
        assert_eq!(
            exported_uuids,
            vec!["pruned-dir".to_string(), custom.stationuuid]
        );
    }

    #[test]
    fn a_smart_playlist_named_queue_is_kept() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let report = apply_changes_on_conn(
            &conn,
            &[LocalChange::PutSmartPlaylist {
                playlist_id: "spl-queue".into(),
                snapshot: SmartPlaylistSnapshot {
                    name: "Queue".into(),
                    rules_json: "genre:ambient".into(),
                    sort_by: None,
                    sort_dir: None,
                    limit: None,
                    custom_cover_hash: None,
                },
            }],
        )
        .unwrap();

        assert_eq!((report.applied, report.skipped), (1, 0));
        let dynamic: bool = conn
            .query_row(
                "SELECT dynamic_enabled FROM playlists WHERE sync_id = 'spl-queue'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(dynamic);
    }

    fn put_playlist(id: &str, name: &str) -> LocalChange {
        LocalChange::PutPlaylist {
            playlist_id: id.into(),
            snapshot: PlaylistSnapshot {
                name: name.into(),
                description: None,
                song_keys: Vec::new(),
                is_pinned: false,
                custom_cover_hash: None,
                spec: None,
                stations: None,
            },
        }
    }

    #[tokio::test]
    async fn a_chunk_that_cannot_commit_leaves_none_of_its_changes() {
        let (_dir, db) = test_db();
        db.pool
            .get()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER boom BEFORE INSERT ON playlists WHEN NEW.name = 'Boom'
                 BEGIN SELECT RAISE(ROLLBACK, 'boom'); END;",
            )
            .unwrap();

        let changes = vec![
            put_playlist("pl-good", "Good"),
            put_playlist("pl-boom", "Boom"),
        ];
        assert!(apply_changes_batched(&db, None, changes).await.is_err());

        let kept: i64 = db
            .pool
            .get()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE sync_id = 'pl-good'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 0);
    }

    #[tokio::test]
    async fn a_remotely_removed_onedrive_folder_retires_its_songs() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let song_id = insert_song(&conn, "onedrive://d/a", "Song A", None);
        conn.execute_batch(&format!(
            "INSERT INTO onedrive_sources (drive_id, item_id, name, path)
                 VALUES ('d', 'music', 'Music', '/Music');
             INSERT INTO onedrive_items (drive_id, item_id, parent_id, name, is_folder)
                 VALUES ('d', 'music', NULL, 'Music', 1);
             INSERT INTO onedrive_items (drive_id, item_id, parent_id, name, song_id)
                 VALUES ('d', 'a', 'music', 'a.flac', {song_id});"
        ))
        .unwrap();

        // Batched, so the removal runs inside the chunk's transaction.
        let report = apply_changes_batched(
            &db,
            None,
            vec![LocalChange::SetMusicSource {
                source_key: luminous_sync::onedrive_source_key("d", "music"),
                source: None,
            }],
        )
        .await
        .unwrap();

        assert_eq!((report.applied, report.skipped), (1, 0));
        assert!(report.emit_library_changed);
        let (unavailable, linked): (bool, i64) = conn
            .query_row(
                "SELECT unavailable,
                        (SELECT COUNT(*) FROM onedrive_items WHERE song_id IS NOT NULL)
                 FROM songs WHERE id = ?1",
                [song_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(unavailable);
        assert_eq!(linked, 0);
    }
}
