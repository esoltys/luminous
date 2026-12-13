use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// Stable identifier for a Luminous installation/device.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub String);

impl DeviceId {
    /// Creates a new [`DeviceId`] from any non-empty string.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Generates a fresh random UUID-based [`DeviceId`].
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// Returns the underlying string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Hybrid Logical Clock timestamp providing a total causal order across devices.
///
/// Ordered lexicographically by `(wall_ms, counter, device_id)`.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct Hlc {
    pub wall_ms: u64,
    pub counter: u16,
    pub device_id: DeviceId,
}

impl Hlc {
    /// Creates a new [`Hlc`] timestamp.
    pub fn new(wall_ms: u64, counter: u16, device_id: DeviceId) -> Self {
        Self {
            wall_ms,
            counter,
            device_id,
        }
    }
}

/// Thread-safe Hybrid Logical Clock generator for a single device.
pub struct HlcClock {
    device_id: DeviceId,
    state: Mutex<(u64, u16)>,
}

impl HlcClock {
    /// Creates a new clock for `device_id`, optionally seeded from a persisted [`Hlc`].
    pub fn new(device_id: DeviceId, last_seen: Option<&Hlc>) -> Self {
        let initial = last_seen.map_or((0, 0), |h| (h.wall_ms, h.counter));
        Self {
            device_id,
            state: Mutex::new(initial),
        }
    }

    /// Returns the device id associated with this clock.
    pub fn device_id(&self) -> &DeviceId {
        &self.device_id
    }

    /// Advances the clock for a local event using the current system wall time.
    pub fn tick(&self) -> Hlc {
        self.tick_at(now_epoch_ms())
    }

    /// Advances the clock for a local event at an explicit `physical_ms` (useful in tests).
    pub fn tick_at(&self, physical_ms: u64) -> Hlc {
        let mut guard = self.state.lock();
        let (last_ms, last_counter) = *guard;
        let (wall_ms, counter) = if physical_ms > last_ms {
            (physical_ms, 0)
        } else {
            (last_ms, last_counter.saturating_add(1))
        };
        *guard = (wall_ms, counter);
        Hlc::new(wall_ms, counter, self.device_id.clone())
    }

    /// Updates the local clock upon observing a remote [`Hlc`] timestamp.
    pub fn observe(&self, remote: &Hlc) -> Hlc {
        self.observe_at(remote, now_epoch_ms())
    }

    /// Updates the local clock upon observing `remote` at an explicit `physical_ms`.
    pub fn observe_at(&self, remote: &Hlc, physical_ms: u64) -> Hlc {
        let mut guard = self.state.lock();
        let (last_ms, last_counter) = *guard;
        let max_ms = physical_ms.max(last_ms).max(remote.wall_ms);
        let counter = if max_ms == last_ms && max_ms == remote.wall_ms {
            last_counter.max(remote.counter).saturating_add(1)
        } else if max_ms == last_ms {
            last_counter.saturating_add(1)
        } else if max_ms == remote.wall_ms {
            remote.counter.saturating_add(1)
        } else {
            0
        };
        *guard = (max_ms, counter);
        Hlc::new(max_ms, counter, self.device_id.clone())
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_is_strictly_monotonic_even_when_wall_clock_stalls_or_regresses() {
        let clock = HlcClock::new(DeviceId::new("dev-a"), None);
        let t1 = clock.tick_at(1000);
        let t2 = clock.tick_at(1000);
        let t3 = clock.tick_at(900);
        let t4 = clock.tick_at(1005);

        assert!(t1 < t2);
        assert!(t2 < t3);
        assert!(t3 < t4);
        assert_eq!(t3.wall_ms, 1000);
        assert_eq!(t3.counter, 2);
        assert_eq!(t4.wall_ms, 1005);
        assert_eq!(t4.counter, 0);
    }

    #[test]
    fn observe_advances_past_remote_clock() {
        let clock = HlcClock::new(DeviceId::new("dev-a"), None);
        let _ = clock.tick_at(1000);
        let remote = Hlc::new(5000, 7, DeviceId::new("dev-b"));
        let observed = clock.observe_at(&remote, 1000);
        assert!(observed > remote);
        assert_eq!(observed.wall_ms, 5000);
        assert_eq!(observed.counter, 8);
    }
}
