//! Filters that shape a transition's overlap (#2764, epic #2761).
//!
//! A [`TransitionFilters`] holds one biquad per channel for each track of an overlap: a low-pass
//! closing over the outgoing track for [`TransitionStyle::FilterFade`], and complementary low
//! shelves that hand the bass from the outgoing to the incoming track for
//! [`TransitionStyle::Blend`]. The equal-power gain curve in `mix_crossfade` is untouched, so the
//! filters only change the spectrum, never the overall level.
//!
//! This runs on the decode thread, where `mix_crossfade` already does its work, never in the
//! output callback. Everything is allocated once, when the overlap starts. A plain
//! [`TransitionStyle::Fade`] builds no filters at all, so it stays bit-identical to the engine's
//! plain crossfade.

use crate::{TransitionPlan, TransitionStyle};

/// Coefficients are recomputed every this many frames while a sweep is moving.
const BLOCK_FRAMES: usize = 64;
/// Where the outgoing low-pass starts and ends its sweep.
const SWEEP_START_HZ: f32 = 18_000.0;
const SWEEP_END_HZ: f32 = 150.0;
/// Corner of the bass shelves.
const BASS_HZ: f32 = 200.0;
/// How far the shelves cut the bass of the track that is stepping aside.
const BASS_CUT_DB: f32 = -24.0;
/// Half-width of the bass handover, as a fraction of the overlap: the swap is a quick ramp
/// rather than a click.
const SWAP_HALF_WIDTH: f32 = 0.05;

#[derive(Clone, Copy)]
struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coeffs {
    const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    fn from_raw(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// RBJ low-pass at `hz`, Butterworth Q.
    fn low_pass(hz: f32, rate: f32) -> Self {
        let w0 = std::f32::consts::TAU * hz.min(rate * 0.45) / rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        Self::from_raw(
            (1.0 - cos) * 0.5,
            1.0 - cos,
            (1.0 - cos) * 0.5,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        )
    }

    /// RBJ low shelf at `hz` with `gain_db`, slope 1.
    fn low_shelf(hz: f32, gain_db: f32, rate: f32) -> Self {
        if gain_db.abs() < 0.01 {
            return Self::IDENTITY;
        }
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * hz / rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / 2.0 * std::f32::consts::SQRT_2;
        let beta = 2.0 * a.sqrt() * alpha;
        Self::from_raw(
            a * ((a + 1.0) - (a - 1.0) * cos + beta),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - beta),
            (a + 1.0) + (a - 1.0) * cos + beta,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - beta,
        )
    }
}

/// One channel's biquad state (transposed direct form II).
#[derive(Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    fn run(&mut self, c: &Coeffs, x: f32) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

/// A per-track filter: one coefficient set shared by every channel, one state per channel.
struct TrackFilter {
    channels: usize,
    states: Vec<BiquadState>,
    /// Frames of the overlap this filter has already processed.
    frame: usize,
}

impl TrackFilter {
    fn new(channels: usize) -> Self {
        Self {
            channels,
            states: vec![BiquadState::default(); channels],
            frame: 0,
        }
    }

    /// Filter `samples` in place; `coeffs_at` gives the coefficients at an overlap frame.
    fn process(&mut self, samples: &mut [f32], coeffs_at: impl Fn(usize) -> Coeffs) {
        let channels = self.channels;
        // Coefficients change on block boundaries only, so splitting a buffer never changes them.
        let mut coeffs = coeffs_at(self.frame - self.frame % BLOCK_FRAMES);
        for (i, frame) in samples.chunks_exact_mut(channels).enumerate() {
            if (self.frame + i).is_multiple_of(BLOCK_FRAMES) {
                coeffs = coeffs_at(self.frame + i);
            }
            for (sample, state) in frame.iter_mut().zip(self.states.iter_mut()) {
                *sample = state.run(&coeffs, *sample);
            }
        }
        self.frame += samples.len() / channels;
    }
}

