//! The real-time visualizer feed: a ring buffer of recently played samples
//! fed by the audio callback, the analyzer that turns it into spectrum bands
//! and bass onsets, and the [`PowerSpectrum`] it shares with the detail feed
//! (`detail.rs`). Callers see only `AudioEngine::visualizer_frame`.

use crate::onset::OnsetDetector;
use parking_lot::Mutex;
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use serde::Serialize;
use std::ops::Range;
use std::sync::Arc;

/// Samples the ring buffer holds: about 340 ms at 384 kHz, so a ~33 ms
/// visualizer tick never loses samples to eviction at any supported rate.
const BUFFER_CAPACITY: usize = 1 << 17;
/// FFT length for the spectrum bands.
const FFT_SIZE: usize = 1024;
/// Unread samples older than this are skipped rather than analysed late, and
/// the onset detector restarts: the reader was away (window minimized, say)
/// and a beat from that long ago is no use to anyone.
const MAX_BACKLOG_MS: u64 = 250;
/// The level, in dB relative to full scale, that reads 0; 0 dB reads 1.
const FLOOR_DB: f32 = -60.0;
/// Silent frames are sent for this long, then none until a signal returns.
const SILENCE_TAIL_MS: u64 = 2000;
/// Spectrum bands per frame.
const BANDS: usize = 32;

// ---------------------------------------------------------------------------
// Real-time playback buffer
// ---------------------------------------------------------------------------

struct Ring {
    data: Box<[f32]>,
    /// Samples ever pushed; the next sample's position in the stream.
    written: u64,
}

/// Fixed-capacity ring buffer of the most recently played mono samples, fed
/// continuously from the CPAL output callback (`OutputRenderer::render`) and
/// read roughly 30 times/sec by the visualizer loop. Every sample has a
/// position in the stream since the buffer was created, so a reader can ask
/// for everything after the last sample it saw. Producer and consumer run on
/// different threads; all access goes through the internal mutex.
pub(crate) struct AudioVisualizerBuffer {
    ring: Mutex<Ring>,
}

/// Outcome of [`AudioVisualizerBuffer::read_since`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReadSince {
    /// Position to pass to the next `read_since`.
    pub(crate) next: u64,
    /// The samples between the requested position and the buffer's oldest
    /// were already gone, so nothing was returned.
    pub(crate) gap: bool,
}

