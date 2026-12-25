//! Local sync edge module (#2800, epic #2872).
//!
//! Hooks owning write modules (ratings, plays, skips, playlists, tags,
//! profiles, pins, EQ presets, radio stations, lyric offsets, dismissals, and
//! allowlisted settings) and records each local mutation as a [`SyncOp`] in
//! `sync_pending_ops` without blocking on the network.

pub mod apply;
pub mod export;
mod outbox;
mod pins;
mod playlist_sync;
pub mod preferences;
pub mod settings_allowlist;
pub mod setup;
pub mod sources;
mod themes;

use crate::models::library_song_where;
use crate::sync_key::{find_sync_key_collisions, SyncKeyCollision};
use anyhow::Result;
use luminous_sync::{station_key_id, DbVersion, LocalChange};
use rusqlite::{params, Connection, OptionalExtension};

pub use outbox::{
    clear_pending_through, device_id, is_enabled, is_onedrive_sync_enabled, is_paid_sync_enabled,
    observe_clock, pending_count, pending_ops, record, record_best_effort, set_enabled,
    set_onedrive_sync_enabled, set_paid_sync_enabled, should_record, SyncSuppressGuard,
};
pub(crate) use outbox::{delete_meta, get_meta, set_meta};
pub use pins::resolve_pinned_sync_key;
pub(crate) use pins::{record_pinned_order_best_effort, resolve_pinned_sync_order};
pub use playlist_sync::{
    build_playlist_snapshot, record_playlist_deleted, record_playlist_snapshot,
};
pub(crate) use playlist_sync::{
    build_smart_playlist_snapshot, delete_unapplied_playlist_songs, station_keys,
    upsert_unapplied_playlist_songs,
};
pub(crate) use themes::{apply_custom_theme_change, parse_custom_themes};

/// This build's database version, which decides the ops it may apply.
pub(crate) const BUILD: DbVersion = crate::db::CURRENT_SCHEMA_VERSION as DbVersion;

