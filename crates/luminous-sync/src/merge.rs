use crate::clock::{DeviceId, Hlc};
use crate::ops::{DbVersion, LocalChange, OpId, SyncKey, SyncOp, SyncPayload};
use crate::state::{LwwRegister, PlayHistoryEntry, SyncedState};
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// Result of a pure [`merge`] call.
#[derive(Clone, Debug, PartialEq)]
pub struct MergeOutcome {
    /// Updated synced state after applying all known operations.
    pub state: SyncedState,
    /// Concrete domain changes the app edge should apply to local storage.
    pub changes: Vec<LocalChange>,
    /// IDs of newly applied operations (excludes duplicates and deferred unknown ops).
    pub applied_op_ids: Vec<OpId>,
    /// Number of `incoming` operations this build may not apply yet.
    pub deferred_count: usize,
}

/// Pure, deterministic merge of `incoming` operations into `state`, by a build
/// whose database version is `build`.
///
/// Guarantees:
/// - **Commutative:** any delivery order of the same ops produces the identical `SyncedState`.
/// - **Associative:** grouping ops into arbitrary batches produces the identical `SyncedState`.
/// - **Idempotent:** duplicate `op_id`s and repeated ops are silent no-ops.
/// - **Forward-compatible:** ops this build may not apply ([`SyncOp::payload_for`])
///   are preserved in `state.deferred_ops` rather than dropped.
///
/// A play or skip op that `state.counted_through` covers adds nothing: a
/// snapshot already brought it in.
pub fn merge(state: &SyncedState, incoming: &[SyncOp], build: DbVersion) -> MergeOutcome {
    let mut next = state.clone();
    let mut changes = Vec::new();
    let mut applied_op_ids = Vec::new();
    let mut deferred_count = 0usize;

    for op in incoming {
        if next.seen_op_ids.contains(&op.op_id) || next.deferred_ops.contains_key(&op.op_id) {
            continue;
        }

        let Some(payload) = op.payload_for(build) else {
            next.deferred_ops.insert(op.op_id.clone(), op.clone());
            deferred_count += 1;
            continue;
        };

        next.seen_op_ids.insert(op.op_id.clone());
        next.min_writer_version = next.min_writer_version.max(op.min_writer_version);
        applied_op_ids.push(op.op_id.clone());

        if let Some(change) = apply_payload(&mut next, op, &payload) {
            changes.push(change);
        }
    }

    MergeOutcome {
        state: next,
        changes,
        applied_op_ids,
        deferred_count,
    }
}

/// [`merge`] for a batch this device has just uploaded, noting in
/// `counted_through` that its counters now include it.
///
/// The device's own earlier mark doesn't apply to what it is only now counting:
/// ops queued by builds from before #3142 can repeat a clock. Upload order must
/// otherwise be clock order, or a device that reads a snapshot would skip an op
/// the snapshot lacks.
pub fn merge_uploaded(state: &SyncedState, uploaded: &[SyncOp], build: DbVersion) -> MergeOutcome {
    let mut unmarked = state.clone();
    let mut marks = std::mem::take(&mut unmarked.counted_through);
    let mut outcome = merge(&unmarked, uploaded, build);
    for op in uploaded {
        if outcome.state.seen_op_ids.contains(&op.op_id) {
            crate::state::raise_mark(&mut marks, &op.device_id, &op.hlc);
        }
    }
    outcome.state.counted_through = marks;
    outcome
}

/// Merges the ops in `state.deferred_ops` that `build` may apply, oldest first,
/// and keeps the rest held.
///
/// Call it once per session, before merging anything new: a snapshot this build
/// may read can already count the plays of an op still held here, and those are
/// only counted once if the op goes first.
pub fn release_held_ops(state: &SyncedState, build: DbVersion) -> MergeOutcome {
    let mut next = state.clone();
    let mut held: Vec<SyncOp> = std::mem::take(&mut next.deferred_ops)
        .into_values()
        .collect();
    held.sort_by(|a, b| a.hlc.cmp(&b.hlc));
    merge(&next, &held, build)
}

/// Writes `value` into the register under `key` if it wins, and returns whether
/// the value changed.
fn apply_lww<K: Ord, V: PartialEq + Serialize>(
    map: &mut BTreeMap<K, LwwRegister<V>>,
    key: K,
    value: V,
    hlc: &Hlc,
) -> bool {
    match map.entry(key) {
        Entry::Occupied(mut existing) => overwrite(existing.get_mut(), value, hlc),
        Entry::Vacant(slot) => {
            slot.insert(LwwRegister {
                value,
                hlc: hlc.clone(),
            });
            true
        }
    }
}

/// [`apply_lww`] for a register that isn't kept in a map.
fn apply_lww_opt<V: PartialEq + Serialize>(
    slot: &mut Option<LwwRegister<V>>,
    value: V,
    hlc: &Hlc,
) -> bool {
    match slot {
        Some(existing) => overwrite(existing, value, hlc),
        None => {
            *slot = Some(LwwRegister {
                value,
                hlc: hlc.clone(),
            });
            true
        }
    }
}

/// The later clock wins. Two writes can carry the same clock (#3142), so a tie
/// goes to the value that serialises higher: whichever arrives first, every
/// device keeps the same one.
fn overwrite<V: PartialEq + Serialize>(register: &mut LwwRegister<V>, value: V, hlc: &Hlc) -> bool {
    let wins = match hlc.cmp(&register.hlc) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => {
            serde_json::to_string(&value).ok() > serde_json::to_string(&register.value).ok()
        }
    };
    if !wins {
        return false;
    }
    let changed = register.value != value;
    register.value = value;
    register.hlc = hlc.clone();
    changed
}