impl AudioVisualizerBuffer {
    pub(crate) fn new() -> Self {
        Self::with_capacity(BUFFER_CAPACITY)
    }

    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            ring: Mutex::new(Ring {
                data: vec![0.0; capacity.max(1)].into_boxed_slice(),
                written: 0,
            }),
        }
    }

    /// Append newly played samples, overwriting the oldest once full.
    /// Allocation-free: this runs on the audio thread.
    pub(crate) fn push(&self, samples: &[f32]) {
        let mut ring = self.ring.lock();
        let cap = ring.data.len();
        // Only the last `cap` samples can survive this push.
        let skip = samples.len().saturating_sub(cap);
        ring.written += skip as u64;
        let mut rest = &samples[skip..];
        while !rest.is_empty() {
            let at = (ring.written % cap as u64) as usize;
            let n = rest.len().min(cap - at);
            ring.data[at..at + n].copy_from_slice(&rest[..n]);
            ring.written += n as u64;
            rest = &rest[n..];
        }
    }

    /// Position the next pushed sample will have.
    pub(crate) fn written(&self) -> u64 {
        self.ring.lock().written
    }

    /// Fill `out` with the most recent `out.len()` samples, oldest first,
    /// zero-padded at the front if fewer have ever been pushed.
    pub(crate) fn latest(&self, out: &mut [f32]) {
        let ring = self.ring.lock();
        let cap = ring.data.len();
        let have = (ring.written.min(cap as u64) as usize).min(out.len());
        let pad = out.len() - have;
        out[..pad].fill(0.0);
        for (i, slot) in out[pad..].iter_mut().enumerate() {
            let pos = ring.written - have as u64 + i as u64;
            *slot = ring.data[(pos % cap as u64) as usize];
        }
    }

    /// Replace `out` with every sample from position `pos` to now, at most
    /// `max_len` of them. If more than that (or more than the buffer holds)
    /// arrived since `pos`, or `pos` is not a position this buffer has
    /// reached, `out` is left empty and the result reports a gap; reading
    /// resumes from now.
    pub(crate) fn read_since(&self, pos: u64, max_len: usize, out: &mut Vec<f32>) -> ReadSince {
        out.clear();
        let ring = self.ring.lock();
        let cap = ring.data.len();
        let keep = cap.min(max_len) as u64;
        if pos > ring.written || ring.written - pos > keep {
            return ReadSince {
                next: ring.written,
                gap: true,
            };
        }
        out.extend((pos..ring.written).map(|p| ring.data[(p % cap as u64) as usize]));
        ReadSince {
            next: ring.written,
            gap: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Levels
// ---------------------------------------------------------------------------

/// The power spectrum of one window of samples, read as levels. The band and
/// detail feeds both read their levels here, so they share one dB scale:
/// -60 dBFS or less is 0, a full-scale sine is 1. Which bins make up a band is
/// each feed's own business.
pub(crate) struct PowerSpectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    fft_buf: Vec<Complex<f32>>,
    power: Vec<f32>,
    /// Summed bin power of a full-scale sine under `window`: 0 dB.
    full_scale_power: f32,
}

impl PowerSpectrum {
    /// An analysis of `size` samples at a time.
    pub(crate) fn new(size: usize) -> Self {
        let window: Vec<f32> = (0..size)
            .map(|i| {
                // Hann window, to reduce spectral leakage.
                0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (size - 1) as f32).cos())
            })
            .collect();
        // Parseval: a unit sine's power in the positive bins.
        let full_scale_power = size as f32 * window.iter().map(|w| w * w).sum::<f32>() / 4.0;
        Self {
            fft: FftPlanner::new().plan_fft_forward(size),
            window,
            fft_buf: vec![Complex { re: 0.0, im: 0.0 }; size],
            power: vec![0.0; size / 2],
            full_scale_power,
        }
    }

    pub(crate) fn size(&self) -> usize {
        self.window.len()
    }

    /// Positive-frequency bins, `sample_rate / size` Hz apart from 0 Hz.
    pub(crate) fn bins(&self) -> usize {
        self.power.len()
    }

    /// Take the spectrum of `samples`, `size` of them.
    pub(crate) fn analyze(&mut self, samples: &[f32]) {
        for ((slot, &s), &w) in self.fft_buf.iter_mut().zip(samples).zip(&self.window) {
            *slot = Complex { re: s * w, im: 0.0 };
        }
        self.fft.process(&mut self.fft_buf);

        // Power of the first half (positive frequencies).
        let half_size = self.power.len();
        for (p, c) in self.power.iter_mut().zip(&self.fft_buf[..half_size]) {
            *p = c.norm_sqr();
        }
    }

    /// The level of `bins` together, in `[0, 1]`. Summed, not averaged: a tone
    /// reads the same in a wide band as in a narrow one.
    pub(crate) fn level(&self, bins: Range<usize>) -> f32 {
        let power: f32 = self.power[bins].iter().sum();
        let db = 10.0 * (power / self.full_scale_power).log10();
        (1.0 - db / FLOOR_DB).clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------------------
// Analyzer
// ---------------------------------------------------------------------------

/// One frame of visualizer data.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VisualizerFrame {
    /// 32 log-spaced spectrum bands, bass to treble, in `[0, 1]`: the level
    /// of each, linear in dB from -60 dBFS (0) to full scale (1).
    pub bands: Vec<f32>,
    /// Strength in `(0, 1]` of the strongest bass onset played since the
    /// previous frame; 0 when there was none.
    pub onset: f32,
}

/// Turns the ring buffer into [`VisualizerFrame`]s: remembers how far it has
/// read so every played sample reaches the onset detector exactly once, and
/// keeps its FFT plan and scratch buffers between frames.
pub(crate) struct VisualizerAnalyzer {
    /// Output rate `onset` was built for; 0 until the first frame.
    sample_rate: u32,
    read_pos: Option<u64>,
    /// Stream position of the first of the silent frames sent since the last
    /// signal; `None` while there is a signal.
    silent_since: Option<u64>,
    onset: OnsetDetector,
    unread: Vec<f32>,
    recent: Vec<f32>,
    spectrum: PowerSpectrum,
}