/// Resolves a song's `sync_key` if present and not in a `tag:` collision.
///
/// Unkeyed songs or colliding `tag:` keys return `None` so callers skip sync
/// recording without failing the local write.
pub fn resolve_song_sync_key(conn: &Connection, song_id: i64) -> Option<String> {
    let key: Option<String> = conn
        .query_row(
            "SELECT sync_key FROM songs WHERE id = ?1",
            params![song_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .flatten();
    let key = key.filter(|k| !k.is_empty())?;
    if key.starts_with("tag:") && is_colliding_tag_key(conn, &key) {
        log::warn!("Skipping sync recording for colliding sync_key {key} (song_id={song_id})");
        return None;
    }
    Some(key)
}

fn is_colliding_tag_key(conn: &Connection, key: &str) -> bool {
    let sql = format!(
        "SELECT COUNT(*) FROM songs s WHERE {} AND s.sync_key = ?1",
        library_song_where("s")
    );
    conn.query_row(&sql, params![key], |r| r.get::<_, i64>(0))
        .unwrap_or(0)
        > 1
}

/// Returns all active `tag:` `sync_key` collisions in the library.
pub fn collision_report(conn: &Connection) -> Result<Vec<SyncKeyCollision>> {
    Ok(find_sync_key_collisions(conn)?)
}

/// Converts Luminous's float rating (`-1.0` unrated, `0.5..=5.0` half-stars)
/// into the `Option<u8>` half-star scale (`1..=10`) used by [`LocalChange`].
pub fn rating_to_u8(rating: f32) -> Option<u8> {
    if rating < 0.0 {
        None
    } else {
        Some((rating * 2.0).round().clamp(1.0, 10.0) as u8)
    }
}

/// Converts a synced `Option<u8>` half-star rating (`1..=10`) back to
/// Luminous's float rating (`-1.0` or `0.5..=5.0`).
pub fn u8_to_rating(rating: Option<u8>) -> f32 {
    match rating {
        Some(v) => (f32::from(v.clamp(1, 10))) / 2.0,
        None => crate::stats::RATING_UNRATED,
    }
}

/// Mode tag recorded on [`luminous_sync::EqPresetSnapshot`] for user presets.
pub const EQ_PRESET_MODE: &str = "parametric";

/// Splits a comma-separated radio station tag string into trimmed non-empty tags.
pub fn parse_radio_tags(tags_csv: &str) -> Vec<String> {
    tags_csv
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Records per-field and tag-membership diffs for an artist profile update.
pub fn record_artist_profile_diff(
    conn: &Connection,
    prev: Option<&crate::models::ArtistProfile>,
    next: &crate::models::ArtistProfile,
) {
    if !should_record(conn) {
        return;
    }
    if prev.and_then(|p| p.bio.as_ref()) != next.bio.as_ref() {
        record_best_effort(
            conn,
            LocalChange::SetArtistProfileField {
                artist_key: next.artist_key.clone(),
                field: luminous_sync::ArtistProfileField::Bio,
                value: next.bio.clone(),
            },
        );
    }
    if prev.and_then(|p| p.country.as_ref()) != next.country.as_ref() {
        record_best_effort(
            conn,
            LocalChange::SetArtistProfileField {
                artist_key: next.artist_key.clone(),
                field: luminous_sync::ArtistProfileField::Country,
                value: next.country.clone(),
            },
        );
    }
    if prev.and_then(|p| p.musicbrainz_artist_id.as_ref()) != next.musicbrainz_artist_id.as_ref() {
        record_best_effort(
            conn,
            LocalChange::SetArtistProfileField {
                artist_key: next.artist_key.clone(),
                field: luminous_sync::ArtistProfileField::MusicBrainzId,
                value: next.musicbrainz_artist_id.clone(),
            },
        );
    }
    let prev_tags: std::collections::HashSet<&str> = prev
        .map(|p| p.tags.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let next_tags: std::collections::HashSet<&str> = next.tags.iter().map(String::as_str).collect();
    for added in next_tags.difference(&prev_tags) {
        record_best_effort(
            conn,
            LocalChange::SetArtistTag {
                artist_key: next.artist_key.clone(),
                tag: (*added).to_string(),
                present: true,
            },
        );
    }
    for removed in prev_tags.difference(&next_tags) {
        record_best_effort(
            conn,
            LocalChange::SetArtistTag {
                artist_key: next.artist_key.clone(),
                tag: (*removed).to_string(),
                present: false,
            },
        );
    }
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
pub(crate) fn resolve_song_ids_for_sync_key(conn: &Connection, sync_key: &str) -> Result<Vec<i64>> {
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

/// Persists an `app_state` setting and records the matching sync op if the key
/// is portable (`settings_allowlist::is_syncable_setting_key`) or `custom_themes`.
///
/// A write that leaves the effective value as it was records nothing: several
/// commands rewrite every key they own when one of them changes, and an
/// unchanged value must not outrank another PC's choice (#2979).
///
/// Writes for `custom_themes` are diffed against the prior array so each
/// added, updated, or removed theme is recorded as an independent
/// [`LocalChange::SetCustomTheme`].
pub fn persist_and_record_setting(conn: &Connection, key: &str, value: &str) -> Result<()> {
    let previous: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?;

    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;

    if key == "custom_themes" {
        themes::record_changes(conn, previous.as_deref(), value);
    } else if settings_allowlist::is_syncable_setting_key(key)
        && match previous.as_deref() {
            Some(old) => old != value,
            None => !crate::ui_preferences::is_default_setting(key, value),
        }
    {
        record_best_effort(
            conn,
            LocalChange::SetSetting {
                key: key.to_string(),
                value: serde_json::Value::String(value.to_string()),
            },
        );
    }

    Ok(())
}
#[cfg(test)]
mod tests {
    use super::outbox::META_HLC_WALL_MS;
    use super::*;
    use crate::db::Database;

    fn dismiss(conn: &Connection, key: &str) {
        let change = LocalChange::SetDismissal {
            dismissal_key: key.into(),
            dismissed: true,
        };
        record(conn, change).unwrap();
    }

    #[test]
    fn changes_recorded_at_once_never_share_a_clock() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::new(tmp.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        set_onedrive_sync_enabled(&conn, true).unwrap();
        // A saved clock ahead of this PC's leaves only the counter to advance,
        // so any two threads reading it together would stamp the same value.
        set_meta(&conn, META_HLC_WALL_MS, &(u64::MAX / 2).to_string()).unwrap();

        std::thread::scope(|scope| {
            for thread in 0..4 {
                let db = &db;
                scope.spawn(move || {
                    let conn = db.pool.get().unwrap();
                    for i in 0..50 {
                        dismiss(&conn, &format!("{thread}-{i}"));
                    }
                });
            }
        });

        let clocks: std::collections::HashSet<_> = pending_ops(&conn, 500)
            .unwrap()
            .into_iter()
            .map(|(_, op)| (op.hlc.wall_ms, op.hlc.counter))
            .collect();
        assert_eq!(clocks.len(), 200);
    }

    #[test]
    fn an_op_is_stamped_with_the_writer_floor_of_the_moment_it_was_recorded() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::new(tmp.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        set_onedrive_sync_enabled(&conn, true).unwrap();

        dismiss(&conn, "before");
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('min_writer_version', 200)",
            [],
        )
        .unwrap();
        dismiss(&conn, "after");

        let stamps: Vec<_> = pending_ops(&conn, 10)
            .unwrap()
            .into_iter()
            .map(|(_, op)| (op.min_writer_version, op.schema_version))
            .collect();
        assert_eq!(stamps, [(0, 1), (200, 2)]);
    }

    #[test]
    fn an_op_queued_before_ops_were_stamped_is_unrestricted() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::new(tmp.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            r#"INSERT INTO sync_pending_ops
                 (op_id, device_id, hlc_wall_ms, hlc_logical, schema_version, payload_json, created_at)
               VALUES ('op', 'dev', 5, 0, 1, '{"op":"delete_playlist","playlist_id":"p"}', 0)"#,
            [],
        )
        .unwrap();
        let (_, op) = pending_ops(&conn, 1).unwrap().remove(0);
        assert_eq!((op.min_writer_version, op.schema_version), (0, 1));
    }
}
