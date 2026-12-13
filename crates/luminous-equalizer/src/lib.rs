//! Luminous's equalizer: a 10-band graphic EQ and an up-to-20-band
//! parametric EQ (peak and shelf bands), each with its own preamp and preset
//! name, run as a cascade of RBJ cookbook biquads over interleaved f32 audio.
//!
//! Callers describe *what* the EQ should be ([`EqualizerConfig`] for edits,
//! [`EqualizerState`] for save/restore, built-in preset names) and read back
//! *what it does* (magnitude response curves, [`EQUALIZER_RANGES`]). Filter
//! coefficients, per-channel state memory and the cascade layout stay inside.
//!
//! Real-time contract: [`Equalizer::process_interleaved`] never allocates or
//! blocks, so it can run inside an audio output callback. Every other method
//! may allocate and belongs off the audio thread.

pub mod apo;
pub use apo::{
    format_parametric_profile, parse_parametric_profile, read_profile_file, ImportError,
    ImportedProfile, RangeField, UnsupportedFilter, MAX_PROFILE_FILE_BYTES,
};

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Inclusive bounds of one EQ value. The EQ clamps with these; callers that
/// need the limits (e.g. for a control's min and max) read them from here, so
/// each range is stated once, at the layer that enforces it. Serializes as
/// `{"min": .., "max": ..}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bounds {
    pub min: f32,
    pub max: f32,
}

impl Bounds {
    /// Clamps `value` into range; NaN falls to `min` rather than passing
    /// through `f32::clamp` unchanged.
    fn clamp(self, value: f32) -> f32 {
        if value.is_nan() {
            self.min
        } else {
            value.clamp(self.min, self.max)
        }
    }

    /// Whether `value` is a finite number inside the range.
    pub fn contains(self, value: f32) -> bool {
        value.is_finite() && value >= self.min && value <= self.max
    }
}

const EQ_BANDS: [f32; 10] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Default Q for graphic-mode bands. The 10 bands are spaced 1 octave apart
/// (9 octaves / 9 gaps across 31.25 Hz – 16 kHz), and the textbook Q for a
/// constant-Q filter whose -3 dB points meet its neighbors at that spacing is
/// `Q = 1 / (2 * sinh((ln2/2) * BW_octaves))`, which for `BW = 1` octave is
/// `sqrt(2) ≈ 1.414` — the standard value used by octave-band graphic EQs.
const GRAPHIC_Q: f32 = std::f32::consts::SQRT_2;

/// Shelf Q giving the RBJ cookbook's slope `S = 1` shelf — "as steep as it
/// can be without overshoot", a smooth monotonic corner. The graphic mode's
/// edge bands use it, as do default/migrated parametric shelves; a
/// parametric shelf may set any Q (higher overshoots, lower is gentler).
const SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Hard bounds of every EQ value (#1249), published as [`EQUALIZER_RANGES`].
const EQ_FREQ_RANGE: Bounds = Bounds {
    min: 20.0,
    max: 20000.0,
};
/// ±20 dB matches AutoEq, whose profiles use up to that per filter (#1336).
const EQ_GAIN_RANGE: Bounds = Bounds {
    min: -20.0,
    max: 20.0,
};
const EQ_Q_RANGE: Bounds = Bounds {
    min: 0.1,
    max: 10.0,
};
/// Deeper cut than boost: an AutoEq preamp is minus the profile's largest
/// boost, so a +16 dB bass shelf ships with −16 dB of preamp.
const EQ_PREAMP_RANGE: Bounds = Bounds {
    min: -24.0,
    max: 12.0,
};

/// A parametric layout holds between `PARAMETRIC_MIN_BANDS` and
/// `PARAMETRIC_MAX_BANDS` bands. The cap keeps the audio thread's cascade a
/// fixed, pre-allocated size.
const PARAMETRIC_MAX_BANDS: usize = 20;
const PARAMETRIC_MIN_BANDS: usize = 1;

/// Every EQ bound in one payload. A parametric layout holds between
/// `min_bands` and `max_bands` bands.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct EqualizerRanges {
    pub freq: Bounds,
    pub gain_db: Bounds,
    pub q: Bounds,
    pub preamp: Bounds,
    pub max_bands: usize,
    pub min_bands: usize,
}

pub const EQUALIZER_RANGES: EqualizerRanges = EqualizerRanges {
    freq: EQ_FREQ_RANGE,
    gain_db: EQ_GAIN_RANGE,
    q: EQ_Q_RANGE,
    preamp: EQ_PREAMP_RANGE,
    max_bands: PARAMETRIC_MAX_BANDS,
    min_bands: PARAMETRIC_MIN_BANDS,
};

/// Which RBJ cookbook filter shape a band uses: a peak (bell that rolls back
/// to 0 dB away from center) or a shelf (holds its gain flat below/above the
/// corner, like a bass/treble control). The same set as Equalizer APO's
/// `PK` / `LSC` / `HSC`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParametricKind {
    #[default]
    Peak,
    LowShelf,
    HighShelf,
}

