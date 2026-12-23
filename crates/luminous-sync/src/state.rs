use crate::clock::{DeviceId, Hlc};
use crate::ops::{
    is_unstamped, AlbumProfileField, ArtistProfileField, DbVersion, EqPresetSnapshot,
    LoudnessSettingsSnapshot, MusicSourceSnapshot, OpId, PlaylistSnapshot, RadioStationSnapshot,
    SmartPlaylistSnapshot, SyncKey, SyncOp, ThemeSnapshot,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A Last-Writer-Wins register ordered by [`Hlc`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwRegister<T> {
    pub value: T,
    pub hlc: Hlc,
}

/// An append-only play history entry.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct PlayHistoryEntry {
    pub sync_key: SyncKey,
    pub device_id: DeviceId,
    pub played_at_ms: u64,
    pub duration_played_ms: Option<u64>,
}

/// Returns `true` when `(tag_key, aud_key)` is a well-formed path-free hint
/// mapping a metadata key (`tag:...`) to an audio stream hash key (`aud:...`).
pub fn is_valid_sync_key_hint(tag_key: &str, aud_key: &str) -> bool {
    tag_key.starts_with("tag:") && aud_key.starts_with("aud:")
}

/// Complete, serialisable synced state maintained by `luminous-sync`.
///
/// Every collection is ordered (`BTreeMap` / `BTreeSet`) so state equality and
/// serialisation are deterministic regardless of operation delivery order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncedState {
    pub seen_op_ids: BTreeSet<OpId>,
    /// Ops this build may not apply yet, waiting for [`crate::release_held_ops`]
    /// in a build that may.
    pub deferred_ops: BTreeMap<OpId, SyncOp>,
    /// The highest [`SyncOp::min_writer_version`] merged into the values below.
    /// They no longer show which op set them, so an older build must hold this
    /// state as a whole.
    #[serde(default, skip_serializing_if = "is_unstamped")]
    pub min_writer_version: DbVersion,

    #[serde(with = "tuple_map")]
    pub device_plays: BTreeMap<(SyncKey, DeviceId), u64>,
    #[serde(with = "tuple_map")]
    pub device_skips: BTreeMap<(SyncKey, DeviceId), u64>,
    /// How far a device's counters above are known to go: every play and skip
    /// op it stamped up to this clock is already in them, so [`crate::merge`]
    /// must not add one again. A published snapshot drops `seen_op_ids`, so
    /// this is what stops its totals being counted twice.
    ///
    /// Only the device itself can say this: [`Self::mark_own_ops_counted`] sets
    /// it, and [`crate::merge_snapshot`] takes it from that device's snapshot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counted_through: BTreeMap<DeviceId, Hlc>,

    pub play_history: BTreeSet<PlayHistoryEntry>,
    pub last_played: BTreeMap<SyncKey, LwwRegister<u64>>,
    pub song_ratings: BTreeMap<SyncKey, LwwRegister<Option<u8>>>,
    pub album_ratings: BTreeMap<String, LwwRegister<Option<u8>>>,

    pub playlists: BTreeMap<String, LwwRegister<Option<PlaylistSnapshot>>>,
    pub smart_playlists: BTreeMap<String, LwwRegister<Option<SmartPlaylistSnapshot>>>,

    #[serde(with = "tuple_map")]
    pub song_tags: BTreeMap<(SyncKey, String), LwwRegister<bool>>,
    #[serde(with = "tuple_map")]
    pub artist_tags: BTreeMap<(String, String), LwwRegister<bool>>,

    #[serde(with = "tuple_map")]
    pub artist_profiles: BTreeMap<(String, ArtistProfileField), LwwRegister<Option<String>>>,
    #[serde(with = "tuple_map")]
    pub album_profiles: BTreeMap<(String, AlbumProfileField), LwwRegister<Option<String>>>,

    #[serde(with = "tuple_map")]
    pub pinned_items: BTreeMap<(String, String), LwwRegister<bool>>,
    #[serde(default)]
    pub pinned_order: Option<LwwRegister<Vec<(String, String)>>>,
    #[serde(default)]
    pub custom_themes: BTreeMap<String, LwwRegister<Option<ThemeSnapshot>>>,
    #[serde(default)]
    pub loudness_settings: Option<LwwRegister<LoudnessSettingsSnapshot>>,
    pub eq_presets: BTreeMap<String, LwwRegister<Option<EqPresetSnapshot>>>,
    pub radio_stations: BTreeMap<String, LwwRegister<Option<RadioStationSnapshot>>>,
    #[serde(default)]
    pub music_sources: BTreeMap<String, LwwRegister<Option<MusicSourceSnapshot>>>,
    pub lyric_offsets: BTreeMap<SyncKey, LwwRegister<i64>>,
    pub stats_exclusions: BTreeMap<SyncKey, LwwRegister<bool>>,
    pub dismissals: BTreeMap<String, LwwRegister<bool>>,
    pub settings: BTreeMap<String, LwwRegister<serde_json::Value>>,
    /// Optional path-free `tag:<sha256>` → `aud:<sha256>` hints so a second PC
    /// can prioritize hashing songs that have waiting synced state (#2967).
    /// Hints never substitute for verified `aud:` hashes when applying changes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sync_key_hints: BTreeMap<SyncKey, SyncKey>,
}

