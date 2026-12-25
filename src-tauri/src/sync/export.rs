//! Resumable, batched initial library export for sync (#2800).
//!
//! When sync is turned on for an existing library, [`export_initial_state`]
//! walks each synced domain in small batches, checkpointing progress in
//! `sync_meta` so an interrupted upload resumes cleanly after a restart
//! without blocking playback or the UI.
//!
//! The export has two halves. Library data (ratings, plays, playlists, ...) is
//! queued before the first pull, since exporting plays after applying another
//! PC's plays would count them twice. Preferences (settings, loudness, pins)
//! are queued after it by [`super::preferences::publish_preferences`].

use super::{
    build_playlist_snapshot, get_meta, is_enabled, rating_to_u8, record, record_playlist_snapshot,
    set_meta, EQ_PRESET_MODE,
};
use crate::db::{run_blocking, Database};
use crate::models::library_song_where;
use crate::sync_key::{find_sync_key_collisions, SyncKeyCollision};
use anyhow::Result;
use luminous_sync::SyncedState;
use luminous_sync::{
    AlbumProfileField, ArtistProfileField, EqPresetSnapshot, LocalChange, SmartPlaylistSnapshot,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

const META_EXPORT_CHECKPOINT: &str = "initial_export_checkpoint";
const META_EXPORT_COMPLETED: &str = "initial_export_completed";
const META_STATION_LISTS_PUBLISHED: &str = "station_lists_published";
const META_CUSTOM_COVERS_PUBLISHED: &str = "custom_covers_published";
const META_ALBUM_ARTIST_CUSTOM_COVERS_PUBLISHED: &str = "album_artist_custom_covers_published";

/// Default number of records exported per SQLite batch.
pub const DEFAULT_BATCH_SIZE: usize = 250;

/// Domains exported during the initial sync upload, in deterministic order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitialExportDomain {
    SongStatsAndRatings,
    AlbumRatings,
    PlayHistory,
    Playlists,
    ArtistProfilesAndTags,
    AlbumProfiles,
    PinnedItems,
    EqPresets,
    RadioStations,
    MusicSources,
    LyricOffsets,
    Dismissals,
    Settings,
    LoudnessSettings,
}

impl InitialExportDomain {
    const ALL: &'static [Self] = &[
        Self::SongStatsAndRatings,
        Self::AlbumRatings,
        Self::PlayHistory,
        Self::Playlists,
        Self::ArtistProfilesAndTags,
        Self::AlbumProfiles,
        Self::PinnedItems,
        Self::EqPresets,
        Self::RadioStations,
        Self::MusicSources,
        Self::LyricOffsets,
        Self::Dismissals,
        Self::Settings,
        Self::LoudnessSettings,
    ];

    fn index(self) -> usize {
        Self::ALL.iter().position(|d| *d == self).unwrap_or(0)
    }

    fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ExportCheckpoint {
    domain: InitialExportDomain,
    offset: usize,
    processed: usize,
    skipped_collisions: usize,
}

impl Default for ExportCheckpoint {
    fn default() -> Self {
        Self {
            domain: InitialExportDomain::SongStatsAndRatings,
            offset: 0,
            processed: 0,
            skipped_collisions: 0,
        }
    }
}

/// Progress snapshot emitted after each exported batch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitialExportProgress {
    pub domain: InitialExportDomain,
    pub processed: usize,
    pub total: usize,
    pub skipped_collisions: usize,
    pub completed: bool,
}

/// Final summary returned when [`export_initial_state`] completes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitialExportSummary {
    pub exported_items: usize,
    pub skipped_collisions: usize,
    pub collisions: Vec<SyncKeyCollision>,
    pub already_completed: bool,
}

/// Returns `true` if the initial export has already finished for this library.
pub fn is_initial_export_completed(conn: &Connection) -> Result<bool> {
    Ok(get_meta(conn, META_EXPORT_COMPLETED)?.is_some_and(|v| v == "1"))
}

/// Resets the initial export checkpoint so a full re-export can run.
pub fn reset_initial_export(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_meta WHERE key IN (?1, ?2)",
        params![META_EXPORT_CHECKPOINT, META_EXPORT_COMPLETED],
    )?;
    Ok(())
}

/// The one-off republishing this install still owes other PCs. Capture it
/// before pulling remote changes, so that what another PC sends is never
/// republished as this PC's own, and publish it once they are all in.
pub struct PendingBackfills {
    station_lists: Vec<i64>,
    custom_covers: (Vec<i64>, Vec<String>),
    artist_album_covers: (Vec<String>, Vec<String>),
}