// ---------------------------------------------------------------------------
// Biquad Filter (Peaking EQ / Shelf, RBJ Audio EQ Cookbook)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct BiquadFilter {
    // Coefficients
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,

    // State memory
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Default for BiquadFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl BiquadFilter {
    fn new() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    /// Set this filter's coefficients for the given band shape.
    fn calculate_for_kind(&mut self, kind: ParametricKind, f0: f32, fs: f32, gain_db: f32, q: f32) {
        match kind {
            ParametricKind::Peak => self.calculate_coefficients_q(f0, fs, gain_db, q),
            ParametricKind::LowShelf => self.calculate_low_shelf(f0, fs, gain_db, q),
            ParametricKind::HighShelf => self.calculate_high_shelf(f0, fs, gain_db, q),
        }
    }

    /// Peaking EQ coefficients with an explicit Q.
    fn calculate_coefficients_q(&mut self, f0: f32, fs: f32, gain_db: f32, q: f32) {
        if self.bypass_if_flat(gain_db) {
            return;
        }

        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let alpha = w0.sin() / (2.0 * q);

        let cos_w0 = w0.cos();

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.normalize(b0, b1, b2, a0, a1, a2);
    }

    /// Low-shelf coefficients (RBJ cookbook, Q form — the Equalizer APO /
    /// AutoEq `LSC` semantics). Holds `gain_db` flat below `f0` instead of
    /// rolling back to 0 dB; `q` sets the corner's steepness (`SHELF_Q` is
    /// the overshoot-free cookbook `S = 1` shelf).
    fn calculate_low_shelf(&mut self, f0: f32, fs: f32, gain_db: f32, q: f32) {
        if self.bypass_if_flat(gain_db) {
            return;
        }

        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.normalize(b0, b1, b2, a0, a1, a2);
    }

    /// High-shelf coefficients (RBJ cookbook, Q form — `HSC`). Holds
    /// `gain_db` flat above `f0` instead of rolling back to 0 dB.
    fn calculate_high_shelf(&mut self, f0: f32, fs: f32, gain_db: f32, q: f32) {
        if self.bypass_if_flat(gain_db) {
            return;
        }

        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * f0 / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.normalize(b0, b1, b2, a0, a1, a2);
    }

    /// Identity (pass-through) coefficients — a flat or disabled band.
    fn set_identity(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    /// Flat (identity) response if gain is zero — every filter shape
    /// converges to a no-op here, so short-circuiting avoids feeding the
    /// trig/sqrt work a degenerate `A = 1` case. Returns whether it bypassed.
    fn bypass_if_flat(&mut self, gain_db: f32) -> bool {
        if gain_db.abs() < 0.05 {
            self.set_identity();
            true
        } else {
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn normalize(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;

        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;

        y
    }

    /// Magnitude of this filter's frequency response |H(e^jω)| at `freq`,
    /// in dB, evaluated from the coefficients `process` actually runs.
    fn magnitude_db(&self, freq: f32, fs: f32) -> f32 {
        let w = 2.0 * std::f64::consts::PI * freq as f64 / fs as f64;
        let (c1, s1) = (w.cos(), w.sin());
        let (c2, s2) = ((2.0 * w).cos(), (2.0 * w).sin());
        let (b0, b1, b2) = (self.b0 as f64, self.b1 as f64, self.b2 as f64);
        let (a1, a2) = (self.a1 as f64, self.a2 as f64);
        // H(z) = (b0 + b1 z^-1 + b2 z^-2) / (1 + a1 z^-1 + a2 z^-2), z = e^jω
        let num_re = b0 + b1 * c1 + b2 * c2;
        let num_im = -(b1 * s1 + b2 * s2);
        let den_re = 1.0 + a1 * c1 + a2 * c2;
        let den_im = -(a1 * s1 + a2 * s2);
        let num = num_re * num_re + num_im * num_im;
        let den = den_re * den_re + den_im * den_im;
        (10.0 * (num / den).log10()) as f32
    }
}

// ---------------------------------------------------------------------------
// Equalizer modes & parametric band definition
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqMode {
    Graphic10,
    /// Stored as `"parametric20"` before #1332; still accepted on load.
    #[serde(alias = "parametric20")]
    Parametric,
}

fn default_true() -> bool {
    true
}

/// One band of the parametric layout. `kind` and `enabled` default so a
/// pre-#1332 `{freq, gain_db, q}` band still parses (as an enabled peak).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParametricBand {
    #[serde(default)]
    pub kind: ParametricKind,
    pub freq: f32,
    pub gain_db: f32,
    pub q: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl ParametricBand {
    /// A flat (0 dB) peak — the neutral band layouts are padded with.
    const fn flat_peak(freq: f32) -> Self {
        Self {
            kind: ParametricKind::Peak,
            freq,
            gain_db: 0.0,
            q: PARAMETRIC_DEFAULT_Q,
            enabled: true,
        }
    }

    /// This band with every numeric field inside its `EQ_*_RANGE`.
    fn clamped(self) -> Self {
        Self {
            freq: EQ_FREQ_RANGE.clamp(self.freq),
            gain_db: EQ_GAIN_RANGE.clamp(self.gain_db),
            q: EQ_Q_RANGE.clamp(self.q),
            ..self
        }
    }
}

/// The default layout's 20 bands are spaced 9/19 ≈ 0.474 octaves apart (see
/// `default_parametric_bands`). Plugging that into the same Q-vs-bandwidth
/// relation used for `GRAPHIC_Q` gives the "critically spaced" Q whose -3 dB
/// points just meet each neighbor (≈3.03) — rounded to a clean default.
const PARAMETRIC_DEFAULT_Q: f32 = 3.0;
const DEFAULT_LAYOUT_BANDS: usize = 20;

/// The default layout: 20 flat bands log-spaced across the same 31.25 Hz –
/// 16 kHz span as the graphic bands (≈ half-octave spacing), with a low
/// shelf at the bottom, a high shelf at the top and peaks in between.
fn default_parametric_bands() -> Vec<ParametricBand> {
    let octaves = (16000.0f32 / 31.25).log2(); // = 9 octaves
    (0..DEFAULT_LAYOUT_BANDS)
        .map(|i| {
            let exp = octaves * i as f32 / (DEFAULT_LAYOUT_BANDS - 1) as f32;
            let mut band = ParametricBand::flat_peak((31.25 * 2.0f32.powf(exp)).round());
            if i == 0 {
                band.kind = ParametricKind::LowShelf;
                band.q = SHELF_Q;
            } else if i == DEFAULT_LAYOUT_BANDS - 1 {
                band.kind = ParametricKind::HighShelf;
                band.q = SHELF_Q;
            }
            band
        })
        .collect()
}

/// Snapshot of the user-adjustable EQ state — the value type crossing the
/// IPC boundary in both directions. The frontend edits a config and applies
/// it whole; the echoed snapshot (post-clamping) is the canonical state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqualizerConfig {
    pub enabled: bool,
    pub mode: EqMode,
    pub gains: [f32; 10],
    pub preamp: f32,
    pub parametric: Vec<ParametricBand>,
    /// The preset the active mode's bands came from: a `BUILTIN_PRESETS`
    /// name, a caller-chosen label (see `Equalizer::load_parametric_preset`),
    /// or `None` (Custom). Backend-owned — `Equalizer::apply` ignores the
    /// incoming value.
    #[serde(default)]
    pub active_preset: Option<String>,
}

/// One mode's own preamp and preset name. Each mode keeps its own, so
/// toggling between them never carries one mode's state over.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeSettings {
    pub preamp: f32,
    pub preset: Option<String>,
}

/// Everything needed to restore an `Equalizer` exactly: both modes' bands
/// and both modes' preamp/preset, not just the active mode's (which is all an
/// `EqualizerConfig` carries). The value to persist across restarts.
#[derive(Clone, Debug, PartialEq)]
pub struct EqualizerState {
    pub enabled: bool,
    pub mode: EqMode,
    pub gains: [f32; 10],
    pub parametric: Vec<ParametricBand>,
    pub graphic_settings: ModeSettings,
    pub parametric_settings: ModeSettings,
}

impl EqualizerState {
    /// `mode`'s preamp and preset.
    pub fn settings(&self, mode: EqMode) -> &ModeSettings {
        match mode {
            EqMode::Graphic10 => &self.graphic_settings,
            EqMode::Parametric => &self.parametric_settings,
        }
    }
}

/// Every built-in preset as its 10 graphic band gains (dB, bass to treble),
/// in picker order: Flat first, then the classic set alphabetically. This is
/// the one definition: the parametric version (`parametric_preset`) and the
/// preamp (`builtin_preamp`) are both derived from these gains, so the three
/// can never disagree.
const BUILTIN_TABLE: [(&str, [f32; 10]); 18] = [
    ("Flat", [0.0; 10]),
    (
        "Classical",
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -4.5, -4.5, -4.5, -6.0],
    ),
    ("Club", [0.0, 0.0, 2.0, 3.5, 3.5, 3.5, 2.0, 0.0, 0.0, 0.0]),
    (
        "Dance",
        [6.0, 4.5, 1.0, -0.5, -0.5, -4.0, -4.5, -4.5, -0.5, -0.5],
    ),
    (
        "Full Bass",
        [6.0, 6.0, 6.0, 3.5, 1.0, -3.0, -5.5, -6.5, -7.0, -7.0],
    ),
    (
        "Full Bass & Treble",
        [4.5, 3.5, 0.0, -4.5, -3.5, 1.0, 5.0, 7.0, 7.5, 7.5],
    ),
    (
        "Full Treble",
        [-6.0, -6.0, -6.0, -3.0, 1.5, 7.0, 10.0, 10.0, 10.0, 11.0],
    ),
    (
        "Laptop Speakers/Headphones",
        [3.0, 7.0, 3.0, -2.5, -2.0, 1.0, 3.0, 6.0, 8.0, 9.0],
    ),
    (
        "Large Hall",
        [6.5, 6.5, 3.5, 3.5, 0.0, -3.5, -3.5, -3.5, 0.0, 0.0],
    ),
    ("Live", [-3.5, 0.0, 2.5, 3.0, 3.5, 3.5, 2.5, 1.5, 1.5, 1.0]),
    ("Party", [4.5, 4.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.5, 4.5]),
    (
        "Pop",
        [-1.5, 3.0, 4.5, 5.0, 3.0, -1.0, -2.0, -2.0, -1.5, -1.5],
    ),
    (
        "Reggae",
        [0.0, 0.0, -0.5, -4.0, 0.0, 4.0, 4.0, 0.0, 0.0, 0.0],
    ),
    (
        "Rock",
        [5.0, 3.0, -3.5, -5.0, -2.5, 2.5, 5.5, 7.0, 7.0, 7.0],
    ),
    (
        "Ska",
        [-2.0, -3.5, -3.0, -0.5, 2.5, 3.5, 5.5, 6.0, 7.0, 6.0],
    ),
    (
        "Soft",
        [3.0, 1.0, -1.0, -2.0, -1.0, 2.5, 5.0, 6.0, 7.0, 7.5],
    ),
    (
        "Soft Rock",
        [2.5, 2.5, 1.0, -0.5, -3.0, -3.5, -2.5, -0.5, 1.5, 5.5],
    ),
    (
        "Techno",
        [5.0, 3.5, 0.0, -3.5, -3.5, 0.0, 5.0, 6.0, 6.0, 5.5],
    ),
];

/// The built-in preset names, in picker order; also the canonical
/// `active_preset` values. Every one has a graphic version (`preset_gains`)
/// and a parametric one (`parametric_preset`).
pub const BUILTIN_PRESETS: [&str; BUILTIN_TABLE.len()] = {
    let mut names = [""; BUILTIN_TABLE.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = BUILTIN_TABLE[i].0;
        i += 1;
    }
    names
};

