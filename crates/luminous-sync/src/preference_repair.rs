//! Restores preferences that a new PC's first sync replaced with its untouched
//! defaults (luminous #2979).
//!
//! Versions before the fix queued every setting, the loudness row and the pins
//! before pulling, so a fresh profile outranked real choices. That can only be
//! undone while the sync folder still holds both sides, and only when the
//! culprit can be told apart from a user's own change:
//!
//! - its folder has never been compacted, so its ops are its whole history;
//! - its initial export carried default loudness and no pin but the default
//!   ones. That export is the burst of ops ending at the first loudness op
//!   (which it queued last), and it includes `language_tags`, which no later
//!   edit writes and fixed versions don't publish beside default loudness.

use std::collections::{BTreeMap, BTreeSet};

use crate::clock::Hlc;
use crate::ops::{LocalChange, LoudnessSettingsSnapshot, SyncOp, SyncPayload};
use crate::state::{LwwRegister, SyncedState};

/// Everything one device's sync folder still holds.
#[derive(Default)]
pub struct DeviceHistory {
    pub ops: Vec<SyncOp>,
    pub snapshots: Vec<SyncedState>,
}

/// What a profile holds before its user touches it.
pub struct UntouchedProfile<'a> {
    pub loudness: LoudnessSettingsSnapshot,
    /// `(kind, item_key)` of the pins seeded on first launch.
    pub pins: &'a [(&'a str, &'a str)],
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Setting(String),
    Loudness,
    Pin(String, String),
    PinOrder,
}

#[derive(Clone, PartialEq)]
enum Value {
    Setting(serde_json::Value),
    Loudness(LoudnessSettingsSnapshot),
    Pinned(bool),
    Order(Vec<(String, String)>),
}

/// The initial export queues its ops back to back; a longer pause between two
/// ops means they came from separate actions.
const EXPORT_BURST_GAP_MS: u64 = 10_000;

/// Comma-separated progress lists, restored as a union so no step is replayed.
const PROGRESS_KEY: &str = "walkthrough_seen_steps";

/// The changes that put back what an untouched profile overwrote. Empty once
/// they have been applied and published, since they then win on their own.
pub fn repair_preferences(
    devices: &[DeviceHistory],
    untouched: &UntouchedProfile<'_>,
) -> Vec<LocalChange> {
    let mut registers: BTreeMap<Key, Vec<(Hlc, Value)>> = BTreeMap::new();
    let mut suspects: BTreeSet<Hlc> = BTreeSet::new();

    for device in devices {
        let mut ops: Vec<&SyncOp> = device.ops.iter().collect();
        ops.sort_by(|a, b| a.hlc.cmp(&b.hlc));
        for op in &ops {
            if let Some((key, value)) = preference(&op.payload) {
                registers
                    .entry(key)
                    .or_default()
                    .push((op.hlc.clone(), value));
            }
        }
        for snapshot in &device.snapshots {
            collect_snapshot(snapshot, &mut registers);
        }
        if device.snapshots.is_empty() {
            suspects.extend(untouched_export(&ops, untouched));
        }
    }

    let real_pins_since = registers
        .iter()
        .filter(|(key, _)| matches!(key, Key::Pin(..)))
        .flat_map(|(_, values)| values)
        .filter(|(hlc, _)| !suspects.contains(hlc))
        .map(|(hlc, _)| hlc)
        .min()
        .cloned();

    registers
        .into_iter()
        .filter_map(|(key, values)| {
            let (winner_hlc, winner) = values.iter().max_by(|a, b| a.0.cmp(&b.0))?;
            if !suspects.contains(winner_hlc) {
                return None;
            }
            let earlier = values
                .iter()
                .filter(|(hlc, _)| !suspects.contains(hlc) && hlc < winner_hlc)
                .max_by(|a, b| a.0.cmp(&b.0))
                .map(|(_, value)| value.clone());
            let restored = match (&key, earlier) {
                (Key::Setting(name), Some(Value::Setting(old))) if name == PROGRESS_KEY => {
                    let Value::Setting(new) = winner else {
                        return None;
                    };
                    Value::Setting(union(&old, new))
                }
                (_, Some(old)) => old,
                // A PC with pins of its own that never mentions a default one
                // had removed it before sync was switched on.
                (Key::Pin(kind, item), None)
                    if untouched.pins.contains(&(kind.as_str(), item.as_str()))
                        && real_pins_since.as_ref().is_some_and(|hlc| hlc < winner_hlc) =>
                {
                    Value::Pinned(false)
                }
                (_, None) => return None,
            };
            (restored != *winner).then(|| change(key, restored))?
        })
        .collect()
}