impl PendingBackfills {
    pub fn capture_before_pull(conn: &Connection) -> Result<Self> {
        Ok(Self {
            station_lists: unpublished_station_lists(conn)?,
            custom_covers: unpublished_custom_covers(conn)?,
            artist_album_covers: unpublished_artist_album_covers(conn)?,
        })
    }

    /// Publishes the preferences `remote` lacks and then what was captured.
    /// Each step stays due until it has run.
    pub fn publish_after_pull(&self, conn: &Connection, remote: &SyncedState) -> Result<()> {
        crate::sync::preferences::publish_preferences(conn, remote)?;
        publish_station_lists_once(conn, &self.station_lists)?;
        publish_custom_covers_once(conn, &self.custom_covers)?;
        publish_artist_album_covers_once(conn, &self.artist_album_covers)
    }
}

/// The station lists, and playlists holding stations, that this install still
/// has to republish; empty once it has. Read this before pulling remote changes,
/// so that a list another PC sends is never republished as this PC's own.
pub fn unpublished_station_lists(conn: &Connection) -> Result<Vec<i64>> {
    if !is_enabled(conn) || get_meta(conn, META_STATION_LISTS_PUBLISHED)?.is_some() {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT p.id FROM playlists p
         WHERE p.dynamic_enabled = 0
           AND (p.dynamic_spec LIKE 'radio:%'
                OR EXISTS(SELECT 1 FROM playlist_items pi
                          LEFT JOIN songs s ON s.id = pi.song_id
                          WHERE pi.playlist_id = p.id
                            AND COALESCE(s.path, pi.url) LIKE 'radio://%'))",
    )?;
    let ids = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// Records `held` once per install, because versions before station sync
/// published them without their stations. Call it after pulling: a list deleted
/// elsewhere is then already gone here. A copy those versions downgraded has
/// neither spec nor stations, so it is never in `held` and cannot replace the
/// original. Best effort: a list that fails to record is logged and waits for
/// its next edit.
pub fn publish_station_lists_once(conn: &Connection, held: &[i64]) -> Result<()> {
    if !is_enabled(conn) || get_meta(conn, META_STATION_LISTS_PUBLISHED)?.is_some() {
        return Ok(());
    }
    for &id in held {
        record_playlist_snapshot(conn, id);
    }
    set_meta(conn, META_STATION_LISTS_PUBLISHED, "1")?;
    Ok(())
}

/// Playlists and saved radio stations that currently have a custom cover and
/// have not yet been republished once after cover sync shipped (#2966).
pub fn unpublished_custom_covers(conn: &Connection) -> Result<(Vec<i64>, Vec<String>)> {
    if !is_enabled(conn) || get_meta(conn, META_CUSTOM_COVERS_PUBLISHED)?.is_some() {
        return Ok((Vec::new(), Vec::new()));
    }
    crate::custom_cover::synced_targets_with_covers(conn)
}

/// Republishes `held` playlists and stations once per install so custom covers
/// set before #2966 shipped are pushed to other PCs automatically.
pub fn publish_custom_covers_once(conn: &Connection, held: &(Vec<i64>, Vec<String>)) -> Result<()> {
    if !is_enabled(conn) || get_meta(conn, META_CUSTOM_COVERS_PUBLISHED)?.is_some() {
        return Ok(());
    }
    for &id in &held.0 {
        record_playlist_snapshot(conn, id);
    }
    for uuid in &held.1 {
        crate::custom_cover::record_target_change(
            conn,
            &crate::custom_cover::CoverTarget::RadioStation { uuid: uuid.clone() },
        );
    }
    set_meta(conn, META_CUSTOM_COVERS_PUBLISHED, "1")?;
    Ok(())
}

/// Artists and albums that currently have a custom cover and have not yet been
/// republished once after #3015 shipped.
pub fn unpublished_artist_album_covers(conn: &Connection) -> Result<(Vec<String>, Vec<String>)> {
    if !is_enabled(conn) || get_meta(conn, META_ALBUM_ARTIST_CUSTOM_COVERS_PUBLISHED)?.is_some() {
        return Ok((Vec::new(), Vec::new()));
    }
    crate::custom_cover::synced_artist_and_album_covers(conn)
}

/// Republishes `held` artists and albums once per install so custom covers set
/// before #3015 shipped (or before sync was enabled) are pushed to other PCs.
pub fn publish_artist_album_covers_once(
    conn: &Connection,
    held: &(Vec<String>, Vec<String>),
) -> Result<()> {
    if !is_enabled(conn) || get_meta(conn, META_ALBUM_ARTIST_CUSTOM_COVERS_PUBLISHED)?.is_some() {
        return Ok(());
    }
    for artist_key in &held.0 {
        crate::custom_cover::record_target_change(
            conn,
            &crate::custom_cover::CoverTarget::Artist {
                key: artist_key.clone(),
            },
        );
    }
    for album_key in &held.1 {
        crate::custom_cover::record_target_change(
            conn,
            &crate::custom_cover::CoverTarget::Album {
                album_key: album_key.clone(),
            },
        );
    }
    set_meta(conn, META_ALBUM_ARTIST_CUSTOM_COVERS_PUBLISHED, "1")?;
    Ok(())
}

/// Runs one batch of the resumable initial export on `conn`.
///
/// Returns `Ok(Some(progress))` while work remains (including the final
/// `completed: true` step), or `Ok(None)` if already completed or sync is off.
pub fn export_next_batch(
    conn: &Connection,
    batch_size: usize,
) -> Result<Option<InitialExportProgress>> {
    if !is_enabled(conn) || is_initial_export_completed(conn)? {
        return Ok(None);
    }

    super::preferences::mark_publication_due(conn)?;

    let batch_size = batch_size.max(1);
    let mut cp: ExportCheckpoint = match get_meta(conn, META_EXPORT_CHECKPOINT)? {
        Some(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        None => ExportCheckpoint::default(),
    };

    let colliding_keys: HashSet<String> = find_sync_key_collisions(conn)?
        .into_iter()
        .map(|c| c.sync_key)
        .collect();

    let total = estimate_total_items(conn)?;
    let (batch_items, has_more_in_domain, batch_collisions) =
        export_domain_batch(conn, cp.domain, cp.offset, batch_size, &colliding_keys)?;

    cp.processed += batch_items;
    cp.skipped_collisions += batch_collisions;

    if has_more_in_domain {
        cp.offset += batch_size;
    } else if let Some(next_domain) = cp.domain.next() {
        cp.domain = next_domain;
        cp.offset = 0;
    } else {
        set_meta(conn, META_EXPORT_COMPLETED, "1")?;
        conn.execute(
            "DELETE FROM sync_meta WHERE key = ?1",
            params![META_EXPORT_CHECKPOINT],
        )?;
        return Ok(Some(InitialExportProgress {
            domain: cp.domain,
            processed: cp.processed,
            total: total.max(cp.processed),
            skipped_collisions: cp.skipped_collisions,
            completed: true,
        }));
    }

    set_meta(conn, META_EXPORT_CHECKPOINT, &serde_json::to_string(&cp)?)?;
    Ok(Some(InitialExportProgress {
        domain: cp.domain,
        processed: cp.processed,
        total: total.max(cp.processed),
        skipped_collisions: cp.skipped_collisions,
        completed: false,
    }))
}

/// Exports all existing synced domains in batches on background DB tasks,
/// yielding between batches so playback and UI remain responsive.
pub async fn export_initial_state<F>(
    db: Arc<Database>,
    batch_size: usize,
    mut on_progress: F,
) -> Result<InitialExportSummary>
where
    F: FnMut(InitialExportProgress) + Send,
{
    let already_done = run_blocking(&db, is_initial_export_completed)
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
    if already_done {
        let collisions = run_blocking(&db, |conn| Ok(find_sync_key_collisions(conn)?))
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        return Ok(InitialExportSummary {
            exported_items: 0,
            skipped_collisions: collisions.len(),
            collisions,
            already_completed: true,
        });
    }

    let mut last_progress: Option<InitialExportProgress> = None;
    loop {
        let step = run_blocking(&db, move |conn| export_next_batch(conn, batch_size))
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        match step {
            Some(progress) => {
                let done = progress.completed;
                on_progress(progress.clone());
                last_progress = Some(progress);
                if done {
                    break;
                }
                tokio::task::yield_now().await;
            }
            None => break,
        }
    }

    let collisions = run_blocking(&db, |conn| Ok(find_sync_key_collisions(conn)?))
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(InitialExportSummary {
        exported_items: last_progress.as_ref().map_or(0, |p| p.processed),
        skipped_collisions: last_progress.as_ref().map_or(0, |p| p.skipped_collisions),
        collisions,
        already_completed: false,
    })
}

fn estimate_total_items(conn: &Connection) -> Result<usize> {
    let song_where = library_song_where("s");
    let songs: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM songs s WHERE {song_where} AND s.sync_key IS NOT NULL"),
        [],
        |r| r.get(0),
    )?;
    let playlists: i64 = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM playlists WHERE {}",
            crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
        ),
        [],
        |r| r.get(0),
    )?;
    let artists: i64 = conn.query_row("SELECT COUNT(*) FROM artist_profiles", [], |r| r.get(0))?;
    let albums: i64 = conn.query_row("SELECT COUNT(*) FROM album_profiles", [], |r| r.get(0))?;
    let eq: i64 = conn.query_row("SELECT COUNT(*) FROM eq_user_presets", [], |r| r.get(0))?;
    let radio: i64 = conn.query_row("SELECT COUNT(*) FROM radio_saved", [], |r| r.get(0))?;
    Ok((songs + playlists + artists + albums + eq + radio).max(0) as usize)
}