/// The canonical `BUILTIN_PRESETS` spelling of `name` (case-insensitive,
/// spaces optional), or `None` if it isn't a built-in. A retired name (Bass
/// Boost, Vocal Boost) is `None`: a stored state naming one loads as custom.
pub fn builtin_preset_name(name: &str) -> Option<&'static str> {
    let key = name.to_lowercase().replace(' ', "");
    BUILTIN_PRESETS
        .into_iter()
        .find(|p| p.to_lowercase().replace(' ', "") == key)
}

/// Named 10-band graphic presets. Unknown names fall back to flat.
pub fn preset_gains(name: &str) -> [f32; 10] {
    let canonical = builtin_preset_name(name).unwrap_or("Flat");
    BUILTIN_TABLE
        .iter()
        .find(|(n, _)| *n == canonical)
        .map_or([0.0; 10], |(_, gains)| *gains)
}

/// The preamp (dB) a built-in loads with: minus its largest boost, as an
/// AutoEq profile does, so the preset never clips. Flat, and any preset that
/// only cuts, gets 0.
pub fn builtin_preamp(name: &str) -> f32 {
    -preset_gains(name).into_iter().fold(0.0, f32::max)
}

/// A built-in as a parametric filter list. Flat is the default 20-band
/// layout; every other preset is the graphic version's own ten filters (edge
/// shelves, peaks between) carrying its gains, so both modes sound alike.
/// `None` for a name that isn't a built-in.
pub fn parametric_preset(name: &str) -> Option<Vec<ParametricBand>> {
    let canonical = builtin_preset_name(name)?;
    if canonical == "Flat" {
        return Some(default_parametric_bands());
    }
    let last = EQ_BANDS.len() - 1;
    Some(
        EQ_BANDS
            .iter()
            .zip(preset_gains(canonical))
            .enumerate()
            .map(|(idx, (&freq, gain_db))| {
                let (kind, q) = match idx {
                    0 => (ParametricKind::LowShelf, SHELF_Q),
                    i if i == last => (ParametricKind::HighShelf, SHELF_Q),
                    _ => (ParametricKind::Peak, GRAPHIC_Q),
                };
                ParametricBand {
                    kind,
                    freq,
                    gain_db,
                    q,
                    enabled: true,
                }
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// Equalizer — 10-band graphic or up-to-20-band parametric cascade
// ---------------------------------------------------------------------------

/// The equalizer: both modes' bands, preamps and preset names, plus the live
/// filter cascade for the output format. Every input is clamped into
/// `EQUALIZER_RANGES` on the way in, so its state is always valid.
#[derive(Debug)]
pub struct Equalizer {
    enabled: bool,
    mode: EqMode,
    gains: [f32; 10], // graphic dB gains per band (EQ_GAIN_RANGE)
    preamp: f32,      // Pre-amp gain (EQ_PREAMP_RANGE) of the active mode
    /// Fixed-size so the audio thread never allocates; only the first
    /// `parametric_len` entries are live.
    parametric: [ParametricBand; PARAMETRIC_MAX_BANDS],
    parametric_len: usize,
    /// See `EqualizerConfig::active_preset`. Never touched by the audio thread.
    active_preset: Option<String>,
    /// The other mode's preamp and preset. Each mode keeps its own, swapped
    /// in by `set_mode`, so toggling never carries one mode's state over.
    inactive_preamp: f32,
    inactive_preset: Option<String>,
    channels: usize,
    channel_filters: Vec<Vec<BiquadFilter>>, // graphic cascade, per channel
    parametric_filters: Vec<Vec<BiquadFilter>>, // parametric cascade (MAX slots), per channel
    sample_rate: u32,
}

impl Default for Equalizer {
    fn default() -> Self {
        Self::new()
    }
}

impl Equalizer {
    pub fn new() -> Self {
        let mut eq = Self {
            enabled: false,
            mode: EqMode::Graphic10,
            gains: [0.0; 10],
            preamp: 0.0,
            parametric: [ParametricBand::flat_peak(1000.0); PARAMETRIC_MAX_BANDS],
            parametric_len: 0,
            active_preset: Some("Flat".to_string()),
            inactive_preamp: 0.0,
            inactive_preset: Some("Flat".to_string()),
            channels: 2,
            channel_filters: vec![vec![BiquadFilter::new(); 10]; 2],
            parametric_filters: vec![vec![BiquadFilter::new(); PARAMETRIC_MAX_BANDS]; 2],
            sample_rate: 44100,
        };
        eq.load_parametric(&default_parametric_bands());
        eq
    }

    /// The live parametric layout, in the order the user arranged it.
    fn parametric_bands(&self) -> &[ParametricBand] {
        &self.parametric[..self.parametric_len]
    }

    /// The sample rate the cascade is tuned for (`update_format`).
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The active mode's user-adjustable state, as the UI edits it.
    pub fn config(&self) -> EqualizerConfig {
        EqualizerConfig {
            enabled: self.enabled,
            mode: self.mode,
            gains: self.gains,
            preamp: self.preamp,
            parametric: self.parametric_bands().to_vec(),
            active_preset: self.active_preset.clone(),
        }
    }

    /// The complete state, both modes included — what to persist.
    pub fn state(&self) -> EqualizerState {
        let active = ModeSettings {
            preamp: self.preamp,
            preset: self.active_preset.clone(),
        };
        let inactive = ModeSettings {
            preamp: self.inactive_preamp,
            preset: self.inactive_preset.clone(),
        };
        let (graphic_settings, parametric_settings) = match self.mode {
            EqMode::Graphic10 => (active, inactive),
            EqMode::Parametric => (inactive, active),
        };
        EqualizerState {
            enabled: self.enabled,
            mode: self.mode,
            gains: self.gains,
            parametric: self.parametric_bands().to_vec(),
            graphic_settings,
            parametric_settings,
        }
    }

    /// Replace the whole state with `state`, clamping every value. An empty
    /// `parametric` list (nothing saved yet) restores the default layout.
    pub fn restore(&mut self, state: &EqualizerState) {
        self.enabled = state.enabled;
        self.load_preset(state.gains);
        if state.parametric.is_empty() {
            self.load_parametric(&default_parametric_bands());
        } else {
            self.load_parametric(&state.parametric);
        }
        self.set_mode(state.mode);
        for mode in [EqMode::Graphic10, EqMode::Parametric] {
            let settings = state.settings(mode);
            self.set_mode_state(mode, settings.preamp, settings.preset.clone());
        }
    }

    /// Turn processing on or off. Bands, preamps and presets are kept.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Name the active mode's current bands, or mark them Custom with `None`.
    /// The label is opaque here; callers use it for their own preset keys.
    pub fn set_active_preset(&mut self, preset: Option<String>) {
        self.active_preset = preset;
    }

    /// How many bands of the active mode currently change the sound: graphic
    /// bands off 0 dB, or enabled parametric bands off 0 dB.
    pub fn active_band_count(&self) -> usize {
        const AUDIBLE_DB: f32 = 0.01;
        match self.mode {
            EqMode::Graphic10 => self.gains.iter().filter(|g| g.abs() > AUDIBLE_DB).count(),
            EqMode::Parametric => self
                .parametric_bands()
                .iter()
                .filter(|b| b.enabled && b.gain_db.abs() > AUDIBLE_DB)
                .count(),
        }
    }

    /// Re-tune the filter cascade for the output device's actual sample
    /// rate/channel count. Call it whenever the output stream is (re)built,
    /// not on every track, since the stream (and its format) stays open
    /// across ordinary track changes. A channel-count change reallocates the
    /// whole cascade — new `BiquadFilter`s start with zeroed state memory —
    /// but a sample-rate-only change just recomputes coefficients in place,
    /// leaving each filter's existing `x1/x2/y1/y2` state as-is.
    pub fn update_format(&mut self, sample_rate: u32, channels: usize) {
        let mut changed = false;
        if self.sample_rate != sample_rate {
            self.sample_rate = sample_rate;
            changed = true;
        }
        if self.channels != channels {
            self.channels = channels;
            self.channel_filters = vec![vec![BiquadFilter::new(); 10]; channels];
            self.parametric_filters =
                vec![vec![BiquadFilter::new(); PARAMETRIC_MAX_BANDS]; channels];
            changed = true;
        }
        if changed {
            self.recalculate();
        }
    }

    /// Switch the active cascade, swapping in that mode's own preamp and
    /// preset. Both modes' bands are always kept; nothing is converted.
    fn set_mode(&mut self, mode: EqMode) {
        if self.mode != mode {
            self.mode = mode;
            std::mem::swap(&mut self.preamp, &mut self.inactive_preamp);
            std::mem::swap(&mut self.active_preset, &mut self.inactive_preset);
            // Recreate filters so the newly active cascade starts with clean
            // state memory instead of stale samples from a previous session.
            self.channel_filters = vec![vec![BiquadFilter::new(); 10]; self.channels];
            self.parametric_filters =
                vec![vec![BiquadFilter::new(); PARAMETRIC_MAX_BANDS]; self.channels];
            self.recalculate();
        }
    }

    fn set_gain(&mut self, band_idx: usize, gain_db: f32) {
        if band_idx < 10 {
            self.gains[band_idx] = EQ_GAIN_RANGE.clamp(gain_db);
            self.recalculate_band(band_idx);
        }
    }

    fn set_preamp(&mut self, preamp_db: f32) {
        self.preamp = EQ_PREAMP_RANGE.clamp(preamp_db);
    }

    /// Set `mode`'s preamp (clamped) and preset, whether or not it is active.
    fn set_mode_state(&mut self, mode: EqMode, preamp_db: f32, preset: Option<String>) {
        let preamp_db = EQ_PREAMP_RANGE.clamp(preamp_db);
        if mode == self.mode {
            self.preamp = preamp_db;
            self.active_preset = preset;
        } else {
            self.inactive_preamp = preamp_db;
            self.inactive_preset = preset;
        }
    }

    fn preset_mut(&mut self, mode: EqMode) -> &mut Option<String> {
        if mode == self.mode {
            &mut self.active_preset
        } else {
            &mut self.inactive_preset
        }
    }

    /// Apply a whole config in one step, clamping every field. Returns the
    /// canonical post-clamp snapshot.
    ///
    /// The config's preamp belongs to the mode it was edited in, so it is set
    /// before any mode change, which then swaps in the new mode's own preamp
    /// and preset. A change to a mode's band shape (graphic gains, parametric
    /// bands) clears that mode's preset — it becomes Custom. Toggling the EQ
    /// or moving the preamp keeps it: the preamp is headroom, not shape.
    pub fn apply(&mut self, config: &EqualizerConfig) -> EqualizerConfig {
        let before = self.config();
        self.enabled = config.enabled;
        for (idx, gain_db) in config.gains.iter().enumerate() {
            self.set_gain(idx, *gain_db);
        }
        self.set_preamp(config.preamp);
        self.load_parametric(&config.parametric);
        if self.gains != before.gains {
            *self.preset_mut(EqMode::Graphic10) = None;
        }
        if self.parametric_bands() != before.parametric.as_slice() {
            *self.preset_mut(EqMode::Parametric) = None;
        }
        self.set_mode(config.mode);
        self.config()
    }

    /// Load a built-in preset into the active mode only: its 10-band gains in
    /// graphic mode, its filter list in parametric mode. The other mode's
    /// bands are left as they are. The active mode's preamp becomes the
    /// preset's headroom (`builtin_preamp`). Returns `false` (and changes
    /// nothing) for a name that isn't a built-in.
    pub fn load_builtin_preset(&mut self, name: &str) -> bool {
        let (Some(canonical), Some(bands)) = (builtin_preset_name(name), parametric_preset(name))
        else {
            return false;
        };
        match self.mode {
            EqMode::Graphic10 => self.load_preset(preset_gains(canonical)),
            EqMode::Parametric => self.load_parametric(&bands),
        }
        self.set_preamp(builtin_preamp(canonical));
        self.active_preset = Some(canonical.to_string());
        true
    }

    /// Restore the default parametric layout — the parametric Flat preset —
    /// whichever mode is active.
    pub fn reset_parametric(&mut self) {
        self.load_parametric(&default_parametric_bands());
        *self.preset_mut(EqMode::Parametric) = Some("Flat".to_string());
    }

    /// Load a parametric preset that isn't a built-in (e.g. one the user
    /// saved or imported): its filter list and preamp, named `label`. Such
    /// presets are parametric-only, so this switches to that mode.
    pub fn load_parametric_preset(&mut self, label: String, bands: &[ParametricBand], preamp: f32) {
        self.set_mode(EqMode::Parametric);
        self.load_parametric(bands);
        self.set_preamp(preamp);
        self.active_preset = Some(label);
    }

    /// Replace the 10 graphic-mode band gains wholesale. Leaves
    /// `active_preset` alone — callers that load a named preset set it.
    fn load_preset(&mut self, gains: [f32; 10]) {
        self.gains = gains.map(|g| EQ_GAIN_RANGE.clamp(g));
        self.recalculate();
    }

    /// Replace the parametric layout wholesale. Keeps the given band order,
    /// truncates past `PARAMETRIC_MAX_BANDS`, pads an empty list up to
    /// `PARAMETRIC_MIN_BANDS` with a flat peak, and clamps every field.
    fn load_parametric(&mut self, bands: &[ParametricBand]) {
        let len = bands
            .len()
            .clamp(PARAMETRIC_MIN_BANDS, PARAMETRIC_MAX_BANDS);
        for idx in 0..PARAMETRIC_MAX_BANDS {
            self.parametric[idx] = match bands.get(idx) {
                Some(band) if idx < len => band.clamped(),
                _ => ParametricBand::flat_peak(1000.0),
            };
        }
        self.parametric_len = len;
        self.recalculate();
    }

    fn recalculate(&mut self) {
        for idx in 0..10 {
            self.recalculate_band(idx);
        }
        for idx in 0..PARAMETRIC_MAX_BANDS {
            self.recalculate_parametric_band(idx);
        }
    }

    fn recalculate_band(&mut self, idx: usize) {
        let f0 = EQ_BANDS[idx];
        let gain_db = self.gains[idx];
        let fs = self.sample_rate as f32;
        // The graphic bands' outermost corners shelve (a true bass/treble
        // control) at the overshoot-free `SHELF_Q`; the rest peak.
        let (kind, q) = if idx == 0 {
            (ParametricKind::LowShelf, SHELF_Q)
        } else if idx == EQ_BANDS.len() - 1 {
            (ParametricKind::HighShelf, SHELF_Q)
        } else {
            (ParametricKind::Peak, GRAPHIC_Q)
        };

        for ch in 0..self.channels {
            if let Some(filters) = self.channel_filters.get_mut(ch) {
                filters[idx].calculate_for_kind(kind, f0, fs, gain_db, q);
            }
        }
    }

    fn recalculate_parametric_band(&mut self, idx: usize) {
        let band = self.parametric[idx];
        let live = idx < self.parametric_len && band.enabled;
        let fs = self.sample_rate as f32;

        for ch in 0..self.channels {
            if let Some(filters) = self.parametric_filters.get_mut(ch) {
                if live {
                    filters[idx].calculate_for_kind(band.kind, band.freq, fs, band.gain_db, band.q);
                } else {
                    filters[idx].set_identity();
                }
            }
        }
    }

    /// Combined magnitude response of the parametric cascade (preamp
    /// excluded) at each of `freqs`, in dB — evaluated from the live filter
    /// coefficients at the engine's real sample rate, so the UI's curve
    /// preview shows exactly what `process_interleaved` applies (#1248).
    pub fn parametric_response_db(&self, freqs: &[f32]) -> Vec<f32> {
        self.cascade_response_db(0..self.parametric_len, freqs)
    }

    /// Magnitude response of parametric band `idx` alone (dB) — the UI's
    /// faint selected-band curve. A band past the live count, or a disabled
    /// one (identity coefficients), reads flat.
    pub fn band_response_db(&self, idx: usize, freqs: &[f32]) -> Vec<f32> {
        let end = (idx + 1).min(self.parametric_len);
        self.cascade_response_db(idx.min(end)..end, freqs)
    }

    /// Combined magnitude response of the active mode's cascade (preamp
    /// excluded) at each of `freqs`, in dB — what `process_interleaved`
    /// applies when enabled. Used by preset previews (#1344).
    pub fn response_db(&self, freqs: &[f32]) -> Vec<f32> {
        match self.mode {
            EqMode::Graphic10 => self.graphic_response_db(freqs),
            EqMode::Parametric => self.parametric_response_db(freqs),
        }
    }

    fn graphic_response_db(&self, freqs: &[f32]) -> Vec<f32> {
        let fs = self.sample_rate as f32;
        let nyquist = fs / 2.0;
        let Some(filters) = self.channel_filters.first() else {
            return vec![0.0; freqs.len()];
        };
        freqs
            .iter()
            .map(|&f| {
                let f = f.clamp(1.0, nyquist * 0.999);
                filters.iter().map(|flt| flt.magnitude_db(f, fs)).sum()
            })
            .collect()
    }

    fn cascade_response_db(&self, range: std::ops::Range<usize>, freqs: &[f32]) -> Vec<f32> {
        let fs = self.sample_rate as f32;
        let nyquist = fs / 2.0;
        let Some(filters) = self.parametric_filters.first() else {
            return vec![0.0; freqs.len()];
        };
        let live = &filters[range];
        freqs
            .iter()
            .map(|&f| {
                let f = f.clamp(1.0, nyquist * 0.999);
                live.iter().map(|flt| flt.magnitude_db(f, fs)).sum()
            })
            .collect()
    }

    /// Apply preamp + the active band cascade (graphic or parametric,
    /// whichever `mode` selects) to interleaved `output` in place, sample by
    /// sample. Returns whether it processed: `false` when disabled, with
    /// `output` untouched. Never allocates or blocks, so it is safe in an
    /// audio output callback. Output is not limited: boosts can exceed full
    /// scale, so the caller owns clipping protection downstream.
    pub fn process_interleaved(&mut self, output: &mut [f32]) -> bool {
        if !self.enabled {
            return false;
        }

        let preamp_linear = 10.0f32.powf(self.preamp / 20.0);
        let (filters, active) = match self.mode {
            EqMode::Graphic10 => (&mut self.channel_filters, EQ_BANDS.len()),
            EqMode::Parametric => (&mut self.parametric_filters, self.parametric_len),
        };

        for (i, sample) in output.iter_mut().enumerate() {
            let ch = i % self.channels;
            let mut out = *sample * preamp_linear;

            if let Some(filters) = filters.get_mut(ch) {
                for filter in filters.iter_mut().take(active) {
                    out = filter.process(out);
                }
            }

            *sample = out;
        }
        true
    }
}

/// Pre-#1332 slope-form (`S = 1`) shelf coefficients, kept only as the
/// reference that proves the Q-form shelves reproduce the old response.
#[cfg(test)]
fn legacy_slope_shelf(high: bool, f0: f32, fs: f32, gain_db: f32) -> BiquadFilter {
    let mut f = BiquadFilter::new();
    if f.bypass_if_flat(gain_db) {
        return f;
    }
    let a = 10.0f32.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * f0 / fs;
    let cos_w0 = w0.cos();
    let slope = 1.0f32;
    let alpha = w0.sin() / 2.0 * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).sqrt();
    let t = 2.0 * a.sqrt() * alpha;
    if high {
        f.normalize(
            a * ((a + 1.0) + (a - 1.0) * cos_w0 + t),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
            a * ((a + 1.0) + (a - 1.0) * cos_w0 - t),
            (a + 1.0) - (a - 1.0) * cos_w0 + t,
            2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
            (a + 1.0) - (a - 1.0) * cos_w0 - t,
        );
    } else {
        f.normalize(
            a * ((a + 1.0) - (a - 1.0) * cos_w0 + t),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
            a * ((a + 1.0) - (a - 1.0) * cos_w0 - t),
            (a + 1.0) + (a - 1.0) * cos_w0 + t,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
            (a + 1.0) + (a - 1.0) * cos_w0 - t,
        );
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, sample_rate: f32, frames: usize, channels: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames * channels);
        for n in 0..frames {
            let v = (2.0 * PI * freq * n as f32 / sample_rate).sin() * 0.5;
            for _ in 0..channels {
                out.push(v);
            }
        }
        out
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    fn band(kind: ParametricKind, freq: f32, gain_db: f32, q: f32) -> ParametricBand {
        ParametricBand {
            kind,
            freq,
            gain_db,
            q,
            enabled: true,
        }
    }

    fn settings(preamp: f32, preset: Option<&str>) -> ModeSettings {
        ModeSettings {
            preamp,
            preset: preset.map(str::to_string),
        }
    }

    fn log_freqs(n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| 20.0 * 1000f32.powf(i as f32 / (n - 1) as f32))
            .collect()
    }

    fn parametric_eq_48k() -> Equalizer {
        let mut eq = Equalizer::new();
        eq.update_format(48000, 2);
        eq.enabled = true;
        eq.set_mode(EqMode::Parametric);
        eq
    }

    #[test]
    fn default_parametric_bands_span_graphic_range_with_edge_shelves() {
        let bands = default_parametric_bands();
        assert_eq!(bands.len(), 20);
        assert!((bands[0].freq - 31.0).abs() < 2.0);
        assert!((bands[19].freq - 16000.0).abs() < 50.0);
        for pair in bands.windows(2) {
            assert!(pair[1].freq > pair[0].freq);
        }
        assert_eq!(bands[0].kind, ParametricKind::LowShelf);
        assert_eq!(bands[19].kind, ParametricKind::HighShelf);
        assert!(bands[1..19].iter().all(|b| b.kind == ParametricKind::Peak));
        assert!(bands.iter().all(|b| b.enabled && b.gain_db == 0.0));
    }

    #[test]
    fn legacy_band_json_parses_as_enabled_peak_and_old_mode_name_loads() {
        let bands: Vec<ParametricBand> =
            serde_json::from_str(r#"[{"freq":100.0,"gain_db":3.0,"q":2.0}]"#).unwrap();
        assert_eq!(bands[0], band(ParametricKind::Peak, 100.0, 3.0, 2.0));
        let mode: EqMode = serde_json::from_str(r#""parametric20""#).unwrap();
        assert_eq!(mode, EqMode::Parametric);
        assert_eq!(
            serde_json::to_string(&EqMode::Parametric).unwrap(),
            r#""parametric""#
        );
        assert_eq!(
            serde_json::to_string(&ParametricKind::LowShelf).unwrap(),
            r#""low_shelf""#
        );
    }

    #[test]
    fn parametric_zero_gain_is_passthrough() {
        let mut eq = Equalizer::new();
        eq.update_format(44100, 2);
        eq.enabled = true;
        eq.set_mode(EqMode::Parametric);

        let original = sine(1000.0, 44100.0, 1024, 2);
        let mut processed = original.clone();
        eq.process_interleaved(&mut processed);

        for (p, o) in processed.iter().zip(original.iter()) {
            assert!((p - o).abs() < 1e-4, "flat parametric EQ altered samples");
        }
    }

    #[test]
    fn parametric_boost_raises_level_at_center_frequency() {
        let mut eq = Equalizer::new();
        eq.update_format(44100, 2);
        eq.enabled = true;
        eq.set_mode(EqMode::Parametric);
        let center = 1234.0;
        eq.load_parametric(&[band(ParametricKind::Peak, center, 9.0, 2.0)]);

        let original = sine(center, 44100.0, 4096, 2);
        let mut processed = original.clone();
        eq.process_interleaved(&mut processed);

        // Skip the filter warm-up region, compare steady-state RMS
        let orig_rms = rms(&original[2048..]);
        let proc_rms = rms(&processed[2048..]);
        assert!(
            proc_rms > orig_rms * 1.5,
            "expected boost at {center} Hz: orig {orig_rms}, processed {proc_rms}"
        );
    }

    #[test]
    fn parametric_band_values_are_clamped() {
        let mut eq = Equalizer::new();
        eq.load_parametric(&[
            band(ParametricKind::Peak, 5.0, 40.0, 100.0),
            band(ParametricKind::HighShelf, 99999.0, -40.0, 0.0),
            band(ParametricKind::Peak, f32::NAN, f32::NAN, f32::NAN),
        ]);
        let got = eq.parametric_bands();
        assert_eq!(
            got[0],
            band(
                ParametricKind::Peak,
                EQ_FREQ_RANGE.min,
                EQ_GAIN_RANGE.max,
                EQ_Q_RANGE.max
            )
        );
        assert_eq!(
            got[1],
            band(
                ParametricKind::HighShelf,
                EQ_FREQ_RANGE.max,
                EQ_GAIN_RANGE.min,
                EQ_Q_RANGE.min
            )
        );
        assert_eq!(
            got[2],
            band(
                ParametricKind::Peak,
                EQ_FREQ_RANGE.min,
                EQ_GAIN_RANGE.min,
                EQ_Q_RANGE.min
            )
        );
    }

    #[test]
    fn band_count_clamped_to_bounds() {
        let mut eq = Equalizer::new();
        let many: Vec<_> = (0..25)
            .map(|i| band(ParametricKind::Peak, 100.0 + i as f32, 1.0, 1.0))
            .collect();
        eq.load_parametric(&many);
        assert_eq!(eq.parametric_bands(), &many[..PARAMETRIC_MAX_BANDS]);

        eq.load_parametric(&[]);
        assert_eq!(eq.parametric_bands().len(), PARAMETRIC_MIN_BANDS);
        assert_eq!(eq.parametric_bands()[0].gain_db, 0.0);
    }

    #[test]
    fn apply_keeps_band_order_and_echoes_clamped_layout() {
        let mut eq = Equalizer::new();
        eq.set_mode(EqMode::Parametric);
        let bands = vec![
            band(ParametricKind::Peak, 5000.0, 3.0, 1.0),
            band(ParametricKind::LowShelf, 80.0, 50.0, 0.7),
        ];
        let echoed = eq.apply(&EqualizerConfig {
            enabled: true,
            mode: EqMode::Parametric,
            gains: [0.0; 10],
            preamp: -40.0,
            parametric: bands,
            active_preset: None,
        });
        assert_eq!(echoed.parametric[0].freq, 5000.0);
        assert_eq!(echoed.parametric[1].kind, ParametricKind::LowShelf);
        assert_eq!(echoed.parametric[1].gain_db, EQ_GAIN_RANGE.max);
        assert_eq!(echoed.preamp, EQ_PREAMP_RANGE.min);
    }

    #[test]
    fn parametric_len_limits_active_filters() {
        let mut eq = parametric_eq_48k();
        eq.load_parametric(&[band(ParametricKind::Peak, 1000.0, 6.0, 1.0); 20]);
        assert!(eq.parametric_response_db(&[1000.0])[0] > 100.0);

        // Shrinking the layout must leave the dropped slots silent — both in
        // the response and in what `process_interleaved` applies.
        eq.load_parametric(&[band(ParametricKind::Peak, 1000.0, 6.0, 1.0)]);
        let predicted = eq.parametric_response_db(&[1000.0])[0];
        assert!((predicted - 6.0).abs() < 0.1, "read {predicted} dB");

        let original = sine(1000.0, 48000.0, 8192, 2);
        let mut processed = original.clone();
        eq.process_interleaved(&mut processed);
        let measured = 20.0 * (rms(&processed[8192..]) / rms(&original[8192..])).log10();
        assert!((measured - 6.0).abs() < 0.2, "measured {measured} dB");
    }

    #[test]
    fn band_response_matches_single_filter() {
        let peak = band(ParametricKind::Peak, 1000.0, 6.0, 2.0);
        let shelf = band(ParametricKind::HighShelf, 8000.0, -4.0, SHELF_Q);
        let freqs = log_freqs(48);

        let mut both = parametric_eq_48k();
        both.load_parametric(&[peak, shelf]);
        let mut alone = parametric_eq_48k();
        alone.load_parametric(&[shelf]);

        let isolated = both.band_response_db(1, &freqs);
        for (a, b) in isolated.iter().zip(alone.parametric_response_db(&freqs)) {
            assert!((a - b).abs() < 1e-4, "band 1 read {a} dB, alone {b} dB");
        }
        // The per-band curves sum to the combined response.
        let summed: Vec<f32> = both
            .band_response_db(0, &freqs)
            .iter()
            .zip(&isolated)
            .map(|(a, b)| a + b)
            .collect();
        for (s, c) in summed.iter().zip(both.parametric_response_db(&freqs)) {
            assert!((s - c).abs() < 1e-3);
        }
        // Out of range reads flat instead of panicking.
        assert!(both.band_response_db(7, &freqs).iter().all(|db| *db == 0.0));
    }

    #[test]
    fn disabled_band_is_passthrough() {
        let mut eq = parametric_eq_48k();
        let mut boost = band(ParametricKind::Peak, 1000.0, 9.0, 1.0);
        boost.enabled = false;
        eq.load_parametric(&[boost]);
        assert!(eq.parametric_bands()[0].gain_db == 9.0, "gain is kept");
        for db in eq.parametric_response_db(&log_freqs(48)) {
            assert!(db.abs() < 1e-4, "disabled band read {db} dB");
        }

        let original = sine(1000.0, 48000.0, 1024, 2);
        let mut processed = original.clone();
        eq.process_interleaved(&mut processed);
        for (p, o) in processed.iter().zip(original.iter()) {
            assert!((p - o).abs() < 1e-5, "disabled band altered samples");
        }
    }

    #[test]
    fn builtins_are_flat_plus_the_classic_set_and_stay_in_range() {
        // Pinned: `src/lib/utils/eqPresets.test.ts` lists the same names to
        // check each has a locale label, so change both together.
        assert_eq!(
            BUILTIN_PRESETS,
            [
                "Flat",
                "Classical",
                "Club",
                "Dance",
                "Full Bass",
                "Full Bass & Treble",
                "Full Treble",
                "Laptop Speakers/Headphones",
                "Large Hall",
                "Live",
                "Party",
                "Pop",
                "Reggae",
                "Rock",
                "Ska",
                "Soft",
                "Soft Rock",
                "Techno",
            ]
        );
        let classic = &BUILTIN_PRESETS[1..];
        let mut sorted = classic.to_vec();
        sorted.sort_unstable();
        assert_eq!(
            classic,
            sorted.as_slice(),
            "classic presets are alphabetical"
        );
        for name in BUILTIN_PRESETS {
            for gain in preset_gains(name) {
                assert!(
                    (EQ_GAIN_RANGE.min..=EQ_GAIN_RANGE.max).contains(&gain),
                    "{name}: {gain} dB is outside the graphic range"
                );
            }
        }
    }

    #[test]
    fn retired_presets_are_no_longer_builtins() {
        for name in ["Bass Boost", "Vocal Boost"] {
            assert_eq!(builtin_preset_name(name), None);
            assert!(parametric_preset(name).is_none());
            assert!(!Equalizer::new().load_builtin_preset(name));
        }
    }

    #[test]
    fn every_builtin_loads_in_both_modes_with_matching_gains() {
        for name in BUILTIN_PRESETS {
            let mut eq = parametric_eq_48k();
            assert!(eq.load_builtin_preset(name), "{name} (parametric)");
            assert_eq!(eq.active_preset.as_deref(), Some(name));
            eq.set_mode(EqMode::Graphic10);
            assert!(eq.load_builtin_preset(name), "{name} (graphic)");
            assert_eq!(eq.gains, preset_gains(name));
        }
        for name in &BUILTIN_PRESETS[1..] {
            let bands = parametric_preset(name).unwrap();
            let gains: Vec<f32> = bands.iter().map(|b| b.gain_db).collect();
            assert_eq!(gains, preset_gains(name), "{name}: parametric gains");
        }
    }

    #[test]
    fn a_builtin_loads_with_minus_its_largest_boost_as_preamp() {
        assert_eq!(builtin_preamp("Flat"), 0.0);
        assert_eq!(builtin_preamp("Full Treble"), -11.0);
        assert_eq!(
            builtin_preamp("Classical"),
            0.0,
            "a cut-only preset needs no headroom"
        );
        for name in BUILTIN_PRESETS {
            for mode in [EqMode::Graphic10, EqMode::Parametric] {
                let mut eq = Equalizer::new();
                eq.set_mode(mode);
                eq.load_builtin_preset(name);
                let peak = preset_gains(name).into_iter().fold(0.0, f32::max);
                assert_eq!(eq.preamp, -peak, "{name} in {mode:?}");
            }
        }
    }

    #[test]
    fn loading_a_builtin_names_it_and_editing_the_shape_makes_it_custom() {
        let mut eq = parametric_eq_48k();
        assert!(eq.load_builtin_preset("soft rock"));
        assert_eq!(eq.active_preset.as_deref(), Some("Soft Rock"));
        assert_eq!(eq.gains, [0.0; 10], "only the active mode's bands load");
        assert_eq!(
            eq.parametric_bands(),
            parametric_preset("Soft Rock").unwrap().as_slice()
        );

        // Toggling and preamp are not shape: the preset name survives.
        let mut config = eq.config();
        config.enabled = !config.enabled;
        config.preamp = -3.0;
        assert_eq!(
            eq.apply(&config).active_preset.as_deref(),
            Some("Soft Rock")
        );

        // The frontend echoes an incoming name; apply ignores it.
        config.parametric[0].gain_db += 1.0;
        config.active_preset = Some("Rock".into());
        assert_eq!(eq.apply(&config).active_preset, None);
    }

    #[test]
    fn each_mode_keeps_its_own_preamp_and_preset_across_toggles() {
        let mut eq = Equalizer::new();
        eq.load_builtin_preset("Rock");
        eq.set_preamp(-4.0);
        eq.set_mode(EqMode::Parametric);
        assert_eq!(eq.preamp, 0.0);
        assert_eq!(eq.active_preset.as_deref(), Some("Flat"));
        eq.load_builtin_preset("Pop");
        eq.set_preamp(-7.5);

        eq.set_mode(EqMode::Graphic10);
        assert_eq!(eq.preamp, -4.0);
        assert_eq!(eq.active_preset.as_deref(), Some("Rock"));
        assert_eq!(eq.gains, preset_gains("Rock"));
        assert_eq!(eq.state().parametric_settings, settings(-7.5, Some("Pop")));

        eq.set_mode(EqMode::Parametric);
        assert_eq!(eq.preamp, -7.5);
        assert_eq!(eq.active_preset.as_deref(), Some("Pop"));
        assert_eq!(
            eq.parametric_bands(),
            parametric_preset("Pop").unwrap().as_slice()
        );
    }

    #[test]
    fn apply_sets_the_preamp_on_the_mode_it_was_edited_in() {
        let mut eq = Equalizer::new();
        eq.load_builtin_preset("Rock");
        let mut config = eq.config();
        config.preamp = -2.0;
        config.mode = EqMode::Parametric;
        let echoed = eq.apply(&config);
        assert_eq!(echoed.preamp, 0.0);
        assert_eq!(echoed.active_preset.as_deref(), Some("Flat"));
        assert_eq!(eq.state().graphic_settings, settings(-2.0, Some("Rock")));
    }

    #[test]
    fn reset_parametric_in_graphic_mode_names_only_the_parametric_preset() {
        let mut eq = Equalizer::new();
        eq.load_builtin_preset("Rock");
        eq.set_mode(EqMode::Parametric);
        eq.load_builtin_preset("Pop");
        eq.set_mode(EqMode::Graphic10);
        eq.reset_parametric();
        assert_eq!(eq.active_preset.as_deref(), Some("Rock"));
        assert_eq!(
            eq.state().parametric_settings.preset.as_deref(),
            Some("Flat")
        );
        assert_eq!(eq.parametric_bands(), default_parametric_bands().as_slice());
    }

    #[test]
    fn loading_an_unknown_builtin_changes_nothing() {
        let mut eq = parametric_eq_48k();
        eq.load_builtin_preset("Rock");
        let before = eq.config();
        assert!(!eq.load_builtin_preset("Nope"));
        let after = eq.config();
        assert_eq!(after.active_preset, before.active_preset);
        assert_eq!(after.parametric, before.parametric);
    }

    #[test]
    fn graphic_mode_builtin_keeps_the_parametric_layout() {
        let mut eq = Equalizer::new();
        let parametric_before = eq.parametric_bands().to_vec();
        eq.load_builtin_preset("Rock");
        assert_eq!(eq.gains, preset_gains("Rock"));
        assert_eq!(eq.parametric_bands(), parametric_before.as_slice());
    }

    #[test]
    fn parametric_preset_switches_to_parametric_and_names_itself() {
        let mut eq = Equalizer::new();
        let bands = [band(ParametricKind::Peak, 2000.0, -4.0, 2.0)];
        eq.load_parametric_preset("user:7".into(), &bands, -2.5);
        assert_eq!(eq.mode, EqMode::Parametric);
        assert_eq!(eq.parametric_bands(), &bands);
        assert_eq!(eq.preamp, -2.5);
        assert_eq!(eq.active_preset.as_deref(), Some("user:7"));
    }

    #[test]
    fn parametric_presets_sound_like_their_graphic_counterparts() {
        for name in BUILTIN_PRESETS {
            let mut eq = parametric_eq_48k();
            eq.load_preset(preset_gains(name));
            let graphic = eq.graphic_response_db(&EQ_BANDS);
            eq.load_parametric(&parametric_preset(name).unwrap());
            let parametric = eq.parametric_response_db(&EQ_BANDS);
            for ((freq, p), g) in EQ_BANDS.iter().zip(parametric).zip(graphic) {
                assert!(
                    (p - g).abs() <= 0.5,
                    "{name} @ {freq} Hz: parametric {p:.1} dB vs graphic {g:.1} dB"
                );
            }
        }
    }

    #[test]
    fn mode_switch_keeps_graphic_settings() {
        let mut eq = Equalizer::new();
        eq.update_format(44100, 2);
        eq.set_gain(3, 6.0);
        eq.set_mode(EqMode::Parametric);
        eq.set_mode(EqMode::Graphic10);
        assert_eq!(eq.gains[3], 6.0);
        assert_eq!(eq.mode, EqMode::Graphic10);
    }

    #[test]
    fn switching_parametric_presets_changes_the_processed_signal() {
        // Like the live engine: one Equalizer, presets swapped in turn while
        // parametric. Each preset's filters must reach `process_interleaved`.
        let mut eq = Equalizer::new();
        eq.update_format(44100, 2);
        eq.enabled = true;
        eq.set_mode(EqMode::Parametric);

        let level_db = |eq: &mut Equalizer, name: &str, freq: f32| {
            assert!(eq.load_builtin_preset(name));
            assert_eq!(eq.mode, EqMode::Parametric);
            let probe = sine(freq, 44100.0, 16384, 2);
            let mut processed = probe.clone();
            eq.process_interleaved(&mut processed);
            20.0 * (rms(&processed[8192..]) / rms(&probe[8192..])).log10()
        };

        let full_bass_low = level_db(&mut eq, "Full Bass", 60.0);
        let full_treble_low = level_db(&mut eq, "Full Treble", 60.0);
        let flat_low = level_db(&mut eq, "Flat", 60.0);
        assert!(
            full_bass_low - full_treble_low > 3.0,
            "Full Bass should lift 60 Hz well above Full Treble: {full_bass_low} vs {full_treble_low} dB"
        );
        assert!(
            flat_low.abs() < 0.1,
            "Flat should pass 60 Hz unchanged: {flat_low} dB"
        );
    }

    #[test]
    fn graphic_low_band_shelves_instead_of_peaking() {
        let mut eq = Equalizer::new();
        eq.update_format(44100, 2);
        eq.enabled = true;
        eq.set_gain(0, 9.0); // boost the 31.25 Hz band

        // A peaking filter centered at 31.25 Hz would have rolled back
        // toward 0 dB well before 20 Hz; a low shelf holds the boost.
        let probe = sine(20.0, 44100.0, 8192, 2);
        let mut processed = probe.clone();
        eq.process_interleaved(&mut processed);

        let orig_rms = rms(&probe[4096..]);
        let proc_rms = rms(&processed[4096..]);
        assert!(
            proc_rms > orig_rms * 2.0,
            "expected shelf boost to hold below 31.25 Hz: orig {orig_rms}, processed {proc_rms}"
        );
    }

    #[test]
    fn graphic_response_unchanged_by_q_shelf_refactor() {
        // The graphic edge bands moved from the slope-form shelf (S = 1) to
        // the Q-form shelf at SHELF_Q; the two must be the same filter.
        let fs = 48000.0;
        let freqs = log_freqs(64);
        for name in ["rock", "full bass", "full treble"] {
            let mut eq = Equalizer::new();
            eq.update_format(48000, 2);
            eq.load_preset(preset_gains(name));
            let gains = preset_gains(name);
            let legacy: Vec<BiquadFilter> = (0..10)
                .map(|i| match i {
                    0 => legacy_slope_shelf(false, EQ_BANDS[0], fs, gains[0]),
                    9 => legacy_slope_shelf(true, EQ_BANDS[9], fs, gains[9]),
                    _ => {
                        let mut f = BiquadFilter::new();
                        f.calculate_coefficients_q(EQ_BANDS[i], fs, gains[i], GRAPHIC_Q);
                        f
                    }
                })
                .collect();
            for &f in &freqs {
                let now: f32 = eq.channel_filters[0]
                    .iter()
                    .map(|flt| flt.magnitude_db(f, fs))
                    .sum();
                let was: f32 = legacy.iter().map(|flt| flt.magnitude_db(f, fs)).sum();
                assert!(
                    (now - was).abs() < 1e-3,
                    "{name} @ {f} Hz: {now} dB now vs {was} dB before"
                );
            }
        }
    }

    #[test]
    fn parametric_high_shelf_holds_boost_above_corner() {
        let mut eq = Equalizer::new();
        eq.update_format(44100, 2);
        eq.enabled = true;
        eq.set_mode(EqMode::Parametric);
        eq.load_parametric(&[band(ParametricKind::HighShelf, 16000.0, 9.0, SHELF_Q)]);

        // A peaking filter centered at 16 kHz would have rolled back toward
        // 0 dB well past 20 kHz; a high shelf holds the boost. Probe near
        // Nyquist for a 44.1 kHz stream.
        let probe = sine(21000.0, 44100.0, 8192, 2);
        let mut processed = probe.clone();
        eq.process_interleaved(&mut processed);

        let orig_rms = rms(&probe[4096..]);
        let proc_rms = rms(&processed[4096..]);
        assert!(
            proc_rms > orig_rms * 2.0,
            "expected shelf boost to hold above 16 kHz: orig {orig_rms}, processed {proc_rms}"
        );
    }

    #[test]
    fn response_of_low_shelf_holds_gain_below_corner() {
        let mut eq = parametric_eq_48k();
        eq.load_parametric(&[band(ParametricKind::LowShelf, 31.0, 6.0, SHELF_Q)]);
        let resp = eq.parametric_response_db(&[10.0, 20.0]);
        assert!(resp[0] >= 5.5, "low shelf at 10 Hz read {} dB", resp[0]);
        assert!(resp[1] >= 4.5, "low shelf at 20 Hz read {} dB", resp[1]);
    }

    #[test]
    fn low_shelf_q_changes_transition_steepness() {
        let probes = [10.0, 100.0, 200.0, 400.0];
        let mut eq = parametric_eq_48k();
        eq.load_parametric(&[band(ParametricKind::LowShelf, 100.0, 6.0, 0.4)]);
        let gentle = eq.parametric_response_db(&probes);
        eq.load_parametric(&[band(ParametricKind::LowShelf, 100.0, 6.0, 2.0)]);
        let steep = eq.parametric_response_db(&probes);

        // Both shelves hold the full gain far below the corner and read half
        // of it at the corner...
        for resp in [&gentle, &steep] {
            assert!((resp[0] - 6.0).abs() < 0.3, "far below read {}", resp[0]);
            assert!((resp[1] - 3.0).abs() < 0.1, "corner read {}", resp[1]);
        }
        // ...but a higher Q falls off faster above it (overshooting past 0).
        assert!(
            steep[3] < gentle[3] - 0.5,
            "Q 2 read {} dB vs Q 0.4 {} dB at 400 Hz",
            steep[3],
            gentle[3]
        );
    }

    #[test]
    fn response_of_high_shelf_holds_gain_above_corner() {
        let mut eq = parametric_eq_48k();
        eq.load_parametric(&[band(ParametricKind::HighShelf, 16000.0, 6.0, SHELF_Q)]);
        let resp = eq.parametric_response_db(&[20000.0]);
        assert!(resp[0] >= 5.0, "high shelf at 20 kHz read {} dB", resp[0]);
    }

    #[test]
    fn response_of_peaking_band_reads_gain_at_center_only() {
        let mut eq = parametric_eq_48k();
        let center = 1000.0;
        eq.load_parametric(&[band(ParametricKind::Peak, center, 6.0, 3.0)]);
        let resp = eq.parametric_response_db(&[center, center / 100.0]);
        assert!(
            (resp[0] - 6.0).abs() < 0.1,
            "peak at center read {} dB",
            resp[0]
        );
        assert!(
            resp[1].abs() < 0.1,
            "peak two decades away read {} dB",
            resp[1]
        );
    }

    #[test]
    fn response_of_flat_eq_is_zero_everywhere() {
        let eq = parametric_eq_48k();
        for db in eq.parametric_response_db(&log_freqs(96)) {
            assert!(db.abs() < 1e-3, "flat EQ read {db} dB");
        }
    }

    #[test]
    fn response_matches_measured_gain_through_process() {
        let mut eq = parametric_eq_48k();
        eq.load_parametric(&[
            band(ParametricKind::LowShelf, 31.0, 6.0, 1.0),
            band(ParametricKind::Peak, 432.0, -4.0, 2.0),
        ]);
        let probe = 432.0 * 1.1;
        let predicted = eq.parametric_response_db(&[probe])[0];

        let original = sine(probe, 48000.0, 16384, 2);
        let mut processed = original.clone();
        eq.process_interleaved(&mut processed);
        let measured = 20.0 * (rms(&processed[16384..]) / rms(&original[16384..])).log10();
        assert!(
            (measured - predicted).abs() < 0.2,
            "predicted {predicted} dB, measured {measured} dB at {probe} Hz"
        );
    }

    #[test]
    fn graphic_response_evaluates_filters() {
        let mut eq = parametric_eq_48k();
        eq.load_preset(preset_gains("Flat"));
        for db in eq.graphic_response_db(&log_freqs(96)) {
            assert!(db.abs() < 1e-3, "flat graphic EQ read {db} dB");
        }

        eq.load_preset(preset_gains("Full Bass"));
        let sub_bass = eq.graphic_response_db(&[31.5])[0];
        let treble = eq.graphic_response_db(&[16000.0])[0];
        assert!(sub_bass > 3.0, "bass boost at 31.5Hz was {sub_bass} dB");
        assert!(treble < sub_bass, "bass was not higher than treble");
    }

    /// `EqualizerConfig` crosses IPC and its bands are stored as JSON in
    /// SQLite, so its serialized shape is a contract (#1554).
    #[test]
    fn config_json_shape_is_pinned() {
        let config = EqualizerConfig {
            enabled: true,
            mode: EqMode::Parametric,
            gains: [1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.0],
            preamp: -3.5,
            parametric: vec![
                band(ParametricKind::LowShelf, 60.0, 4.0, 0.5),
                ParametricBand {
                    enabled: false,
                    ..band(ParametricKind::HighShelf, 8000.0, -2.0, 1.0)
                },
            ],
            active_preset: Some("user:3".into()),
        };
        let json = serde_json::to_string(&config).unwrap();
        assert_eq!(
            json,
            concat!(
                r#"{"enabled":true,"mode":"parametric","#,
                r#""gains":[1.5,0.0,0.0,0.0,0.0,0.0,0.0,0.0,0.0,-2.0],"preamp":-3.5,"#,
                r#""parametric":[{"kind":"low_shelf","freq":60.0,"gain_db":4.0,"q":0.5,"enabled":true},"#,
                r#"{"kind":"high_shelf","freq":8000.0,"gain_db":-2.0,"q":1.0,"enabled":false}],"#,
                r#""active_preset":"user:3"}"#,
            )
        );
        assert_eq!(
            serde_json::from_str::<EqualizerConfig>(&json).unwrap(),
            config
        );
    }

    #[test]
    fn state_round_trips_both_modes_through_restore() {
        let mut eq = Equalizer::new();
        eq.load_builtin_preset("Rock");
        eq.set_preamp(-4.0);
        eq.set_mode(EqMode::Parametric);
        eq.load_builtin_preset("Pop");
        eq.set_preamp(-7.5);
        eq.set_enabled(true);
        let saved = eq.state();

        let mut restored = Equalizer::new();
        restored.restore(&saved);
        assert_eq!(restored.state(), saved);
        assert_eq!(saved.graphic_settings, settings(-4.0, Some("Rock")));
        assert_eq!(saved.parametric_settings, settings(-7.5, Some("Pop")));
    }

    #[test]
    fn restore_clamps_and_treats_no_bands_as_the_default_layout() {
        let mut eq = Equalizer::new();
        eq.restore(&EqualizerState {
            enabled: false,
            mode: EqMode::Graphic10,
            gains: [99.0; 10],
            parametric: vec![],
            graphic_settings: settings(-99.0, None),
            parametric_settings: settings(0.0, Some("Flat")),
        });
        let state = eq.state();
        assert_eq!(state.gains, [EQ_GAIN_RANGE.max; 10]);
        assert_eq!(state.graphic_settings.preamp, EQ_PREAMP_RANGE.min);
        assert_eq!(state.parametric, default_parametric_bands());
    }

    #[test]
    fn active_band_count_counts_only_bands_that_change_the_sound() {
        let mut eq = Equalizer::new();
        assert_eq!(eq.active_band_count(), 0);
        eq.load_builtin_preset("Reggae"); // four non-zero graphic bands
        assert_eq!(eq.active_band_count(), 4);
        let off = ParametricBand {
            enabled: false,
            ..band(ParametricKind::Peak, 500.0, 6.0, 1.0)
        };
        eq.load_parametric_preset(
            "custom".into(),
            &[band(ParametricKind::Peak, 1000.0, 3.0, 1.0), off],
            0.0,
        );
        assert_eq!(eq.active_band_count(), 1);
    }
}
