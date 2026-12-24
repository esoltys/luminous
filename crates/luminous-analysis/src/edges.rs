//! What a transition planner needs to know about each end of a track (#2762, epic #2761).
//!
//! The whole module is one deep entry point, [`analyze_edges`]: hand it a decoded mono track and get
//! back where the music starts and ends, and for the opening and closing 30 s a beat grid (with a
//! confidence) and a coarse loudness envelope. Everything is an estimate and nothing can fail:
//! material without a usable pulse (speech, ambient, noise, a window too short to judge) comes back
//! with no grid and confidence 0, which a planner treats the same as a track that was never
//! analysed.
//!
//! The beat period comes from the same onset envelope and autocorrelation the tempo estimator in
//! `musical.rs` uses. What is new here is phase and fit: the period is refined, and the time of one
//! beat found, on the edge window itself, because intros and outros often differ from the middle of
//! the song (a beatless intro, a slowing ending).

use crate::musical::{bpm_from_envelope, onset_envelope};
use serde::{Deserialize, Serialize};

/// Bump when the estimator changes enough that stored results should be recomputed.
pub const EDGE_ANALYSIS_VERSION: i64 = 1;

/// How much of each end is analysed.
pub const EDGE_WINDOW_SECONDS: usize = 30;
/// Resolution of [`EdgeAnalysis::energy`].
pub const ENERGY_STEP_MS: u32 = 100;

/// Quieter than this (-60 dBFS RMS over 10 ms) is silence, for finding where the music starts and
/// ends.
const SILENCE_RMS: f32 = 0.001;
const SILENCE_BLOCK_MS: usize = 10;
/// Windows shorter than this give the tempo estimator too little to judge.
const MIN_BEAT_WINDOW_SECONDS: usize = 8;
/// The grid period may differ from the tempo estimate by this fraction: the estimate is rounded to
/// 0.1 BPM, which over 30 s drifts by a fraction of a beat.
const PERIOD_SEARCH_SPAN: f32 = 0.01;
const PERIOD_SEARCH_STEPS: i32 = 50;
/// Beat phases are tried at this fraction of an onset frame.
const PHASE_STEP_FRAMES: f32 = 0.25;
/// A beat counts as "hit" when the onset envelope near it reaches this share of a typical strong
/// onset.
const HIT_STRENGTH: f32 = 0.3;
/// Share of beats hit at which confidence is 0 (a steady grid hits nearly every beat; a grid fitted
/// to noise hits about as many as chance).
const HIT_RATE_FLOOR: f32 = 0.4;

/// A steady pulse: the beats fall at `anchor_ms + k * period_ms` for every whole `k`, before and
/// after the anchor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BeatGrid {
    /// Time of one beat, in milliseconds from the start of the track.
    pub anchor_ms: f32,
    /// Time between beats.
    pub period_ms: f32,
}

impl BeatGrid {
    pub fn bpm(&self) -> f32 {
        60_000.0 / self.period_ms
    }

    /// The first beat at or after `ms`.
    pub fn beat_at_or_after(&self, ms: f32) -> f32 {
        let k = ((ms - self.anchor_ms) / self.period_ms - 1e-4).ceil();
        self.anchor_ms + k * self.period_ms
    }
}

/// What a transition planner needs to know about one end of a track. Every field is an estimate;
/// `beat_confidence` says how far the beat fields can be trusted, from 0 (none) to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeAnalysis {
    /// Absent when no steady pulse was found.
    pub beat_grid: Option<BeatGrid>,
    pub beat_confidence: f32,
    /// RMS loudness of the analysed window in [`ENERGY_STEP_MS`] steps, so a planner can find quiet
    /// stretches without seeing PCM. The first step starts at [`TrackEdges::music_start_ms`] for
    /// the intro and at `music_end_ms` minus the window for the outro, or at `music_start_ms` when
    /// the audible part is shorter than the window.
    pub energy: Vec<f32>,
}

impl EdgeAnalysis {
    fn unknown() -> Self {
        Self {
            beat_grid: None,
            beat_confidence: 0.0,
            energy: Vec::new(),
        }
    }
}

/// Both ends of a track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackEdges {
    pub duration_ms: u32,
    /// First audible moment (silence is quieter than -60 dBFS), and the analysis of the 30 s that
    /// follow it.
    pub music_start_ms: u32,
    pub intro: EdgeAnalysis,
    /// End of the last audible moment, and the analysis of the 30 s that lead up to it.
    pub music_end_ms: u32,
    pub outro: EdgeAnalysis,
}

