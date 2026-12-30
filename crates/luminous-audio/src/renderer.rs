//! The real-time output callback: ring buffer to device, through the gain chain.

use crate::{scope, timeline::SharedPlayout, AudioShared, NO_LOUDNESS_SWITCH, TRUE_PEAK_CEILING};
use ringbuf::traits::Consumer;
use std::sync::{atomic::Ordering, Arc};

/// Offset into a callback buffer of `played` samples, which starts at
/// played-sample index `played_before`, where a loudness switch scheduled at
/// `switch_at` takes effect; `None` if it lies beyond this buffer. The end is
/// inclusive so a switch landing exactly on a buffer boundary fires in the
/// buffer that reached it, before the decode thread can rebase the counter.
/// `speed` converts timeline samples to the buffer's output samples (#2142).
pub(super) fn loudness_switch_offset(
    switch_at: u64,
    played_before: u64,
    played: usize,
    speed: f32,
) -> Option<usize> {
    // `switch_at` and `played_before` are timeline samples; the buffer's
    // `played` samples cover `played * speed` of them.
    let covered = (played as f64 * speed as f64).round() as u64;
    if switch_at == NO_LOUDNESS_SWITCH || switch_at > played_before + covered {
        return None;
    }
    let offset = (switch_at.saturating_sub(played_before) as f64 / speed as f64).round() as usize;
    Some(offset.min(played))
}

/// The output callback's state: everything it reads, plus its preallocated
/// scratch. Kept out of the closure so the hot path can be driven (and timed)
/// without a CPAL device.
pub(crate) struct OutputRenderer {
    pub(crate) shared: Arc<AudioShared>,
    pub(crate) playout: SharedPlayout,
    pub(crate) mono_scratch: Vec<f32>,
    /// The vectorscope's fold to L/R for layouts other than stereo.
    pub(crate) stereo_scratch: Vec<f32>,
    pub(crate) sample_rate: u32,
    pub(crate) channels: u16,
}

impl OutputRenderer {
    /// A renderer whose callback bursts never exceed `max_block` samples
    /// (interleaved), with every scratch buffer reserved for that up front:
    /// the callback must never allocate.
    pub(crate) fn new(
        shared: Arc<AudioShared>,
        playout: SharedPlayout,
        sample_rate: u32,
        channels: u16,
        max_block: usize,
    ) -> Self {
        Self {
            shared,
            playout,
            // Built before the stream starts, never on the audio thread.
            // ast-grep-ignore: audio-callback-no-alloc
            mono_scratch: Vec::with_capacity(max_block),
            // Mono doubles into pairs; every other layout shrinks.
            // ast-grep-ignore: audio-callback-no-alloc
            stereo_scratch: Vec::with_capacity(2 * max_block),
            sample_rate,
            channels,
        }
    }

