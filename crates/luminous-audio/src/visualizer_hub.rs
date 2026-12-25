//! What the visualizers are fed: the taps the output callback fills and the engine's readers.

use super::*;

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

impl AudioEngine {
    /// Start or stop feeding the visualizer. While it is off the output
    /// callback skips the work and `visualizer_frame` returns `None`.
    pub fn set_spectrum_enabled(&self, enabled: bool) {
        self.shared
            .visualizer
            .spectrum_enabled
            .store(enabled, Ordering::Relaxed);
    }

    /// The spectrum of what is playing now, and the strongest bass onset
    /// played since the previous call, for a loop calling this ~30 times a
    /// second. Levels are measured before master volume; muted counts as
    /// silence. `None` while the visualizer is off or playback isn't running
    /// (the onset detector then starts afresh, so resuming isn't a beat), and
    /// after about two seconds of silence, until a signal returns.
    pub fn visualizer_frame(&self) -> Option<VisualizerFrame> {
        let mut analyzer = self.visualizer.lock();
        if !self.spectrum_enabled() || self.current_state() != EngineState::Playing {
            analyzer.reset();
            return None;
        }
        let sample_rate = self.shared.output.read().sample_rate;
        let muted = self.shared.current_volume() <= 0.0;
        analyzer.frame(&self.shared.visualizer.visualizer_buf, sample_rate, muted)
    }

    /// Start or stop the detail feed. While it is off `detail_frame` returns
    /// `None`, and the output callback skips the downmix unless the spectrum
    /// needs it.
    pub fn set_detail_enabled(&self, enabled: bool) {
        self.shared
            .visualizer
            .detail_enabled
            .store(enabled, Ordering::Relaxed);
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
            self.detail
                .lock()
                .frame(&self.shared.visualizer.visualizer_buf, sample_rate),
        )
    }

    /// Start or stop feeding the vectorscope. While it is off the output
    /// callback skips the stereo copy and `scope_frame` returns `None`.
    pub fn set_scope_enabled(&self, enabled: bool) {
        self.shared
            .visualizer
            .scope_enabled
            .store(enabled, Ordering::Relaxed);
    }

    /// The stereo trace and meters of what played since the previous call,
    /// measured before master volume, for a loop calling this ~30 times a
    /// second. `None` while the scope is off (the meters then start afresh),
    /// playback isn't running (they carry on after a pause, which is still the
    /// same programme), or no new audio has been rendered since the last tick.
    pub fn scope_frame(&self) -> Option<ScopeFrame> {
        let mut analyzer = self.scope.lock();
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

    /// Start or stop the PCM feed. While it is off `pcm_frame` returns `None`.
    pub fn set_pcm_enabled(&self, enabled: bool) {
        self.shared
            .visualizer
            .pcm_enabled
            .store(enabled, Ordering::Relaxed);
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