/// The filters of one overlap.
pub(crate) struct TransitionFilters {
    style: TransitionStyle,
    rate: f32,
    total_frames: f32,
    outgoing: TrackFilter,
    incoming: TrackFilter,
}

impl TransitionFilters {
    /// The filters `plan` calls for over an overlap of `total_samples` interleaved samples, or
    /// `None` for a plain fade. Allocates; call it when the overlap starts, never per buffer.
    pub(crate) fn for_plan(
        plan: &TransitionPlan,
        total_samples: usize,
        rate: u32,
        channels: usize,
    ) -> Option<Self> {
        match plan.style {
            TransitionStyle::Fade => None,
            style => Some(Self {
                style,
                rate: rate as f32,
                total_frames: (total_samples / channels.max(1)).max(1) as f32,
                outgoing: TrackFilter::new(channels),
                incoming: TrackFilter::new(channels),
            }),
        }
    }

    /// Filter the next stretch of an overlap in place. `incoming` spans the whole stretch;
    /// `outgoing` may be shorter (a tail that ended early), and its filter's clock still moves on
    /// over the silent remainder so the two stay level.
    pub(crate) fn filter_pair(&mut self, outgoing: &mut [f32], incoming: &mut [f32]) {
        self.filter_outgoing(outgoing);
        self.skip_outgoing(incoming.len().saturating_sub(outgoing.len()));
        self.filter_incoming(incoming);
    }

    /// Filter the next stretch of the outgoing track's overlap audio in place.
    fn filter_outgoing(&mut self, samples: &mut [f32]) {
        let (style, rate, total) = (self.style, self.rate, self.total_frames);
        self.outgoing.process(samples, |frame| match style {
            TransitionStyle::Fade => Coeffs::IDENTITY,
            TransitionStyle::FilterFade => {
                // Close the filter exponentially, so each octave takes equal time.
                let p = (frame as f32 / total).clamp(0.0, 1.0);
                Coeffs::low_pass(
                    SWEEP_START_HZ * (SWEEP_END_HZ / SWEEP_START_HZ).powf(p),
                    rate,
                )
            }
            TransitionStyle::Blend { bass_swap } => Coeffs::low_shelf(
                BASS_HZ,
                bass_cut_db(frame as f32 / total, bass_swap, true),
                rate,
            ),
        });
    }

    /// Move the outgoing filter's clock on over `samples` interleaved samples of the overlap that
    /// had no outgoing audio (a tail that ended early), so it stays level with the incoming one.
    fn skip_outgoing(&mut self, samples: usize) {
        self.outgoing.frame += samples / self.outgoing.channels;
    }

    /// Filter the next stretch of the incoming track's overlap audio in place.
    fn filter_incoming(&mut self, samples: &mut [f32]) {
        let (style, rate, total) = (self.style, self.rate, self.total_frames);
        self.incoming.process(samples, |frame| match style {
            TransitionStyle::Blend { bass_swap } => Coeffs::low_shelf(
                BASS_HZ,
                bass_cut_db(frame as f32 / total, bass_swap, false),
                rate,
            ),
            // Only the outgoing track is filtered in a filter fade.
            _ => Coeffs::IDENTITY,
        });
    }
}

