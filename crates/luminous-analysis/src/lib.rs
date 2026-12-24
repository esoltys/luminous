//! Offline audio analysis DSP: ITU-R BS.1770 loudness, ReplayGain/DR gain law,
//! RMS waveform envelopes, 3-band FFT visualizers, tempo/key estimation, and track-edge
//! (intro/outro beat grid and silence) analysis.
//!
//! Must never depend on Tauri, SQLite, reqwest, or Tokio (#1765, epic #1762).

pub mod edges;
pub mod integrity;
pub mod loudness;
pub mod musical;
pub mod provenance;
pub mod transition;
pub mod visualizer;

pub use edges::{
    analyze_edges, BeatGrid, EdgeAnalysis, TrackEdges, EDGE_ANALYSIS_VERSION, EDGE_WINDOW_SECONDS,
    ENERGY_STEP_MS,
};
pub use integrity::{is_file_reachable, verify_audio_file, IntegrityVerdict};

pub use loudness::{
    album_loudness, analyze_integrated_loudness, analyze_integrated_loudness_file, compute_gain,
    GainResult, LoudnessGainSource, LoudnessMode, LoudnessSettings, SettingRange,
    ANALYSIS_FAILED_SENTINEL, FALLBACK_GAIN_DB_RANGE, PLAUSIBLE_LUFS_RANGE, TARGET_LUFS_RANGE,
};
pub use musical::{analyze_musical_properties, KeySignature, MusicalAnalysis};
pub use provenance::{
    analyze_provenance, analyze_provenance_from_samples, ProvenanceAnalysis, ProvenanceVerdict,
};
pub use transition::{plain_fade, plan_transition, TransitionTrack};
pub use visualizer::{
    analyze_visualizer, compute_band_waveform_data, compute_waveform_peaks, decode_mono,
    VisualizerAnalysis, VisualizerOptions, BAND_WAVEFORM_POINTS, BAND_WAVEFORM_STYLE_VERSION,
    WAVEFORM_POINTS, WAVEFORM_STYLE_VERSION,
};
