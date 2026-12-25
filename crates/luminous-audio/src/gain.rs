//! Gains that glide: the fade envelope and loudness gain.

use super::*;

/// Step count and per-step sleep duration for a gain ramp spread over
/// `duration_ms` in ~10ms increments. Shared by `RampedGain::ramp` and
/// `RampedGain::fade_out_then`.
pub(super) fn ramp_steps(duration_ms: u64) -> (u64, std::time::Duration) {
    let steps = (duration_ms / 10).max(1);
    let step_dur = std::time::Duration::from_millis(duration_ms / steps);
    (steps, step_dur)
}

/// Linear interpolation from `start_gain` to `end_gain` at step `i` of
/// `steps` total (`i == steps` yields exactly `end_gain`).
pub(super) fn ramp_gain_at_step(start_gain: f32, end_gain: f32, steps: u64, i: u64) -> f32 {
    let t = i as f32 / steps as f32;
    start_gain + (end_gain - start_gain) * t
}

/// An atomic `f32` multiplier paired with a monotonic generation counter so
/// any newer write or ramp cancels an older background ramp in flight.
pub(crate) struct RampedGain {
    pub(super) value: AtomicU32,
    pub(super) generation: AtomicU64,
}

impl RampedGain {
    /// Creates a gain initialized to `initial`.
    pub(crate) fn new(initial: f32) -> Self {
        Self {
            value: AtomicU32::new(initial.to_bits()),
            generation: AtomicU64::new(0),
        }
    }

    /// Reads the current multiplier. Allocation-free for the audio callback.
    pub(crate) fn get(&self) -> f32 {
        f32::from_bits(self.value.load(Ordering::Relaxed))
    }

    /// Immediately stores `value` and cancels any in-flight ramp so an older
    /// background ramp cannot overwrite it.
    pub(crate) fn set(&self, value: f32) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.value.store(value.to_bits(), Ordering::Relaxed);
    }

    /// Bumps the generation without changing `value`, stopping any ramp in flight.
    pub(super) fn cancel_ramp(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Glides from `start` to `target` over `duration_ms` on a background
    /// thread named `thread_name`. Immediately sets `start` and bumps the
    /// generation; lands on `target` immediately when `duration_ms == 0`, the
    /// change is below `f32::EPSILON`, or the worker thread cannot be spawned.
    pub(crate) fn ramp(
        self: &Arc<Self>,
        start: f32,
        target: f32,
        duration_ms: u64,
        thread_name: &'static str,
    ) {
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.value.store(start.to_bits(), Ordering::Relaxed);

        if duration_ms == 0 || (target - start).abs() < f32::EPSILON {
            self.value.store(target.to_bits(), Ordering::Relaxed);
            return;
        }

        let gain = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                let (steps, step_dur) = ramp_steps(duration_ms);
                for i in 0..=steps {
                    if gain.generation.load(Ordering::Acquire) != generation {
                        return;
                    }
                    let g = ramp_gain_at_step(start, target, steps, i);
                    gain.value.store(g.to_bits(), Ordering::Relaxed);
                    std::thread::sleep(step_dur);
                }
            });
        if spawned.is_err() {
            // No thread to ramp on: land on target immediately.
            self.value.store(target.to_bits(), Ordering::Relaxed);
        }
    }

    /// Ramps the multiplier down from its current level to `0.0` over
    /// `duration_ms`, runs `then` (pause or stop the stream), and restores it
    /// to `1.0` via `set(1.0)`. Bumps generation so any in-flight fade-in ramp
    /// is cleanly cancelled. With no duration the multiplier is reset to `1.0`
    /// at once, so an instant pause stays bit-identical to playing up to that
    /// point.
    pub(crate) fn fade_out_then(&self, duration_ms: u64, then: impl FnOnce()) {
        if duration_ms == 0 {
            self.set(1.0);
            then();
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let start = self.get();
        let (steps, step_dur) = ramp_steps(duration_ms);
        for i in 0..=steps {
            if self.generation.load(Ordering::Acquire) != generation {
                break;
            }
            let g = ramp_gain_at_step(start, 0.0, steps, i);
            self.value.store(g.to_bits(), Ordering::Relaxed);
            std::thread::sleep(step_dur);
        }
        then();
        self.set(1.0);
    }
}

// ---------------------------------------------------------------------------
// Control messages sent to the decode thread
// ---------------------------------------------------------------------------
