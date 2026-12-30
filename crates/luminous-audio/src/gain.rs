//! Gains that glide: the fade envelope and loudness gain.

use parking_lot::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// A multiplier that can glide. Control threads say where it should go; the output callback
/// moves it there one frame at a time as it renders, so a ramp is exactly as long as the audio
/// it covers and needs no thread of its own. A ramp therefore stands still while no callback runs.
pub(crate) struct RampedGain {
    /// The multiplier as of the last write or rendered buffer, for readers that must not lock.
    value: AtomicU32,
    ramp: Mutex<Ramp>,
}

struct Ramp {
    gain: f32,
    target: f32,
    /// Length of a ramp the callback hasn't started: only it knows the sample rate.
    pending_ms: u64,
    /// Frames still to go.
    frames_left: u64,
}

impl Ramp {
    fn jump(&mut self, gain: f32) {
        *self = Ramp {
            gain,
            target: gain,
            pending_ms: 0,
            frames_left: 0,
        };
    }

    fn start(&mut self, sample_rate: u32) {
        if self.pending_ms > 0 {
            self.frames_left = (self.pending_ms * u64::from(sample_rate) / 1000).max(1);
            self.pending_ms = 0;
        }
    }

    /// Moves `frames` further along the straight line to the target.
    fn advance(&mut self, frames: u64) {
        if self.frames_left == 0 {
            return;
        }
        if frames >= self.frames_left {
            self.jump(self.target);
        } else {
            self.gain += (self.target - self.gain) * (frames as f32 / self.frames_left as f32);
            self.frames_left -= frames;
        }
    }
}

impl RampedGain {
    /// Creates a gain initialized to `initial`.
    pub(crate) fn new(initial: f32) -> Self {
        let mut ramp = Ramp {
            gain: 0.0,
            target: 0.0,
            pending_ms: 0,
            frames_left: 0,
        };
        ramp.jump(initial);
        Self {
            value: AtomicU32::new(initial.to_bits()),
            ramp: Mutex::new(ramp),
        }
    }

    /// Reads the current multiplier.
    pub(crate) fn get(&self) -> f32 {
        f32::from_bits(self.value.load(Ordering::Relaxed))
    }

    fn publish(&self, gain: f32) {
        self.value.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Immediately stores `value`, ending any ramp.
    pub(crate) fn set(&self, value: f32) {
        let mut ramp = self.ramp.lock();
        ramp.jump(value);
        self.publish(value);
    }

    /// Ends any ramp where it has got to.
    pub(super) fn cancel_ramp(&self) {
        let mut ramp = self.ramp.lock();
        let gain = ramp.gain;
        ramp.jump(gain);
    }

    /// Glides from `start` to `target` over `duration_ms` of rendered audio, replacing any ramp
    /// in progress. A zero duration or an imperceptible change lands on `target` at once.
    pub(crate) fn ramp(&self, start: f32, target: f32, duration_ms: u64) {
        if duration_ms == 0 || (target - start).abs() < f32::EPSILON {
            self.set(target);
            return;
        }
        let mut ramp = self.ramp.lock();
        *ramp = Ramp {
            gain: start,
            target,
            pending_ms: duration_ms,
            frames_left: 0,
        };
        self.publish(start);
    }

    /// Glides from the current level to `target`.
    pub(crate) fn ramp_to(&self, target: f32, duration_ms: u64) {
        self.ramp(self.get(), target, duration_ms);
    }

    /// Whether a ramp still has audio to cover.
    pub(super) fn is_ramping(&self) -> bool {
        let ramp = self.ramp.lock();
        ramp.pending_ms > 0 || ramp.frames_left > 0
    }

    /// The callback's hold on the gain for one buffer, or `None` while a control thread is
    /// writing it. Never blocks or allocates.
    pub(super) fn for_callback(&self) -> Option<CallbackGain<'_>> {
        Some(CallbackGain {
            ramp: self.ramp.try_lock()?,
            owner: self,
        })
    }
}

/// See [`RampedGain::for_callback`]. Dropping it publishes where the ramp got to.
pub(super) struct CallbackGain<'a> {
    ramp: parking_lot::MutexGuard<'a, Ramp>,
    owner: &'a RampedGain,
}

impl CallbackGain<'_> {
    /// Multiplies interleaved `samples` by the gain, moving it one frame at a time. Leaves them
    /// untouched at unity, and returns whether it changed any level.
    pub(super) fn apply(&mut self, samples: &mut [f32], channels: usize, sample_rate: u32) -> bool {
        self.ramp.start(sample_rate);
        let channels = channels.max(1);
        let mut changed = false;
        let mut done = 0;
        while self.ramp.frames_left > 0 && done < samples.len() {
            self.ramp.advance(1);
            let gain = self.ramp.gain;
            let end = (done + channels).min(samples.len());
            for sample in &mut samples[done..end] {
                *sample *= gain;
            }
            done = end;
            changed = true;
        }
        if self.ramp.gain != 1.0 {
            for sample in &mut samples[done..] {
                *sample *= self.ramp.gain;
            }
            changed = true;
        }
        changed
    }

    /// Time that passed with nothing to play (an underrun): the ramp keeps to it.
    pub(super) fn pass(&mut self, frames: usize, sample_rate: u32) {
        self.ramp.start(sample_rate);
        self.ramp.advance(frames as u64);
    }

    pub(super) fn jump(&mut self, gain: f32) {
        self.ramp.jump(gain);
    }
}

impl Drop for CallbackGain<'_> {
    fn drop(&mut self) {
        self.owner.publish(self.ramp.gain);
    }
}

// ---------------------------------------------------------------------------
// Control messages sent to the decode thread
// ---------------------------------------------------------------------------