impl SyncedState {
    /// Whether any op waits for a newer build than `build`, so this state may be
    /// missing changes other devices have made.
    pub fn is_holding(&self, build: DbVersion) -> bool {
        self.deferred_ops
            .values()
            .any(|op| op.needs_newer_build(build))
    }

    /// Records that the counters include `ops`, this device's own, merged just
    /// now. Pass every batch a device uploads, in the order it uploads them: the
    /// clocks must only rise, or an op below the mark would never be counted.
    pub fn mark_own_ops_counted(&mut self, ops: &[SyncOp]) {
        for op in ops {
            if self.seen_op_ids.contains(&op.op_id) {
                raise_mark(&mut self.counted_through, &op.device_id, &op.hlc);
            }
        }
    }

    /// Whether `device`'s counters already include what it stamped `hlc`.
    pub(crate) fn is_counted(&self, device: &DeviceId, hlc: &Hlc) -> bool {
        self.counted_through
            .get(device)
            .is_some_and(|mark| hlc <= mark)
    }

    /// The part of this state for `publisher` to publish as a compacted snapshot.
    ///
    /// Leaves out `seen_op_ids` (they grow forever) and `deferred_ops`. Every
    /// device reads every other device's own folder, so relaying a held op or
    /// another device's counters adds nothing, and would count plays twice on a
    /// device that reads that folder afterwards.
    pub fn to_published_snapshot(&self, publisher: &DeviceId) -> Self {
        let own = |map: &BTreeMap<(SyncKey, DeviceId), u64>| {
            map.iter()
                .filter(|((_, device), _)| device == publisher)
                .map(|(key, count)| (key.clone(), *count))
                .collect()
        };
        Self {
            seen_op_ids: BTreeSet::new(),
            deferred_ops: BTreeMap::new(),
            device_plays: own(&self.device_plays),
            device_skips: own(&self.device_skips),
            counted_through: self
                .counted_through
                .get_key_value(publisher)
                .map(|(device, mark)| (device.clone(), mark.clone()))
                .into_iter()
                .collect(),
            ..self.clone()
        }
    }

    /// Returns the total play count for `sync_key` summed across all devices.
    pub fn total_plays(&self, sync_key: &str) -> u64 {
        self.device_plays
            .range((sync_key.to_string(), DeviceId::new(""))..)
            .take_while(|((k, _), _)| k == sync_key)
            .map(|(_, count)| *count)
            .sum()
    }