/// Analyses a decoded mono track. Pure computation: no I/O, no shared state. Never fails: material
/// without a usable pulse comes back with `beat_grid: None` and confidence 0.
pub fn analyze_edges(pcm: &[f32], sample_rate: u32) -> TrackEdges {
    if sample_rate == 0 || pcm.is_empty() {
        return TrackEdges {
            duration_ms: 0,
            music_start_ms: 0,
            intro: EdgeAnalysis::unknown(),
            music_end_ms: 0,
            outro: EdgeAnalysis::unknown(),
        };
    }
    let sr = sample_rate as usize;
    let (start, end) = audible_span(pcm, sr);
    let window = EDGE_WINDOW_SECONDS * sr;
    TrackEdges {
        duration_ms: to_ms(pcm.len(), sr),
        music_start_ms: to_ms(start, sr),
        intro: analyze_window(pcm, sample_rate, start, (start + window).min(end)),
        music_end_ms: to_ms(end, sr),
        outro: analyze_window(pcm, sample_rate, end.saturating_sub(window).max(start), end),
    }
}

fn to_ms(samples: usize, sr: usize) -> u32 {
    (samples as u64 * 1000 / sr as u64).min(u32::MAX as u64) as u32
}

/// Sample range between the first and the last audible 10 ms blocks; the whole track when it is all
/// silent, so the range is never inverted.
fn audible_span(pcm: &[f32], sr: usize) -> (usize, usize) {
    let block = (sr * SILENCE_BLOCK_MS / 1000).max(1);
    let audible = |chunk: &[f32]| rms(chunk) >= SILENCE_RMS;
    let first = pcm.chunks(block).position(audible);
    let last = pcm.chunks(block).rposition(audible);
    match (first, last) {
        (Some(first), Some(last)) => (first * block, ((last + 1) * block).min(pcm.len())),
        _ => (0, pcm.len()),
    }
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn analyze_window(pcm: &[f32], sample_rate: u32, start: usize, end: usize) -> EdgeAnalysis {
    let sr = sample_rate as usize;
    let window = &pcm[start.min(end)..end];
    let step = (sr * ENERGY_STEP_MS as usize / 1000).max(1);
    // Four decimals keep the stored envelope small without a visible loss: it only locates quiet
    // stretches.
    let energy = window
        .chunks(step)
        .map(|chunk| (rms(chunk) * 1e4).round() / 1e4)
        // A float file can hold NaN or infinite samples, which don't survive storage as JSON.
        .map(|v| if v.is_finite() { v } else { 0.0 })
        .collect();

    let (beat_grid, beat_confidence) = if window.len() >= MIN_BEAT_WINDOW_SECONDS * sr {
        let window_ms = start as f32 * 1000.0 / sr as f32;
        fit_beat_grid(window, sample_rate)
            .map(|(grid, confidence)| {
                let grid = BeatGrid {
                    anchor_ms: grid.anchor_ms + window_ms,
                    ..grid
                };
                (Some(grid), confidence)
            })
            .unwrap_or((None, 0.0))
    } else {
        (None, 0.0)
    };
    EdgeAnalysis {
        beat_grid,
        beat_confidence,
        energy,
    }
}

/// The beat grid of `window` (times relative to its start) and how consistently onsets land on it.
fn fit_beat_grid(window: &[f32], sample_rate: u32) -> Option<(BeatGrid, f32)> {
    let envelope = onset_envelope(window, sample_rate)?;
    let bpm = bpm_from_envelope(&envelope)?;
    let fps = envelope.frame_rate;
    let nominal = fps * 60.0 / bpm;

    // Fit period and phase together: the (period, phase) whose beats collect the most onset energy.
    let mut best: Option<(f32, f32, f32)> = None; // (mean onset at beats, period, phase), in frames
    for i in -PERIOD_SEARCH_STEPS..=PERIOD_SEARCH_STEPS {
        let period = nominal * (1.0 + PERIOD_SEARCH_SPAN * i as f32 / PERIOD_SEARCH_STEPS as f32);
        let mut phase = 0.0;
        while phase < period {
            let score = mean_onset_at_beats(&envelope.values, period, phase);
            if best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, period, phase));
            }
            phase += PHASE_STEP_FRAMES;
        }
    }
    let (_, period, phase) = best?;

    let confidence = ((hit_rate(&envelope.values, period, phase) - HIT_RATE_FLOOR)
        / (1.0 - HIT_RATE_FLOOR))
        .clamp(0.0, 1.0);
    // A grid the onsets don't support is no grid.
    if confidence <= 0.0 {
        return None;
    }
    let anchor_s = envelope.origin_s + phase / fps;
    Some((
        BeatGrid {
            anchor_ms: anchor_s * 1000.0,
            period_ms: period / fps * 1000.0,
        },
        confidence,
    ))
}

