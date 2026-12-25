use crate::clock::{DeviceId, Hlc};
use crate::ops::{
    is_unstamped, AlbumProfileField, ArtistProfileField, DbVersion, EqPresetSnapshot, LocalChange,
    LoudnessSettingsSnapshot, MusicSourceSnapshot, OpId, PlaylistSnapshot, RadioStationSnapshot,
    SmartPlaylistSnapshot, SyncKey, SyncOp, SyncPayload, ThemeSnapshot,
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
    /// Ops this build may not apply yet, waiting for a [`crate::MergeSession`]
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
    /// Only the device itself can say this: [`crate::MergeSession::merge_uploaded`] sets it,
    /// and [`crate::merge_snapshot`] takes it from that device's snapshot.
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
        let mut max = self.deferred_ops.values().map(|op| &op.hlc).max();
        self.for_each_register(|hlc, _| max = max.max(Some(hlc)));
        max.cloned()
    }

    /// Visits every LWW register with its clock and the write that would set it.
    ///
    /// This is the one list of register domains: the destructuring names every
    /// field, so a new one doesn't compile until it is placed here.
    pub(crate) fn for_each_register<'a>(
        &'a self,
        mut visit: impl FnMut(&'a Hlc, &dyn Fn() -> SyncPayload),
    ) {
        let Self {
            // Not registers.
            seen_op_ids: _,
            deferred_ops: _,
            min_writer_version: _,
            device_plays: _,
            device_skips: _,
            counted_through: _,
            play_history: _,
            sync_key_hints: _,
            last_played,
            song_ratings,
            album_ratings,
            playlists,
            smart_playlists,
            song_tags,
            artist_tags,
            artist_profiles,
            album_profiles,
            pinned_items,
            pinned_order,
            custom_themes,
            loudness_settings,
            eq_presets,
            radio_stations,
            music_sources,
            lyric_offsets,
            stats_exclusions,
            dismissals,
            settings,
        } = self;
        macro_rules! each {
            ($registers:expr, |$key:pat_param, $value:ident| $write:expr) => {
                for (key, register) in $registers {
                    visit(&register.hlc, &|| {
                        let $key = key.clone();
                        let $value = register.value.clone();
                        $write
                    });
                }
            };
        }
        macro_rules! one {
            ($register:expr, |$value:ident| $write:expr) => {
                if let Some(register) = $register {
                    visit(&register.hlc, &|| {
                        let $value = register.value.clone();
                        $write
                    });
                }
            };
        }
        use SyncPayload as P;

        each!(last_played, |sync_key, played_at_ms| P::SetLastPlayed {
            sync_key,
            played_at_ms
        });
        each!(song_ratings, |sync_key, rating| P::SetSongRating {
            sync_key,
            rating
        });
        each!(album_ratings, |album_key, rating| P::SetAlbumRating {
            album_key,
            rating
        });
        each!(playlists, |playlist_id, value| match value {
            Some(snapshot) => P::PutPlaylist {
                playlist_id,
                snapshot
            },
            None => P::DeletePlaylist { playlist_id },
        });
        each!(smart_playlists, |playlist_id, value| match value {
            Some(snapshot) => P::PutSmartPlaylist {
                playlist_id,
                snapshot
            },
            None => P::DeleteSmartPlaylist { playlist_id },
        });
        each!(song_tags, |(sync_key, tag), present| P::SetSongTag {
            sync_key,
            tag,
            present
        });
        each!(artist_tags, |(artist_key, tag), present| P::SetArtistTag {
            artist_key,
            tag,
            present
        });
        each!(artist_profiles, |(artist_key, field), value| {
            P::SetArtistProfileField {
                artist_key,
                field,
                value,
            }
        });
        each!(album_profiles, |(album_key, field), value| {
            P::SetAlbumProfileField {
                album_key,
                field,
                value,
            }
        });
        each!(pinned_items, |(kind, item_key), pinned| P::SetPinnedItem {
            kind,
            item_key,
            pinned
        });
        one!(pinned_order, |order| P::SetPinnedOrder { order });
        each!(custom_themes, |theme_id, theme| P::SetCustomTheme {
            theme_id,
            theme
        });
        one!(loudness_settings, |settings| P::SetLoudnessSettings {
            settings
        });
        each!(eq_presets, |preset_id, preset| P::SetEqPreset {
            preset_id,
            preset
        });
        each!(radio_stations, |station_uuid, station| P::SetRadioStation {
            station_uuid,
            station
        });
        each!(music_sources, |source_key, source| P::SetMusicSource {
            source_key,
            source
        });
        each!(lyric_offsets, |sync_key, offset_ms| P::SetLyricOffset {
            sync_key,
            offset_ms
        });
        each!(stats_exclusions, |sync_key, excluded| {
            P::SetStatsExclusion { sync_key, excluded }
        });
        each!(dismissals, |dismissal_key, dismissed| P::SetDismissal {
            dismissal_key,
            dismissed
        });
        each!(settings, |key, value| P::SetSetting { key, value });
    }

    /// The change that binds each custom cover this state knows of.
    fn cover_bindings(&self) -> impl Iterator<Item = LocalChange> + '_ {
        let playlists = self.playlists.iter().filter_map(|(id, register)| {
            Some(LocalChange::PutPlaylist {
                playlist_id: id.clone(),
                snapshot: register.value.clone()?,
            })
        });
        let smart_playlists = self.smart_playlists.iter().filter_map(|(id, register)| {
            Some(LocalChange::PutSmartPlaylist {
                playlist_id: id.clone(),
                snapshot: register.value.clone()?,
            })
        });
        let stations =
            self.radio_stations
                .iter()
                .map(|(uuid, register)| LocalChange::SetRadioStation {
                    station_uuid: uuid.clone(),
                    station: register.value.clone(),
                });
        let artists = self
            .artist_profiles
            .iter()
            .filter(|((_, field), _)| *field == ArtistProfileField::CustomCoverHash)
            .map(
                |((artist_key, field), register)| LocalChange::SetArtistProfileField {
                    artist_key: artist_key.clone(),
                    field: field.clone(),
                    value: register.value.clone(),
                },
            );
        let albums = self
            .album_profiles
            .iter()
            .filter(|((_, field), _)| *field == AlbumProfileField::CustomCoverHash)
            .map(
                |((album_key, field), register)| LocalChange::SetAlbumProfileField {
                    album_key: album_key.clone(),
                    field: field.clone(),
                    value: register.value.clone(),
                },
            );
        playlists
            .chain(smart_playlists)
            .chain(stations)
            .chain(artists)
            .chain(albums)
    }

    /// The hashes of every custom cover this state refers to.
    pub fn referenced_cover_hashes(&self) -> BTreeSet<String> {
        self.cover_bindings()
            .flat_map(|change| {
                change
                    .referenced_cover_hashes()
                    .into_iter()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The changes to apply again now that the covers in `downloaded` have
    /// arrived, for whatever `existing` doesn't already bind.
    pub fn cover_retry_changes(
        &self,
        existing: &[LocalChange],
        downloaded: &BTreeSet<String>,
    ) -> Vec<LocalChange> {
        let bound: BTreeSet<_> = existing
            .iter()
            .filter_map(LocalChange::cover_target)
            .collect();
        self.cover_bindings()
            .filter(|change| {
                change
                    .referenced_cover_hashes()
                    .iter()
                    .any(|hash| downloaded.contains(*hash))
                    && change
                        .cover_target()
                        .is_some_and(|target| !bound.contains(&target))
            })
            .collect()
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