/// The HLCs of `ops`' initial export, if it came from an untouched profile.
fn untouched_export(ops: &[&SyncOp], untouched: &UntouchedProfile<'_>) -> Vec<Hlc> {
    let Some(end) = ops
        .iter()
        .position(|op| matches!(op.payload, SyncPayload::SetLoudnessSettings { .. }))
    else {
        return Vec::new();
    };
    let mut start = end;
    while start > 0 && ops[start].hlc.wall_ms - ops[start - 1].hlc.wall_ms <= EXPORT_BURST_GAP_MS {
        start -= 1;
    }
    let export = &ops[start..=end];
    if !export.iter().any(
        |op| matches!(&op.payload, SyncPayload::SetSetting { key, .. } if key == "language_tags"),
    ) {
        return Vec::new();
    }
    let chose_something = export.iter().any(|op| match &op.payload {
        SyncPayload::SetLoudnessSettings { settings } => *settings != untouched.loudness,
        SyncPayload::SetPinnedItem {
            kind,
            item_key,
            pinned: true,
        } => !untouched.pins.contains(&(kind.as_str(), item_key.as_str())),
        _ => false,
    });
    if chose_something {
        return Vec::new();
    }
    export.iter().map(|op| op.hlc.clone()).collect()
}

fn preference(payload: &SyncPayload) -> Option<(Key, Value)> {
    Some(match payload {
        SyncPayload::SetSetting { key, value } => {
            (Key::Setting(key.clone()), Value::Setting(value.clone()))
        }
        SyncPayload::SetLoudnessSettings { settings } => {
            (Key::Loudness, Value::Loudness(settings.clone()))
        }
        SyncPayload::SetPinnedItem {
            kind,
            item_key,
            pinned,
        } => (
            Key::Pin(kind.clone(), item_key.clone()),
            Value::Pinned(*pinned),
        ),
        SyncPayload::SetPinnedOrder { order } => (Key::PinOrder, Value::Order(order.clone())),
        _ => return None,
    })
}

fn collect_snapshot(state: &SyncedState, registers: &mut BTreeMap<Key, Vec<(Hlc, Value)>>) {
    fn add<V: Clone>(
        registers: &mut BTreeMap<Key, Vec<(Hlc, Value)>>,
        key: Key,
        register: &LwwRegister<V>,
        value: impl FnOnce(V) -> Value,
    ) {
        registers
            .entry(key)
            .or_default()
            .push((register.hlc.clone(), value(register.value.clone())));
    }

    for (key, r) in &state.settings {
        add(registers, Key::Setting(key.clone()), r, Value::Setting);
    }
    if let Some(r) = &state.loudness_settings {
        add(registers, Key::Loudness, r, Value::Loudness);
    }
    for ((kind, item), r) in &state.pinned_items {
        add(
            registers,
            Key::Pin(kind.clone(), item.clone()),
            r,
            Value::Pinned,
        );
    }
    if let Some(r) = &state.pinned_order {
        add(registers, Key::PinOrder, r, Value::Order);
    }
}

fn union(old: &serde_json::Value, new: &serde_json::Value) -> serde_json::Value {
    let mut steps: Vec<&str> = Vec::new();
    for list in [old, new] {
        for step in list.as_str().unwrap_or_default().split(',') {
            if !step.is_empty() && !steps.contains(&step) {
                steps.push(step);
            }
        }
    }
    serde_json::Value::String(steps.join(","))
}