    /// Fill one device buffer from the ring buffer and run the gain chain.
    /// Runs on the real-time audio thread: never allocates or blocks.
    pub(crate) fn render(&mut self, output: &mut [f32]) {
        let vol = f32::from_bits(self.shared.volume.load(Ordering::Relaxed));
        let mut played = 0;

        // Non-blocking try_lock ensures CPAL callback never stalls. The lock is
        // held until the position is published, so a restart can't land in
        // between and have this buffer counted against it.
        let mut playout = self.playout.try_lock();
        let played_before = playout.as_ref().map_or(0, |p| p.timeline.played());
        // Read under the lock: a speed change restarts the ring first.
        let speed = f32::from_bits(self.shared.speed.load(Ordering::Relaxed));
        output.fill(0.0);
        if let Some(playout) = playout.as_mut() {
            for sample in output.iter_mut() {
                let Some(s) = playout.ring.try_pop() else {
                    break;
                };
                *sample = s;
                played += 1;
            }
        }

        // DSP chain: loudness gain → EQ preamp → EQ bands → fade
        // envelope → volume. Every stage is skipped when neutral, so
        // with the EQ disabled and all gains at 1.0 the decoded
        // samples reach the device untouched (bit-perfect).

        // 1) Per-track loudness normalization gain (#77). A switch
        // scheduled inside this buffer (crossfade start, #1238)
        // splits it: the old gain up to the switch sample, the new
        // one from there on.
        let channels = usize::from(self.channels).max(1);
        let idle_frames = (output.len() - played) / channels;
        // Without the ring there is no stream clock to measure it against.
        let switch_at = match playout {
            Some(_) => self.shared.loudness_switch_at.load(Ordering::Acquire),
            None => NO_LOUDNESS_SWITCH,
        };
        let normalized = match self.shared.loudness_gain.for_callback() {
            Some(mut loudness) => {
                let mut split = 0;
                let mut changed = false;
                if let Some(k) = loudness_switch_offset(switch_at, played_before, played, speed) {
                    if self
                        .shared
                        .loudness_switch_at
                        .compare_exchange(
                            switch_at,
                            NO_LOUDNESS_SWITCH,
                            Ordering::AcqRel,
                            Ordering::Relaxed,
                        )
                        .is_ok()
                    {
                        changed = loudness.apply(&mut output[..k], channels, self.sample_rate);
                        loudness.jump(f32::from_bits(
                            self.shared.loudness_switch_gain.load(Ordering::Relaxed),
                        ));
                        split = k;
                    }
                }
                changed |= loudness.apply(&mut output[split..played], channels, self.sample_rate);
                loudness.pass(idle_frames, self.sample_rate);
                changed
            }
            // A control thread is writing it: hold the last level for this buffer. A switch
            // due now lands at the start of the next one.
            None => scale(&mut output[..played], self.shared.loudness_gain.get()),
        };

        // 2) Equalizer (preamp + band cascade; no-op when disabled)
        let mut eq_applied = false;
        if let Some(mut eq) = self.shared.equalizer.try_lock() {
            eq_applied = eq.process_interleaved(&mut output[..played]);
        }

        // 3) Fade envelope (#79)
        match self.shared.fade_gain.for_callback() {
            Some(mut fade) => {
                fade.apply(&mut output[..played], channels, self.sample_rate);
                fade.pass(idle_frames, self.sample_rate);
            }
            None => {
                scale(&mut output[..played], self.shared.fade_gain.get());
            }
        }

        // The visualizers show what is playing (normalized, equalized,
        // faded) but not how loud the listener set it, so every feed taps
        // here, before volume, in the software and hardware volume paths.
        // Skip all taps if a device reports 0 channels (matching
        // `scope::tap_stereo`'s invariant): avoids panicking in `chunks(0)`
        // and avoids pushing synthetic samples for an unknown layout.
        let raw_channels = usize::from(self.channels);
        if played > 0 && raw_channels > 0 {
            let taps = &self.shared.visualizer;
            if taps.scope_enabled.load(Ordering::Relaxed)
                || taps.pcm_enabled.load(Ordering::Relaxed)
            {
                scope::tap_stereo(
                    &taps.scope_buf,
                    &mut self.stereo_scratch,
                    &output[..played],
                    raw_channels,
                );
            }

            if taps.spectrum_enabled.load(Ordering::Relaxed)
                || taps.detail_enabled.load(Ordering::Relaxed)
            {
                self.mono_scratch.clear();
                for chunk in output[..played].chunks(raw_channels) {
                    let sum: f32 = chunk.iter().sum();
                    // Reserved to buffer_capacity up front and cleared per callback.
                    // ast-grep-ignore: audio-callback-no-alloc
                    self.mono_scratch.push(sum / raw_channels as f32);
                }
                // Fixed-size ring buffer: overwrites the oldest samples, never allocates.
                // ast-grep-ignore: audio-callback-no-alloc
                taps.visualizer_buf.push(&self.mono_scratch);
            }
        }

        // 4) Master volume: bypassed when hardware volume is active (keeps samples bit-perfect)
        let skip_software_volume = self.shared.skip_software_volume.load(Ordering::Relaxed);
        if !skip_software_volume && vol != 1.0 {
            for sample in output[..played].iter_mut() {
                *sample *= vol;
            }
        }

        // 5) Final clip guard and true-peak ceiling limiter.
        // When loudness normalization or EQ is active, samples can be boosted
        // significantly past full scale (loudness boost up to +12 dB, or EQ
        // preamp up to +12 dB stacked on top of positive band gains).
        // We enforce a true-peak ceiling (-1.0 dBTP = 0.8912509) to prevent inter-sample
        // clipping during D/A reconstruction.
        // When both loudness normalization and EQ are neutral/disabled, the signal
        // passes through unaltered for bit-perfect output.
        if normalized || eq_applied {
            for sample in output[..played].iter_mut() {
                *sample = sample.clamp(-TRUE_PEAK_CEILING, TRUE_PEAK_CEILING);
            }
        }

        if self.shared.silent_output.load(Ordering::Relaxed) && played > 0 {
            output[..played].fill(0.0);
        }

        let Some(playout) = playout.as_mut() else {
            return;
        };
        let total_played = playout.timeline.advance(played, speed);
        let pos_ns = (total_played as f64 * 1_000_000_000.0
            / (self.sample_rate as f64 * self.channels as f64)) as u64;
        self.shared.position.store(pos_ns, Ordering::Relaxed);
    }
}

/// Multiplies `samples` by `gain` unless it is unity, returning whether it did.
fn scale(samples: &mut [f32], gain: f32) -> bool {
    if gain == 1.0 {
        return false;
    }
    for sample in samples {
        *sample *= gain;
    }
    true
}