pub(crate) fn export_domain_batch(
    conn: &Connection,
    domain: InitialExportDomain,
    offset: usize,
    limit: usize,
    colliding_keys: &HashSet<String>,
) -> Result<(usize, bool, usize)> {
    let fetch_limit = (limit + 1) as i64;
    let offset_i64 = offset as i64;

    match domain {
        InitialExportDomain::SongStatsAndRatings => {
            let sql = format!(
                "SELECT s.sync_key, s.rating, s.playcount, s.skipcount, s.lastplayed,
                        EXISTS(
                            SELECT 1 FROM stats_exclusions se
                            WHERE se.entity_type = 'song' AND se.entity_key = CAST(s.id AS TEXT)
                        )
                 FROM songs s
                 WHERE {} AND s.sync_key IS NOT NULL AND s.sync_key != ''
                 ORDER BY s.id ASC
                 LIMIT ?1 OFFSET ?2",
                library_song_where("s")
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows: Vec<(String, f32, i64, i64, Option<i64>, i64)> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            let mut skipped = 0;
            for (sync_key, rating, playcount, skipcount, lastplayed, excluded) in
                rows.into_iter().take(limit)
            {
                count += 1;
                if colliding_keys.contains(&sync_key) {
                    skipped += 1;
                    continue;
                }
                if rating >= 0.0 {
                    record(
                        conn,
                        LocalChange::SetSongRating {
                            sync_key: sync_key.clone(),
                            rating: rating_to_u8(rating),
                        },
                    )?;
                }
                if playcount > 0 {
                    record(
                        conn,
                        LocalChange::AddPlays {
                            sync_key: sync_key.clone(),
                            delta: playcount as u64,
                        },
                    )?;
                }
                if skipcount > 0 {
                    record(
                        conn,
                        LocalChange::AddSkips {
                            sync_key: sync_key.clone(),
                            delta: skipcount as u64,
                        },
                    )?;
                }
                if let Some(lp) = lastplayed.filter(|v| *v > 0) {
                    record(
                        conn,
                        LocalChange::SetLastPlayed {
                            sync_key: sync_key.clone(),
                            played_at_ms: (lp as u64).saturating_mul(1000),
                        },
                    )?;
                }
                if excluded != 0 {
                    record(
                        conn,
                        LocalChange::SetStatsExclusion {
                            sync_key,
                            excluded: true,
                        },
                    )?;
                }
            }
            Ok((count, has_more, skipped))
        }
        InitialExportDomain::AlbumRatings => {
            let mut stmt = conn.prepare(
                "SELECT album_key, rating FROM album_ratings
                 WHERE rating >= 0
                 ORDER BY album_key ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<(String, f32)> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            for (album_key, rating) in rows.into_iter().take(limit) {
                count += 1;
                record(
                    conn,
                    LocalChange::SetAlbumRating {
                        album_key,
                        rating: rating_to_u8(rating),
                    },
                )?;
            }
            Ok((count, has_more, 0))
        }
        InitialExportDomain::PlayHistory => {
            let mut stmt = conn.prepare(
                "SELECT s.sync_key, ph.played_at, ph.duration_secs
                 FROM play_history ph
                 JOIN songs s ON s.id = ph.song_id
                 WHERE s.sync_key IS NOT NULL AND s.sync_key != ''
                 ORDER BY ph.id ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<(String, i64, Option<i64>)> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            let mut skipped = 0;
            for (sync_key, played_at, duration_secs) in rows.into_iter().take(limit) {
                count += 1;
                if colliding_keys.contains(&sync_key) {
                    skipped += 1;
                    continue;
                }
                record(
                    conn,
                    LocalChange::AddPlayHistory {
                        sync_key,
                        played_at_ms: (played_at.max(0) as u64).saturating_mul(1000),
                        duration_played_ms: duration_secs
                            .filter(|d| *d > 0)
                            .map(|d| (d as u64).saturating_mul(1000)),
                    },
                )?;
            }
            Ok((count, has_more, skipped))
        }
        InitialExportDomain::Playlists => {
            struct PlaylistRow {
                id: i64,
                sync_id: Option<String>,
                name: String,
                dynamic_enabled: bool,
                dynamic_spec: Option<String>,
                is_system: bool,
            }
            let mut stmt = conn.prepare(&format!(
                "SELECT id, sync_id, name, dynamic_enabled, dynamic_spec, COALESCE(is_system, 0)
                 FROM playlists
                 WHERE {}
                 ORDER BY id ASC
                 LIMIT ?1 OFFSET ?2",
                crate::models::SYNCABLE_PLAYLIST_WHERE_SQL
            ))?;
            let rows: Vec<PlaylistRow> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok(PlaylistRow {
                        id: r.get(0)?,
                        sync_id: r.get(1)?,
                        name: r.get(2)?,
                        dynamic_enabled: r.get(3)?,
                        dynamic_spec: r.get(4)?,
                        is_system: r.get(5)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            for PlaylistRow {
                id,
                sync_id,
                name,
                dynamic_enabled,
                dynamic_spec,
                is_system,
            } in rows.into_iter().take(limit)
            {
                count += 1;
                if !crate::models::Playlist::is_syncable_row(&name, dynamic_enabled, is_system) {
                    continue;
                }
                let Some(playlist_id) = sync_id.filter(|s| !s.is_empty()) else {
                    continue;
                };
                if dynamic_enabled {
                    if let Some(rules_json) = dynamic_spec {
                        let rules_json = crate::sync::portable_smart_rules(conn, &rules_json);
                        let custom_cover_hash = crate::custom_cover::current(
                            conn,
                            &crate::custom_cover::CoverTarget::Playlist { id },
                        )?;
                        record(
                            conn,
                            LocalChange::PutSmartPlaylist {
                                playlist_id,
                                snapshot: SmartPlaylistSnapshot {
                                    name,
                                    rules_json,
                                    sort_by: None,
                                    sort_dir: None,
                                    limit: None,
                                    custom_cover_hash,
                                },
                            },
                        )?;
                    }
                } else {
                    let snapshot = build_playlist_snapshot(conn, id, name, Some(colliding_keys))?;
                    record(
                        conn,
                        LocalChange::PutPlaylist {
                            playlist_id,
                            snapshot,
                        },
                    )?;
                }
            }
            Ok((count, has_more, 0))
        }
        InitialExportDomain::ArtistProfilesAndTags => {
            struct ArtistRow {
                artist_key: String,
                bio: Option<String>,
                country: Option<String>,
                mbid: Option<String>,
                tags_json: String,
            }
            let mut stmt = conn.prepare(
                "SELECT artist_key, bio, country, musicbrainz_artist_id, tags
                 FROM artist_profiles
                 ORDER BY artist_key ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<ArtistRow> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok(ArtistRow {
                        artist_key: r.get(0)?,
                        bio: r.get(1)?,
                        country: r.get(2)?,
                        mbid: r.get(3)?,
                        tags_json: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            for ArtistRow {
                artist_key,
                bio,
                country,
                mbid,
                tags_json,
            } in rows.into_iter().take(limit)
            {
                count += 1;
                if let Some(v) = bio.filter(|s| !s.is_empty()) {
                    record(
                        conn,
                        LocalChange::SetArtistProfileField {
                            artist_key: artist_key.clone(),
                            field: ArtistProfileField::Bio,
                            value: Some(v),
                        },
                    )?;
                }
                if let Some(v) = country.filter(|s| !s.is_empty()) {
                    record(
                        conn,
                        LocalChange::SetArtistProfileField {
                            artist_key: artist_key.clone(),
                            field: ArtistProfileField::Country,
                            value: Some(v),
                        },
                    )?;
                }
                if let Some(v) = mbid.filter(|s| !s.is_empty()) {
                    record(
                        conn,
                        LocalChange::SetArtistProfileField {
                            artist_key: artist_key.clone(),
                            field: ArtistProfileField::MusicBrainzId,
                            value: Some(v),
                        },
                    )?;
                }
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                for tag in tags {
                    record(
                        conn,
                        LocalChange::SetArtistTag {
                            artist_key: artist_key.clone(),
                            tag,
                            present: true,
                        },
                    )?;
                }
            }
            Ok((count, has_more, 0))
        }
        InitialExportDomain::AlbumProfiles => {
            let mut stmt = conn.prepare(
                "SELECT album_key, description
                 FROM album_profiles
                 ORDER BY album_key ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<(String, Option<String>)> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            for (album_key, description) in rows.into_iter().take(limit) {
                count += 1;
                if let Some(v) = description.filter(|s| !s.is_empty()) {
                    record(
                        conn,
                        LocalChange::SetAlbumProfileField {
                            album_key,
                            field: AlbumProfileField::Notes,
                            value: Some(v),
                        },
                    )?;
                }
            }
            Ok((count, has_more, 0))
        }
        InitialExportDomain::EqPresets => {
            let mut stmt = conn.prepare(
                "SELECT sync_id, name, bands, preamp
                 FROM eq_user_presets
                 ORDER BY id ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<(Option<String>, String, String, f64)> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            for (sync_id, name, bands_json, preamp) in rows.into_iter().take(limit) {
                count += 1;
                let Some(preset_id) = sync_id.filter(|s| !s.is_empty()) else {
                    continue;
                };
                record(
                    conn,
                    LocalChange::SetEqPreset {
                        preset_id,
                        preset: Some(EqPresetSnapshot {
                            name,
                            mode: EQ_PRESET_MODE.to_string(),
                            bands_json,
                            preamp_db: preamp as f32,
                        }),
                    },
                )?;
            }
            Ok((count, has_more, 0))
        }
        InitialExportDomain::RadioStations => {
            let mut stmt = conn.prepare(
                "SELECT stationuuid FROM radio_saved ORDER BY position ASC LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<String> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            for station_uuid in rows.into_iter().take(limit) {
                count += 1;
                let Some(station) = crate::radio_directory::station_snapshot(conn, &station_uuid)?
                else {
                    continue;
                };
                record(
                    conn,
                    LocalChange::SetRadioStation {
                        station_uuid,
                        station: Some(station),
                    },
                )?;
            }
            Ok((count, has_more, 0))
        }
        InitialExportDomain::MusicSources => {
            let changes = super::sources::collect_all_music_sources(conn)?;
            let count = changes.len();
            for change in changes {
                record(conn, change)?;
            }
            Ok((count, false, 0))
        }
        InitialExportDomain::LyricOffsets => {
            let mut stmt = conn.prepare(
                "SELECT s.sync_key, lo.offset_ms
                 FROM song_lyrics_offsets lo
                 JOIN songs s ON s.id = lo.song_id
                 WHERE lo.offset_ms != 0
                   AND s.sync_key IS NOT NULL AND s.sync_key != ''
                 ORDER BY lo.song_id ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<(String, i64)> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            let mut count = 0;
            let mut skipped = 0;
            for (sync_key, offset_ms) in rows.into_iter().take(limit) {
                count += 1;
                if colliding_keys.contains(&sync_key) {
                    skipped += 1;
                    continue;
                }
                record(
                    conn,
                    LocalChange::SetLyricOffset {
                        sync_key,
                        offset_ms,
                    },
                )?;
            }
            Ok((count, has_more, skipped))
        }
        InitialExportDomain::Dismissals => {
            let mut count = 0;
            let mut stmt = conn.prepare(
                "SELECT 'discover:' || artist_key FROM discover_feedback WHERE kind = 'not_interested'
                 UNION ALL
                 SELECT 'fresh:' || release_group_mbid FROM fresh_releases_dismissed
                 ORDER BY 1 ASC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let rows: Vec<String> = stmt
                .query_map(params![fetch_limit, offset_i64], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let has_more = rows.len() > limit;
            for dismissal_key in rows.into_iter().take(limit) {
                count += 1;
                record(
                    conn,
                    LocalChange::SetDismissal {
                        dismissal_key,
                        dismissed: true,
                    },
                )?;
            }
            Ok((count, has_more, 0))
        }
        // Queued by `publish_preferences` once the first pull is in. The variants
        // remain so that a checkpoint saved by an older version still parses.
        InitialExportDomain::PinnedItems
        | InitialExportDomain::Settings
        | InitialExportDomain::LoudnessSettings => Ok((0, false, 0)),
    }
}
