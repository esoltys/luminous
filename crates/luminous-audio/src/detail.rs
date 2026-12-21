//! The detail visualizer feed: a fine-grained spectrum of what is playing,
//! one column of a spectrogram per read. It reads the same mono ring as the
//! spectrum bands and measures on the same dB scale. Callers see only
//! `AudioEngine::detail_frame`.

use crate::spectrum::{AudioVisualizerBuffer, PowerSpectrum};
use serde::Serialize;

/// Log-spaced frequency rows per frame.
const ROWS: usize = 128;
const LOW_HZ: f32 = 20.0;
const HIGH_HZ: f32 = 20_000.0;

/// One frame of the detail feed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DetailFrame {
    /// 128 log-spaced levels from 20 Hz to 20 kHz, lowest first, in `[0, 1]`:
    /// linear in dB from -60 dBFS (0) to full scale (1).
    pub rows: Vec<f32>,
}

/// Turns the ring buffer into [`DetailFrame`]s, keeping its FFT plan between
/// frames.
pub(crate) struct DetailAnalyzer {
    /// Output rate `spectrum` was sized for; 0 until the first frame.
    sample_rate: u32,
    spectrum: PowerSpectrum,
    recent: Vec<f32>,
}

/// Samples analyzed at `sample_rate`: the power of two covering about 85 ms
/// (4096 at 48 kHz), so bins stay about 12 Hz wide and the bass rows stay
/// apart at any rate.
fn fft_size(sample_rate: u32) -> usize {
    let samples = (u64::from(sample_rate) * 4096 / 48_000) as usize;
    samples.next_power_of_two().max(1024)
}

impl DetailAnalyzer {
    pub(crate) fn new() -> Self {
        Self {
            sample_rate: 0,
            spectrum: PowerSpectrum::new(fft_size(0)),
            recent: Vec::new(),
        }
    }

    /// The spectrum of the newest samples in `buffer`, played at
    /// `sample_rate`.
    pub(crate) fn frame(
        &mut self,
        buffer: &AudioVisualizerBuffer,
        sample_rate: u32,
    ) -> DetailFrame {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            let size = fft_size(sample_rate);
            if size != self.spectrum.size() {
                self.spectrum = PowerSpectrum::new(size);
            }
        }
        self.recent.resize(self.spectrum.size(), 0.0);
        buffer.latest(&mut self.recent);
        self.spectrum.analyse(&self.recent);
        DetailFrame {
            rows: (0..ROWS).map(|row| self.row(row, sample_rate)).collect(),
        }
    }

    /// The level of row `row`: the bins centred inside its range, or, where
    /// the row is narrower than a bin, the one nearest its middle. 0 above the
    /// Nyquist frequency.
    fn row(&self, row: usize, sample_rate: u32) -> f32 {
        let edge = |i: usize| LOW_HZ * (HIGH_HZ / LOW_HZ).powf(i as f32 / ROWS as f32);
        let (low, high) = (edge(row), edge(row + 1));
        if low >= sample_rate as f32 / 2.0 {
            return 0.0;
        }
        let hz_per_bin = sample_rate as f32 / self.spectrum.size() as f32;
        let bin = |hz: f32| ((hz / hz_per_bin).round() as usize).min(self.spectrum.bins() - 1);
        let (start, end) = (bin(low), bin(high));
        if end > start {
            self.spectrum.level(start..end)
        } else {
            let middle = bin((low * high).sqrt());
            self.spectrum.level(middle..middle + 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame for a steady tone at `hz` played at `rate`.
    fn tone_rows(analyzer: &mut DetailAnalyzer, hz: f32, amplitude: f32, rate: u32) -> Vec<f32> {
        let buf = AudioVisualizerBuffer::new();
        let tone: Vec<f32> = (0..rate / 4)
            .map(|i| amplitude * (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin())
            .collect();
        buf.push(&tone);
        analyzer.frame(&buf, rate).rows
    }

    fn loudest(rows: &[f32]) -> usize {
        (0..rows.len())
            .max_by(|&a, &b| rows[a].total_cmp(&rows[b]))
            .unwrap()
    }

    /// The row whose range holds `hz`.
    fn row_of(hz: f32) -> usize {
        ((hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln() * ROWS as f32) as usize
    }

    #[test]
    fn a_tone_lights_the_row_at_its_frequency_at_every_sample_rate() {
        let mut analyzer = DetailAnalyzer::new();
        for rate in [44_100, 48_000, 96_000, 192_000, 48_000] {
            for hz in [100.0, 1000.0, 10_000.0] {
                let rows = tone_rows(&mut analyzer, hz, 1.0, rate);
                assert_eq!(rows.len(), ROWS);
                // Bass rows are narrower than a bin, so several share one:
                // the guarantee is one bin or one row, whichever is wider.
                let row = loudest(&rows);
                let bin_hz = rate as f32 / fft_size(rate) as f32;
                let row_hz = LOW_HZ * (HIGH_HZ / LOW_HZ).powf((row as f32 + 0.5) / ROWS as f32);
                assert!(
                    (row_hz - hz).abs() <= bin_hz.max(hz * 0.06),
                    "{hz} Hz at {rate} shows at {row_hz} Hz"
                );
                assert!(rows[row] > 0.9, "{hz} Hz at {rate} reads {}", rows[row]);
            }
        }
    }

    #[test]
    fn a_row_is_linear_in_db() {
        let mut analyzer = DetailAnalyzer::new();
        let full = tone_rows(&mut analyzer, 1000.0, 1.0, 48_000);
        let quieter = tone_rows(&mut analyzer, 1000.0, 0.1, 48_000); // -20 dB
        let row = loudest(&full);
        assert!((full[row] - quieter[row] - 20.0 / 60.0).abs() < 0.01);
    }

    #[test]
    fn silence_is_a_frame_of_zeros() {
        let rows = DetailAnalyzer::new()
            .frame(&AudioVisualizerBuffer::new(), 48_000)
            .rows;
        assert_eq!(rows, vec![0.0; ROWS]);
    }

    #[test]
    fn rows_above_the_nyquist_frequency_read_zero() {
        let rows = tone_rows(&mut DetailAnalyzer::new(), 7_900.0, 1.0, 16_000);
        assert!(rows[row_of(9_000.0)..].iter().all(|&level| level == 0.0));
    }

    #[test]
    fn the_fft_grows_with_the_sample_rate() {
        assert_eq!(fft_size(44_100), 4096);
        assert_eq!(fft_size(48_000), 4096);
        assert_eq!(fft_size(96_000), 8192);
        assert_eq!(fft_size(192_000), 16_384);
    }
}
