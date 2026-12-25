//! Local sync edge module (#2800, epic #2872).
//!
//! Hooks owning write modules (ratings, plays, skips, playlists, tags,
//! profiles, pins, EQ presets, radio stations, lyric offsets, dismissals, and
//! allowlisted settings) and records each local mutation as a [`SyncOp`] in
//! `sync_pending_ops` without blocking on the network.

pub mod apply;
pub mod export;
pub mod preferences;
pub mod settings_allowlist;
pub mod setup;
pub mod sources;

use crate::models::library_song_where;
use crate::sync_key::{find_sync_key_collisions, SyncKeyCollision};
use anyhow::Result;
use luminous_sync::{
    station_key, DbVersion, DeviceId, Hlc, HlcClock, LocalChange, OpId, SyncOp, SyncPayload,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::cell::Cell;
use std::marker::PhantomData;
use std::time::{SystemTime, UNIX_EPOCH};

/// This build's database version, which decides the ops it may apply.
pub(crate) const BUILD: DbVersion = crate::db::CURRENT_SCHEMA_VERSION as DbVersion;

const META_SYNC_ENABLED: &str = "sync_enabled";
const META_PAID_SYNC_ENABLED: &str = "paid_sync_enabled";
const META_ONEDRIVE_SYNC_ENABLED: &str = "onedrive_sync_enabled";
const META_DEVICE_ID: &str = "device_id";
const META_HLC_WALL_MS: &str = "hlc_last_wall_ms";
const META_HLC_LOGICAL: &str = "hlc_last_logical";

thread_local! {
    static SUPPRESS_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// RAII guard that suppresses local sync op recording on the current thread
/// while applying remote ops (#2801) or running internal migrations/reconciles.
///
/// Not `Send`: the depth it raises belongs to one thread, so holding it across
/// an `.await` would lower another thread's (#3267).
pub struct SyncSuppressGuard(PhantomData<*const ()>);

// Stops compiling if the guard ever becomes `Send`, which would leave two
// candidates for `check`.
const _: fn() = || {
    trait NotSend<A> {
        fn check() {}
    }
    impl<T: ?Sized> NotSend<()> for T {}
    impl<T: ?Sized + Send> NotSend<u8> for T {}
    let _ = <SyncSuppressGuard as NotSend<_>>::check;
};

impl SyncSuppressGuard {
    /// Suppresses sync recording on the current thread until dropped.
    pub fn enter() -> Self {
        SUPPRESS_DEPTH.with(|d| d.set(d.get().saturating_add(1)));
        Self(PhantomData)
    }

    /// Returns `true` if sync recording is currently suppressed on this thread.
    pub fn is_suppressed() -> bool {
        SUPPRESS_DEPTH.with(|d| d.get() > 0)
    }
}

impl Drop for SyncSuppressGuard {
    fn drop(&mut self) {
        SUPPRESS_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

/// Returns `true` if library sync is currently enabled in `sync_meta`.
pub fn is_enabled(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM sync_meta WHERE key = ?1",
        params![META_SYNC_ENABLED],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .is_some_and(|v| v == "1")
}

/// Enables or disables library sync in `sync_meta`.
pub fn set_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    let val = if enabled { "1" } else { "0" };
    conn.execute(
        "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![META_SYNC_ENABLED, val],
    )?;
    Ok(())
}

/// Returns `true` if paid live sync is currently active on this PC.
pub fn is_paid_sync_enabled(conn: &Connection) -> bool {
    get_meta(conn, META_PAID_SYNC_ENABLED)
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

/// Enables or disables paid live sync. Turning paid sync on automatically
/// disables OneDrive sync so the two never run together (#2825).
pub fn set_paid_sync_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    set_meta(
        conn,
        META_PAID_SYNC_ENABLED,
        if enabled { "1" } else { "0" },
    )?;
    if enabled {
        set_meta(conn, META_ONEDRIVE_SYNC_ENABLED, "0")?;
    }
    let od = is_onedrive_sync_enabled(conn);
    set_enabled(conn, enabled || od)?;
    Ok(())
}

/// Returns `true` if OneDrive library sync is currently enabled.
pub fn is_onedrive_sync_enabled(conn: &Connection) -> bool {
    get_meta(conn, META_ONEDRIVE_SYNC_ENABLED)
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

/// Enables or disables OneDrive library sync, keeping `sync_enabled` active
/// when either OneDrive sync or paid sync is enabled (#2825).
pub fn set_onedrive_sync_enabled(conn: &Connection, enabled: bool) -> Result<()> {
    set_meta(
        conn,
        META_ONEDRIVE_SYNC_ENABLED,
        if enabled { "1" } else { "0" },
    )?;
    if enabled {
        set_meta(conn, META_PAID_SYNC_ENABLED, "0")?;
    }
    let paid = is_paid_sync_enabled(conn);
    set_enabled(conn, enabled || paid)?;
    Ok(())
}

/// Returns this installation's persistent [`DeviceId`], generating and saving
/// one on first access.
pub fn device_id(conn: &Connection) -> Result<DeviceId> {
    if let Some(existing) = get_meta(conn, META_DEVICE_ID)? {
        if !existing.is_empty() {
            return Ok(DeviceId::new(existing));
        }
    }
    let generated = DeviceId::generate();
    set_meta(conn, META_DEVICE_ID, generated.as_str())?;
    Ok(generated)
}

/// The persistent clock, as last saved in `sync_meta`.
fn saved_clock(conn: &Connection) -> Result<HlcClock> {
    let dev = device_id(conn)?;
    let last_wall = get_meta(conn, META_HLC_WALL_MS)?
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let last_logical = get_meta(conn, META_HLC_LOGICAL)?
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let last =
        (last_wall > 0 || last_logical > 0).then(|| Hlc::new(last_wall, last_logical, dev.clone()));
    Ok(HlcClock::new(dev, last.as_ref()))
}

fn save_clock(conn: &Connection, hlc: &Hlc) -> Result<()> {
    set_meta(conn, META_HLC_WALL_MS, &hlc.wall_ms.to_string())?;
    set_meta(conn, META_HLC_LOGICAL, &hlc.counter.to_string())
}

/// Advances the persistent HLC clock for a local event and saves it. Call inside
/// [`with_clock_locked`], or two threads could be handed the same clock.
fn next_hlc(conn: &Connection) -> Result<Hlc> {
    let next = saved_clock(conn)?.tick();
    save_clock(conn, &next)?;
    Ok(next)
}

/// Returns `true` if sync is enabled and not suppressed on this thread.
pub fn should_record(conn: &Connection) -> bool {
    !SyncSuppressGuard::is_suppressed() && is_enabled(conn)
}

/// Records a [`LocalChange`] as a pending [`SyncOp`] in `sync_pending_ops`
/// when sync is enabled and not suppressed.
pub fn record(conn: &Connection, change: LocalChange) -> Result<()> {
    if !should_record(conn) {
        return Ok(());
    }
    let Some(payload) = SyncPayload::from_local_change(&change) else {
        return Ok(());
    };
    with_clock_locked(conn, || store_pending_op(conn, payload))
}

/// Moves the saved clock past `seen`, the newest clock merged from other
/// devices, so a change recorded from now on wins over it even when this PC's
/// clock runs behind (#3142).
pub fn observe_clock(conn: &Connection, seen: &Hlc) -> Result<()> {
    with_clock_locked(conn, || save_clock(conn, &saved_clock(conn)?.observe(seen)))
}

/// Runs `f` holding the database's write lock, so no other thread reads or moves
/// the saved clock meanwhile (#3142). A savepoint, because the caller may be in
/// a transaction.
fn with_clock_locked<T>(conn: &Connection, f: impl FnOnce() -> Result<T>) -> Result<T> {
    conn.execute_batch("SAVEPOINT sync_clock")?;
    // The update writes nothing, but takes the write lock before `f` reads.
    let result = conn
        .execute("UPDATE sync_meta SET value = value WHERE 0", [])
        .map_err(Into::into)
        .and_then(|_| f());
    if result.is_err() {
        conn.execute_batch("ROLLBACK TO sync_clock")?;
    }
    conn.execute_batch("RELEASE sync_clock")?;
    result
}

/// Stamps `payload` and adds it to `sync_pending_ops`.
fn store_pending_op(conn: &Connection, payload: SyncPayload) -> Result<()> {
    let hlc = next_hlc(conn)?;
    let op = SyncOp::new(OpId::generate(), hlc.device_id.clone(), hlc, payload)
        .with_min_writer_version(crate::db::min_writer_version(conn)?.max(0) as DbVersion);
    let payload_json = serde_json::to_string(&op.payload)?;
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    conn.execute(
        "INSERT INTO sync_pending_ops
             (op_id, device_id, hlc_wall_ms, hlc_logical, schema_version, min_writer_version,
              payload_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            op.op_id.as_str(),
            op.device_id.as_str(),
            op.hlc.wall_ms as i64,
            i64::from(op.hlc.counter),
            i64::from(op.schema_version),
            i64::from(op.min_writer_version),
            payload_json,
            now_secs,
        ],
    )?;
    Ok(())
}

/// Best-effort wrapper around [`record`] that logs failures instead of failing
/// the caller's local database write.
pub fn record_best_effort(conn: &Connection, change: LocalChange) {
    if let Err(e) = record(conn, change) {
        log::warn!("sync::record failed (local write preserved): {e}");
    }
}

/// Parses a JSON-encoded `custom_themes` array from `app_state`, returning an
/// empty vector if the JSON is empty or malformed.
pub(crate) fn parse_custom_themes(raw: &str) -> Vec<luminous_sync::ThemeSnapshot> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<luminous_sync::ThemeSnapshot>>(raw).unwrap_or_else(|e| {
        log::warn!("Failed to parse custom_themes JSON for sync: {e}");
        Vec::new()
    })
}

/// Upserts or removes a single custom theme by ID in `app_state['custom_themes']`,
/// preserving all other custom themes on this machine.
pub(crate) fn apply_custom_theme_change(
    conn: &Connection,
    theme_id: &str,
    theme: Option<&luminous_sync::ThemeSnapshot>,
) -> Result<()> {
    let existing_raw: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'custom_themes'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let mut themes = existing_raw
        .as_deref()
        .map(parse_custom_themes)
        .unwrap_or_default();
    match theme {
        Some(snap) => {
            if let Some(slot) = themes.iter_mut().find(|t| t.id == theme_id) {
                *slot = snap.clone();
            } else {
                themes.push(snap.clone());
            }
        }
        None => {
            themes.retain(|t| t.id != theme_id);
        }
    }
    let encoded = serde_json::to_string(&themes)?;
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('custom_themes', ?1)",
        params![encoded],
    )?;
    Ok(())
}

/// Returns the current pinned Home items in display order, mapped to portable
/// `(kind, item_key)` sync pairs (skipping items without a portable sync key).
pub(crate) fn resolve_pinned_sync_order(conn: &Connection) -> Result<Vec<(String, String)>> {
    Ok(crate::pins::pinned_refs(conn)?
        .into_iter()
        .filter_map(|(kind, ref_key)| {
            resolve_pinned_sync_key(conn, &kind, &ref_key).map(|item_key| (kind, item_key))
        })
        .collect())
}

/// Records the current portable pin order as a `SetPinnedOrder` op.
///
/// No-op when no pins have a portable sync key; logs and swallows errors so
/// local pin writes never fail due to sync bookkeeping.
pub(crate) fn record_pinned_order_best_effort(conn: &Connection) {
    match resolve_pinned_sync_order(conn) {
        Ok(order) if !order.is_empty() => {
            record_best_effort(conn, LocalChange::SetPinnedOrder { order });
        }
        Ok(_) => {}
        Err(e) => log::warn!("sync failed to resolve pinned order: {e}"),
    }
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
        let old_map: std::collections::BTreeMap<String, luminous_sync::ThemeSnapshot> = previous
            .as_deref()
            .map(parse_custom_themes)
            .unwrap_or_default()
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        let new_map: std::collections::BTreeMap<String, luminous_sync::ThemeSnapshot> =
            parse_custom_themes(value)
                .into_iter()
                .map(|t| (t.id.clone(), t))
                .collect();

        for (id, new_theme) in &new_map {
            if old_map.get(id) != Some(new_theme) {
                record_best_effort(
                    conn,
                    LocalChange::SetCustomTheme {
                        theme_id: id.clone(),
                        theme: Some(new_theme.clone()),
                    },
                );
            }
        }
        for id in old_map.keys() {
            if !new_map.contains_key(id) {
                record_best_effort(
                    conn,
                    LocalChange::SetCustomTheme {
                        theme_id: id.clone(),
                        theme: None,
                    },
                );
            }
        }
    } else if settings_allowlist::is_syncable_setting_key(key)
        && match previous.as_deref() {
            Some(old) => old != value,
            None => !crate::commands::settings::is_default_setting(key, value),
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

/// Maps a local `pinned_items.ref_key` to a portable sync key for `item_type`.
///
/// Playlists use their `playlists.sync_id` UUID (never the local integer `id`);
/// songs use `resolve_song_sync_key`. Returns `None` when the target lacks a
/// portable key so callers skip sync recording instead of leaking a local ID.
pub fn resolve_pinned_sync_key(
    conn: &Connection,
    item_type: &str,
    ref_key: &str,
) -> Option<String> {
    match item_type {
        "playlist" => {
            let playlist_id: i64 = ref_key.parse().ok()?;
            conn.query_row(
                "SELECT sync_id FROM playlists WHERE id = ?1",
                params![playlist_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
            .filter(|id| !id.is_empty())
        }
        "song" => {
            let song_id: i64 = ref_key.parse().ok()?;
            resolve_song_sync_key(conn, song_id)
        }
        _ => Some(ref_key.to_string()),
    }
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

/// Returns the number of queued local operations in `sync_pending_ops`.
pub fn pending_count(conn: &Connection) -> Result<usize> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM sync_pending_ops", [], |r| r.get(0))?;
    Ok(count.max(0) as usize)
}

/// Reads up to `limit` queued operations from `sync_pending_ops` in FIFO
/// (`seq ASC`) order, returning `(seq, SyncOp)` pairs.
pub fn pending_ops(conn: &Connection, limit: usize) -> Result<Vec<(i64, SyncOp)>> {
    let mut stmt = conn.prepare(
        "SELECT seq, op_id, device_id, hlc_wall_ms, hlc_logical, min_writer_version, payload_json
         FROM sync_pending_ops
         ORDER BY seq ASC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        let seq: i64 = r.get(0)?;
        let op_id: String = r.get(1)?;
        let device_id: String = r.get(2)?;
        let hlc_wall_ms: i64 = r.get(3)?;
        let hlc_logical: i64 = r.get(4)?;
        let min_writer_version: i64 = r.get(5)?;
        let payload_json: String = r.get(6)?;
        Ok((
            seq,
            op_id,
            device_id,
            hlc_wall_ms,
            hlc_logical,
            min_writer_version,
            payload_json,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let (seq, op_id, device_id, wall_ms, logical, min_writer_version, payload_json) = row?;
        let payload: SyncPayload = serde_json::from_str(&payload_json)?;
        let op = SyncOp::new(
            OpId::new(op_id),
            DeviceId::new(device_id.clone()),
            Hlc::new(
                wall_ms.max(0) as u64,
                logical.max(0) as u16,
                DeviceId::new(device_id),
            ),
            payload,
        )
        .with_min_writer_version(min_writer_version.max(0) as DbVersion);
        out.push((seq, op));
    }
    Ok(out)
}

/// Removes queued operations up to and including `up_to_seq` after they have
/// been pushed to the remote sync service.
pub fn clear_pending_through(conn: &Connection, up_to_seq: i64) -> Result<usize> {
    let deleted = conn.execute(
        "DELETE FROM sync_pending_ops WHERE seq <= ?1",
        params![up_to_seq],
    )?;
    Ok(deleted)
}

pub(crate) fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?)
}

pub(crate) fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO sync_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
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

/// One item of a playlist, as sync identifies it.
struct PlaylistEntry {
    sync_key: Option<String>,
    station_id: Option<String>,
}

fn playlist_entries(conn: &Connection, playlist_id: i64) -> Result<Vec<PlaylistEntry>> {
    // An item can outlive its `songs` row, keeping only its `radio://` url.
    let mut stmt = conn.prepare(
        "SELECT s.sync_key, COALESCE(s.path, pi.url)
         FROM playlist_items pi
         LEFT JOIN songs s ON s.id = pi.song_id
         WHERE pi.playlist_id = ?1
         ORDER BY pi.position ASC",
    )?;
    let entries = stmt
        .query_map(params![playlist_id], |r| {
            let path: Option<String> = r.get(1)?;
            Ok(PlaylistEntry {
                sync_key: r.get(0)?,
                station_id: path
                    .as_deref()
                    .and_then(crate::radio_directory::parse_station_uuid)
                    .map(str::to_string),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(entries)
}

/// The station entries of a playlist, in order, as snapshot song keys.
pub(crate) fn station_keys(conn: &Connection, playlist_id: i64) -> Result<Vec<String>> {
    Ok(playlist_entries(conn, playlist_id)?
        .iter()
        .filter_map(|e| e.station_id.as_deref())
        .map(station_key)
        .collect())
}

/// Loads the deferred remote `song_keys` for a playlist's `sync_id`, if any.
pub(crate) fn load_unapplied_playlist_songs(
    conn: &Connection,
    playlist_sync_id: &str,
) -> Result<Option<Vec<String>>> {
    let json: Option<String> = conn
        .query_row(
            "SELECT song_keys_json
             FROM sync_unapplied_playlist_songs
             WHERE playlist_sync_id = ?1",
            params![playlist_sync_id],
            |r| r.get(0),
        )
        .optional()?;
    json.map(|raw| serde_json::from_str::<Vec<String>>(&raw).map_err(Into::into))
        .transpose()
}

/// Persists `song_keys` in `sync_unapplied_playlist_songs` for `playlist_sync_id`.
pub(crate) fn upsert_unapplied_playlist_songs(
    conn: &Connection,
    playlist_sync_id: &str,
    song_keys: &[String],
    updated_at: i64,
) -> Result<()> {
    let keys_json = serde_json::to_string(song_keys)?;
    conn.execute(
        "INSERT INTO sync_unapplied_playlist_songs (playlist_sync_id, song_keys_json, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(playlist_sync_id) DO UPDATE SET
            song_keys_json = excluded.song_keys_json,
            updated_at = excluded.updated_at",
        params![playlist_sync_id, keys_json, updated_at],
    )?;
    Ok(())
}

/// Removes any deferred `sync_unapplied_playlist_songs` row for `playlist_sync_id`.
pub(crate) fn delete_unapplied_playlist_songs(
    conn: &Connection,
    playlist_sync_id: &str,
) -> Result<()> {
    conn.execute(
        "DELETE FROM sync_unapplied_playlist_songs WHERE playlist_sync_id = ?1",
        params![playlist_sync_id],
    )?;
    Ok(())
}

/// Merges local resolved playlist keys with any unresolved keys still waiting in
/// `sync_unapplied_playlist_songs`.
///
/// Returns `(merged_keys, has_unresolved)`:
/// - Keys in `pending_keys` that match an occurrence in `local_keys` act as
///   resolved anchors.
/// - Keys in `pending_keys` absent from `local_keys` that still do not resolve
///   in `songs` are kept as unresolved entries.
/// - Keys in `pending_keys` absent from `local_keys` that *do* resolve in
///   `songs` were intentionally removed locally and are dropped.
///
/// The returned order follows `local_keys` for all resolved entries while
/// keeping unresolved entries anchored after their preceding resolved anchor
/// (or at the start for leading unresolved entries).
fn merge_playlist_keys_with_pending(
    conn: &Connection,
    local_keys: Vec<String>,
    pending_keys: Vec<String>,
) -> Result<(Vec<String>, bool)> {
    // Track remaining unmatched occurrences in `local_keys` so duplicates
    // match 1-to-1.
    let mut local_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for key in &local_keys {
        *local_counts.entry(key.clone()).or_insert(0) += 1;
    }

    enum PendingEntry {
        Resolved(String),
        Unresolved(String),
    }

    let mut filtered = Vec::with_capacity(pending_keys.len());
    let mut has_unresolved = false;
    for key in pending_keys {
        if let Some(count) = local_counts.get_mut(&key) {
            if *count > 0 {
                *count -= 1;
                filtered.push(PendingEntry::Resolved(key));
                continue;
            }
        }
        // Not matched in local_keys: keep only if it is still unresolved locally.
        if apply::resolve_playlist_key_ids(conn, &key)?.is_empty() {
            has_unresolved = true;
            filtered.push(PendingEntry::Unresolved(key));
        }
    }

    if !has_unresolved {
        return Ok((local_keys, false));
    }

    let mut leading: Vec<String> = Vec::new();
    let mut trailing_by_anchor: std::collections::HashMap<
        String,
        std::collections::VecDeque<Vec<String>>,
    > = std::collections::HashMap::new();
    let mut current_anchor: Option<String> = None;
    let mut pending_run: Vec<String> = Vec::new();

    for entry in filtered {
        match entry {
            PendingEntry::Unresolved(u) => pending_run.push(u),
            PendingEntry::Resolved(anchor) => {
                match &current_anchor {
                    None => {
                        if !pending_run.is_empty() {
                            leading.append(&mut pending_run);
                        }
                    }
                    Some(prev) => {
                        // Push even when empty so duplicate anchors keep
                        // per-occurrence alignment.
                        trailing_by_anchor
                            .entry(prev.clone())
                            .or_default()
                            .push_back(std::mem::take(&mut pending_run));
                    }
                }
                current_anchor = Some(anchor);
            }
        }
    }
    if !pending_run.is_empty() {
        match &current_anchor {
            None => leading.append(&mut pending_run),
            Some(prev) => trailing_by_anchor
                .entry(prev.clone())
                .or_default()
                .push_back(pending_run),
        }
    }

    let mut merged = Vec::with_capacity(local_keys.len() + leading.len());
    merged.extend(leading);
    for key in local_keys {
        merged.push(key.clone());
        if let Some(runs) = trailing_by_anchor.get_mut(&key) {
            if let Some(run) = runs.pop_front() {
                merged.extend(run);
            }
        }
    }
    debug_assert!(trailing_by_anchor
        .values()
        .all(std::collections::VecDeque::is_empty));

    Ok((merged, true))
}

struct BuiltPlaylistSnapshot {
    snapshot: luminous_sync::PlaylistSnapshot,
    had_pending_row: bool,
    has_unresolved: bool,
}

fn build_playlist_snapshot_inner(
    conn: &Connection,
    playlist_id: i64,
    name: String,
    colliding_keys: Option<&std::collections::HashSet<String>>,
) -> Result<BuiltPlaylistSnapshot> {
    let entries = playlist_entries(conn, playlist_id)?;
    let mut song_keys = Vec::with_capacity(entries.len());
    let mut stations = std::collections::BTreeMap::new();
    for PlaylistEntry {
        sync_key,
        station_id,
    } in entries
    {
        if let Some(id) = station_id {
            if let Some(station) = crate::radio_directory::station_snapshot(conn, &id)? {
                stations.insert(id.clone(), station);
            }
            song_keys.push(station_key(&id));
            continue;
        }
        let Some(key) = sync_key.filter(|k| !k.is_empty()) else {
            continue;
        };
        let collides = match colliding_keys {
            Some(set) => set.contains(&key),
            None => key.starts_with("tag:") && is_colliding_tag_key(conn, &key),
        };
        if !collides {
            song_keys.push(key);
        }
    }

    let (sync_id, spec): (Option<String>, Option<String>) = conn.query_row(
        "SELECT sync_id, dynamic_spec FROM playlists WHERE id = ?1",
        params![playlist_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let mut had_pending_row = false;
    let mut has_unresolved = false;
    if let Some(sid) = sync_id.as_deref().filter(|s| !s.is_empty()) {
        if let Some(pending_keys) = load_unapplied_playlist_songs(conn, sid)? {
            had_pending_row = true;
            (song_keys, has_unresolved) =
                merge_playlist_keys_with_pending(conn, song_keys, pending_keys)?;
        }
    }

    let is_pinned: bool = conn
        .query_row(
            "SELECT 1 FROM pinned_items WHERE item_type = 'playlist' AND ref_key = ?1",
            params![playlist_id.to_string()],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);

    let custom_cover_hash = crate::custom_cover::current(
        conn,
        &crate::custom_cover::CoverTarget::Playlist { id: playlist_id },
    )?;

    Ok(BuiltPlaylistSnapshot {
        snapshot: luminous_sync::PlaylistSnapshot {
            name,
            description: None,
            song_keys,
            is_pinned,
            custom_cover_hash,
            spec,
            stations: Some(stations),
        },
        had_pending_row,
        has_unresolved,
    })
}

/// Builds a [`luminous_sync::PlaylistSnapshot`] for a regular playlist.
/// Fails rather than returning a partial one, which would replace the whole
/// playlist on other PCs.
pub fn build_playlist_snapshot(
    conn: &Connection,
    playlist_id: i64,
    name: String,
    colliding_keys: Option<&std::collections::HashSet<String>>,
) -> Result<luminous_sync::PlaylistSnapshot> {
    Ok(build_playlist_snapshot_inner(conn, playlist_id, name, colliding_keys)?.snapshot)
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

/// Snapshots a regular or smart playlist by local `playlist_id` and records a
/// `PutPlaylist` or `PutSmartPlaylist` op when sync is enabled and the playlist
/// is not the built-in Queue.
pub fn record_playlist_snapshot(conn: &Connection, playlist_id: i64) {
    if !should_record(conn) {
        return;
    }
    struct PlaylistSnapshotRow {
        sync_id: Option<String>,
        name: String,
        dynamic_enabled: bool,
        dynamic_spec: Option<String>,
        is_system: bool,
    }
    let row: Option<PlaylistSnapshotRow> = conn
        .query_row(
            "SELECT sync_id, name, dynamic_enabled, dynamic_spec, COALESCE(is_system, 0)
             FROM playlists
             WHERE id = ?1",
            params![playlist_id],
            |r| {
                Ok(PlaylistSnapshotRow {
                    sync_id: r.get(0)?,
                    name: r.get(1)?,
                    dynamic_enabled: r.get(2)?,
                    dynamic_spec: r.get(3)?,
                    is_system: r.get(4)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten();
    let Some(PlaylistSnapshotRow {
        sync_id: Some(sync_id),
        name,
        dynamic_enabled,
        dynamic_spec,
        is_system,
    }) = row
    else {
        return;
    };
    if sync_id.is_empty()
        || !crate::models::Playlist::is_syncable_row(&name, dynamic_enabled, is_system)
    {
        return;
    }
    if dynamic_enabled {
        if let Some(rules_json) = dynamic_spec {
            let rules_json = portable_smart_rules(conn, &rules_json);
            let custom_cover_hash = match crate::custom_cover::current(
                conn,
                &crate::custom_cover::CoverTarget::Playlist { id: playlist_id },
            ) {
                Ok(hash) => hash,
                Err(e) => {
                    log::warn!("sync: skipping smart playlist {playlist_id} snapshot after cover lookup failed: {e}");
                    return;
                }
            };
            record_best_effort(
                conn,
                LocalChange::PutSmartPlaylist {
                    playlist_id: sync_id,
                    snapshot: luminous_sync::SmartPlaylistSnapshot {
                        name,
                        rules_json,
                        sort_by: None,
                        sort_dir: None,
                        limit: None,
                        custom_cover_hash,
                    },
                },
            );
        }
        return;
    }

    match build_playlist_snapshot_inner(conn, playlist_id, name, None) {
        Ok(built) => {
            if built.had_pending_row {
                let res = if built.has_unresolved {
                    upsert_unapplied_playlist_songs(
                        conn,
                        &sync_id,
                        &built.snapshot.song_keys,
                        crate::clock::unix_now(),
                    )
                } else {
                    delete_unapplied_playlist_songs(conn, &sync_id)
                };
                if let Err(e) = res {
                    log::warn!(
                        "Failed to update pending sync keys for playlist {playlist_id}: {e}"
                    );
                }
            }
            record_best_effort(
                conn,
                LocalChange::PutPlaylist {
                    playlist_id: sync_id,
                    snapshot: built.snapshot,
                },
            );
        }
        Err(e) => log::warn!("Failed to snapshot playlist {playlist_id} for sync: {e}"),
    }
}

/// Records deletion of a regular or smart playlist by its stable `sync_id`.
pub fn record_playlist_deleted(conn: &Connection, sync_id: &str, is_dynamic: bool) {
    if sync_id.is_empty() {
        return;
    }
    let change = if is_dynamic {
        LocalChange::DeleteSmartPlaylist {
            playlist_id: sync_id.to_string(),
        }
    } else {
        LocalChange::DeletePlaylist {
            playlist_id: sync_id.to_string(),
        }
    };
    record_best_effort(conn, change);
}

/// Rewrites `onedrive:<id>` tokens in a smart playlist spec to portable
/// `onedrive:<op><drive_id>/<item_id>` tokens.
pub(crate) fn portable_smart_rules(conn: &Connection, spec: &str) -> String {
    crate::filter_parser::rewrite_onedrive_tokens(spec, |source_id| {
        conn.query_row(
            "SELECT drive_id, item_id FROM onedrive_sources WHERE id = ?1",
            params![source_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    })
}

#[cfg(test)]
mod tests {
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