/// Positions, in frames, of the beats of a grid over `len` frames.
fn beat_frames(period: f32, phase: f32, len: usize) -> impl Iterator<Item = f32> {
    let last = (len - 1) as f32;
    (0..)
        .map(move |k| phase + k as f32 * period)
        .take_while(move |&pos| pos <= last)
}

fn sample_at(values: &[f32], pos: f32) -> f32 {
    let i = pos.floor() as usize;
    let frac = pos - i as f32;
    let next = values.get(i + 1).copied().unwrap_or(values[i]);
    values[i] * (1.0 - frac) + next * frac
}

fn mean_onset_at_beats(values: &[f32], period: f32, phase: f32) -> f32 {
    let (sum, count) = beat_frames(period, phase, values.len())
        .fold((0.0f32, 0u32), |(sum, count), pos| {
            (sum + sample_at(values, pos), count + 1)
        });
    sum / count.max(1) as f32
}

/// Share of beats with a clear onset within a frame of them.
fn hit_rate(values: &[f32], period: f32, phase: f32) -> f32 {
    // A typical strong onset: the mean of the top tenth of the envelope.
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let top = &sorted[..(sorted.len() / 10).max(1)];
    let threshold = HIT_STRENGTH * top.iter().sum::<f32>() / top.len() as f32;

    let (hits, total) =
        beat_frames(period, phase, values.len()).fold((0u32, 0u32), |(h, n), pos| {
            let centre = pos.round() as usize;
            let near = &values[centre.saturating_sub(1)..(centre + 2).min(values.len())];
            let peak = near.iter().copied().fold(0.0f32, f32::max);
            (h + (peak >= threshold) as u32, n + 1)
        });
    hits as f32 / total.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const SR: u32 = 22_050;

    /// `seconds` of audio with a decaying 1 kHz click on every beat of a `bpm` grid whose first
    /// beat is `first_beat_s` in.
    fn clicks(bpm: f32, first_beat_s: f32, seconds: f32) -> Vec<f32> {
        let mut out = vec![0.0f32; (SR as f32 * seconds) as usize];
        let beat = SR as f32 * 60.0 / bpm;
        let mut n = 0.0f32;
        loop {
            let start = (first_beat_s * SR as f32 + n * beat) as usize;
            if start >= out.len() {
                return out;
            }
            for i in 0..(SR as usize / 25).min(out.len() - start) {
                let t = i as f32 / SR as f32;
                out[start + i] += 0.8 * (-t / 0.006).exp() * (2.0 * PI * 1000.0 * t).sin();
            }
            n += 1.0;
        }
    }

    fn noise(len: usize) -> Vec<f32> {
        // Deterministic LCG so the test never flakes.
        let mut state = 0x1234_5678u32;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn silence(seconds: f32) -> Vec<f32> {
        vec![0.0; (SR as f32 * seconds) as usize]
    }

    /// Distance in ms from `grid` to the nearest beat of a true grid.
    fn phase_error_ms(grid: &BeatGrid, true_anchor_ms: f32, true_period_ms: f32) -> f32 {
        let k = ((grid.anchor_ms - true_anchor_ms) / true_period_ms).round();
        (grid.anchor_ms - (true_anchor_ms + k * true_period_ms)).abs()
    }

    #[test]
    fn recovers_a_click_grid_with_high_confidence() {
        for (bpm, first_beat_s) in [(120.0, 0.3), (100.0, 0.05), (140.0, 0.2)] {
            let edges = analyze_edges(&clicks(bpm, first_beat_s, 70.0), SR);
            let period = 60_000.0 / bpm;
            for (name, edge, window_start_ms) in [
                ("intro", &edges.intro, 0.0),
                ("outro", &edges.outro, edges.music_end_ms as f32 - 30_000.0),
            ] {
                let grid = edge
                    .beat_grid
                    .unwrap_or_else(|| panic!("{bpm} {name}: no grid"));
                assert!(
                    (grid.bpm() - bpm).abs() < 0.5,
                    "{bpm} {name}: tempo {}",
                    grid.bpm()
                );
                let error = phase_error_ms(&grid, first_beat_s * 1000.0, period);
                assert!(error < 25.0, "{bpm} {name}: beat {error:.1} ms off");
                assert!(
                    edge.beat_confidence > 0.8,
                    "{bpm} {name}: {}",
                    edge.beat_confidence
                );
                assert!(grid.anchor_ms >= window_start_ms - period);
            }
        }
    }

    #[test]
    fn noise_has_no_grid() {
        let edges = analyze_edges(&noise(SR as usize * 70), SR);
        for edge in [&edges.intro, &edges.outro] {
            assert_eq!(edge.beat_grid, None);
            assert_eq!(edge.beat_confidence, 0.0);
        }
    }

    #[test]
    fn leading_and_trailing_silence_are_found() {
        let mut pcm = silence(5.0);
        pcm.extend(clicks(120.0, 0.0, 40.0));
        pcm.extend(silence(5.0));
        let edges = analyze_edges(&pcm, SR);
        assert_eq!(edges.duration_ms, 50_000);
        assert!(
            (4_990..=5_050).contains(&edges.music_start_ms),
            "start {}",
            edges.music_start_ms
        );
        assert!(
            (44_500..=45_100).contains(&edges.music_end_ms),
            "end {}",
            edges.music_end_ms
        );
        // The grid is measured from the first audible beat, not from 0:00.
        let grid = edges.intro.beat_grid.expect("intro grid");
        assert!(phase_error_ms(&grid, 5_000.0, 500.0) < 25.0);
    }

    #[test]
    fn intro_and_outro_may_differ_in_tempo() {
        let mut pcm = clicks(100.0, 0.0, 40.0);
        pcm.extend(clicks(140.0, 0.0, 40.0));
        let edges = analyze_edges(&pcm, SR);
        let intro = edges.intro.beat_grid.expect("intro grid");
        let outro = edges.outro.beat_grid.expect("outro grid");
        assert!((intro.bpm() - 100.0).abs() < 0.5, "{}", intro.bpm());
        assert!((outro.bpm() - 140.0).abs() < 0.5, "{}", outro.bpm());
    }

    #[test]
    fn a_beatless_intro_has_no_confident_grid() {
        let mut pcm: Vec<f32> = noise(SR as usize * 12).iter().map(|s| s * 0.05).collect();
        pcm.extend(clicks(120.0, 0.0, 60.0));
        let edges = analyze_edges(&pcm, SR);
        assert!(
            edges.intro.beat_grid.is_none() || edges.intro.beat_confidence < 0.6,
            "intro {:?}",
            edges.intro.beat_confidence
        );
        assert!(edges.outro.beat_confidence > 0.8);
    }

    #[test]
    fn energy_envelope_shows_a_quiet_stretch() {
        let mut pcm = clicks(120.0, 0.0, 10.0);
        pcm.extend(silence(2.0));
        pcm.extend(clicks(120.0, 0.0, 10.0));
        let edges = analyze_edges(&pcm, SR);
        let steps_per_s = 1000 / ENERGY_STEP_MS as usize;
        assert!(edges.intro.energy.len() >= 21 * steps_per_s);
        let loud = edges.intro.energy[..10 * steps_per_s]
            .iter()
            .cloned()
            .fold(0.0, f32::max);
        let quiet = &edges.intro.energy[10 * steps_per_s + 1..12 * steps_per_s - 1];
        assert!(loud > 0.05);
        assert!(quiet.iter().all(|&e| e < 0.001), "{quiet:?}");
    }

    #[test]
    fn degenerate_input_never_fails() {
        assert_eq!(analyze_edges(&[], SR).duration_ms, 0);
        assert_eq!(analyze_edges(&[0.5; 100], 0).duration_ms, 0);
        let silent = analyze_edges(&silence(20.0), SR);
        assert_eq!((silent.music_start_ms, silent.music_end_ms), (0, 20_000));
        assert_eq!(silent.intro.beat_grid, None);
        let short = analyze_edges(&clicks(120.0, 0.0, 3.0), SR);
        assert_eq!(short.intro.beat_grid, None);
    }

    #[test]
    fn a_non_finite_sample_leaves_the_stored_energy_finite() {
        let mut pcm = vec![0.5; 8_000 * 2];
        pcm[100] = f32::NAN;
        pcm[9_000] = f32::INFINITY;
        let edges = analyze_edges(&pcm, 8_000);
        assert!(edges.intro.energy.iter().all(|v| v.is_finite()));
        assert!(edges.outro.energy.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn beat_grid_extends_both_ways() {
        let grid = BeatGrid {
            anchor_ms: 1_000.0,
            period_ms: 500.0,
        };
        assert_eq!(grid.beat_at_or_after(1_000.0), 1_000.0);
        assert_eq!(grid.beat_at_or_after(1_001.0), 1_500.0);
        assert_eq!(grid.beat_at_or_after(0.0), 0.0);
        assert_eq!(grid.bpm(), 120.0);
    }

    #[test]
    fn round_trips_through_json() {
        let edges = analyze_edges(&clicks(120.0, 0.0, 20.0), SR);
        let json = serde_json::to_string(&edges).expect("serialize");
        let back: TrackEdges = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, edges);
    }
}