fn apply_payload(
    state: &mut SyncedState,
    op: &SyncOp,
    payload: &SyncPayload,
) -> Option<LocalChange> {
    let hlc = &op.hlc;
    match payload {
        SyncPayload::SetSongRating { sync_key, rating } => {
            if apply_lww(&mut state.song_ratings, sync_key.clone(), *rating, hlc) {
                Some(LocalChange::SetSongRating {
                    sync_key: sync_key.clone(),
                    rating: *rating,
                })
            } else {
                None
            }
        }
        SyncPayload::SetAlbumRating { album_key, rating } => {
            if apply_lww(&mut state.album_ratings, album_key.clone(), *rating, hlc) {
                Some(LocalChange::SetAlbumRating {
                    album_key: album_key.clone(),
                    rating: *rating,
                })
            } else {
                None
            }
        }
        SyncPayload::AddPlays { sync_key, delta } => {
            if state.is_counted(&op.device_id, hlc) {
                return None;
            }
            let entry = state
                .device_plays
                .entry((sync_key.clone(), op.device_id.clone()))
                .or_insert(0);
            *entry = entry.saturating_add(*delta);
            if *delta > 0 {
                Some(LocalChange::SetTotalPlayCount {
                    sync_key: sync_key.clone(),
                    total_plays: state.total_plays(sync_key),
                })
            } else {
                None
            }
        }
        SyncPayload::AddSkips { sync_key, delta } => {
            if state.is_counted(&op.device_id, hlc) {
                return None;
            }
            let entry = state
                .device_skips
                .entry((sync_key.clone(), op.device_id.clone()))
                .or_insert(0);
            *entry = entry.saturating_add(*delta);
            if *delta > 0 {
                Some(LocalChange::SetTotalSkipCount {
                    sync_key: sync_key.clone(),
                    total_skips: state.total_skips(sync_key),
                })
            } else {
                None
            }
        }
        SyncPayload::SetLastPlayed {
            sync_key,
            played_at_ms,
        } => {
            if apply_lww(&mut state.last_played, sync_key.clone(), *played_at_ms, hlc) {
                Some(LocalChange::SetLastPlayed {
                    sync_key: sync_key.clone(),
                    played_at_ms: *played_at_ms,
                })
            } else {
                None
            }
        }
        SyncPayload::AddPlayHistory {
            sync_key,
            played_at_ms,
            duration_played_ms,
        } => {
            let inserted = state.play_history.insert(PlayHistoryEntry {
                sync_key: sync_key.clone(),
                device_id: op.device_id.clone(),
                played_at_ms: *played_at_ms,
                duration_played_ms: *duration_played_ms,
            });
            if inserted {
                Some(LocalChange::AddPlayHistory {
                    sync_key: sync_key.clone(),
                    played_at_ms: *played_at_ms,
                    duration_played_ms: *duration_played_ms,
                })
            } else {
                None
            }
        }
        SyncPayload::PutPlaylist {
            playlist_id,
            snapshot,
        } => {
            if apply_lww(
                &mut state.playlists,
                playlist_id.clone(),
                Some(snapshot.clone()),
                hlc,
            ) {
                Some(LocalChange::PutPlaylist {
                    playlist_id: playlist_id.clone(),
                    snapshot: snapshot.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::DeletePlaylist { playlist_id } => {
            if apply_lww(&mut state.playlists, playlist_id.clone(), None, hlc) {
                Some(LocalChange::DeletePlaylist {
                    playlist_id: playlist_id.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::PutSmartPlaylist {
            playlist_id,
            snapshot,
        } => {
            if apply_lww(
                &mut state.smart_playlists,
                playlist_id.clone(),
                Some(snapshot.clone()),
                hlc,
            ) {
                Some(LocalChange::PutSmartPlaylist {
                    playlist_id: playlist_id.clone(),
                    snapshot: snapshot.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::DeleteSmartPlaylist { playlist_id } => {
            if apply_lww(&mut state.smart_playlists, playlist_id.clone(), None, hlc) {
                Some(LocalChange::DeleteSmartPlaylist {
                    playlist_id: playlist_id.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetSongTag {
            sync_key,
            tag,
            present,
        } => {
            if apply_lww(
                &mut state.song_tags,
                (sync_key.clone(), tag.clone()),
                *present,
                hlc,
            ) {
                Some(LocalChange::SetSongTag {
                    sync_key: sync_key.clone(),
                    tag: tag.clone(),
                    present: *present,
                })
            } else {
                None
            }
        }
        SyncPayload::SetArtistTag {
            artist_key,
            tag,
            present,
        } => {
            if apply_lww(
                &mut state.artist_tags,
                (artist_key.clone(), tag.clone()),
                *present,
                hlc,
            ) {
                Some(LocalChange::SetArtistTag {
                    artist_key: artist_key.clone(),
                    tag: tag.clone(),
                    present: *present,
                })
            } else {
                None
            }
        }
        SyncPayload::SetArtistProfileField {
            artist_key,
            field,
            value,
        } => {
            if apply_lww(
                &mut state.artist_profiles,
                (artist_key.clone(), field.clone()),
                value.clone(),
                hlc,
            ) {
                Some(LocalChange::SetArtistProfileField {
                    artist_key: artist_key.clone(),
                    field: field.clone(),
                    value: value.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetAlbumProfileField {
            album_key,
            field,
            value,
        } => {
            if apply_lww(
                &mut state.album_profiles,
                (album_key.clone(), field.clone()),
                value.clone(),
                hlc,
            ) {
                Some(LocalChange::SetAlbumProfileField {
                    album_key: album_key.clone(),
                    field: field.clone(),
                    value: value.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetPinnedItem {
            kind,
            item_key,
            pinned,
        } => {
            if apply_lww(
                &mut state.pinned_items,
                (kind.clone(), item_key.clone()),
                *pinned,
                hlc,
            ) {
                Some(LocalChange::SetPinnedItem {
                    kind: kind.clone(),
                    item_key: item_key.clone(),
                    pinned: *pinned,
                })
            } else {
                None
            }
        }
        SyncPayload::SetPinnedOrder { order } => {
            if apply_lww_opt(&mut state.pinned_order, order.clone(), hlc) {
                Some(LocalChange::SetPinnedOrder {
                    order: order.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetCustomTheme { theme_id, theme } => {
            if apply_lww(
                &mut state.custom_themes,
                theme_id.clone(),
                theme.clone(),
                hlc,
            ) {
                Some(LocalChange::SetCustomTheme {
                    theme_id: theme_id.clone(),
                    theme: theme.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetLoudnessSettings { settings } => {
            if apply_lww_opt(&mut state.loudness_settings, settings.clone(), hlc) {
                Some(LocalChange::SetLoudnessSettings {
                    settings: settings.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetEqPreset { preset_id, preset } => {
            if apply_lww(
                &mut state.eq_presets,
                preset_id.clone(),
                preset.clone(),
                hlc,
            ) {
                Some(LocalChange::SetEqPreset {
                    preset_id: preset_id.clone(),
                    preset: preset.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetRadioStation {
            station_uuid,
            station,
        } => {
            if apply_lww(
                &mut state.radio_stations,
                station_uuid.clone(),
                station.clone(),
                hlc,
            ) {
                Some(LocalChange::SetRadioStation {
                    station_uuid: station_uuid.clone(),
                    station: station.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetMusicSource { source_key, source } => {
            if apply_lww(
                &mut state.music_sources,
                source_key.clone(),
                source.clone(),
                hlc,
            ) {
                Some(LocalChange::SetMusicSource {
                    source_key: source_key.clone(),
                    source: source.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::SetLyricOffset {
            sync_key,
            offset_ms,
        } => {
            if apply_lww(&mut state.lyric_offsets, sync_key.clone(), *offset_ms, hlc) {
                Some(LocalChange::SetLyricOffset {
                    sync_key: sync_key.clone(),
                    offset_ms: *offset_ms,
                })
            } else {
                None
            }
        }
        SyncPayload::SetStatsExclusion { sync_key, excluded } => {
            if apply_lww(
                &mut state.stats_exclusions,
                sync_key.clone(),
                *excluded,
                hlc,
            ) {
                Some(LocalChange::SetStatsExclusion {
                    sync_key: sync_key.clone(),
                    excluded: *excluded,
                })
            } else {
                None
            }
        }
        SyncPayload::SetDismissal {
            dismissal_key,
            dismissed,
        } => {
            if apply_lww(
                &mut state.dismissals,
                dismissal_key.clone(),
                *dismissed,
                hlc,
            ) {
                Some(LocalChange::SetDismissal {
                    dismissal_key: dismissal_key.clone(),
                    dismissed: *dismissed,
                })
            } else {
                None
            }
        }
        SyncPayload::SetSetting { key, value } => {
            if apply_lww(&mut state.settings, key.clone(), value.clone(), hlc) {
                Some(LocalChange::SetSetting {
                    key: key.clone(),
                    value: value.clone(),
                })
            } else {
                None
            }
        }
        SyncPayload::Uninterpreted { .. } => None,
    }
}

fn merge_lww_map<K: Ord + Clone, V: Clone + PartialEq + Serialize>(
    target: &mut BTreeMap<K, LwwRegister<V>>,
    incoming: &BTreeMap<K, LwwRegister<V>>,
    changes: &mut Vec<LocalChange>,
    mut to_change: impl FnMut(&K, &V) -> LocalChange,
) {
    for (key, reg) in incoming {
        if apply_lww(target, key.clone(), reg.value.clone(), &reg.hlc) {
            changes.push(to_change(key, &reg.value));
        }
    }
}

/// Raises `target`'s counters to `publisher`'s in `incoming`, and returns the
/// songs whose counter rose.
fn max_counters(
    target: &mut BTreeMap<(SyncKey, DeviceId), u64>,
    incoming: &BTreeMap<(SyncKey, DeviceId), u64>,
    publisher: &DeviceId,
) -> BTreeSet<SyncKey> {
    let mut raised = BTreeSet::new();
    for (key, &count) in incoming {
        if &key.1 != publisher {
            continue;
        }
        let entry = target.entry(key.clone()).or_insert(0);
        if count > *entry {
            *entry = count;
            raised.insert(key.0.clone());
        }
    }
    raised
}

/// Pure, deterministic merge of a compacted remote [`SyncedState`] snapshot
/// into `state`.
///
/// LWW registers resolve by `Hlc` and play-history entries union by exact key.
/// Of the play/skip counters only `publisher`'s are read, as
/// `max(local, snapshot)`: another device's may repeat ops that are still in
/// that device's folder. `publisher`'s own mark in `counted_through` then keeps
/// [`merge`] from adding its older ops on top.
///
/// The caller must not pass a snapshot whose `min_writer_version` is above its
/// own build; `SyncEnvelope::decode` refuses those.
pub fn merge_snapshot(
    state: &SyncedState,
    snapshot: &SyncedState,
    publisher: &DeviceId,
) -> MergeOutcome {
    let mut next = state.clone();
    let mut changes = Vec::new();

    next.min_writer_version = next.min_writer_version.max(snapshot.min_writer_version);
    for op_id in &snapshot.seen_op_ids {
        next.seen_op_ids.insert(op_id.clone());
    }
    for (op_id, op) in &snapshot.deferred_ops {
        if !next.seen_op_ids.contains(op_id) {
            next.deferred_ops
                .entry(op_id.clone())
                .or_insert_with(|| op.clone());
        }
    }

    if let Some(mark) = snapshot.counted_through.get(publisher) {
        crate::state::raise_mark(&mut next.counted_through, publisher, mark);
    }

    for sync_key in max_counters(&mut next.device_plays, &snapshot.device_plays, publisher) {
        let total_plays = next.total_plays(&sync_key);
        changes.push(LocalChange::SetTotalPlayCount {
            sync_key,
            total_plays,
        });
    }
    for sync_key in max_counters(&mut next.device_skips, &snapshot.device_skips, publisher) {
        let total_skips = next.total_skips(&sync_key);
        changes.push(LocalChange::SetTotalSkipCount {
            sync_key,
            total_skips,
        });
    }

    for entry in &snapshot.play_history {
        if next.play_history.insert(entry.clone()) {
            changes.push(LocalChange::AddPlayHistory {
                sync_key: entry.sync_key.clone(),
                played_at_ms: entry.played_at_ms,
                duration_played_ms: entry.duration_played_ms,
            });
        }
    }

    merge_lww_map(
        &mut next.last_played,
        &snapshot.last_played,
        &mut changes,
        |sync_key, &played_at_ms| LocalChange::SetLastPlayed {
            sync_key: sync_key.clone(),
            played_at_ms,
        },
    );
    merge_lww_map(
        &mut next.song_ratings,
        &snapshot.song_ratings,
        &mut changes,
        |sync_key, &rating| LocalChange::SetSongRating {
            sync_key: sync_key.clone(),
            rating,
        },
    );
    merge_lww_map(
        &mut next.album_ratings,
        &snapshot.album_ratings,
        &mut changes,
        |album_key, &rating| LocalChange::SetAlbumRating {
            album_key: album_key.clone(),
            rating,
        },
    );
    merge_lww_map(
        &mut next.playlists,
        &snapshot.playlists,
        &mut changes,
        |playlist_id, snap| match snap {
            Some(snapshot) => LocalChange::PutPlaylist {
                playlist_id: playlist_id.clone(),
                snapshot: snapshot.clone(),
            },
            None => LocalChange::DeletePlaylist {
                playlist_id: playlist_id.clone(),
            },
        },
    );
    merge_lww_map(
        &mut next.smart_playlists,
        &snapshot.smart_playlists,
        &mut changes,
        |playlist_id, snap| match snap {
            Some(snapshot) => LocalChange::PutSmartPlaylist {
                playlist_id: playlist_id.clone(),
                snapshot: snapshot.clone(),
            },
            None => LocalChange::DeleteSmartPlaylist {
                playlist_id: playlist_id.clone(),
            },
        },
    );
    merge_lww_map(
        &mut next.song_tags,
        &snapshot.song_tags,
        &mut changes,
        |(sync_key, tag), &present| LocalChange::SetSongTag {
            sync_key: sync_key.clone(),
            tag: tag.clone(),
            present,
        },
    );
    merge_lww_map(
        &mut next.artist_tags,
        &snapshot.artist_tags,
        &mut changes,
        |(artist_key, tag), &present| LocalChange::SetArtistTag {
            artist_key: artist_key.clone(),
            tag: tag.clone(),
            present,
        },
    );
    merge_lww_map(
        &mut next.artist_profiles,
        &snapshot.artist_profiles,
        &mut changes,
        |(artist_key, field), value| LocalChange::SetArtistProfileField {
            artist_key: artist_key.clone(),
            field: field.clone(),
            value: value.clone(),
        },
    );
    merge_lww_map(
        &mut next.album_profiles,
        &snapshot.album_profiles,
        &mut changes,
        |(album_key, field), value| LocalChange::SetAlbumProfileField {
            album_key: album_key.clone(),
            field: field.clone(),
            value: value.clone(),
        },
    );
    merge_lww_map(
        &mut next.pinned_items,
        &snapshot.pinned_items,
        &mut changes,
        |(kind, item_key), &pinned| LocalChange::SetPinnedItem {
            kind: kind.clone(),
            item_key: item_key.clone(),
            pinned,
        },
    );
    if let Some(reg) = &snapshot.pinned_order {
        if apply_lww_opt(&mut next.pinned_order, reg.value.clone(), &reg.hlc) {
            changes.push(LocalChange::SetPinnedOrder {
                order: reg.value.clone(),
            });
        }
    }
    merge_lww_map(
        &mut next.custom_themes,
        &snapshot.custom_themes,
        &mut changes,
        |theme_id, snap| LocalChange::SetCustomTheme {
            theme_id: theme_id.clone(),
            theme: snap.clone(),
        },
    );
    if let Some(reg) = &snapshot.loudness_settings {
        if apply_lww_opt(&mut next.loudness_settings, reg.value.clone(), &reg.hlc) {
            changes.push(LocalChange::SetLoudnessSettings {
                settings: reg.value.clone(),
            });
        }
    }
    merge_lww_map(
        &mut next.eq_presets,
        &snapshot.eq_presets,
        &mut changes,
        |preset_id, snap| LocalChange::SetEqPreset {
            preset_id: preset_id.clone(),
            preset: snap.clone(),
        },
    );
    merge_lww_map(
        &mut next.radio_stations,
        &snapshot.radio_stations,
        &mut changes,
        |station_uuid, snap| LocalChange::SetRadioStation {
            station_uuid: station_uuid.clone(),
            station: snap.clone(),
        },
    );
    merge_lww_map(
        &mut next.music_sources,
        &snapshot.music_sources,
        &mut changes,
        |source_key, snap| LocalChange::SetMusicSource {
            source_key: source_key.clone(),
            source: snap.clone(),
        },
    );
    merge_lww_map(
        &mut next.lyric_offsets,
        &snapshot.lyric_offsets,
        &mut changes,
        |sync_key, &offset_ms| LocalChange::SetLyricOffset {
            sync_key: sync_key.clone(),
            offset_ms,
        },
    );
    merge_lww_map(
        &mut next.stats_exclusions,
        &snapshot.stats_exclusions,
        &mut changes,
        |sync_key, &excluded| LocalChange::SetStatsExclusion {
            sync_key: sync_key.clone(),
            excluded,
        },
    );
    merge_lww_map(
        &mut next.dismissals,
        &snapshot.dismissals,
        &mut changes,
        |dismissal_key, &dismissed| LocalChange::SetDismissal {
            dismissal_key: dismissal_key.clone(),
            dismissed,
        },
    );
    merge_lww_map(
        &mut next.settings,
        &snapshot.settings,
        &mut changes,
        |key, value| LocalChange::SetSetting {
            key: key.clone(),
            value: value.clone(),
        },
    );
    for (tag_key, aud_key) in &snapshot.sync_key_hints {
        if crate::state::is_valid_sync_key_hint(tag_key, aud_key) {
            next.sync_key_hints
                .entry(tag_key.clone())
                .or_insert_with(|| aud_key.clone());
        }
    }

    MergeOutcome {
        state: next,
        changes,
        applied_op_ids: Vec::new(),
        deferred_count: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::DeviceId;
    use crate::ops::{
        AlbumProfileField, ArtistProfileField, EqPresetSnapshot, PlaylistSnapshot,
        RadioStationSnapshot, SmartPlaylistSnapshot,
    };
    use proptest::prelude::*;

    /// The merging build's database version.
    const BUILD: DbVersion = 123;

    fn arb_device() -> impl Strategy<Value = DeviceId> {
        prop_oneof![
            Just(DeviceId::new("dev-a")),
            Just(DeviceId::new("dev-b")),
            Just(DeviceId::new("dev-c")),
        ]
    }

    fn arb_hlc() -> impl Strategy<Value = Hlc> {
        (1_000u64..10_000u64, 0u16..5u16, arb_device())
            .prop_map(|(wall_ms, counter, device_id)| Hlc::new(wall_ms, counter, device_id))
    }

    fn arb_payload() -> impl Strategy<Value = SyncPayload> {
        let song_key = prop_oneof![Just("aud:111".to_string()), Just("aud:222".to_string())];
        let rating = prop_oneof![Just(None), (1u8..=5u8).prop_map(Some)];
        prop_oneof![
            (song_key.clone(), rating.clone())
                .prop_map(|(sync_key, rating)| SyncPayload::SetSongRating { sync_key, rating }),
            (
                prop_oneof![Just("alb:1".to_string()), Just("alb:2".to_string())],
                rating
            )
                .prop_map(|(album_key, rating)| SyncPayload::SetAlbumRating { album_key, rating }),
            (song_key.clone(), 1u64..5u64)
                .prop_map(|(sync_key, delta)| SyncPayload::AddPlays { sync_key, delta }),
            (song_key.clone(), 1u64..5u64)
                .prop_map(|(sync_key, delta)| SyncPayload::AddSkips { sync_key, delta }),
            (song_key.clone(), 1000u64..9999u64).prop_map(|(sync_key, played_at_ms)| {
                SyncPayload::SetLastPlayed {
                    sync_key,
                    played_at_ms,
                }
            }),
            (song_key.clone(), 1000u64..9999u64, Just(Some(180_000u64))).prop_map(
                |(sync_key, played_at_ms, duration_played_ms)| SyncPayload::AddPlayHistory {
                    sync_key,
                    played_at_ms,
                    duration_played_ms,
                }
            ),
            (
                prop_oneof![Just("pl-1".to_string()), Just("pl-2".to_string())],
                prop_oneof![Just("Road Trip".to_string()), Just("Chill".to_string())],
                any::<bool>(),
            )
                .prop_map(|(playlist_id, name, is_pinned)| SyncPayload::PutPlaylist {
                    playlist_id,
                    snapshot: PlaylistSnapshot {
                        name,
                        description: None,
                        song_keys: vec!["aud:111".to_string()],
                        is_pinned,
                        custom_cover_hash: None,
                        spec: None,
                        stations: None,
                    },
                }),
            Just(SyncPayload::DeletePlaylist {
                playlist_id: "pl-1".to_string()
            }),
            Just(SyncPayload::PutSmartPlaylist {
                playlist_id: "spl-1".to_string(),
                snapshot: SmartPlaylistSnapshot {
                    name: "Top".to_string(),
                    rules_json: "[]".to_string(),
                    sort_by: None,
                    sort_dir: None,
                    limit: Some(50),
                    custom_cover_hash: None,
                },
            }),
            Just(SyncPayload::DeleteSmartPlaylist {
                playlist_id: "spl-1".to_string()
            }),
            (
                song_key.clone(),
                Just("shoegaze".to_string()),
                any::<bool>()
            )
                .prop_map(|(sync_key, tag, present)| SyncPayload::SetSongTag {
                    sync_key,
                    tag,
                    present,
                }),
            (
                Just("Slowdive".to_string()),
                Just("british".to_string()),
                any::<bool>(),
            )
                .prop_map(|(artist_key, tag, present)| SyncPayload::SetArtistTag {
                    artist_key,
                    tag,
                    present,
                }),
            (
                Just("Slowdive".to_string()),
                Just(ArtistProfileField::Bio),
                prop_oneof![Just(None), Just(Some("Band bio".to_string()))],
            )
                .prop_map(|(artist_key, field, value)| {
                    SyncPayload::SetArtistProfileField {
                        artist_key,
                        field,
                        value,
                    }
                }),
            (
                Just("alb:1".to_string()),
                Just(AlbumProfileField::Notes),
                prop_oneof![Just(None), Just(Some("Remaster".to_string()))],
            )
                .prop_map(|(album_key, field, value)| {
                    SyncPayload::SetAlbumProfileField {
                        album_key,
                        field,
                        value,
                    }
                }),
            (
                Just("album".to_string()),
                Just("alb:1".to_string()),
                any::<bool>()
            )
                .prop_map(|(kind, item_key, pinned)| SyncPayload::SetPinnedItem {
                    kind,
                    item_key,
                    pinned,
                }),
            proptest::collection::vec(
                (Just("album".to_string()), Just("alb:1".to_string())),
                0..4,
            )
            .prop_map(|order| SyncPayload::SetPinnedOrder { order }),
            (Just("theme-1".to_string()), any::<bool>()).prop_map(|(theme_id, keep)| {
                let mut colors = std::collections::BTreeMap::new();
                colors.insert("bg-main".to_string(), "#191918".to_string());
                SyncPayload::SetCustomTheme {
                    theme_id: theme_id.clone(),
                    theme: keep.then(|| crate::ops::ThemeSnapshot {
                        id: theme_id,
                        name: "Neon".to_string(),
                        colors,
                        is_custom: Some(true),
                    }),
                }
            }),
            any::<bool>().prop_map(|enabled| SyncPayload::SetLoudnessSettings {
                settings: crate::ops::LoudnessSettingsSnapshot {
                    enabled,
                    target_lufs: -16.0,
                    mode: "track".to_string(),
                    fallback_gain_db: 0.0,
                },
            }),
            (Just("eq-1".to_string()), any::<bool>()).prop_map(|(preset_id, keep)| {
                SyncPayload::SetEqPreset {
                    preset_id,
                    preset: keep.then(|| EqPresetSnapshot {
                        name: "Warm".to_string(),
                        mode: "graphic".to_string(),
                        bands_json: "[1,0]".to_string(),
                        preamp_db: -1.5,
                    }),
                }
            }),
            (Just("rad-1".to_string()), any::<bool>()).prop_map(|(station_uuid, keep)| {
                SyncPayload::SetRadioStation {
                    station_uuid,
                    station: keep.then(|| RadioStationSnapshot {
                        name: "KEXP".to_string(),
                        stream_url: "https://example.org/stream".to_string(),
                        homepage: None,
                        favicon: None,
                        country: Some("US".to_string()),
                        tags: vec!["indie".to_string()],
                        custom_cover_hash: None,
                    }),
                }
            }),
            (
                prop_oneof![
                    Just("webdav:https://dav.example|/".to_string()),
                    Just("onedrive:d/music".to_string()),
                ],
                any::<bool>(),
            )
                .prop_map(|(source_key, keep)| SyncPayload::SetMusicSource {
                    source_key,
                    source: keep.then(|| crate::ops::MusicSourceSnapshot::WebDav {
                        name: "NAS".to_string(),
                        url: "https://dav.example".to_string(),
                        username: None,
                        remote_path: "/".to_string(),
                        appearance: Default::default(),
                    }),
                }),
            (song_key.clone(), -500i64..500i64).prop_map(|(sync_key, offset_ms)| {
                SyncPayload::SetLyricOffset {
                    sync_key,
                    offset_ms,
                }
            }),
            (song_key, any::<bool>()).prop_map(|(sync_key, excluded)| {
                SyncPayload::SetStatsExclusion { sync_key, excluded }
            }),
            (Just("disc-1".to_string()), any::<bool>()).prop_map(|(dismissal_key, dismissed)| {
                SyncPayload::SetDismissal {
                    dismissal_key,
                    dismissed,
                }
            }),
            (Just("replaygain_mode".to_string()), any::<bool>()).prop_map(|(key, b)| {
                SyncPayload::SetSetting {
                    key,
                    value: serde_json::json!(b),
                }
            }),
            Just(SyncPayload::Uninterpreted {
                schema_version: 99,
                raw: serde_json::json!({ "kind": "future_op", "v": 1 }),
            }),
        ]
    }

    fn arb_ops() -> impl Strategy<Value = Vec<SyncOp>> {
        proptest::collection::vec((any::<u32>(), arb_hlc(), arb_payload()), 1..25).prop_map(
            |items| {
                items
                    .into_iter()
                    .enumerate()
                    .map(|(idx, (salt, hlc, payload))| {
                        let device_id = hlc.device_id.clone();
                        SyncOp::new(
                            OpId::new(format!("op-{idx}-{salt}")),
                            device_id,
                            hlc,
                            payload,
                        )
                    })
                    .collect()
            },
        )
    }

    #[test]
    fn ops_with_the_same_clock_merge_the_same_in_either_order() {
        let clock = Hlc::new(1000, 0, DeviceId::new("dev-a"));
        let op = |id: &str, played_at_ms| {
            SyncOp::new(
                OpId::new(id),
                DeviceId::new("dev-a"),
                clock.clone(),
                SyncPayload::SetLastPlayed {
                    sync_key: "aud:222".into(),
                    played_at_ms,
                },
            )
        };
        let ops = [op("op-1", 1000), op("op-2", 1001)];
        let reversed = [ops[1].clone(), ops[0].clone()];

        let forward = merge(&SyncedState::default(), &ops, BUILD).state;
        let backward = merge(&SyncedState::default(), &reversed, BUILD).state;

        assert_eq!(forward, backward);
    }

    proptest! {
        #[test]
        fn merge_is_commutative(ops in arb_ops(), idx_seed in any::<u64>()) {
            let mut reversed = ops.clone();
            reversed.reverse();

            // Also test a deterministic rotation based on idx_seed.
            let mut rotated = ops.clone();
            let rot = (idx_seed as usize) % ops.len().max(1);
            rotated.rotate_left(rot);

            let s1 = merge(&SyncedState::default(), &ops, BUILD).state;
            let s2 = merge(&SyncedState::default(), &reversed, BUILD).state;
            let s3 = merge(&SyncedState::default(), &rotated, BUILD).state;

            prop_assert_eq!(&s1, &s2);
            prop_assert_eq!(&s1, &s3);
        }

        #[test]
        fn merge_is_associative(ops in arb_ops(), split in 0usize..25) {
            let split_at = split % (ops.len() + 1);
            let (first, second) = ops.split_at(split_at);

            let all_at_once = merge(&SyncedState::default(), &ops, BUILD).state;
            let step1 = merge(&SyncedState::default(), first, BUILD).state;
            let step2 = merge(&step1, second, BUILD).state;

            prop_assert_eq!(all_at_once, step2);
        }

        #[test]
        fn merge_is_idempotent(ops in arb_ops()) {
            let once = merge(&SyncedState::default(), &ops, BUILD);
            let twice = merge(&once.state, &ops, BUILD);

            prop_assert_eq!(&once.state, &twice.state);
            prop_assert!(twice.changes.is_empty());
            prop_assert!(twice.applied_op_ids.is_empty());
            prop_assert_eq!(twice.deferred_count, 0);
        }

        #[test]
        fn merge_handles_arbitrary_permutations_with_duplicates(
            ops in arb_ops(),
            dup_indices in proptest::collection::vec(0usize..25, 0..10)
        ) {
            let mut with_dups = ops.clone();
            for idx in dup_indices {
                with_dups.push(ops[idx % ops.len()].clone());
            }
            let mut reversed_dups = with_dups.clone();
            reversed_dups.reverse();

            let s_orig = merge(&SyncedState::default(), &ops, BUILD).state;
            let s_dups = merge(&SyncedState::default(), &with_dups, BUILD).state;
            let s_rev = merge(&SyncedState::default(), &reversed_dups, BUILD).state;

            prop_assert_eq!(&s_orig, &s_dups);
            prop_assert_eq!(&s_orig, &s_rev);
        }
    }

    proptest! {
        #[test]
        fn holding_ops_until_an_update_ends_in_the_same_state_as_applying_them_at_once(
            ops in arb_ops(),
            stamps in proptest::collection::vec(prop_oneof![Just(0u32), Just(BUILD + 1)], 25)
        ) {
            let ops: Vec<SyncOp> = ops
                .into_iter()
                .zip(stamps)
                .map(|(op, stamp)| op.with_min_writer_version(stamp))
                .collect();
            let old_build = merge(&SyncedState::default(), &ops, BUILD).state;
            let updated = release_held_ops(&old_build, BUILD + 1).state;
            let at_once = merge(&SyncedState::default(), &ops, BUILD + 1).state;
            prop_assert_eq!(updated, at_once);
        }
    }

    fn op_at(id: &str, wall_ms: u64, stamp: DbVersion, payload: SyncPayload) -> SyncOp {
        let dev = DeviceId::new(format!("dev-{id}"));
        SyncOp::new(
            OpId::new(id),
            dev.clone(),
            Hlc::new(wall_ms, 0, dev),
            payload,
        )
        .with_min_writer_version(stamp)
    }

    fn rate(id: &str, wall_ms: u64, stamp: DbVersion, rating: u8) -> SyncOp {
        op_at(
            id,
            wall_ms,
            stamp,
            SyncPayload::SetSongRating {
                sync_key: "aud:1".into(),
                rating: Some(rating),
            },
        )
    }

    #[test]
    fn a_held_op_changes_nothing_until_a_build_that_may_apply_it() {
        let held = merge(
            &SyncedState::default(),
            &[rate("a", 10, BUILD + 1, 8)],
            BUILD,
        );
        assert_eq!((held.changes.len(), held.deferred_count), (0, 1));
        assert!(held.state.is_holding(BUILD));
        assert_eq!(
            held.state.min_writer_version, 0,
            "nothing stamped is merged"
        );

        let same_build = release_held_ops(&held.state, BUILD);
        assert_eq!(same_build.state, held.state);
        assert!(same_build.changes.is_empty());

        let updated = release_held_ops(&held.state, BUILD + 1);
        assert_eq!(updated.changes.len(), 1);
        assert!(!updated.state.is_holding(BUILD + 1));
        assert_eq!(updated.state.min_writer_version, BUILD + 1);
    }

    #[test]
    fn a_released_op_loses_to_a_newer_edit_and_beats_an_older_one() {
        for (local_ms, expected) in [(20, 2), (5, 8)] {
            let ops = [
                rate("held", 10, BUILD + 1, 8),
                rate("local", local_ms, 0, 2),
            ];
            let state = merge(&SyncedState::default(), &ops, BUILD).state;
            assert_eq!(state.song_ratings["aud:1"].value, Some(2));
            let state = release_held_ops(&state, BUILD + 1).state;
            assert_eq!(state.song_ratings["aud:1"].value, Some(expected));
        }
    }

    #[test]
    fn held_plays_are_counted_once_when_the_sender_compacts_meanwhile() {
        let plays = op_at(
            "a",
            10,
            BUILD + 1,
            SyncPayload::AddPlays {
                sync_key: "aud:1".into(),
                delta: 3,
            },
        );
        let sender = merge(
            &SyncedState::default(),
            std::slice::from_ref(&plays),
            BUILD + 1,
        )
        .state;
        let publisher = plays.device_id.clone();
        let snapshot = sender.to_published_snapshot(&publisher);
        assert_eq!(snapshot.min_writer_version, BUILD + 1);

        let holder = merge(&SyncedState::default(), &[plays], BUILD).state;
        assert!(holder
            .to_published_snapshot(&publisher)
            .deferred_ops
            .is_empty());

        let released = release_held_ops(&holder, BUILD + 1).state;
        let merged = merge_snapshot(&released, &snapshot, &publisher).state;
        assert_eq!(merged.total_plays("aud:1"), 3);
    }

    /// A play and a skip count of `delta` that `device` stamped at `wall_ms`.
    fn counted(device: &str, wall_ms: u64, delta: u64) -> Vec<SyncOp> {
        let device_id = DeviceId::new(device);
        let sync_key = "aud:1".to_string();
        let payloads = [
            SyncPayload::AddPlays {
                sync_key: sync_key.clone(),
                delta,
            },
            SyncPayload::AddSkips { sync_key, delta },
        ];
        payloads
            .into_iter()
            .enumerate()
            .map(|(i, payload)| {
                SyncOp::new(
                    OpId::new(format!("{device}-{wall_ms}-{i}")),
                    device_id.clone(),
                    Hlc::new(wall_ms, i as u16, device_id.clone()),
                    payload,
                )
            })
            .collect()
    }

    /// What `device` holds after uploading `own` and reading `others`.
    fn after_upload(device: &str, own: &[SyncOp], others: &[SyncOp]) -> SyncedState {
        let state = merge_uploaded(&SyncedState::default(), own, BUILD).state;
        let state = merge(&state, others, BUILD).state;
        assert!(state.counted_through.contains_key(&DeviceId::new(device)));
        state
    }

    #[derive(Debug)]
    enum RemoteFile {
        Ops(Vec<SyncOp>),
        Snapshot(&'static str, Box<SyncedState>),
    }

    fn orders(len: usize) -> Vec<Vec<usize>> {
        if len == 0 {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for shorter in orders(len - 1) {
            for at in 0..len {
                let mut order = shorter.clone();
                order.insert(at, len - 1);
                out.push(order);
            }
        }
        out
    }

    #[test]
    fn plays_and_skips_count_once_in_every_folder_order() {
        let m_ops = counted("m", 10, 5);
        let n_ops = counted("n", 20, 2);
        let m_new = counted("m", 30, 1);
        let m = after_upload("m", &m_ops, &n_ops);
        let n = after_upload("n", &n_ops, &m_ops);
        let publish = |state: &SyncedState, device: &str| {
            Box::new(state.to_published_snapshot(&DeviceId::new(device)))
        };
        // As builds before this change published it: every device's counters.
        let mut n_unfiltered = publish(&n, "n");
        n_unfiltered.device_plays = n.device_plays.clone();
        n_unfiltered.device_skips = n.device_skips.clone();
        n_unfiltered.counted_through.clear();

        // An unmarked snapshot can't protect its own folder's ops, so N's are
        // gone beside that one, as compaction leaves them.
        let cases = [
            (publish(&n, "n"), n_ops.clone()),
            (n_unfiltered, Vec::new()),
        ];
        for (n_snapshot, n_left_behind) in cases {
            // M's first ops file is still there beside the snapshot that
            // counts it, as when a delete fails or hasn't happened yet.
            let files = [
                RemoteFile::Ops(m_ops.clone()),
                RemoteFile::Snapshot("m", publish(&m, "m")),
                RemoteFile::Ops(m_new.clone()),
                RemoteFile::Ops(n_left_behind),
                RemoteFile::Snapshot("n", n_snapshot),
            ];
            // A folder's snapshot is read before the ops uploaded after it.
            let at = |order: &[usize], file| order.iter().position(|&i| i == file);
            for order in orders(files.len())
                .into_iter()
                .filter(|order| at(order, 1) < at(order, 2))
            {
                let mut joiner = SyncedState::default();
                for &i in &order {
                    joiner = match &files[i] {
                        RemoteFile::Ops(ops) => merge(&joiner, ops, BUILD).state,
                        RemoteFile::Snapshot(device, state) => {
                            merge_snapshot(&joiner, state, &DeviceId::new(*device)).state
                        }
                    };
                }
                assert_eq!(
                    (joiner.total_plays("aud:1"), joiner.total_skips("aud:1")),
                    (8, 8),
                    "{order:?}"
                );
            }
        }
    }

    #[test]
    fn a_batch_repeating_the_last_uploaded_clock_is_still_counted() {
        let first = counted("m", 10, 5);
        let mut second = counted("m", 10, 2);
        for op in &mut second {
            op.op_id = OpId::new(format!("again-{}", op.op_id.0));
        }
        let state = merge_uploaded(&SyncedState::default(), &first, BUILD).state;
        let state = merge_uploaded(&state, &second, BUILD).state;
        // Uploading a batch again, after a failed cycle, adds nothing.
        let state = merge_uploaded(&state, &second, BUILD).state;
        assert_eq!(
            (state.total_plays("aud:1"), state.total_skips("aud:1")),
            (7, 7)
        );
    }

    #[test]
    fn deleting_non_existent_playlist_is_valid_tombstone_not_error() {
        let hlc_delete = Hlc::new(2000, 0, DeviceId::new("dev-a"));
        let hlc_stale_put = Hlc::new(1000, 0, DeviceId::new("dev-b"));

        let delete_op = SyncOp::new(
            OpId::new("op-del"),
            DeviceId::new("dev-a"),
            hlc_delete,
            SyncPayload::DeletePlaylist {
                playlist_id: "pl-missing".to_string(),
            },
        );
        let stale_put = SyncOp::new(
            OpId::new("op-put"),
            DeviceId::new("dev-b"),
            hlc_stale_put,
            SyncPayload::PutPlaylist {
                playlist_id: "pl-missing".to_string(),
                snapshot: PlaylistSnapshot {
                    name: "Ghost".to_string(),
                    description: None,
                    song_keys: vec![],
                    is_pinned: false,
                    custom_cover_hash: None,
                    spec: None,
                    stations: None,
                },
            },
        );

        let out = merge(&SyncedState::default(), &[delete_op, stale_put], BUILD);
        assert_eq!(out.state.playlists["pl-missing"].value, None);
    }

    #[test]
    fn per_device_play_counters_sum_across_devices() {
        let op_a = SyncOp::new(
            OpId::new("op-a"),
            DeviceId::new("dev-a"),
            Hlc::new(1000, 0, DeviceId::new("dev-a")),
            SyncPayload::AddPlays {
                sync_key: "aud:abc".to_string(),
                delta: 3,
            },
        );
        let op_b = SyncOp::new(
            OpId::new("op-b"),
            DeviceId::new("dev-b"),
            Hlc::new(1001, 0, DeviceId::new("dev-b")),
            SyncPayload::AddPlays {
                sync_key: "aud:abc".to_string(),
                delta: 2,
            },
        );

        let out = merge(&SyncedState::default(), &[op_a, op_b], BUILD);
        assert_eq!(out.state.total_plays("aud:abc"), 5);
    }

    #[test]
    fn custom_themes_merge_per_id_without_clobbering() {
        let dev_a = DeviceId::new("dev-a");
        let dev_b = DeviceId::new("dev-b");
        let mut colors_a = std::collections::BTreeMap::new();
        colors_a.insert("bg-main".to_string(), "#111111".to_string());
        let mut colors_b = std::collections::BTreeMap::new();
        colors_b.insert("bg-main".to_string(), "#222222".to_string());

        let op_a = SyncOp::new(
            OpId::new("op-a"),
            dev_a.clone(),
            Hlc::new(100, 0, dev_a),
            SyncPayload::SetCustomTheme {
                theme_id: "theme-a".into(),
                theme: Some(crate::ops::ThemeSnapshot {
                    id: "theme-a".into(),
                    name: "Alpha".into(),
                    colors: colors_a,
                    is_custom: Some(true),
                }),
            },
        );
        let op_b = SyncOp::new(
            OpId::new("op-b"),
            dev_b.clone(),
            Hlc::new(200, 0, dev_b),
            SyncPayload::SetCustomTheme {
                theme_id: "theme-b".into(),
                theme: Some(crate::ops::ThemeSnapshot {
                    id: "theme-b".into(),
                    name: "Beta".into(),
                    colors: colors_b,
                    is_custom: Some(true),
                }),
            },
        );

        let outcome = merge(&SyncedState::default(), &[op_a, op_b], BUILD);
        assert!(outcome.state.custom_themes.contains_key("theme-a"));
        assert!(outcome.state.custom_themes.contains_key("theme-b"));
        assert_eq!(outcome.changes.len(), 2);
    }

    #[test]
    fn pinned_order_and_loudness_use_hlc_lww() {
        let dev_a = DeviceId::new("dev-a");
        let dev_b = DeviceId::new("dev-b");
        let older_order = SyncOp::new(
            OpId::new("op-1"),
            dev_a.clone(),
            Hlc::new(100, 0, dev_a),
            SyncPayload::SetPinnedOrder {
                order: vec![("album".into(), "alb:1".into())],
            },
        );
        let newer_order = SyncOp::new(
            OpId::new("op-2"),
            dev_b.clone(),
            Hlc::new(200, 0, dev_b.clone()),
            SyncPayload::SetPinnedOrder {
                order: vec![
                    ("artist".into(), "art:1".into()),
                    ("album".into(), "alb:1".into()),
                ],
            },
        );
        let loudness_op = SyncOp::new(
            OpId::new("op-3"),
            dev_b.clone(),
            Hlc::new(300, 0, dev_b),
            SyncPayload::SetLoudnessSettings {
                settings: crate::ops::LoudnessSettingsSnapshot {
                    enabled: true,
                    target_lufs: -14.0,
                    mode: "album".into(),
                    fallback_gain_db: -2.0,
                },
            },
        );

        let outcome = merge(
            &SyncedState::default(),
            &[newer_order, older_order, loudness_op],
            BUILD,
        );
        assert_eq!(
            outcome.state.pinned_order.unwrap().value,
            vec![
                ("artist".to_string(), "art:1".to_string()),
                ("album".to_string(), "alb:1".to_string()),
            ]
        );
        assert!(outcome.state.loudness_settings.unwrap().value.enabled);
    }

    #[test]
    fn merge_snapshot_merges_valid_sync_key_hints_and_defaults_older_snapshots() {
        let mut legacy_json = serde_json::to_value(SyncedState::default()).unwrap();
        legacy_json
            .as_object_mut()
            .unwrap()
            .remove("sync_key_hints");
        let legacy: SyncedState = serde_json::from_value(legacy_json).unwrap();
        assert!(legacy.sync_key_hints.is_empty());

        let mut remote = SyncedState::default();
        remote
            .sync_key_hints
            .insert("tag:abc".into(), "aud:123".into());
        remote
            .sync_key_hints
            .insert("bad:key".into(), "aud:999".into());
        remote
            .sync_key_hints
            .insert("tag:xyz".into(), "bad:val".into());

        let outcome = merge_snapshot(&legacy, &remote, &DeviceId::new("dev-b"));
        assert_eq!(outcome.state.sync_key_hints.len(), 1);
        assert_eq!(
            outcome
                .state
                .sync_key_hints
                .get("tag:abc")
                .map(String::as_str),
            Some("aud:123")
        );
    }
}