/// Bass cut in dB at overlap progress `p`: the outgoing track keeps its bass until `swap`, the
/// incoming track has none until then, and the two trade places across a short ramp.
fn bass_cut_db(p: f32, swap: f32, outgoing: bool) -> f32 {
    let swap = swap.clamp(0.0, 1.0);
    let t = ((p - (swap - SWAP_HALF_WIDTH)) / (2.0 * SWAP_HALF_WIDTH)).clamp(0.0, 1.0);
    let after = if outgoing { t } else { 1.0 - t };
    BASS_CUT_DB * after
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn plan(style: TransitionStyle) -> TransitionPlan {
        TransitionPlan {
            handover_at_ms: 0,
            incoming_cue_ms: 0,
            overlap_ms: 1_000,
            incoming_rate: 1.0,
            style,
        }
    }

    fn sine(hz: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let v = (i as f32 / RATE as f32 * hz * std::f32::consts::TAU).sin() * 0.5;
                [v, v]
            })
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn a_plain_fade_has_no_filters() {
        assert!(
            TransitionFilters::for_plan(&plan(TransitionStyle::Fade), 88_200, RATE, 2).is_none()
        );
    }

    #[test]
    fn the_sweep_closes_over_the_outgoing_track_only() {
        let total = RATE as usize * 2;
        let mut f = TransitionFilters::for_plan(&plan(TransitionStyle::FilterFade), total, RATE, 2)
            .unwrap();
        let mut treble = sine(8_000.0, RATE as usize);
        let before = rms(&treble);
        f.filter_outgoing(&mut treble);
        // Early in the sweep a high tone passes; by the end it is gone.
        let early = rms(&treble[..4_000]);
        assert!(early > before * 0.8, "{early} vs {before}");
        let mut late = sine(8_000.0, RATE as usize);
        f.filter_outgoing(&mut late);
        assert!(rms(&late[late.len() - 4_000..]) < before * 0.05);

        // The incoming side is untouched.
        let mut inc = sine(8_000.0, 1_000);
        let orig = inc.clone();
        f.filter_incoming(&mut inc);
        assert_eq!(inc, orig);
    }

    #[test]
    fn the_bass_changes_hands_at_the_swap_point() {
        let total = RATE as usize * 2;
        let style = TransitionStyle::Blend { bass_swap: 0.5 };
        let mut f = TransitionFilters::for_plan(&plan(style), total, RATE, 2).unwrap();
        let frames = RATE as usize; // half the overlap
        let bass = sine(60.0, frames * 2);
        let (mut out, mut inc) = (bass.clone(), bass.clone());
        // First half: the outgoing track keeps its bass, the incoming has none.
        let end = 30_000; // 0.34 of the way through, before the swap
        f.filter_outgoing(&mut out[..end]);
        f.filter_incoming(&mut inc[..end]);
        let tail = |s: &[f32]| rms(&s[end - 8_000..end - 2_000]);
        assert!(tail(&out) > 0.3, "outgoing bass {}", tail(&out));
        assert!(tail(&inc) < 0.05, "incoming bass {}", tail(&inc));
    }

    #[test]
    fn bass_cuts_are_complementary_and_swap_in_the_middle() {
        for p in [0.0f32, 0.2, 0.44] {
            assert_eq!(bass_cut_db(p, 0.5, true), 0.0);
            assert_eq!(bass_cut_db(p, 0.5, false), BASS_CUT_DB);
        }
        for p in [0.56f32, 0.8, 1.0] {
            assert_eq!(bass_cut_db(p, 0.5, true), BASS_CUT_DB);
            assert_eq!(bass_cut_db(p, 0.5, false), 0.0);
        }
        let mid = bass_cut_db(0.5, 0.5, true) + bass_cut_db(0.5, 0.5, false);
        assert!((mid - BASS_CUT_DB).abs() < 1e-4);
    }

    #[test]
    fn filtering_is_continuous_across_calls() {
        // Splitting a buffer anywhere gives the same output as one call.
        let total = RATE as usize * 2;
        let style = TransitionStyle::FilterFade;
        let input = sine(1_000.0, 20_000);
        let mut whole = input.clone();
        TransitionFilters::for_plan(&plan(style), total, RATE, 2)
            .unwrap()
            .filter_outgoing(&mut whole);
        let mut split = input;
        let mut f = TransitionFilters::for_plan(&plan(style), total, RATE, 2).unwrap();
        let (a, b) = split.split_at_mut(12_346);
        f.filter_outgoing(a);
        f.filter_outgoing(b);
        assert_eq!(whole, split);
    }
}