impl VisualizerAnalyzer {
    pub(crate) fn new() -> Self {
        Self {
            sample_rate: 0,
            read_pos: None,
            silent_since: None,
            // Rebuilt by the first frame, for the real output rate.
            onset: OnsetDetector::new(0),
            unread: Vec::new(),
            recent: vec![0.0; FFT_SIZE],
            spectrum: PowerSpectrum::new(FFT_SIZE),
        }
    }

    /// Forget the stream so far, as when playback pauses or the spectrum is
    /// switched off: the next frame starts reading from then, and what
    /// arrives first is never counted as an onset.
    pub(crate) fn reset(&mut self) {
        self.read_pos = None;
        self.silent_since = None;
        self.onset.reset();
    }

    /// The next frame, from what `buffer` received at `sample_rate` since the
    /// previous one. A window at or below -60 dBFS, or a `muted` output, is
    /// silent: its bands are all zero. After about two seconds of silent
    /// frames, `None` until a signal returns.
    pub(crate) fn frame(
        &mut self,
        buffer: &AudioVisualizerBuffer,
        sample_rate: u32,
        muted: bool,
    ) -> Option<VisualizerFrame> {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.onset = OnsetDetector::new(sample_rate);
            self.read_pos = None;
        }
        let (onset, position) = match self.read_pos {
            None => (0.0, buffer.written()),
            Some(pos) => {
                let max_backlog = (u64::from(sample_rate) * MAX_BACKLOG_MS / 1000) as usize;
                let read = buffer.read_since(pos, max_backlog, &mut self.unread);
                let onset = if read.gap {
                    self.onset.reset();
                    0.0
                } else {
                    // Fed even while muted, so unmuting isn't an onset.
                    self.onset.process(&self.unread)
                };
                (onset, read.next)
            }
        };
        self.read_pos = Some(position);