fn change(key: Key, value: Value) -> Option<LocalChange> {
    Some(match (key, value) {
        (Key::Setting(key), Value::Setting(value)) => LocalChange::SetSetting { key, value },
        (Key::Loudness, Value::Loudness(settings)) => LocalChange::SetLoudnessSettings { settings },
        (Key::Pin(kind, item_key), Value::Pinned(pinned)) => LocalChange::SetPinnedItem {
            kind,
            item_key,
            pinned,
        },
        (Key::PinOrder, Value::Order(order)) => LocalChange::SetPinnedOrder { order },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceId, OpId};

    const PINS: &[(&str, &str)] = &[("auto_playlist", "favourites")];

    fn loudness(enabled: bool) -> LoudnessSettingsSnapshot {
        LoudnessSettingsSnapshot {
            enabled,
            target_lufs: -16.0,
            mode: "track".into(),
            fallback_gain_db: -6.0,
        }
    }

    fn history(device: &str, wall_ms: u64, changes: Vec<LocalChange>) -> DeviceHistory {
        let ops = changes
            .into_iter()
            .enumerate()
            .map(|(i, change)| {
                SyncOp::new(
                    OpId::generate(),
                    DeviceId::new(device),
                    Hlc::new(wall_ms + i as u64, 0, DeviceId::new(device)),
                    SyncPayload::from_local_change(&change).unwrap(),
                )
            })
            .collect();
        DeviceHistory {
            ops,
            snapshots: Vec::new(),
        }
    }

    fn language(value: &str) -> LocalChange {
        LocalChange::SetSetting {
            key: "language".into(),
            value: value.into(),
        }
    }

    fn tags() -> LocalChange {
        LocalChange::SetSetting {
            key: "language_tags".into(),
            value: "1".into(),
        }
    }

    fn export(value: &str, loudness_on: bool) -> Vec<LocalChange> {
        vec![
            language(value),
            tags(),
            LocalChange::SetLoudnessSettings {
                settings: loudness(loudness_on),
            },
        ]
    }

    fn repair(devices: &[DeviceHistory]) -> Vec<LocalChange> {
        repair_preferences(
            devices,
            &UntouchedProfile {
                loudness: loudness(false),
                pins: PINS,
            },
        )
    }

    #[test]
    fn restores_what_an_untouched_profile_overwrote() {
        let real = history("a", 100, export("en-CA", true));
        let mut fresh = export("en-US", false);
        fresh.insert(
            0,
            LocalChange::SetPinnedItem {
                kind: "auto_playlist".into(),
                item_key: "favourites".into(),
                pinned: true,
            },
        );

        assert_eq!(
            repair(&[real, history("b", 200, fresh)]),
            vec![
                language("en-CA"),
                LocalChange::SetLoudnessSettings {
                    settings: loudness(true),
                },
            ]
        );
    }

    #[test]
    fn leaves_later_choices_and_compacted_folders_alone() {
        // Changed by hand after the export.
        let mut chosen = history("b", 200, export("en-US", false));
        chosen
            .ops
            .extend(history("b", 300, vec![language("fr")]).ops);
        assert_eq!(
            repair(&[history("a", 100, export("en-CA", false)), chosen]),
            Vec::new()
        );

        let mut compacted = history("b", 200, export("en-US", false));
        compacted.snapshots.push(SyncedState::default());
        assert_eq!(
            repair(&[history("a", 100, export("en-CA", true)), compacted]),
            Vec::new()
        );
    }

    #[test]
    fn edits_made_on_a_fixed_version_are_not_mistaken_for_an_export() {
        // Joined a sync with loudness on, then chose a language and, much
        // later or right after, turned loudness off.
        for later in [300, 100_000] {
            let mut edits = history("b", 200, vec![language("fr")]);
            edits.ops.extend(
                history(
                    "b",
                    later,
                    vec![LocalChange::SetLoudnessSettings {
                        settings: loudness(false),
                    }],
                )
                .ops,
            );
            assert_eq!(
                repair(&[history("a", 100, export("en-CA", true)), edits]),
                Vec::new()
            );
        }
    }

    #[test]
    fn a_second_pc_that_chose_something_is_not_overridden() {
        let second = history("b", 200, export("fr", true));
        assert_eq!(
            repair(&[history("a", 100, export("en-CA", false)), second]),
            Vec::new()
        );
    }
}
