//! What the visualizers are fed: the taps the output callback fills and the engine's readers.

use crate::{
    detail, pcm_feed, scope, spectrum, AudioEngine, DetailFrame, EngineState, PcmFrame, ScopeFrame,
    VisualizerFrame,
};
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};

/// Shared ring buffers and enable flags for the spectrum, detail and stereo
/// vectorscope taps fed by the audio callback.
pub(crate) struct VisualizerTaps {
    /// Mono downmix of what plays, taken before master volume, for the
    /// spectrum and onsets (`spectrum.rs`) and the detail feed (`detail.rs`).
    pub(crate) visualizer_buf: spectrum::AudioVisualizerBuffer,
    /// Whether something shows the spectrum. The downmix into
    /// `visualizer_buf` is skipped while this and `detail_enabled` are off.
    pub(crate) spectrum_enabled: AtomicBool,
    /// Whether something shows the detail feed.
    pub(crate) detail_enabled: AtomicBool,
    /// L/R pairs of what plays, taken before master volume, for the
    /// vectorscope (`scope.rs`) and the PCM feed (`pcm_feed.rs`).
    pub(crate) scope_buf: spectrum::AudioVisualizerBuffer,
    /// Whether a vectorscope is shown. The stereo copy into `scope_buf` is
    /// skipped while this and `pcm_enabled` are off.
    pub(crate) scope_enabled: AtomicBool,
    /// Whether something reads the PCM feed.
    pub(crate) pcm_enabled: AtomicBool,
    /// Bumped whenever the programme changes (a seek, a new track, gapless
    /// or not, or a rebuilt device), so the vectorscope's meters, peak hold
    /// and loudness history start afresh instead of spanning the change.
    pub(crate) scope_epoch: AtomicU64,
}

impl VisualizerTaps {
    pub(crate) fn new() -> Self {
        Self {
            visualizer_buf: spectrum::AudioVisualizerBuffer::new(),
            spectrum_enabled: AtomicBool::new(false),
            detail_enabled: AtomicBool::new(false),
            scope_buf: scope::new_stereo_buffer(),
            scope_enabled: AtomicBool::new(false),
            pcm_enabled: AtomicBool::new(false),
            scope_epoch: AtomicU64::new(0),
        }
    }

    /// Tell the vectorscope meters the programme changed (see `scope_epoch`).
    pub(crate) fn restart_scope(&self) {
        self.scope_epoch.fetch_add(1, Ordering::Relaxed);
    }
}

impl Default for VisualizerTaps {
    fn default() -> Self {
        Self::new()
    }
}

/// One of the feeds the output callback can fill. Each is skipped while off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VisualizerFeed {
    /// [`AudioEngine::visualizer_frame`].
    Spectrum,
    /// [`AudioEngine::scope_frame`].
    Scope,
    /// [`AudioEngine::detail_frame`].
    Detail,
    /// [`AudioEngine::pcm_frame`].
    Pcm,
}

/// See [`AudioEngine::visualizer_feeds`].
#[derive(Clone)]
pub struct VisualizerFeeds(Arc<VisualizerTaps>);

impl VisualizerFeeds {
    pub fn set(&self, feed: VisualizerFeed, enabled: bool) {
        let flag = match feed {
            VisualizerFeed::Spectrum => &self.0.spectrum_enabled,
            VisualizerFeed::Scope => &self.0.scope_enabled,
            VisualizerFeed::Detail => &self.0.detail_enabled,
            VisualizerFeed::Pcm => &self.0.pcm_enabled,
        };
        flag.store(enabled, Ordering::Relaxed);
    }
}

/// The engine's readers of the taps, each with what it remembers between frames.
pub(crate) struct VisualizerHub {
    /// Reads `visualizer_buf`: read position and onset state.
    pub(crate) spectrum: Mutex<spectrum::VisualizerAnalyzer>,
    /// Reads `visualizer_buf` at fine resolution.
    pub(crate) detail: Mutex<detail::DetailAnalyzer>,
    /// Reads `scope_buf`: read position and meter state.
    pub(crate) scope: Mutex<scope::ScopeAnalyzer>,
}

impl AudioEngine {
    /// The on/off switches for the visualizer feeds. They share nothing with the engine's
    /// other controls, so callers can hold one and flip it without waiting for the engine.
    pub fn visualizer_feeds(&self) -> VisualizerFeeds {
        VisualizerFeeds(Arc::clone(&self.shared.visualizer))
    }

    /// The spectrum of what is playing now, and the strongest bass onset
    /// played since the previous call, for a loop calling this ~30 times a
    /// second. Levels are measured before master volume; muted counts as
    /// silence. `None` while the visualizer is off or playback isn't running
    /// (the onset detector then starts afresh, so resuming isn't a beat), and
    /// after about two seconds of silence, until a signal returns.
    pub fn visualizer_frame(&self) -> Option<VisualizerFrame> {
        let mut analyzer = self.visualizers.spectrum.lock();
        if !self
            .shared
            .visualizer
            .spectrum_enabled
            .load(Ordering::Relaxed)
            || self.current_state() != EngineState::Playing
        {
            analyzer.reset();
            return None;
        }
        let sample_rate = self.shared.output.read().sample_rate;
        let muted = self.shared.current_volume() <= 0.0;
        analyzer.frame(&self.shared.visualizer.visualizer_buf, sample_rate, muted)
    }

    /// The fine-grained spectrum of what is playing now, for a loop calling
    /// this ~30 times a second. Levels are measured before master
    /// volume, so neither volume nor mute changes them. `None` while the feed
    /// is off or playback isn't running; silence while playing is a frame of
    /// zeros.
    pub fn detail_frame(&self) -> Option<DetailFrame> {
        if !self
            .shared
            .visualizer
            .detail_enabled
            .load(Ordering::Relaxed)
            || self.current_state() != EngineState::Playing
        {
            return None;
        }
        let sample_rate = self.shared.output.read().sample_rate;
        Some(
            self.visualizers
                .detail
                .lock()
                .frame(&self.shared.visualizer.visualizer_buf, sample_rate),
        )
    }

    /// The stereo trace and meters of what played since the previous call,
    /// measured before master volume, for a loop calling this ~30 times a
    /// second. `None` while the scope is off (the meters then start afresh),
    /// playback isn't running (they carry on after a pause, which is still the
    /// same programme), or no new audio has been rendered since the last tick.
    pub fn scope_frame(&self) -> Option<ScopeFrame> {
        let mut analyzer = self.visualizers.scope.lock();
        if !self.shared.visualizer.scope_enabled.load(Ordering::Relaxed) {
            analyzer.reset();
            return None;
        }
        if self.current_state() != EngineState::Playing {
            return None;
        }
        let sample_rate = self.shared.output.read().sample_rate;
        let epoch = self.shared.visualizer.scope_epoch.load(Ordering::Relaxed);
        analyzer.frame(&self.shared.visualizer.scope_buf, sample_rate, epoch)
    }

    /// The newest samples that played, for a loop calling this ~30 times a
    /// second. `None` while the feed is off or playback isn't running.
    pub fn pcm_frame(&self) -> Option<PcmFrame> {
        if !self.shared.visualizer.pcm_enabled.load(Ordering::Relaxed)
            || self.current_state() != EngineState::Playing
        {
            return None;
        }
        let sample_rate = self.shared.output.read().sample_rate;
        Some(pcm_feed::latest_frame(
            &self.shared.visualizer.scope_buf,
            sample_rate,
        ))
    }
}