        buffer.latest(&mut self.recent);
        let floor_amplitude = 10.0f32.powf(FLOOR_DB / 20.0);
        let silent = muted || self.recent.iter().all(|s| s.abs() <= floor_amplitude);
        if silent {
            // Counted from the first silent frame, not the last signal, so the
            // reader gets its zero bands even if it was away when the signal
            // stopped.
            let since = *self.silent_since.get_or_insert(position);
            if position - since >= u64::from(sample_rate) * SILENCE_TAIL_MS / 1000 {
                return None;
            }
        } else {
            self.silent_since = None;
        }
        Some(VisualizerFrame {
            bands: if silent {
                vec![0.0; BANDS]
            } else {
                self.bands(sample_rate)
            },
            onset: if muted { 0.0 } else { onset },
        })
    }

    /// The level of 32 log-spaced frequency bands (bass to treble) of the
    /// samples in `recent`, on the [`VisualizerFrame::bands`] scale.
    fn bands(&mut self, sample_rate: u32) -> Vec<f32> {
        self.spectrum.analyze(&self.recent);

        // Group the spectrum into bands log-spaced by actual frequency (not
        // raw FFT index) so each band is a consistent Hz range regardless of
        // sample rate. The 62.5 Hz - 16 kHz window is chosen so band 8 lands
        // exactly on 250 Hz and band 20 on 2 kHz — the same bass/mid/treble
        // cutoffs `band_waveform.rs` uses — which is what the frontend's
        // slice(0,8)/slice(8,20)/slice(20,32) split assumes.
        const LOW_FREQ: f32 = 62.5;
        const HIGH_FREQ: f32 = 16_000.0;
        let nyquist = sample_rate as f32 / 2.0;
        let hz_per_fft_bin = sample_rate as f32 / FFT_SIZE as f32;
        let half_size = self.spectrum.bins();

        (0..BANDS)
            .map(|i| {
                let freq_lo = LOW_FREQ * (HIGH_FREQ / LOW_FREQ).powf(i as f32 / BANDS as f32);
                let freq_hi = (LOW_FREQ
                    * (HIGH_FREQ / LOW_FREQ).powf((i + 1) as f32 / BANDS as f32))
                .min(nyquist);

                let start = ((freq_lo / hz_per_fft_bin) as usize).min(half_size - 1);
                let end = ((freq_hi / hz_per_fft_bin) as usize).clamp(start + 1, half_size);
                self.spectrum.level(start..end)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_since_returns_every_sample_across_wraparound() {
        let buf = AudioVisualizerBuffer::with_capacity(8);
        let mut out = Vec::new();
        buf.push(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let first = buf.read_since(0, usize::MAX, &mut out);
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        buf.push(&[7.0, 8.0, 9.0, 10.0]);
        let second = buf.read_since(first.next, usize::MAX, &mut out);
        assert_eq!(out, [7.0, 8.0, 9.0, 10.0]);
        assert_eq!(
            second,
            ReadSince {
                next: 10,
                gap: false
            }
        );
    }

    #[test]
    fn read_since_reports_evicted_samples_as_a_gap() {
        let buf = AudioVisualizerBuffer::with_capacity(4);
        let mut out = vec![99.0];
        buf.push(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(
            buf.read_since(0, usize::MAX, &mut out),
            ReadSince { next: 5, gap: true }
        );
        assert!(out.is_empty());
    }

    #[test]
    fn read_since_treats_a_backlog_beyond_max_len_as_a_gap() {
        let buf = AudioVisualizerBuffer::with_capacity(16);
        let mut out = Vec::new();
        buf.push(&[0.0; 10]);
        assert!(buf.read_since(0, 4, &mut out).gap);
        assert!(!buf.read_since(6, 4, &mut out).gap);
        assert_eq!(out.len(), 4);
    }

    #[test]
    fn read_since_a_future_position_is_a_gap() {
        let buf = AudioVisualizerBuffer::with_capacity(4);
        let mut out = Vec::new();
        buf.push(&[1.0]);
        assert!(buf.read_since(5, usize::MAX, &mut out).gap);
    }

    #[test]
    fn latest_pads_the_front_until_enough_samples_arrive() {
        let buf = AudioVisualizerBuffer::with_capacity(4);
        let mut out = [9.0; 3];
        buf.push(&[1.0, 2.0]);
        buf.latest(&mut out);
        assert_eq!(out, [0.0, 1.0, 2.0]);
        buf.push(&[3.0, 4.0, 5.0]);
        buf.latest(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0]);
    }

    #[test]
    fn push_longer_than_capacity_keeps_the_newest() {
        let buf = AudioVisualizerBuffer::with_capacity(3);
        let mut out = [0.0; 3];
        buf.push(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        buf.latest(&mut out);
        assert_eq!(out, [3.0, 4.0, 5.0]);
        assert_eq!(buf.written(), 5);
    }

    /// One second of silence with a kick in the middle.
    fn kick_after_silence(rate: u32) -> Vec<f32> {
        let mut samples = vec![0.0f32; rate as usize];
        let at = rate as usize / 2;
        for i in 0..(rate as usize / 5) {
            let t = i as f32 / rate as f32;
            samples[at + i] =
                0.8 * (-t / 0.08).exp() * (2.0 * std::f32::consts::PI * 55.0 * t).sin();
        }
        samples
    }

    #[test]
    fn analyzer_reports_an_onset_played_between_frames() {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        let mut analyzer = VisualizerAnalyzer::new();
        next_frame(&mut analyzer, &buf, rate); // starts reading from here
        let mut onsets = 0;
        for tick in kick_after_silence(rate).chunks(1600) {
            buf.push(tick);
            let frame = next_frame(&mut analyzer, &buf, rate);
            assert_eq!(frame.bands.len(), 32);
            if frame.onset > 0.0 {
                onsets += 1;
            }
        }
        assert_eq!(onsets, 1);
    }

    #[test]
    fn analyzer_skips_a_backlog_instead_of_reporting_it_late() {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        let mut analyzer = VisualizerAnalyzer::new();
        next_frame(&mut analyzer, &buf, rate);
        // A whole second (kick included) played while nobody read.
        buf.push(&kick_after_silence(rate));
        assert_eq!(next_frame(&mut analyzer, &buf, rate).onset, 0.0);
    }

    fn next_frame(
        analyzer: &mut VisualizerAnalyzer,
        buf: &AudioVisualizerBuffer,
        rate: u32,
    ) -> VisualizerFrame {
        analyzer.frame(buf, rate, false).expect("a frame")
    }

    fn tone(secs: f32, hz: f32, amplitude: f32, rate: u32) -> Vec<f32> {
        (0..(secs * rate as f32) as usize)
            .map(|i| amplitude * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    /// The bands of a steady tone, and the index of the loudest.
    fn tone_bands(hz: f32, amplitude: f32) -> (Vec<f32>, usize) {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        buf.push(&tone(0.1, hz, amplitude, rate));
        let bands = next_frame(&mut VisualizerAnalyzer::new(), &buf, rate).bands;
        let loudest = (0..bands.len())
            .max_by(|&a, &b| bands[a].total_cmp(&bands[b]))
            .unwrap();
        (bands, loudest)
    }

    #[test]
    fn a_full_scale_tone_reads_one_in_a_narrow_or_wide_band() {
        // FFT bins 3 and 320 at 48 kHz: a one-bin band and a ~50-bin one.
        for (hz, band) in [(140.625, 6), (15_000.0, 31)] {
            let (bands, loudest) = tone_bands(hz, 1.0);
            assert_eq!(loudest, band, "{hz} Hz");
            assert!(bands[band] > 0.95, "{hz} Hz reads {}", bands[band]);
        }
    }

    #[test]
    fn a_band_is_linear_in_db_down_to_the_floor() {
        let (full, band) = tone_bands(15_000.0, 1.0);
        let (quieter, _) = tone_bands(15_000.0, 0.1); // -20 dB
        assert!((full[band] - quieter[band] - 20.0 / 60.0).abs() < 0.01);
        let (floor, _) = tone_bands(15_000.0, 0.001); // -60 dB
        assert!(floor.iter().all(|&b| b == 0.0));
    }

    #[test]
    fn silence_sends_zero_bands_for_two_seconds_then_stops_until_a_signal() {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        let mut analyzer = VisualizerAnalyzer::new();
        next_frame(&mut analyzer, &buf, rate);
        buf.push(&tone(0.1, 1000.0, 0.5, rate));
        next_frame(&mut analyzer, &buf, rate);

        let tick = vec![0.0; 4800]; // 100 ms
        for i in 1..=20 {
            buf.push(&tick);
            let frame = next_frame(&mut analyzer, &buf, rate);
            assert!(frame.bands.iter().all(|&b| b == 0.0), "tick {i}");
        }
        for _ in 0..3 {
            buf.push(&tick);
            assert_eq!(analyzer.frame(&buf, rate, false), None);
        }
        buf.push(&tone(0.1, 1000.0, 0.5, rate));
        assert!(next_frame(&mut analyzer, &buf, rate)
            .bands
            .iter()
            .any(|&b| b > 0.0));
    }

    #[test]
    fn silence_missed_by_the_reader_still_sends_zero_bands() {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        let mut analyzer = VisualizerAnalyzer::new();
        next_frame(&mut analyzer, &buf, rate);
        buf.push(&tone(0.1, 1000.0, 0.5, rate));
        next_frame(&mut analyzer, &buf, rate);
        // Three seconds of silence played while nobody read.
        buf.push(&vec![0.0; rate as usize * 3]);
        let frame = next_frame(&mut analyzer, &buf, rate);
        assert!(frame.bands.iter().all(|&b| b == 0.0));
    }

    #[test]
    fn muted_counts_as_silence_and_unmuting_is_not_an_onset() {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        let mut analyzer = VisualizerAnalyzer::new();
        next_frame(&mut analyzer, &buf, rate);
        let bass = tone(3.0, 70.0, 0.5, rate);
        let mut ticks = bass.chunks(1600);
        for tick in ticks.by_ref().take(15) {
            buf.push(tick);
            next_frame(&mut analyzer, &buf, rate);
        }
        for tick in ticks.by_ref().take(30) {
            buf.push(tick);
            let frame = analyzer.frame(&buf, rate, true).expect("tail");
            assert_eq!(frame.onset, 0.0);
            assert!(frame.bands.iter().all(|&b| b == 0.0));
        }
        for tick in ticks {
            buf.push(tick);
            assert_eq!(next_frame(&mut analyzer, &buf, rate).onset, 0.0);
        }
    }

    #[test]
    fn analyzer_first_frame_has_no_onset() {
        let rate = 48_000;
        let buf = AudioVisualizerBuffer::new();
        buf.push(&kick_after_silence(rate));
        let mut analyzer = VisualizerAnalyzer::new();
        assert_eq!(next_frame(&mut analyzer, &buf, rate).onset, 0.0);
    }
}