    /// Returns the total skip count for `sync_key` summed across all devices.
    pub fn total_skips(&self, sync_key: &str) -> u64 {
        self.device_skips
            .range((sync_key.to_string(), DeviceId::new(""))..)
            .take_while(|((k, _), _)| k == sync_key)
            .map(|(_, count)| *count)
            .sum()
    }

    /// Returns every `aud:` song sync key referenced by ratings, plays, skips,
    /// history, playlists, lyric offsets, or stats exclusions in this state.
    pub fn referenced_audio_keys(&self) -> BTreeSet<SyncKey> {
        let mut keys = BTreeSet::new();
        let mut push_aud = |k: &str| {
            if k.starts_with("aud:") {
                keys.insert(k.to_string());
            }
        };
        for (k, _) in self.device_plays.keys() {
            push_aud(k);
        }
        for (k, _) in self.device_skips.keys() {
            push_aud(k);
        }
        for entry in &self.play_history {
            push_aud(&entry.sync_key);
        }
        for k in self.last_played.keys() {
            push_aud(k);
        }
        for k in self.song_ratings.keys() {
            push_aud(k);
        }
        for reg in self.playlists.values() {
            if let Some(pl) = &reg.value {
                for k in &pl.song_keys {
                    push_aud(k);
                }
            }
        }
        for k in self.lyric_offsets.keys() {
            push_aud(k);
        }
        for k in self.stats_exclusions.keys() {
            push_aud(k);
        }
        keys
    }

    /// Returns the maximum [`Hlc`] across all LWW registers and deferred ops,
    /// used to seed [`crate::clock::HlcClock`] across restarts.
    pub fn max_hlc(&self) -> Option<Hlc> {
        fn max_in<K, V>(map: &BTreeMap<K, LwwRegister<V>>) -> Option<&Hlc> {
            map.values().map(|r| &r.hlc).max()
        }
        [
            max_in(&self.last_played),
            max_in(&self.song_ratings),
            max_in(&self.album_ratings),
            max_in(&self.playlists),
            max_in(&self.smart_playlists),
            max_in(&self.song_tags),
            max_in(&self.artist_tags),
            max_in(&self.artist_profiles),
            max_in(&self.album_profiles),
            max_in(&self.pinned_items),
            self.pinned_order.as_ref().map(|r| &r.hlc),
            max_in(&self.custom_themes),
            self.loudness_settings.as_ref().map(|r| &r.hlc),
            max_in(&self.eq_presets),
            max_in(&self.radio_stations),
            max_in(&self.music_sources),
            max_in(&self.lyric_offsets),
            max_in(&self.stats_exclusions),
            max_in(&self.dismissals),
            max_in(&self.settings),
            self.deferred_ops.values().map(|op| &op.hlc).max(),
        ]
        .into_iter()
        .flatten()
        .max()
        .cloned()
    }
}

/// Moves `device`'s mark in [`SyncedState::counted_through`] up to `hlc`,
/// never down.
pub(crate) fn raise_mark(marks: &mut BTreeMap<DeviceId, Hlc>, device: &DeviceId, hlc: &Hlc) {
    match marks.get_mut(device) {
        Some(mark) if *mark >= *hlc => {}
        Some(mark) => *mark = hlc.clone(),
        None => {
            marks.insert(device.clone(), hlc.clone());
        }
    }
}

/// Serializes `BTreeMap<K, V>` as a JSON array of `[K, V]` pairs so tuple keys
/// remain valid JSON while preserving `BTreeMap` ordering and lookup.
mod tuple_map {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<K, V, S>(map: &BTreeMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
    where
        K: Serialize,
        V: Serialize,
        S: Serializer,
    {
        let pairs: Vec<(&K, &V)> = map.iter().collect();
        pairs.serialize(serializer)
    }

    pub fn deserialize<'de, K, V, D>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
    where
        K: Ord + Deserialize<'de>,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        let pairs = Vec::<(K, V)>::deserialize(deserializer)?;
        Ok(pairs.into_iter().collect())
    }
}
