//! The PCM feed: the last moments of what played as raw stereo samples, for a
//! visualizer that does its own analysis. Callers see only
//! `AudioEngine::pcm_frame`.
//!
//! A frame is [`FRAME_SAMPLES`] contiguous samples per channel at no more than
//! [`MAX_RATE`], as unsigned bytes centred on 128. Those are the terms
//! MilkDrop-style engines expect: they run their own FFT over exactly this many
//! samples and place their band edges assuming 44.1 kHz.
//!
//! It reads the same stereo ring as the vectorscope (`scope.rs`) without
//! consuming it, so the two feeds don't disturb each other, and the output
//! callback does nothing extra for this one.

use crate::spectrum::AudioVisualizerBuffer;
use serde::Serialize;

/// Samples per channel in a frame.
const FRAME_SAMPLES: usize = 1024;
/// Higher device rates are averaged down to this.
const MAX_RATE: u32 = 44_100;

/// One frame of the PCM feed, taken before master volume.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PcmFrame {
    /// The newest 1,024 left samples, oldest first: 128 is silence, 0 and 255
    /// are full scale.
    pub left: Vec<u8>,
    /// The right channel, sample for sample with `left`.
    pub right: Vec<u8>,
}

/// The newest frame in `ring`, which holds interleaved L/R at `sample_rate`.
/// Before that much audio has played, the frame starts with silence.
pub(crate) fn latest_frame(ring: &AudioVisualizerBuffer, sample_rate: u32) -> PcmFrame {
    // Source samples per output sample. Never below 1: lower rates pass through.
    let step = f64::from(sample_rate.max(MAX_RATE)) / f64::from(MAX_RATE);
    let pairs = (FRAME_SAMPLES as f64 * step).ceil() as usize;
    let mut source = vec![0.0f32; pairs * 2];
    ring.latest(&mut source);

    // Output sample `i` averages the source span `[start, start + step)`,
    // weighting the pairs cut by either edge, so uneven ratios such as
    // 48 kHz neither skip nor repeat audio. The last span ends on the newest
    // pair.
    let origin = pairs as f64 - FRAME_SAMPLES as f64 * step;
    let mut left = Vec::with_capacity(FRAME_SAMPLES);
    let mut right = Vec::with_capacity(FRAME_SAMPLES);
    for i in 0..FRAME_SAMPLES {
        let start = (origin + i as f64 * step).max(0.0);
        let end = (origin + (i + 1) as f64 * step).min(pairs as f64);
        let (mut l, mut r) = (0.0f64, 0.0f64);
        let mut at = start.floor() as usize;
        while (at as f64) < end && at < pairs {
            let weight = end.min(at as f64 + 1.0) - start.max(at as f64);
            l += weight * f64::from(source[at * 2]);
            r += weight * f64::from(source[at * 2 + 1]);
            at += 1;
        }
        let span = end - start;
        left.push(to_byte(l / span));
        right.push(to_byte(r / span));
    }
    PcmFrame { left, right }
}

fn to_byte(sample: f64) -> u8 {
    // Float-to-int casts saturate, so overs clip at full scale.
    (sample * 128.0 + 128.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring_of(pairs: &[(f32, f32)]) -> AudioVisualizerBuffer {
        let ring = AudioVisualizerBuffer::with_capacity(1 << 16);
        let flat: Vec<f32> = pairs.iter().flat_map(|&(l, r)| [l, r]).collect();
        ring.push(&flat);
        ring
    }

    #[test]
    fn passes_the_newest_samples_through_at_44k() {
        let mut pairs = vec![(1.0, 1.0); 100];
        pairs.extend(vec![(0.5, -0.5); FRAME_SAMPLES]);
        let frame = latest_frame(&ring_of(&pairs), 44_100);
        assert_eq!(frame.left, vec![192; FRAME_SAMPLES]);
        assert_eq!(frame.right, vec![64; FRAME_SAMPLES]);
    }

    #[test]
    fn starts_with_silence_before_enough_has_played() {
        let frame = latest_frame(&ring_of(&[(1.0, -1.0); 24]), 44_100);
        assert_eq!(&frame.left[..1000], &[128; 1000]);
        assert_eq!(&frame.left[1000..], &[255; 24]);
        assert_eq!(&frame.right[1000..], &[0; 24]);
    }

    #[test]
    fn covers_the_same_time_at_a_higher_rate() {
        // A 441 Hz sine is 10.24 cycles in 1,024 samples at 44.1 kHz,
        // whatever the device rate.
        for rate in [48_000u32, 96_000, 192_000, 384_000] {
            let pairs: Vec<(f32, f32)> = (0..20_000)
                .map(|n| {
                    let s = (n as f32 * 441.0 * std::f32::consts::TAU / rate as f32).sin();
                    (s * 0.9, s * 0.9)
                })
                .collect();
            let frame = latest_frame(&ring_of(&pairs), rate);
            let rising = frame
                .left
                .windows(2)
                .filter(|w| w[0] < 128 && w[1] >= 128)
                .count();
            assert!((10..=11).contains(&rising), "{rate}: {rising} cycles");
        }
    }

    #[test]
    fn overs_clip_at_full_scale() {
        let frame = latest_frame(&ring_of(&[(2.0, -2.0); FRAME_SAMPLES]), 44_100);
        assert_eq!((frame.left[0], frame.right[0]), (255, 0));
    }
}
