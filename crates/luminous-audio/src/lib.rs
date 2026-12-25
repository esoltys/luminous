//! Audio engine — Symphonia decoder + CPAL output pipeline.
//!
//! The decode loop runs in a plain `std::thread` (not tokio) because
//! `cpal::Stream` is `!Send` and cannot be held across `.await` points.
//! Communication uses `std::sync::mpsc` channels.
//!
//! ## Gapless playback
//! The engine emits `AboutToFinish` when the playing track is within
//! [`PRELOAD_LEAD_NS`] of its end boundary. The player responds with a
//! `PreloadNext` command; the decode thread opens and primes the next track
//! immediately, and when the current file is exhausted it continues decoding
//! the preloaded track into the same ring buffer without pausing the CPAL
//! stream — the buffer never drains, so there is no audible gap. When the
//! last sample of the finished track is actually consumed by the output
//! callback, `TrackTransitioned` is emitted so the player can advance its
//! bookkeeping without issuing a new `Play`.
//!
//! ## Auto-crossfade (#1238) and transitions (#2764)
//! When the player answers with `PreloadNextTransition` instead, the handover
//! starts at the plan's `handover_at_ms` (anywhere in the outgoing track's last
//! [`TRANSITION_WINDOW_SECS`], not necessarily `overlap` before its end): the preloaded
//! track becomes current and the old one's tail is mixed into it on the
//! decode thread with an equal-power curve. The handover is tracked exactly
//! like a gapless one, so `TrackTransitioned` fires when the overlap becomes
//! audible. The loudness gain switches to the incoming track's at the
//! overlap's first sample (scheduled into the callback), and the tail is
//! pre-scaled by the ratio of the two gains so it keeps its own level.
//!
//! ## Playback speed (#2142)
//! `decode → resample → channel match → speed stage → ring buffer`. The speed
//! stage (`speed.rs`) is a passthrough at 1.0 and a pitch-preserving
//! time-stretch otherwise; it runs on the decode thread, so the DSP chain below
//! only ever sees already-stretched audio. Position counters stay on the
//! track's own timeline: the decode thread counts what it feeds the stage and
//! the output callback scales what it plays by the speed.
//!
//! ## DSP chain (contract shared with #77/#79)
//! `decode → loudness gain (#77) → EQ preamp → EQ bands → fade envelope (#79)
//! → volume → clip guard → output`. Each gain stage is a single precomputed
//! multiplier read from an atomic — nothing in the output callback allocates
//! or blocks. When every stage is neutral (EQ off, gains at 1.0) samples pass
//! through bit-perfect.

mod aac;
pub mod asio;
mod codecs;
mod decode;
mod detail;
mod device;
mod gain;
mod onset;
mod output;
pub mod pcm;
mod pcm_feed;
mod prefetch;
mod renderer;
mod resample;
mod scope;
pub mod sink;
mod source;
mod spectrum;
mod speed;
mod timeline;
mod track;
mod transition;
mod transition_filter;
mod transition_plan;
// Each sink's platform-neutral helpers (failure mapping, device naming) are
// only called on its own platform, but are built and tested everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod alsa_direct;
#[cfg(target_os = "linux")]
mod libavcodec_aac;
#[cfg(windows)]
mod mf_aac;
#[cfg(target_os = "linux")]
mod reserve_device;
#[cfg_attr(not(windows), allow(dead_code))]
mod wasapi;

use anyhow::{anyhow, Result};
use decode::*;
use device::*;
use gain::*;
use output::*;
use parking_lot::Mutex;
use renderer::*;
use resample::*;
use source::ProbedTrack;
use std::path::Path;
use timeline::{SharedPlayout, TimelineWriter};
use track::*;
use transition::*;

pub use aac::decodes_full_he_aac;
pub use codecs::{can_play_stream, plays_at_reduced_quality};
pub use detail::DetailFrame;
pub use pcm_feed::PcmFrame;
pub use prefetch::{
    open_prefetch_file, ChunkSource, ChunkedPrefetchReader, FetchedChunk as PrefetchedChunk,
    DEFAULT_CHUNK_SIZE,
};
pub use scope::ScopeFrame;
pub use sink::{
    enumerate_output_devices, AudioBackendKind, AudioDeviceInfo, AudioOutputConfig, AudioSink,
    OutputFallbackReason,
};
pub use source::{
    compute_audio_stream_hash, compute_audio_stream_hash_from_source, compute_verified_flac_md5,
    normalize_probe_mime, IntegrityCheck, OfflineDecoder,
};
pub use spectrum::VisualizerFrame;
pub use speed::{snap_speed, MAX_SPEED, MIN_SPEED, SPEED_STEP};
pub use symphonia::core::io::MediaSource;
pub use transition_plan::{TransitionPlan, TransitionStyle};

use ringbuf::{
    traits::{Consumer, Observer, Producer, Split},
    HeapRb,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    mpsc, Arc,
};
use symphonia::core::{
    codecs::audio::AudioDecoder, errors::Error as SymphoniaError, formats::FormatReader,
};

/// How far before the end boundary the `AboutToFinish` signal fires.
/// Consumers: gapless preload (here), auto-crossfade (#79), CUE
/// sibling-track continuation (#78). Measured from the *audible* position,
/// while decode runs up to ~1.5s ahead of it, so this must exceed the longest
/// transition window ([`TRANSITION_WINDOW_SECS`]) plus that lead plus time to
/// open the next track — otherwise a handover at the window's start has
/// already been decoded by the time the preload arrives (#1238, #2764).
const PRELOAD_LEAD_NS: u64 = 36_000_000_000;

/// How far before a track's end a transition may begin (#2764): the planner
/// places the handover anywhere in this window. The preload must arrive before
/// the window has been decoded, so `PRELOAD_LEAD_NS` is sized from this.
pub const TRANSITION_WINDOW_SECS: u32 = 30;

/// The longest overlap the engine accepts (#79, #2764): room for 16 beats at
/// 60 BPM. The app's crossfade setting takes its upper bound from here rather
/// than retyping it.
pub const MAX_AUTO_CROSSFADE_SECS: f32 = 16.0;

/// Decode runs up to ~1.5 s ahead of what is audible, and opening the next
/// track takes time too; this much must remain after the whole window, and
/// the longest overlap must fit inside the window.
const _: () = assert!(PRELOAD_LEAD_NS >= (TRANSITION_WINDOW_SECS as u64 + 3) * 1_000_000_000);
const _: () = assert!(MAX_AUTO_CROSSFADE_SECS as u32 <= TRANSITION_WINDOW_SECS);

/// Maximum linear amplitude allowed when dynamic processing (loudness normalization
/// or equalizer) is active. Set to -1.0 dBTP (True Peak) ≈ 0.8912509 linear amplitude
/// (10^(-1/20)) to prevent inter-sample clipping during digital-to-analog reconstruction.
const TRUE_PEAK_CEILING: f32 = 0.891_250_9;

enum AudioCommand {
    Play(PlayRequest),
    Cue(PlayRequest),
    /// Fade out over this many ms (0 = at once), then pause.
    Pause(u32),
    /// Fade in over this many ms (0 = at once), then resume a paused track (#1718).
    Resume(u32),
    /// Fade out over this many ms (0 = at once), then stop.
    Stop(u32),
    SeekTo(u64), // target position in nanoseconds
    /// Prime the next track for a gapless transition after the current one.
    PreloadNext(PlayRequest),
    /// Prime the next track for a planned transition (#79, #2764). Carries the
    /// plan and the incoming track's loudness-normalization gain, which takes
    /// over when the overlap starts.
    PreloadNextTransition(PlayRequest, TransitionPlan, f32),
    /// Drop a primed next track (playback context changed) and re-arm the
    /// `AboutToFinish` signal so a fresh preload can be requested.
    ClearPreload,
    /// Force a rebuild of the audio output stream (e.g. backend or device changed).
    RebuildOutput,
    /// Push the current master volume (`AudioShared::volume`) to the active
    /// sink's hardware mixer. It carries no level so a stale command can never
    /// apply one the safety ceiling has since lowered.
    SyncHardwareVolume,
    /// Play at this speed (already snapped) from now on. Restarts the ring
    /// buffer at the audible position when something is playing (#2142).
    SetSpeed(f32),
}

struct PlayRequest {
    track: Track,
    start_nanosec: u64,
}

/// What the engine needs to know to play one track; the app builds it from
/// its own song model.
#[derive(Debug, Clone, Default)]
pub struct Track {
    /// The app's id for the track, echoed back in [`AudioEvent`]s.
    pub id: i64,
    /// Handed to the source opener: a file path for the default opener, or
    /// whatever the app's opener understands (URLs, custom schemes). Its
    /// extension, if any, hints the format probe.
    pub location: String,
    /// Extension (without the dot) to hint the format probe when `location`
    /// has none, e.g. a stream URL for a song whose file is known to be FLAC.
    pub extension_hint: Option<String>,
    /// Hard stop inside the file (a CUE sheet track's end); `None` plays to EOF.
    pub end_ns: Option<u64>,
    /// The tagged length, used for the `AboutToFinish` signal when there is
    /// no `end_ns`.
    pub length_ns: Option<u64>,
    /// True for unbounded live streams (Icecast/Shoutcast internet radio, #2002).
    /// Disables initial and mid-stream seeking (making `seek_to` a no-op),
    /// suppresses `AboutToFinish` and auto-crossfade, handles Ogg chained-stream
    /// resets, and treats a stream termination as [`AudioEvent::Error`] rather
    /// than [`AudioEvent::TrackFinished`].
    pub live: bool,
}

/// Station metadata headers sent by an Icecast/Shoutcast server at connect time (#2002).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IcyHeaders {
    pub name: Option<String>,
    pub genre: Option<String>,
    pub bitrate_kbps: Option<u32>,
}

/// An opened media source together with transport-discovered probe hints and
/// optional live ICY metadata (#2002).
pub struct OpenedSource {
    pub reader: Box<dyn MediaSource>,
    /// MIME type reported by the transport (e.g. HTTP `Content-Type`), if any,
    /// used to hint Symphonia's format probe when `location` has no extension.
    pub mime_type: Option<String>,
    /// Icecast/Shoutcast station headers discovered on the HTTP response.
    pub icy_headers: Option<IcyHeaders>,
    /// Receiver of deduplicated in-stream `StreamTitle` updates parsed from
    /// interleaved ICY metadata blocks.
    pub metadata_rx: Option<mpsc::Receiver<String>>,
}

impl OpenedSource {
    /// Wraps a bare [`MediaSource`] with no transport MIME hint or ICY metadata.
    pub fn new(reader: Box<dyn MediaSource>) -> Self {
        Self {
            reader,
            mime_type: None,
            icy_headers: None,
            metadata_rx: None,
        }
    }
}

impl From<Box<dyn MediaSource>> for OpenedSource {
    fn from(reader: Box<dyn MediaSource>) -> Self {
        Self::new(reader)
    }
}

/// Playback state as the engine sees it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EngineState {
    #[default]
    Stopped,
    Playing,
    Paused,
}

/// Opens the bytes behind a [`Track::location`]. The engine's default opener
/// reads local files; the app injects one that also knows its remote sources.
type SourceOpener = dyn Fn(&str) -> Result<OpenedSource, String> + Send + Sync;

fn open_file(path: &str) -> Result<OpenedSource, String> {
    Ok(OpenedSource::new(Box::new(open_prefetch_file(path)?)))
}

/// Facts about the output stage, for the app's pipeline display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub device_name: String,
    pub backend_name: String,
    /// Whether the open output bypasses the system mixer (see
    /// [`AudioBackendKind::bypasses_mixer`]); false after a fallback to
    /// shared output, whatever backend is configured.
    pub bypasses_mixer: bool,
    /// The configured bit-perfect backend couldn't open, so this is shared
    /// output standing in for it.
    pub fell_back: bool,
    /// The sample format the device receives, e.g. "24-bit integer PCM".
    pub format: String,
    /// Whether volume control occurs in device hardware (keeping software gain at unity).
    pub hardware_volume: bool,
}

/// Facts about the input stage (decoded stream), for the app's pipeline display.
/// Keyed by [`Track::id`] so the UI never pairs one track's format with another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputInfo {
    pub track_id: i64,
    /// Codec short name reported by the active decoder (e.g. `"aac"`, `"mp3"`, `"opus"`, `"flac"`).
    pub codec: String,
    /// Human-readable format name derived from `codec` (e.g. `"AAC"`, `"MP3"`, `"Opus"`, `"FLAC"`).
    pub format: String,
    /// Decoded sample rate in Hz.
    pub sample_rate: u32,
    /// Decoded channel count.
    pub channels: u16,
    /// Bit depth reported by the container/stream header, if known.
    pub bits_per_sample: Option<u32>,
    /// Decoder chosen by the engine (e.g. `"Symphonia FLAC decoder"`, `"libopus (via Symphonia)"`, `"Media Foundation AAC"`).
    pub decoder_name: String,
    /// True when an HE-AAC stream is decoded by Symphonia's core-only decoder at <= 24 kHz (no SBR/PS).
    pub aac_core_only: bool,
}

// ---------------------------------------------------------------------------
// Events emitted from the decode thread back to the player
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum AudioEvent {
    Playing {
        track_id: i64,
    },
    Paused,
    Stopped,
    TrackFinished {
        track_id: i64,
    },
    /// The playing track is within `PRELOAD_LEAD_NS` of its end boundary.
    AboutToFinish {
        track_id: i64,
    },
    /// A gapless transition completed: `finished_track_id` played to its end
    /// and `track_id` is now audible, with no interruption of the stream.
    TrackTransitioned {
        finished_track_id: i64,
        track_id: i64,
    },
    /// The audio pipeline has changed (e.g. output device reconnected or changed format).
    PipelineChanged,
    /// Hardware volume changed externally (e.g. via alsamixer or a physical DAC knob).
    VolumeChanged(f32),
    /// The configured bit-perfect backend couldn't be opened, so playback
    /// continues through shared output. Sent with each output (re)build that
    /// falls back; informational only.
    OutputFallback {
        requested: AudioBackendKind,
        reason: OutputFallbackReason,
    },
    /// The output stream could not be (re)built — typically a device switch
    /// whose new device can't be opened. The track is already parked paused at
    /// its position (a `Paused` event precedes this one); informational only,
    /// so the player must not treat it as a bad track. Play retries.
    OutputUnavailable {
        message: String,
    },
    /// A live stream's in-band metadata announced a new `StreamTitle` (#2008):
    /// the raw, untrimmed text the station sent, for the track `track_id`.
    /// Sent only when the title changes; parsing it is the app's job.
    StreamTitle {
        track_id: i64,
        title: String,
    },
    Error {
        message: String,
    },
}

// ---------------------------------------------------------------------------
// Shared audio-graph handles — bundled so the decode/output plumbing threads
// a single value instead of 6-10 individual Arcs through every layer.
// ---------------------------------------------------------------------------

/// Snapshot of the active audio output's published configuration and format,
/// updated atomically under a lock by `AudioOutput::publish` and read by UI /
/// analyzer callers (never touched on the audio callback thread).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutputDescriptor {
    pub sample_rate: u32,
    pub channels: u16,
    pub device_name: Option<String>,
    pub backend_name: String,
    pub bypasses_mixer: bool,
    pub fell_back: bool,
    pub format: &'static str,
    pub hardware_volume: bool,
}

impl Default for OutputDescriptor {
    fn default() -> Self {
        Self {
            sample_rate: 44_100,
            channels: 2,
            device_name: None,
            backend_name: "CPAL".to_string(),
            bypasses_mixer: false,
            fell_back: false,
            format: "32-bit float PCM",
            hardware_volume: false,
        }
    }
}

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

pub(crate) struct AudioShared {
    pub(crate) open_source: Box<SourceOpener>,
    pub(crate) position: AtomicU64,
    /// Master volume, never above `volume_ceiling`. Write it only through
    /// `store_volume`, which keeps that true.
    pub(crate) volume: AtomicU32,
    /// The volume safety ceiling (#1890); 1.0 while there is none.
    pub(crate) volume_ceiling: AtomicU32,
    pub(crate) play_state: Mutex<EngineState>,
    pub(crate) visualizer: VisualizerTaps,
    /// When `LUMINOUS_SILENT_AUDIO` is set (automated capture), zeroes the
    /// output buffer after feeding `visualizer_buf` so visualizers still
    /// react without playing sound out of speakers.
    pub(crate) silent_output: bool,
    pub(crate) output: parking_lot::RwLock<OutputDescriptor>,
    pub(crate) output_config: parking_lot::RwLock<AudioOutputConfig>,
    pub(crate) input_info: parking_lot::RwLock<Option<InputInfo>>,
    pub(crate) equalizer: Mutex<luminous_equalizer::Equalizer>,
    pub(crate) loudness_gain: Arc<RampedGain>,
    /// A loudness-gain change scheduled at an exact played-sample index
    /// (stream-clock space, see [`timeline`]), applied by the output callback
    /// mid-buffer so a crossfade's incoming track takes over its gain at the
    /// sample the overlap starts (#1238). `NO_LOUDNESS_SWITCH` when idle.
    pub(crate) loudness_switch_at: AtomicU64,
    /// The gain `loudness_switch_at` switches to; written before it.
    pub(crate) loudness_switch_gain: AtomicU32,
    /// Playback speed (#2142), in effect for the audio in the ring buffer.
    /// Only the decode thread writes it, together with a ring restart, so
    /// the output callback never sees audio decoded at another speed.
    pub(crate) speed: AtomicU32,
    /// Whether the decoder holds a next track with a transition plan.
    transition_armed: AtomicBool,
    pub(crate) fade_gain: Arc<RampedGain>,
    /// Bypass software volume scaling in `OutputRenderer::render` when device
    /// hardware controls master volume; synced with `output.hardware_volume`
    /// via `set_hardware_volume`.
    pub(crate) skip_software_volume: AtomicBool,
    pub(crate) event_tx: mpsc::Sender<AudioEvent>,
}

/// `AudioShared::loudness_switch_at` value meaning no switch is scheduled.
const NO_LOUDNESS_SWITCH: u64 = u64::MAX;

impl AudioShared {
    /// Switch the loudness gain to `gain` when the output callback plays
    /// sample `at`, replacing any switch already scheduled.
    fn schedule_loudness_switch(&self, at: u64, gain: f32) {
        self.loudness_gain.cancel_ramp();
        self.loudness_switch_gain
            .store(gain.max(0.0).to_bits(), Ordering::Relaxed);
        self.loudness_switch_at.store(at, Ordering::Release);
    }

    /// Store `vol` as the master volume, clamped to 0.0–1.0 and to the safety
    /// ceiling, and return the level stored.
    fn store_volume(&self, vol: f32) -> f32 {
        // The ceiling is re-checked after the store so a concurrent
        // `set_volume_ceiling` can't be overtaken: whichever runs second sees
        // the other's write (both are `SeqCst`), so the volume never stays
        // above the newest ceiling.
        let ceiling = f32::from_bits(self.volume_ceiling.load(Ordering::SeqCst));
        let vol = vol.clamp(0.0, 1.0).min(ceiling);
        self.volume.store(vol.to_bits(), Ordering::SeqCst);
        self.enforce_volume_ceiling()
    }

    /// Set (or, with `None`, lift) the safety ceiling and lower the master
    /// volume to it if needed; returns the volume afterwards.
    fn set_volume_ceiling(&self, ceiling: Option<f32>) -> f32 {
        let ceiling = ceiling.map_or(1.0, |c| c.clamp(0.0, 1.0));
        self.volume_ceiling
            .store(ceiling.to_bits(), Ordering::SeqCst);
        self.enforce_volume_ceiling()
    }

    /// Lower the master volume to the safety ceiling if it is above it, and
    /// return the volume afterwards.
    fn enforce_volume_ceiling(&self) -> f32 {
        let ceiling = f32::from_bits(self.volume_ceiling.load(Ordering::SeqCst));
        let mut bits = self.volume.load(Ordering::SeqCst);
        while f32::from_bits(bits) > ceiling {
            match self.volume.compare_exchange_weak(
                bits,
                ceiling.to_bits(),
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return ceiling,
                Err(now) => bits = now,
            }
        }
        f32::from_bits(bits)
    }

    /// Take in a volume change made outside the app (a DAC knob, alsamixer,
    /// the OS endpoint volume): store it under the safety ceiling and report
    /// it as [`AudioEvent::VolumeChanged`]. Returns the level kept, which is
    /// below `reading` when the ceiling cut it; the hardware listener then
    /// writes that level back to the device.
    pub(crate) fn accept_external_volume(&self, reading: f32) -> f32 {
        let kept = self.store_volume(reading);
        self.emit(AudioEvent::VolumeChanged(kept));
        kept
    }

    /// Reports `event` to whoever took [`AudioEngine::take_events`].
    pub(crate) fn emit(&self, event: AudioEvent) {
        // Nobody listening is fine.
        let _ = self.event_tx.send(event);
    }

    fn current_volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    /// Records whether device hardware controls master volume, keeping the
    /// callback's software-volume bypass flag and `output.hardware_volume`
    /// in sync.
    pub(crate) fn set_hardware_volume(&self, active: bool) {
        self.skip_software_volume.store(active, Ordering::Release);
        self.output.write().hardware_volume = active;
    }

    /// Drop a scheduled loudness switch: the played-sample space it was
    /// measured in has been reset (seek, new track, device rebuild).
    fn cancel_loudness_switch(&self) {
        self.loudness_switch_at
            .store(NO_LOUDNESS_SWITCH, Ordering::Release);
    }

    /// Immediately set `fade_gain` to `gain`, cancelling any in-flight fade ramp.
    pub(crate) fn set_fade_gain(&self, gain: f32) {
        self.fade_gain.set(gain.clamp(0.0, 1.0));
    }

    /// Reset `fade_gain` to unity (1.0), cancelling any in-flight fade ramp.
    pub(crate) fn reset_fade_gain(&self) {
        self.set_fade_gain(1.0);
    }

    /// Glide `fade_gain` from `start` to `target` over `duration_ms`.
    /// Immediately sets `fade_gain` to `start` and cancels any older ramp.
    pub(crate) fn ramp_fade_gain(self: &Arc<Self>, start: f32, target: f32, duration_ms: u32) {
        self.fade_gain.ramp(
            start.clamp(0.0, 1.0),
            target.clamp(0.0, 1.0),
            u64::from(duration_ms),
            "luminous-fade-ramp",
        );
    }
}

// ---------------------------------------------------------------------------
// AudioEngine — public handle
// ---------------------------------------------------------------------------

/// The playback engine. Commands are queued to a dedicated decode thread
/// and return immediately; what actually happened is reported as
/// [`AudioEvent`]s on [`AudioEngine::take_events`], so callers react to the engine
/// instead of assuming the outcome of a call.
pub struct AudioEngine {
    cmd_tx: mpsc::SyncSender<AudioCommand>,
    event_rx: Mutex<Option<mpsc::Receiver<AudioEvent>>>,
    shared: Arc<AudioShared>,
    /// Reader side of `shared.visualizer.visualizer_buf`: read position and onset state.
    visualizer: Mutex<spectrum::VisualizerAnalyzer>,
    detail: Mutex<detail::DetailAnalyzer>,
    /// Reader side of `shared.visualizer.scope_buf`: read position and meter state.
    scope: Mutex<scope::ScopeAnalyzer>,
}

impl AudioEngine {
    /// An engine that opens [`Track::location`]s as local file paths.
    pub fn new() -> Self {
        Self::with_source_opener(open_file)
    }

    /// An engine that opens every [`Track::location`] through `open_source`,
    /// on the decode thread, each time a track starts or is reopened.
    pub fn with_source_opener<R>(
        open_source: impl Fn(&str) -> Result<R, String> + Send + Sync + 'static,
    ) -> Self
    where
        R: Into<OpenedSource>,
    {
        let open_source: Box<SourceOpener> = Box::new(move |loc| open_source(loc).map(Into::into));
        let (cmd_tx, cmd_rx) = mpsc::sync_channel::<AudioCommand>(64);
        let (event_tx, event_rx) = mpsc::channel::<AudioEvent>();
        let shared = Arc::new(AudioShared {
            open_source,
            position: AtomicU64::new(0),
            volume: AtomicU32::new(1.0f32.to_bits()),
            volume_ceiling: AtomicU32::new(1.0f32.to_bits()),
            play_state: Mutex::new(EngineState::Stopped),
            visualizer: VisualizerTaps::new(),
            silent_output: std::env::var_os("LUMINOUS_SILENT_AUDIO")
                .is_some_and(|v| !v.is_empty() && v != "0"),
            output: parking_lot::RwLock::new(OutputDescriptor {
                device_name: get_default_device_name(),
                ..OutputDescriptor::default()
            }),
            output_config: parking_lot::RwLock::new(AudioOutputConfig::default()),
            input_info: parking_lot::RwLock::new(None),
            equalizer: Mutex::new(luminous_equalizer::Equalizer::new()),
            loudness_gain: Arc::new(RampedGain::new(1.0)),
            loudness_switch_at: AtomicU64::new(NO_LOUDNESS_SWITCH),
            loudness_switch_gain: AtomicU32::new(1.0f32.to_bits()),
            speed: AtomicU32::new(1.0f32.to_bits()),
            transition_armed: AtomicBool::new(false),
            fade_gain: Arc::new(RampedGain::new(1.0)),
            skip_software_volume: AtomicBool::new(false),
            event_tx,
        });
        let shared_clone = Arc::clone(&shared);

        // Spawn a plain OS thread — no Send requirement on cpal::Stream
        std::thread::Builder::new()
            .name("luminous-audio".to_string())
            .spawn(move || {
                decode_thread(cmd_rx, shared_clone);
            })
            .expect("failed to spawn audio thread");

        Self {
            cmd_tx,
            event_rx: Mutex::new(Some(event_rx)),
            visualizer: Mutex::new(spectrum::VisualizerAnalyzer::new()),
            detail: Mutex::new(detail::DetailAnalyzer::new()),
            scope: Mutex::new(scope::ScopeAnalyzer::new()),
            shared,
        }
    }

    fn send_cmd(&self, cmd: AudioCommand) -> Result<()> {
        self.cmd_tx
            .send(cmd)
            .map_err(|_| anyhow!("audio thread shut down"))
    }

    pub fn play(&self, track: Track, start_nanosec: u64) -> Result<()> {
        // A jump to other audio, not a beat.
        self.visualizer.lock().reset();
        self.send_cmd(AudioCommand::Play(PlayRequest {
            track,
            start_nanosec,
        }))
    }

    /// Park `track` paused at `start_nanosec`, ready for `resume`, which is
    /// when it and the output are opened. Ignored while something is playing.
    /// For live streams (`track.live`), `start_nanosec` is ignored (always 0).
    pub fn cue(&self, track: Track, start_nanosec: u64) -> Result<()> {
        let start_nanosec = if track.live { 0 } else { start_nanosec };
        self.send_cmd(AudioCommand::Cue(PlayRequest {
            track,
            start_nanosec,
        }))
    }

    /// Prime the track that follows the current one, for a gapless handover.
    /// The usual answer to [`AudioEvent::AboutToFinish`].
    pub fn preload_next(&self, track: Track, start_nanosec: u64) -> Result<()> {
        self.send_cmd(AudioCommand::PreloadNext(PlayRequest {
            track,
            start_nanosec,
        }))
    }

    /// Like `preload_next`, but carry out `plan` instead of a gapless handover:
    /// when the outgoing track reaches `plan.handover_at_ms`, overlap it with
    /// `track` started at `plan.incoming_cue_ms` (on top of `start_nanosec`, the
    /// track's own beginning, which a CUE-sheet track keeps). A plain fade plan
    /// behaves exactly like the auto-crossfade it replaces. `plan.handover_at_ms` is a
    /// position in the outgoing *file* (a CUE-sheet track's beginning included), not an offset
    /// from where playback happened to start. `loudness_gain` takes over when the overlap starts.
    ///
    /// A plan the engine cannot honour exactly (the preload arrived after the
    /// handover point, or the outgoing file is shorter than tagged) degrades to
    /// the best it still can: a later handover, or a plain fade from wherever
    /// playback is. It never errors or goes silent.
    pub fn preload_next_with_transition(
        &self,
        track: Track,
        start_nanosec: u64,
        plan: TransitionPlan,
        loudness_gain: f32,
    ) -> Result<()> {
        self.send_cmd(AudioCommand::PreloadNextTransition(
            PlayRequest {
                track,
                start_nanosec,
            },
            plan,
            loudness_gain,
        ))
    }

    /// Whether the next track is primed with a transition plan. False when the
    /// preload failed or needs another output rate, whatever was asked for.
    pub fn transition_armed(&self) -> bool {
        self.shared.transition_armed.load(Ordering::Relaxed)
    }

    /// Drop a primed next track (the playback context changed) and re-arm
    /// `AboutToFinish` so a fresh preload can be requested.
    pub fn clear_preload(&self) -> Result<()> {
        self.send_cmd(AudioCommand::ClearPreload)
    }

    /// Pause, fading out over `fade_ms` first (0 pauses at once).
    pub fn pause(&self, fade_ms: u32) -> Result<()> {
        self.send_cmd(AudioCommand::Pause(fade_ms))
    }

    /// Resume a paused or cued track. `fade_ms` is the fade-in length
    /// (0 resumes at once).
    pub fn resume(&self, fade_ms: u32) -> Result<()> {
        self.send_cmd(AudioCommand::Resume(fade_ms))
    }

    /// Stop, fading out over `fade_ms` first (0 stops at once).
    pub fn stop(&self, fade_ms: u32) -> Result<()> {
        self.send_cmd(AudioCommand::Stop(fade_ms))
    }

    pub fn seek_to(&self, position_nanosec: u64) -> Result<()> {
        // A jump to other audio, not a beat.
        self.visualizer.lock().reset();
        self.send_cmd(AudioCommand::SeekTo(position_nanosec))
    }

    /// Play at `speed` times normal without changing pitch (#2142). The
    /// request is clamped to `MIN_SPEED..=MAX_SPEED` and snapped to
    /// `SPEED_STEP`; the speed actually used is returned, so a caller never
    /// needs to validate. Position, seeking and handover stay on the track's
    /// own timeline at any speed, and 1.0 leaves samples untouched.
    pub fn set_playback_speed(&self, speed: f32) -> Result<f32> {
        let speed = snap_speed(speed);
        self.send_cmd(AudioCommand::SetSpeed(speed))?;
        Ok(speed)
    }

    /// Set the master volume, clamped to 0.0–1.0 and to the safety ceiling
    /// (see [`set_volume_ceiling`](Self::set_volume_ceiling)). A level above
    /// the ceiling sets the ceiling. Returns the volume applied.
    pub fn set_volume(&self, vol: f32) -> f32 {
        let applied = self.shared.store_volume(vol);
        let _ = self.send_cmd(AudioCommand::SyncHardwareVolume);
        applied
    }

    /// Cap the master volume at `ceiling` (0.0–1.0), or lift the cap with
    /// `None` (#1890). While a cap is set, no volume command and no external
    /// hardware change can exceed it, on any output backend; a current
    /// volume above it is lowered at once. Lifting the cap leaves the volume
    /// where it is. Returns the volume afterwards.
    pub fn set_volume_ceiling(&self, ceiling: Option<f32>) -> f32 {
        let before = self.shared.current_volume();
        let after = self.shared.set_volume_ceiling(ceiling);
        if after != before {
            let _ = self.send_cmd(AudioCommand::SyncHardwareVolume);
        }
        after
    }

    /// Step the per-track loudness-normalization multiplier (#77) at once,
    /// e.g. as a track starts. Cancels any ramp in progress.
    pub fn set_loudness_gain(&self, gain: f32) {
        self.shared.loudness_gain.set(gain.max(0.0));
    }

    /// Glide the loudness multiplier to `target` over `duration_ms`, for a
    /// change in the middle of continuous audio where a hard step would be
    /// an audible click. Returns at once; the ramp runs on its own thread
    /// and stops early if any newer loudness write (a set, another ramp, a
    /// crossfade's switch) lands first.
    pub fn ramp_loudness_gain(&self, target: f32, duration_ms: u32) {
        let start = self.shared.loudness_gain.get();
        self.shared.loudness_gain.ramp(
            start,
            target.max(0.0),
            u64::from(duration_ms),
            "luminous-loudness-ramp",
        );
    }

    /// Audible position in the current track.
    pub fn current_position_nanosec(&self) -> u64 {
        self.shared.position.load(Ordering::Relaxed)
    }

    pub fn current_volume(&self) -> f32 {
        self.shared.current_volume()
    }

    /// The loudness multiplier in effect now (mid-ramp, the current step).
    pub fn current_loudness_gain(&self) -> f32 {
        self.shared.loudness_gain.get()
    }

    pub fn current_state(&self) -> EngineState {
        *self.shared.play_state.lock()
    }

    /// One controlled escape hatch for equalizer mutation/inspection —
    /// centralizes locking instead of callers reaching into the field.
    pub fn with_equalizer<R>(&self, f: impl FnOnce(&mut luminous_equalizer::Equalizer) -> R) -> R {
        let mut eq = self.shared.equalizer.lock();
        f(&mut eq)
    }

    pub fn spectrum_enabled(&self) -> bool {
        self.shared
            .visualizer
            .spectrum_enabled
            .load(Ordering::Relaxed)
    }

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

    /// The output stage as currently configured, with sensible defaults
    /// before the first stream is built.
    pub fn output_info(&self) -> OutputInfo {
        let desc = self.shared.output.read().clone();
        let device_name = desc
            .device_name
            .or_else(get_default_device_name)
            .unwrap_or_else(|| "Default Audio Device".to_string());
        OutputInfo {
            sample_rate: if desc.sample_rate > 0 {
                desc.sample_rate
            } else {
                44_100
            },
            channels: if desc.channels > 0 { desc.channels } else { 2 },
            device_name,
            backend_name: if desc.backend_name.is_empty() {
                "CPAL".to_string()
            } else {
                desc.backend_name
            },
            bypasses_mixer: desc.bypasses_mixer,
            fell_back: desc.fell_back,
            format: desc.format.to_string(),
            hardware_volume: desc.hardware_volume,
        }
    }

    /// The input stage for the currently playing track, if a decoder is open.
    pub fn input_info(&self) -> Option<InputInfo> {
        self.shared.input_info.read().clone()
    }

    /// Update the preferred audio output configuration (backend and device).
    pub fn set_output_config(&self, config: AudioOutputConfig) -> Result<()> {
        *self.shared.output_config.write() = config;
        self.send_cmd(AudioCommand::RebuildOutput)
    }

    /// Read the active/preferred audio output configuration.
    pub fn output_config(&self) -> AudioOutputConfig {
        self.shared.output_config.read().clone()
    }

    /// When following the system default device, refresh the cached device name
    /// so idle callers (e.g. opening Equalizer settings while paused) see OS
    /// default changes without waiting for playback to resume. Returns the new
    /// device name if it changed.
    pub fn refresh_default_device(&self) -> Option<String> {
        let cfg = self.shared.output_config.read().clone();
        if !is_tracking_default(&cfg) {
            return None;
        }
        let current = get_default_device_name()?;
        let mut output = self.shared.output.write();
        if output.device_name.as_deref() == Some(current.as_str()) {
            return None;
        }
        output.device_name = Some(current.clone());
        Some(current)
    }

    /// The engine's event stream, handed out once: the first call returns
    /// it, later calls `None`. Drain it on a dedicated thread (blocking on
    /// `Receiver::iter()`), not while holding a lock on the engine.
    pub fn take_events(&self) -> Option<mpsc::Receiver<AudioEvent>> {
        self.event_rx.lock().take()
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Extracts the bare file extension (without dot) from a file path or a URL
/// whose query string / fragment has been stripped.
pub fn extension_from_location(location: &str) -> Option<&str> {
    let without_fragment = location.split('#').next().unwrap_or(location);
    let without_query = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);
    Path::new(without_query)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty())
}

/// Convert an absolute track time to an interleaved-sample count at the
/// output device's rate/channel format.
fn samples_for_ns(ns: u64, rate: u32, channels: u16) -> u64 {
    (ns as f64 * rate as f64 * channels as f64 / 1_000_000_000.0) as u64
}

impl AudioShared {
    /// Record whether a planned transition is armed, telling the app when that is
    /// news: a plan just armed, or one that was armed is gone.
    fn publish_armed_transition(&self, armed: bool) {
        if self.transition_armed.swap(armed, Ordering::Relaxed) || armed {
            self.emit(AudioEvent::PipelineChanged);
        }
    }
}

/// Writes a 16-bit PCM WAV with one `Vec` of samples per channel (all the
/// same length), for tests that need a real file on the offline decode path.
/// Also used by the app crate's tests, through the `test-util` feature.
#[cfg(any(test, feature = "test-util"))]
pub fn write_test_pcm16_wav(path: &Path, sample_rate: u32, channels: &[Vec<i16>]) {
    let channel_count = channels.len() as u16;
    let frames = channels.first().map_or(0, Vec::len);
    let block_align = channel_count * 2;
    let mut data = Vec::with_capacity(frames * block_align as usize);
    for frame in 0..frames {
        for channel in channels {
            data.extend_from_slice(&channel[frame].to_le_bytes());
        }
    }

    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&channel_count.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * block_align as u32).to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    std::fs::write(path, wav).expect("failed to write test wav fixture");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(backend: AudioBackendKind, device_id: &str) -> AudioOutputConfig {
        AudioOutputConfig {
            backend,
            device_id: Some(device_id.to_string()),
        }
    }

    #[test]
    fn an_unplugged_chosen_device_is_missing_until_it_is_listed_again() {
        for backend in [
            AudioBackendKind::Alsa,
            AudioBackendKind::WasapiExclusive,
            AudioBackendKind::Cpal,
        ] {
            let cfg = chosen(backend, "hw:CARD=EarPods,DEV=0");
            assert!(device_missing(&cfg, |_, _| false), "{backend} unplugged");
            assert!(!device_missing(&cfg, |_, _| true), "{backend} back");
        }
    }

    #[test]
    fn the_chosen_id_is_looked_up_in_its_own_backends_list() {
        let cfg = chosen(AudioBackendKind::Alsa, "hw:CARD=EarPods,DEV=0");
        assert!(!device_missing(&cfg, |backend, id| {
            backend == AudioBackendKind::Alsa && id == "hw:CARD=EarPods,DEV=0"
        }));
    }

    #[test]
    fn nothing_is_missing_without_a_chosen_device_or_for_asio() {
        let unreachable = |_: AudioBackendKind, _: &str| -> bool {
            panic!("no device list should be enumerated")
        };
        for backend in [AudioBackendKind::Alsa, AudioBackendKind::Cpal] {
            for device_id in [None, Some(String::new())] {
                let cfg = AudioOutputConfig { backend, device_id };
                assert!(!device_missing(&cfg, unreachable), "{backend}");
            }
        }
        let asio = chosen(
            AudioBackendKind::Asio,
            "462F2ABF-5278-436A-95B6-72CBF65482AE",
        );
        assert!(!device_missing(&asio, unreachable));
    }

    #[test]
    fn moving_from_shared_to_bit_perfect_output_bypasses_system_volume() {
        for new in [
            AudioBackendKind::Asio,
            AudioBackendKind::WasapiExclusive,
            AudioBackendKind::Alsa,
        ] {
            assert!(bypasses_system_volume(AudioBackendKind::Cpal, new));
        }
    }

    #[test]
    fn other_output_moves_keep_the_level() {
        use AudioBackendKind::*;
        // Rebuilding the same kind, or falling back to shared output (quieter
        // at worst), never jumps up in level.
        for (old, new) in [
            (Cpal, Cpal),
            (Asio, Asio),
            (Asio, Cpal),
            (WasapiExclusive, Cpal),
        ] {
            assert!(!bypasses_system_volume(old, new), "{old} -> {new}");
        }
    }

    pub(super) fn shared_sending_to(event_tx: mpsc::Sender<AudioEvent>) -> AudioShared {
        AudioShared {
            event_tx,
            ..test_shared()
        }
    }

    pub(super) fn test_shared() -> AudioShared {
        AudioShared {
            position: AtomicU64::new(0),
            volume: AtomicU32::new(1.0f32.to_bits()),
            volume_ceiling: AtomicU32::new(1.0f32.to_bits()),
            open_source: Box::new(open_file),
            play_state: Mutex::new(EngineState::Playing),
            visualizer: VisualizerTaps::new(),
            silent_output: false,
            output: parking_lot::RwLock::new(OutputDescriptor {
                backend_name: "Test".to_string(),
                ..OutputDescriptor::default()
            }),
            output_config: parking_lot::RwLock::new(crate::sink::AudioOutputConfig::default()),
            input_info: parking_lot::RwLock::new(None),
            equalizer: Mutex::new(luminous_equalizer::Equalizer::new()),
            loudness_gain: Arc::new(RampedGain::new(1.0)),
            loudness_switch_at: AtomicU64::new(NO_LOUDNESS_SWITCH),
            loudness_switch_gain: AtomicU32::new(1.0f32.to_bits()),
            speed: AtomicU32::new(1.0f32.to_bits()),
            transition_armed: AtomicBool::new(false),
            fade_gain: Arc::new(RampedGain::new(1.0)),
            skip_software_volume: AtomicBool::new(false),
            event_tx: mpsc::channel().0,
        }
    }

    #[test]
    fn park_without_output_pauses_at_position_and_reports_device_failure() {
        let (tx, rx) = mpsc::channel();
        let shared = shared_sending_to(tx);
        let mut paused_req = None;
        let req = PlayRequest {
            track: Track::default(),
            start_nanosec: 42_000,
        };

        park_without_output(&shared, &mut paused_req, req, "no device".into());

        assert_eq!(shared.position.load(Ordering::Relaxed), 42_000);
        assert_eq!(*shared.play_state.lock(), EngineState::Paused);
        assert_eq!(paused_req.expect("parked").start_nanosec, 42_000);
        assert!(matches!(rx.try_recv(), Ok(AudioEvent::Paused)));
        match rx.try_recv() {
            Ok(AudioEvent::OutputUnavailable { message }) => assert_eq!(message, "no device"),
            other => panic!("expected OutputUnavailable, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "no track Error may be emitted");
    }

    #[test]
    fn equal_power_gains_keep_constant_power() {
        assert_eq!(equal_power_gains(0.0), (1.0, 0.0));
        let (a_end, b_end) = equal_power_gains(1.0);
        assert!(a_end.abs() < 1e-6 && (b_end - 1.0).abs() < 1e-6);
        for step in 0..=100 {
            let (a, b) = equal_power_gains(step as f32 / 100.0);
            assert!((a * a + b * b - 1.0).abs() < 1e-6, "p = {step}/100");
        }
    }

    #[test]
    fn latest_queued_keeps_only_the_newest_stream_title() {
        let (tx, rx) = mpsc::channel::<String>();
        assert_eq!(latest_queued(&rx), None, "nothing queued");
        tx.send("A - One".into()).unwrap();
        tx.send("B - Two".into()).unwrap();
        assert_eq!(latest_queued(&rx).as_deref(), Some("B - Two"));
        assert_eq!(latest_queued(&rx), None, "drained");
        drop(tx);
        assert_eq!(latest_queued(&rx), None, "a closed reader is not an error");
    }

    #[test]
    fn volume_never_exceeds_the_safety_ceiling() {
        let shared = test_shared();
        assert_eq!(shared.store_volume(0.9), 0.9, "no ceiling: any level");
        assert_eq!(shared.store_volume(1.5), 1.0, "still clamped to 1.0");

        // Setting a ceiling below the current level lowers it at once.
        assert_eq!(shared.set_volume_ceiling(Some(0.7)), 0.7);
        assert_eq!(shared.current_volume(), 0.7);

        // A request above the ceiling sets the ceiling; below it is kept.
        assert_eq!(shared.store_volume(0.95), 0.7);
        assert_eq!(shared.store_volume(0.4), 0.4);

        // Raising the ceiling doesn't raise the volume, nor does lifting it.
        assert_eq!(shared.set_volume_ceiling(Some(0.9)), 0.4);
        assert_eq!(shared.set_volume_ceiling(None), 0.4);
        assert_eq!(shared.store_volume(1.0), 1.0, "lifted: full range again");
    }

    #[test]
    fn external_volume_is_kept_under_the_ceiling_and_reported() {
        let (tx, rx) = mpsc::channel();
        let shared = shared_sending_to(tx);
        shared.set_volume_ceiling(Some(0.6));

        assert_eq!(shared.accept_external_volume(0.5), 0.5);
        assert!(matches!(rx.try_recv(), Ok(AudioEvent::VolumeChanged(v)) if v == 0.5));

        // A knob turned past the ceiling is held at it, and the held level is
        // what the app hears about.
        assert_eq!(shared.accept_external_volume(0.9), 0.6);
        assert_eq!(shared.current_volume(), 0.6);
        assert!(matches!(rx.try_recv(), Ok(AudioEvent::VolumeChanged(v)) if v == 0.6));
    }

    #[test]
    fn hardware_volume_bypasses_software_gain_multiplier() {
        let shared = test_shared();
        shared.volume.store(0.5f32.to_bits(), Ordering::Relaxed);
        let shared = Arc::new(shared);
        let rb = HeapRb::<f32>::new(16);
        let (mut prod, cons) = rb.split();
        let _ = prod.try_push(0.8);
        let _ = prod.try_push(0.8);
        let _ = prod.try_push(-0.4);
        let _ = prod.try_push(-0.4);

        let mut renderer =
            OutputRenderer::new(Arc::clone(&shared), timeline::playout(cons).0, 44100, 2, 0);

        // 1) With hardware volume inactive, 0.5 software gain is applied: 0.8 * 0.5 = 0.4
        let mut out = [0.0f32; 2];
        renderer.render(&mut out);
        assert!((out[0] - 0.4).abs() < 1e-6);
        assert!((out[1] - 0.4).abs() < 1e-6);

        // 2) With hardware volume active, samples pass through at unity: -0.4 * 1.0 = -0.4
        shared.set_hardware_volume(true);
        let mut out2 = [0.0f32; 2];
        renderer.render(&mut out2);
        assert!((out2[0] - (-0.4)).abs() < 1e-6);
        assert!((out2[1] - (-0.4)).abs() < 1e-6);
    }

    #[test]
    fn spectrum_tap_ignores_volume() {
        for hardware in [false, true] {
            let shared = test_shared();
            shared.volume.store(0.25f32.to_bits(), Ordering::Relaxed);
            shared.set_hardware_volume(hardware);
            shared
                .visualizer
                .spectrum_enabled
                .store(true, Ordering::Relaxed);
            let shared = Arc::new(shared);
            let rb = HeapRb::<f32>::new(4);
            let (mut prod, cons) = rb.split();
            let _ = prod.try_push(0.8);
            let _ = prod.try_push(0.4);
            let mut renderer =
                OutputRenderer::new(Arc::clone(&shared), timeline::playout(cons).0, 44100, 2, 0);
            renderer.render(&mut [0.0f32; 2]);
            let mut tapped = [0.0f32; 1];
            shared.visualizer.visualizer_buf.latest(&mut tapped);
            assert!((tapped[0] - 0.6).abs() < 1e-6, "hardware = {hardware}");
        }
    }

    #[test]
    fn set_hardware_volume_keeps_callback_flag_and_descriptor_in_sync() {
        let shared = test_shared();
        assert!(!shared.skip_software_volume.load(Ordering::Relaxed));
        assert!(!shared.output.read().hardware_volume);

        shared.set_hardware_volume(true);
        assert!(shared.skip_software_volume.load(Ordering::Acquire));
        assert!(shared.output.read().hardware_volume);

        shared.set_hardware_volume(false);
        assert!(!shared.skip_software_volume.load(Ordering::Acquire));
        assert!(!shared.output.read().hardware_volume);
    }

    #[test]
    fn publish_updates_output_descriptor_atomically() {
        struct HardwareTestSink;
        impl crate::sink::AudioSink for HardwareTestSink {
            fn play(&self) -> Result<(), String> {
                Ok(())
            }
            fn pause(&self) -> Result<(), String> {
                Ok(())
            }
            fn sample_rate(&self) -> u32 {
                96_000
            }
            fn channels(&self) -> u16 {
                2
            }
            fn device_name(&self) -> Option<String> {
                Some("Test USB DAC".into())
            }
            fn backend(&self) -> AudioBackendKind {
                AudioBackendKind::WasapiExclusive
            }
            fn output_format(&self) -> &'static str {
                "24-bit integer PCM"
            }
            fn is_errored(&self) -> bool {
                false
            }
            fn has_hardware_volume(&self) -> bool {
                true
            }
        }

        let (event_tx, event_rx) = mpsc::channel();
        let shared = shared_sending_to(event_tx);
        let (producer, consumer) = HeapRb::<f32>::new(16).split();
        let (playout, timeline) = timeline::playout(consumer);
        let out = AudioOutput {
            sink: Box::new(HardwareTestSink),
            producer,
            playout,
            timeline,
            sample_rate: 96_000,
            channels: 2,
            device_name: Some("Test USB DAC".into()),
            backend_name: AudioBackendKind::WasapiExclusive.to_string(),
            fallback: Some((AudioBackendKind::Asio, OutputFallbackReason::DeviceInUse)),
            stands_in: false,
            requested_rate: 96_000,
        };

        out.publish(&shared);

        let desc = shared.output.read().clone();
        assert_eq!(desc.sample_rate, 96_000);
        assert_eq!(desc.channels, 2);
        assert_eq!(desc.device_name.as_deref(), Some("Test USB DAC"));
        assert_eq!(desc.backend_name, "WASAPI Exclusive");
        assert!(desc.bypasses_mixer);
        assert!(desc.fell_back);
        assert_eq!(desc.format, "24-bit integer PCM");
        assert!(desc.hardware_volume);
        assert!(matches!(
            event_rx.try_recv(),
            Ok(AudioEvent::OutputFallback {
                requested: AudioBackendKind::Asio,
                reason: OutputFallbackReason::DeviceInUse,
            })
        ));
    }

    #[test]
    fn mix_crossfade_overlap_matches_configured_length() {
        // Outgoing = 1.0, incoming = 0.0, stereo: a sample differs from pure
        // incoming exactly where the outgoing tail is still audible.
        let channels = 2;
        let total = 1_000 * channels;
        let mut mixed = 0;
        let mut out = Vec::new();
        // Uneven chunk sizes, as packets from two files never line up.
        for chunk in [74, 500, 2, 1_200, 800] {
            let mut b = vec![0.0f32; chunk];
            let a = vec![1.0f32; chunk];
            mixed += mix_crossfade(&mut b, &a, 1.0, mixed, total, channels);
            out.extend(b);
        }
        assert_eq!(mixed, total);
        assert!(out[..total].iter().all(|&s| s > 0.0));
        assert!(out[total..].iter().all(|&s| s == 0.0));
        // Both channels of a frame share one gain; the curve falls monotonically.
        for frame in out[..total].chunks(channels) {
            assert_eq!(frame[0], frame[1]);
        }
        assert!(out[..total]
            .windows(2 * channels)
            .step_by(channels)
            .all(|w| w[channels] <= w[0]));
        assert_eq!(out[0], 1.0);
        assert!(out[total - 1] < 0.01);
    }

    #[test]
    fn mix_crossfade_short_tail_fades_in_from_silence() {
        let mut b = vec![1.0f32; 8];
        let a = [1.0f32; 2];
        let n = mix_crossfade(&mut b, &a, 1.0, 0, 8, 2);
        assert_eq!(n, 8);
        // Past the tail the outgoing contribution is silence, so only the
        // incoming ramp remains.
        let (_, gb) = equal_power_gains(2.0 / 4.0);
        assert!((b[4] - gb).abs() < 1e-6);
        assert!(b[4] < 1.0);
    }

    #[test]
    fn crossfade_keeps_each_track_at_its_own_loudness_gain() {
        // A loud outgoing track (gain 0.475) into a quiet incoming one (gain
        // 1.41): after the callback scales the mix by the incoming gain, each
        // track must still sit at its own gain — not the tail at 1.41.
        let (old_gain, new_gain) = (0.475f32, 1.41f32);
        let (a_val, b_val) = (0.8f32, 0.3f32);
        let mut b = vec![b_val; 8];
        let a = [a_val; 8];
        mix_crossfade(&mut b, &a, tail_gain_ratio(old_gain, new_gain), 0, 8, 2);
        for (frame, pair) in b.chunks(2).enumerate() {
            let (ga, gb) = equal_power_gains(frame as f32 / 4.0);
            let expected = a_val * ga * old_gain + b_val * gb * new_gain;
            assert!((pair[0] * new_gain - expected).abs() < 1e-5);
        }
    }

    #[test]
    fn tail_gain_ratio_ignores_silent_incoming_gain() {
        assert_eq!(tail_gain_ratio(0.5, 0.0), 1.0);
        assert!((tail_gain_ratio(0.5, 2.0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn loudness_switch_offset_lands_on_the_scheduled_sample() {
        // Buffer covers played-sample indices 1000..1512.
        assert_eq!(loudness_switch_offset(1200, 1000, 512, 1.0), Some(200));
        // Exactly at the buffer's end: fires now (offset = whole buffer), so
        // the next buffer isn't racing the decode thread's counter rebase.
        assert_eq!(loudness_switch_offset(1512, 1000, 512, 1.0), Some(512));
        assert_eq!(loudness_switch_offset(1513, 1000, 512, 1.0), None);
        // Already passed (e.g. a buffer with no output): apply immediately.
        assert_eq!(loudness_switch_offset(900, 1000, 512, 1.0), Some(0));
        assert_eq!(
            loudness_switch_offset(NO_LOUDNESS_SWITCH, 1000, 512, 1.0),
            None
        );
    }

    #[test]
    fn crossfade_overlap_samples_follows_window_and_falls_back_to_gapless() {
        let s = 1_000_000_000u64;
        let minute = Some(60 * s);
        assert_eq!(
            crossfade_overlap_samples(3.0, minute, minute, 44_100, 2),
            264_600
        );
        assert_eq!(
            crossfade_overlap_samples(3.0, minute, minute, 48_000, 2),
            288_000
        );
        // Off, or unknown outgoing end: gapless.
        assert_eq!(crossfade_overlap_samples(0.0, minute, minute, 48_000, 2), 0);
        assert_eq!(
            crossfade_overlap_samples(-1.0, minute, minute, 48_000, 2),
            0
        );
        assert_eq!(
            crossfade_overlap_samples(f32::NAN, minute, minute, 48_000, 2),
            0
        );
        assert_eq!(crossfade_overlap_samples(3.0, None, minute, 48_000, 2), 0);
        // Incoming shorter than twice the window: gapless.
        assert_eq!(
            crossfade_overlap_samples(8.0, minute, Some(15 * s), 48_000, 2),
            0
        );
        assert_eq!(
            crossfade_overlap_samples(8.0, minute, Some(16 * s), 48_000, 2),
            768_000
        );
        // Unknown incoming length doesn't block the crossfade.
        assert_eq!(
            crossfade_overlap_samples(1.0, minute, None, 48_000, 2),
            96_000
        );
        // A late start clamps to what's left of the outgoing track.
        assert_eq!(
            crossfade_overlap_samples(8.0, Some(2 * s), minute, 48_000, 2),
            192_000
        );
    }

    #[test]
    fn bit_perfect_outputs_reopen_only_for_a_rate_not_yet_asked_for() {
        use AudioBackendKind::*;
        for backend in [Asio, WasapiExclusive] {
            assert_eq!(rate_switch(backend, 44_100, 44_100, 96_000), Some(96_000));
            // Same rate as the open output: reuse it (gapless stays gapless).
            assert_eq!(rate_switch(backend, 96_000, 96_000, 96_000), None);
            // Asked for 352.8 kHz and got 176.4: don't ask again, and a
            // 176.4 kHz track already plays natively.
            assert_eq!(rate_switch(backend, 352_800, 176_400, 352_800), None);
            assert_eq!(rate_switch(backend, 352_800, 176_400, 176_400), None);
            // A 48 kHz-only device asked for 44.1: neither rate reopens it.
            assert_eq!(rate_switch(backend, 44_100, 48_000, 48_000), None);
            assert_eq!(rate_switch(backend, 44_100, 48_000, 44_100), None);
        }
    }

    #[test]
    fn shared_output_never_follows_the_track_rate() {
        // Also the stand-in when a bit-perfect backend fell back.
        assert_eq!(
            rate_switch(AudioBackendKind::Cpal, 44_100, 48_000, 96_000),
            None
        );
    }

    /// A sink that only reports its backend and whether its stream errored.
    struct FakeSink {
        backend: AudioBackendKind,
        errored: bool,
    }

    impl crate::sink::AudioSink for FakeSink {
        fn play(&self) -> Result<(), String> {
            Ok(())
        }
        fn pause(&self) -> Result<(), String> {
            Ok(())
        }
        fn sample_rate(&self) -> u32 {
            unreachable!("AudioOutput keeps its own format")
        }
        fn channels(&self) -> u16 {
            unreachable!("AudioOutput keeps its own format")
        }
        fn device_name(&self) -> Option<String> {
            None
        }
        fn backend(&self) -> AudioBackendKind {
            self.backend
        }
        fn output_format(&self) -> &'static str {
            "test"
        }
        fn is_errored(&self) -> bool {
            self.errored
        }
    }

    /// An output on `backend` opened at (and asked for) `rate`.
    pub(super) fn fake_output(backend: AudioBackendKind, rate: u32, errored: bool) -> AudioOutput {
        let (producer, consumer) = HeapRb::<f32>::new(16).split();
        let (playout, timeline) = timeline::playout(consumer);
        AudioOutput {
            sink: Box::new(FakeSink { backend, errored }),
            producer,
            playout,
            timeline,
            sample_rate: rate,
            channels: 2,
            device_name: None,
            backend_name: backend.to_string(),
            fallback: None,
            stands_in: false,
            requested_rate: rate,
        }
    }

    #[test]
    fn an_errored_output_reopens_before_playing_on_any_backend() {
        use AudioBackendKind::*;
        // Shared output never switches rate, so without the error check a
        // dead stream would be reused forever (#2275).
        for backend in [Cpal, WasapiExclusive, Asio, Alsa] {
            let out = fake_output(backend, 44_100, true);
            assert_eq!(out.reopen_rate_for(44_100), Some(44_100), "{backend}");
            assert_eq!(out.reopen_rate_for(96_000), Some(96_000), "{backend}");
        }
    }

    #[test]
    fn a_healthy_output_reopens_only_for_a_rate_switch() {
        use AudioBackendKind::*;
        let shared = fake_output(Cpal, 48_000, false);
        assert_eq!(shared.reopen_rate_for(48_000), None);
        assert_eq!(shared.reopen_rate_for(96_000), None);

        let bit_perfect = fake_output(WasapiExclusive, 44_100, false);
        assert_eq!(bit_perfect.reopen_rate_for(44_100), None);
        assert_eq!(bit_perfect.reopen_rate_for(96_000), Some(96_000));
    }

    #[test]
    fn samples_for_ns_maps_time_to_interleaved_samples() {
        // 1 second at 44100 Hz stereo = 88200 interleaved samples
        assert_eq!(samples_for_ns(1_000_000_000, 44100, 2), 88_200);
        assert_eq!(samples_for_ns(0, 44100, 2), 0);
        // 500 ms at 48000 Hz stereo
        assert_eq!(samples_for_ns(500_000_000, 48000, 2), 48_000);
    }

    #[test]
    fn resampler_passthrough_when_rates_match() {
        let mut r = Resampler::new(44100, 44100, 2);
        let input = vec![0.1, 0.2, 0.3, 0.4];
        assert_eq!(r.resample(&input), input);
    }

    #[test]
    fn convert_channels_mono_to_stereo_duplicates() {
        let out = convert_channels(&[0.5, -0.5], 1, 2);
        assert_eq!(out, vec![0.5, 0.5, -0.5, -0.5]);
    }

    /// Times the output callback's hot path (gain chain, EQ, limiter,
    /// visualizer downmix) on a 48 kHz stereo, 1024-frame buffer, the
    /// comparison point for "no callback-timing regression" (#1556). Run it
    /// in release: `cargo test --release -p luminous-audio
    /// output_render_timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing benchmark; run manually in release"]
    fn output_render_timing() {
        const FRAMES: usize = 1024;
        const CHANNELS: u16 = 2;
        const ITERS: usize = 20_000;
        let shared = Arc::new(test_shared());
        {
            let mut eq = shared.equalizer.lock();
            eq.update_format(48_000, CHANNELS as usize);
            assert!(eq.load_builtin_preset("Rock"));
            eq.set_enabled(true);
        }
        shared.loudness_gain.set(0.8);
        shared.volume.store(0.7f32.to_bits(), Ordering::Relaxed);
        // Measure the worst case: the spectrum downmix runs too.
        shared
            .visualizer
            .spectrum_enabled
            .store(true, Ordering::Relaxed);
        let len = FRAMES * CHANNELS as usize;
        let (mut producer, consumer) = HeapRb::<f32>::new(len * 2).split();
        let mut renderer = OutputRenderer::new(
            Arc::clone(&shared),
            timeline::playout(consumer).0,
            48_000,
            CHANNELS,
            len,
        );
        let input: Vec<f32> = (0..len).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        let mut output = vec![0.0f32; len];
        let mut total = std::time::Duration::ZERO;
        for _ in 0..ITERS {
            producer.push_slice(&input);
            let t = std::time::Instant::now();
            renderer.render(&mut output);
            total += t.elapsed();
        }
        let per = total / ITERS as u32;
        let budget_us = FRAMES as f64 / 48_000.0 * 1e6;
        println!(
            "output render: {:.2} us per {FRAMES}-frame buffer ({:.3}% of the {:.0} us budget)",
            per.as_secs_f64() * 1e6,
            per.as_secs_f64() * 1e6 / budget_us * 100.0,
            budget_us
        );
        std::hint::black_box(&output);
    }

    /// A renderer over a ring buffer pre-filled with `frames` of silence.
    fn renderer_with_audio(
        shared: &Arc<AudioShared>,
        frames: usize,
    ) -> (OutputRenderer, TimelineWriter) {
        let len = frames * 2;
        let (mut producer, consumer) = HeapRb::<f32>::new(len).split();
        producer.push_slice(&vec![0.0f32; len]);
        let (playout, writer) = timeline::playout(consumer);
        let renderer = OutputRenderer::new(Arc::clone(shared), playout, 48_000, 2, len);
        (renderer, writer)
    }

    #[test]
    fn position_runs_on_the_track_timeline_at_any_speed() {
        for (speed, expected_secs) in [(1.0f32, 1.0f64), (2.0, 2.0), (0.5, 0.5), (1.05, 1.05)] {
            let shared = Arc::new(test_shared());
            shared.speed.store(speed.to_bits(), Ordering::Relaxed);
            // One second of output, rendered in odd-sized buffers so the
            // fractional carry is exercised.
            let (mut renderer, _) = renderer_with_audio(&shared, 48_000);
            let mut buf = vec![0.0f32; 2 * 441];
            let mut rendered = 0;
            while rendered + buf.len() <= 2 * 48_000 {
                renderer.render(&mut buf);
                rendered += buf.len();
            }
            let secs = shared.position.load(Ordering::Relaxed) as f64 / 1e9;
            let played_secs = rendered as f64 / 2.0 / 48_000.0;
            assert!(
                (secs - played_secs * expected_secs).abs() < 0.001,
                "speed {speed}: position {secs}s after {played_secs}s of output"
            );
        }
    }

    #[test]
    fn loudness_switch_offset_converts_timeline_samples_at_speed() {
        // A 512-sample buffer at 2x covers 1024 timeline samples.
        assert_eq!(loudness_switch_offset(1400, 1000, 512, 2.0), Some(200));
        assert_eq!(loudness_switch_offset(2024, 1000, 512, 2.0), Some(512));
        assert_eq!(loudness_switch_offset(2025, 1000, 512, 2.0), None);
        // At half speed the same buffer covers 256 timeline samples.
        assert_eq!(loudness_switch_offset(1100, 1000, 512, 0.5), Some(200));
        assert_eq!(loudness_switch_offset(1257, 1000, 512, 0.5), None);
    }

    #[test]
    fn setting_the_speed_returns_the_snapped_value() {
        let engine = AudioEngine::new();
        assert_eq!(engine.set_playback_speed(1.12).unwrap(), 1.10);
        assert_eq!(engine.set_playback_speed(99.0).unwrap(), MAX_SPEED);
        assert_eq!(engine.set_playback_speed(0.0).unwrap(), MIN_SPEED);
        assert_eq!(engine.set_playback_speed(f32::NAN).unwrap(), 1.0);
    }

    /// Waits for `cond` to become `true`, panicking with `msg` if the deadline expires.
    fn poll_until(msg: &str, mut cond: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !cond() {
            assert!(std::time::Instant::now() < deadline, "{msg}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    mod ramped_gain {
        use super::*;

        #[test]
        fn ramp_lands_on_target() {
            let gain = Arc::new(RampedGain::new(0.0));
            gain.ramp(0.0, 1.0, 30, "test-ramp-target");
            poll_until("ramp never reached target", || gain.get() == 1.0);
        }

        #[test]
        fn set_cancels_ramp_in_flight() {
            let gain = Arc::new(RampedGain::new(0.0));
            gain.ramp(0.0, 1.0, 2_000, "test-ramp-cancel");
            gain.set(0.4);
            // Give the ramp thread several of its ~10 ms steps to (not) run.
            std::thread::sleep(std::time::Duration::from_millis(60));
            assert_eq!(gain.get(), 0.4);
        }

        #[test]
        fn fade_out_then_ramps_from_current_and_preempts() {
            let gain = Arc::new(RampedGain::new(0.0));
            gain.ramp(0.0, 1.0, 2_000, "test-ramp-preempt");
            // Wait for the background ramp thread to advance past 0.0 rather than
            // sleeping a fixed duration that can flake under heavy CPU contention.
            poll_until("fade ramp never started advancing", || gain.get() > 0.0);
            let mid_gain = gain.get();
            assert!(mid_gain > 0.0 && mid_gain < 1.0);

            let mut then_called = false;
            gain.fade_out_then(30, || {
                then_called = true;
                assert_eq!(gain.get(), 0.0);
            });
            assert!(then_called);
            assert_eq!(gain.get(), 1.0);
        }
    }

    #[test]
    fn set_loudness_gain_cancels_a_ramp_in_flight() {
        let engine = AudioEngine::new();
        engine.set_loudness_gain(1.0);
        engine.ramp_loudness_gain(0.0, 2_000);
        engine.set_loudness_gain(0.5);
        // Give the ramp thread several of its ~10 ms steps to (not) run.
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!(engine.current_loudness_gain(), 0.5);
    }

    #[test]
    fn ramp_loudness_gain_lands_on_its_target() {
        let engine = AudioEngine::new();
        engine.set_loudness_gain(1.0);
        engine.ramp_loudness_gain(0.25, 30);
        poll_until("ramp never reached its target", || {
            engine.current_loudness_gain() == 0.25
        });
    }

    #[test]
    fn gain_callers_preserve_clamping_invariants() {
        let shared = Arc::new(test_shared());
        shared.set_fade_gain(-0.5);
        assert_eq!(shared.fade_gain.get(), 0.0);
        shared.set_fade_gain(2.5);
        assert_eq!(shared.fade_gain.get(), 1.0);
        shared.ramp_fade_gain(-1.0, 3.0, 0);
        assert_eq!(shared.fade_gain.get(), 1.0);

        shared.schedule_loudness_switch(10, -0.5);
        assert_eq!(
            f32::from_bits(shared.loudness_switch_gain.load(Ordering::Relaxed)),
            0.0
        );

        let engine = AudioEngine::new();
        engine.set_loudness_gain(-0.2);
        assert_eq!(engine.current_loudness_gain(), 0.0);
        engine.set_loudness_gain(2.0);
        assert_eq!(engine.current_loudness_gain(), 2.0);
        engine.ramp_loudness_gain(-1.0, 0);
        assert_eq!(engine.current_loudness_gain(), 0.0);
    }

    #[test]
    fn scheduled_loudness_switch_updates_gain_and_cancels_ramp() {
        let shared = Arc::new(test_shared());
        shared.loudness_gain.set(1.0);
        shared.schedule_loudness_switch(2, 0.5);
        // Start a ramp after scheduling so `OutputRenderer::render` is what
        // cancels it via `RampedGain::set(new_gain)`.
        shared
            .loudness_gain
            .ramp(1.0, 0.2, 2_000, "test-switch-cancel");

        let rb = HeapRb::<f32>::new(8);
        let (mut prod, cons) = rb.split();
        prod.push_slice(&[0.8, 0.8, 0.8, 0.8]);
        let mut renderer =
            OutputRenderer::new(Arc::clone(&shared), timeline::playout(cons).0, 48_000, 2, 4);
        let mut out = [0.0f32; 4];
        renderer.render(&mut out);
        assert!((out[0] - 0.8).abs() < 1e-6);
        assert!((out[2] - 0.4).abs() < 1e-6);
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!(shared.loudness_gain.get(), 0.5);
    }

    /// What the vectorscope tap receives from one rendered buffer of
    /// `input`, interleaved at `channels`, with master volume at `volume`.
    fn scope_tap_of(input: &[f32], channels: u16, volume: f32) -> Vec<f32> {
        let shared = Arc::new(test_shared());
        shared
            .visualizer
            .scope_enabled
            .store(true, Ordering::Relaxed);
        shared.volume.store(volume.to_bits(), Ordering::Relaxed);
        let (mut producer, consumer) = HeapRb::<f32>::new(input.len()).split();
        producer.push_slice(input);
        let mut renderer = OutputRenderer::new(
            Arc::clone(&shared),
            timeline::playout(consumer).0,
            48_000,
            channels,
            input.len(),
        );
        let mut output = vec![0.0f32; input.len()];
        renderer.render(&mut output);
        let mut tapped = Vec::new();
        shared
            .visualizer
            .scope_buf
            .read_since(0, usize::MAX, &mut tapped);
        tapped
    }

    #[test]
    fn scope_tap_is_taken_before_master_volume() {
        let input = [0.5, -0.25, 0.4, 0.1];
        assert_eq!(scope_tap_of(&input, 2, 0.3), input);
        assert_eq!(scope_tap_of(&input, 2, 0.0), input);
    }

    #[test]
    fn scope_tap_folds_mono_into_pairs() {
        assert_eq!(
            scope_tap_of(&[0.5, -0.25], 1, 1.0),
            [0.5, 0.5, -0.25, -0.25]
        );
    }

    #[test]
    fn resume_with_fade_leaves_fade_gain_below_one_at_first_rendered_buffer() {
        let shared = Arc::new(test_shared());
        shared.ramp_fade_gain(0.0, 1.0, 300);

        const FRAMES: usize = 256;
        const CHANNELS: u16 = 2;
        let len = FRAMES * CHANNELS as usize;
        let (mut producer, consumer) = HeapRb::<f32>::new(len * 2).split();
        let mut renderer = OutputRenderer::new(
            Arc::clone(&shared),
            timeline::playout(consumer).0,
            48_000,
            CHANNELS,
            len,
        );
        let input = vec![1.0f32; len];
        producer.push_slice(&input);

        let mut output = vec![0.0f32; len];
        renderer.render(&mut output);

        let current_fade = shared.fade_gain.get();
        assert!(
            current_fade < 1.0,
            "expected initial fade gain to be below 1.0, got {current_fade}"
        );
        assert!(
            output[0] < 1.0,
            "expected rendered audio to be attenuated, got {}",
            output[0]
        );
    }

    #[test]
    fn a_track_without_a_location_fails_to_open() {
        let err = ActiveTrack::open(&open_file, Track::default(), 0, 48_000, 2)
            .err()
            .expect("an empty location can't open");
        assert_eq!(err, "Track has no playable location");
    }

    #[test]
    fn active_track_reads_its_location_through_the_injected_opener() {
        let dir =
            std::env::temp_dir().join(format!("luminous-audio-opener-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("a.wav");
        write_test_pcm16_wav(&wav, 48_000, &[vec![0; 4_800]]);
        let real = wav.to_string_lossy().into_owned();
        let opener = move |location: &str| {
            assert_eq!(location, "custom://song/1");
            open_file(&real)
        };
        let spec = Track {
            id: 7,
            location: "custom://song/1".into(),
            extension_hint: Some("wav".into()),
            ..Track::default()
        };
        let track = ActiveTrack::open(&opener, spec, 0, 48_000, 2).expect("opens via the opener");
        assert_eq!(track.spec.id, 7);
        assert_eq!(track.src_rate, 48_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_track_disables_initial_seek_end_cutoffs_and_treats_disconnect_as_error() {
        let dir = std::env::temp_dir().join(format!("luminous-audio-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("live.wav");
        write_test_pcm16_wav(&wav, 48_000, &[vec![100; 480]]);
        let real = wav.to_string_lossy().into_owned();
        let opener = move |_: &str| open_file(&real);
        let spec = Track {
            id: 99,
            location: "http://radio.example/live".into(),
            extension_hint: Some("wav".into()),
            end_ns: Some(500_000),
            length_ns: Some(1_000_000),
            live: true,
        };
        // Even when passed a non-zero start_nanosec, end_ns, and length_ns,
        // a live track starts at 0 and has no end_ns or about_end_ns.
        let mut track =
            ActiveTrack::open(&opener, spec, 500_000_000, 48_000, 2).expect("opens live track");
        assert_eq!(track.start_ns, 0);
        assert_eq!(track.decoded_pos_ns, 0);
        assert!(track.end_ns.is_none());
        assert!(track.about_end_ns.is_none());

        // Drain packets until the underlying stream ends: a live track must report
        // ReadFailed (which emits AudioEvent::Error), never setting `track.eof = true`.
        let mut saw_read_failed = false;
        for _ in 0..32 {
            match decode_track_packet(&mut track, 2) {
                PacketStep::Samples(_) | PacketStep::Skip => {}
                PacketStep::ReadFailed(msg) => {
                    assert!(
                        msg.contains("Live stream disconnected") || msg.contains("Decode error"),
                        "unexpected live disconnect message: {msg}"
                    );
                    saw_read_failed = true;
                    break;
                }
                PacketStep::DecoderFailed => panic!("unexpected decoder failure"),
            }
        }
        assert!(
            saw_read_failed,
            "live track disconnect must surface ReadFailed"
        );
        assert!(
            !track.eof,
            "live track disconnect must never be treated as normal EOF"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_from_location_strips_query_and_fragment() {
        assert_eq!(
            extension_from_location("https://stream.example.com/radio.mp3?token=abc#live"),
            Some("mp3")
        );
        assert_eq!(
            extension_from_location("https://stream.example.com/live"),
            None
        );
        assert_eq!(extension_from_location("/music/track.flac"), Some("flac"));
    }

    #[test]
    fn cpal_error_fatality_classification() {
        assert!(!is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::Xrun
        )));
        assert!(!is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::RealtimeDenied
        )));

        assert!(is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::DeviceNotAvailable
        )));
        assert!(is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::StreamInvalidated
        )));
        assert!(is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::DeviceBusy
        )));
        assert!(is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::DeviceChanged
        )));
        assert!(is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::BackendError
        )));
        assert!(is_fatal_cpal_error(&cpal::Error::new(
            cpal::ErrorKind::Other
        )));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_virtual_alias_and_wpctl_parsing() {
        assert!(is_virtual_sound_server_alias("Default Audio Device"));
        assert!(is_virtual_sound_server_alias("alsa:default"));
        assert!(is_virtual_sound_server_alias("PipeWire Sound Server"));
        assert!(is_virtual_sound_server_alias("default"));
        assert!(is_virtual_sound_server_alias(
            "Default ALSA Output (currently PipeWire Media Server)"
        ));
        assert!(!is_virtual_sound_server_alias("soundcore Liberty 5"));
        assert!(!is_virtual_sound_server_alias(
            "HDA Intel PCH, ALC289 Analog"
        ));

        assert!(looks_like_raw_sink_name("bluez_output.90_BF_D9_68_B3_7E.1"));
        assert!(looks_like_raw_sink_name(
            "alsa_output.pci-0000_00_1f.3.analog-stereo"
        ));
        assert!(!looks_like_raw_sink_name("soundcore Liberty 5"));

        let sample = "\
id 76, type PipeWire:Interface:Node
  * node.description = \"soundcore Liberty 5\"
  * node.name = \"bluez_output.90_BF_D9_68_B3_7E.1\"
";
        assert_eq!(
            parse_wpctl_default_sink(sample).as_deref(),
            Some("soundcore Liberty 5")
        );

        let fallback_order = "\
  * node.name = \"bluez_output.90_BF_D9_68_B3_7E.1\"
  * node.nick = \"Liberty 5 Nick\"
  * media.name = \"soundcore Liberty 5\"
";
        assert_eq!(
            parse_wpctl_default_sink(fallback_order).as_deref(),
            Some("soundcore Liberty 5")
        );

        let device_desc_wins_over_media = "\
  * media.name = \"Media Name\"
  * device.description = \"Device Desc\"
  * node.description = \"Node Desc\"
";
        assert_eq!(
            parse_wpctl_default_sink(device_desc_wins_over_media).as_deref(),
            Some("Node Desc")
        );

        let no_desc = "  * node.name = \"alsa_output.pci-0000_00_1f.3.analog-stereo\"\n";
        assert_eq!(
            parse_wpctl_default_sink(no_desc).as_deref(),
            Some("alsa_output.pci-0000_00_1f.3.analog-stereo")
        );

        let pactl_sinks = "\
Sink #48
\tState: SUSPENDED
\tName: alsa_output.pci-0000_00_1f.3.analog-stereo
\tDescription: Built-in Audio Analog Stereo
\tDriver: PipeWire

Sink #76
\tState: RUNNING
\tName: bluez_output.90_BF_D9_68_B3_7E.1
\tDescription: soundcore Liberty 5
\tDriver: PipeWire
";
        assert_eq!(
            parse_pactl_sink_description(pactl_sinks, "bluez_output.90_BF_D9_68_B3_7E.1")
                .as_deref(),
            Some("soundcore Liberty 5")
        );
        assert_eq!(
            parse_pactl_sink_description(pactl_sinks, "alsa_output.pci-0000_00_1f.3.analog-stereo")
                .as_deref(),
            Some("Built-in Audio Analog Stereo")
        );
        assert_eq!(
            parse_pactl_sink_description(pactl_sinks, "missing_sink"),
            None
        );
    }

    #[test]
    fn active_track_populates_input_info_and_detects_format_changes_per_track() {
        let dir = std::env::temp_dir().join(format!(
            "luminous_input_info_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        write_test_pcm16_wav(&wav, 44_100, &[vec![100; 441]]);
        let real = wav.to_string_lossy().into_owned();
        let location = real.clone();
        let opener = move |_: &str| open_file(&real);
        let spec = Track {
            id: 77,
            location,
            extension_hint: None,
            end_ns: None,
            length_ns: None,
            live: false,
        };
        let mut track = ActiveTrack::open(&opener, spec, 0, 48_000, 2).expect("opens wav");
        assert_eq!(track.input_info.track_id, 77);
        assert_eq!(track.input_info.codec, "pcm_s16le");
        assert_eq!(track.input_info.format, "PCM");
        assert_eq!(track.input_info.sample_rate, 44_100);
        assert_eq!(track.input_info.channels, 1);
        assert_eq!(track.input_info.decoder_name, "Symphonia PCM decoder");
        assert!(!track.input_info.aac_core_only);
        assert!(!track.input_changed);

        // Simulate a stale initial rate before the first packet settles on 44.1 kHz:
        // decode_track_packet marks `track.input_changed` without touching `AudioShared`.
        track.src_rate = 22_050;
        track.input_info.sample_rate = 22_050;
        let step = decode_track_packet(&mut track, 2);
        assert!(matches!(step, PacketStep::Samples(_)));
        assert!(track.input_changed);
        assert_eq!(track.input_info.sample_rate, 44_100);

        // Verify AAC core-only flag logic via build_input_info.
        let mf_info = symphonia::core::codecs::CodecInfo {
            short_name: "aac",
            long_name: "Media Foundation AAC",
            profiles: &[],
        };
        let libav_info = symphonia::core::codecs::CodecInfo {
            short_name: "aac",
            long_name: "libavcodec AAC",
            profiles: &[],
        };
        let core_info = symphonia::core::codecs::CodecInfo {
            short_name: "aac",
            long_name: "Advanced Audio Coding",
            profiles: &[],
        };
        let opus_info = symphonia::core::codecs::CodecInfo {
            short_name: "opus",
            long_name: "Opus",
            profiles: &[],
        };
        assert!(input_info_from_codec(1, &core_info, 24_000, 2, None).aac_core_only);
        assert!(!input_info_from_codec(1, &core_info, 44_100, 2, None).aac_core_only);
        let mf = input_info_from_codec(1, &mf_info, 24_000, 2, None);
        assert!(!mf.aac_core_only);
        assert_eq!(mf.decoder_name, "Media Foundation AAC");
        let libav = input_info_from_codec(1, &libav_info, 24_000, 2, None);
        assert!(!libav.aac_core_only);
        assert_eq!(libav.decoder_name, "libavcodec AAC");
        assert_eq!(
            input_info_from_codec(1, &opus_info, 48_000, 2, None).decoder_name,
            "libopus (via Symphonia)"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Transitions through the real decode path (#2764): tracks are WAV files, and the harness runs
/// the same chunk-by-chunk steps as the decode thread, with everything but the sound card.
#[cfg(test)]
mod transition_tests {
    use super::tests::test_shared;
    use super::*;

    const RATE: u32 = 8_000;
    const CHANNELS: usize = 2;

    /// A sample value an `i16` DC level decodes to.
    fn level(v: i16) -> f32 {
        v as f32 / 32768.0
    }

    /// A stereo WAV whose level steps through `(from_seconds, i16 level)` segments.
    fn wav(name: &str, secs: u32, steps: &[(u32, i16)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("luminous-transition-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let frames = (secs * RATE) as usize;
        let samples: Vec<i16> = (0..frames)
            .map(|i| {
                let t = i as u32 / RATE;
                steps.iter().rev().find(|(from, _)| t >= *from).unwrap().1
            })
            .collect();
        write_test_pcm16_wav(&path, RATE, &[samples.clone(), samples]);
        path
    }

    fn open(path: &std::path::Path, id: i64, start_ns: u64, secs: u32) -> ActiveTrack {
        let real = path.to_string_lossy().into_owned();
        let opener = move |_: &str| open_file(&real);
        let spec = Track {
            id,
            location: format!("test://{id}"),
            extension_hint: Some("wav".into()),
            length_ns: Some(secs as u64 * 1_000_000_000),
            ..Track::default()
        };
        ActiveTrack::open(&opener, spec, start_ns, RATE, CHANNELS).expect("opens")
    }

    fn plan(handover_s: f32, overlap_s: f32, rate: f32, style: TransitionStyle) -> TransitionPlan {
        TransitionPlan {
            handover_at_ms: (handover_s * 1000.0) as u32,
            incoming_cue_ms: 0,
            overlap_ms: (overlap_s * 1000.0) as u32,
            incoming_rate: rate,
            style,
        }
    }

    struct Run {
        /// Everything pushed to the ring buffer.
        out: Vec<f32>,
        /// Index into `out` where the overlap began.
        overlap_start: usize,
        playout: SharedPlayout,
        boundary: u64,
    }

    fn timeline_only() -> (SharedPlayout, TimelineWriter) {
        timeline::playout(HeapRb::<f32>::new(1).split().1)
    }

    /// Plays `outgoing` into `incoming` per `plan`. The preload arrives once the outgoing track
    /// has decoded `preload_at_s` seconds.
    fn run(
        outgoing: &std::path::Path,
        out_secs: u32,
        incoming: &std::path::Path,
        in_secs: u32,
        plan: TransitionPlan,
        preload_at_s: f32,
    ) -> Run {
        let shared = test_shared();
        let cue_ns = plan.incoming_cue_ms as u64 * 1_000_000;
        let mut session = DecodeSession {
            current: open(outgoing, 1, 0, out_secs),
            next: None,
            transition: None,
            plan: None,
            glide: None,
            crossfade_incoming_gain: 1.0,
            outgoing: None,
            pushed_samples: 0,
            speed: speed::SpeedStage::new(1.0),
            target_sample_rate: RATE,
            target_channels: CHANNELS as u16,
            last_device_check: std::time::Instant::now(),
            force_device_rebuild: false,
        };
        let mut out = Vec::new();
        let (playout, mut writer) = timeline_only();
        let mut overlap_start = 0;
        let mut boundary = 0;
        let mut preloaded = false;
        loop {
            if !preloaded && session.current.decoded_pos_ns as f32 >= preload_at_s * 1e9 {
                session.next = Some(open(incoming, 2, cue_ns, in_secs));
                session.plan = Some(plan);
                preloaded = true;
            }
            let before = session.outgoing.is_some();
            maybe_start_crossfade(&mut session, &shared, &mut writer);
            if !before && session.outgoing.is_some() {
                overlap_start = out.len();
                boundary = session.pushed_samples;
            }
            if session.current.eof {
                break;
            }
            match decode_track_packet(&mut session.current, CHANNELS) {
                PacketStep::Samples(s) => out.extend(shape_chunk(&mut session, &mut writer, s)),
                PacketStep::Skip => {}
                _ => panic!("decode failed"),
            }
        }
        // End of the track, as `handle_eof` does for a tempo match still gliding.
        if let Some(mut g) = session.glide.take() {
            let held = g.flush();
            session.pushed_samples += held.len() as u64;
            writer.adjust(session.pushed_samples, -(held.len() as i64));
            out.extend(held);
        }
        Run {
            out,
            overlap_start,
            playout,
            boundary,
        }
    }

    fn secs(samples: usize) -> f32 {
        samples as f32 / (RATE as usize * CHANNELS) as f32
    }

    #[test]
    fn the_overlap_starts_at_the_handover_and_ends_the_outgoing_track_early() {
        let a = wav("a.wav", 20, &[(0, 16384)]);
        let b = wav("b.wav", 20, &[(0, -16384)]);
        let r = run(
            &a,
            20,
            &b,
            20,
            plan(12.0, 4.0, 1.0, TransitionStyle::Fade),
            0.0,
        );
        // A packet is a few hundredths of a second; the handover lands on the first one after 12 s.
        assert!(
            (secs(r.overlap_start) - 12.0).abs() < 0.3,
            "{}",
            secs(r.overlap_start)
        );
        // The outgoing track's last 4 s are never played: 12 s of it, then the whole incoming one.
        assert!(
            (secs(r.out.len()) - 32.0).abs() < 0.3,
            "{}",
            secs(r.out.len())
        );
        assert!(r.out[..r.overlap_start]
            .iter()
            .all(|s| (*s - level(16384)).abs() < 1e-6));
    }

    #[test]
    fn the_handover_is_a_file_position_whatever_point_playback_started_from() {
        // The app resumed this track at 6 s; the handover is still 12 s into the file.
        let a = wav("m_a.wav", 20, &[(0, 16384)]);
        let b = wav("m_b.wav", 20, &[(0, -16384)]);
        let shared = test_shared();
        let mut session = DecodeSession {
            current: open(&a, 1, 6_000_000_000, 20),
            next: Some(open(&b, 2, 0, 20)),
            transition: None,
            plan: Some(plan(12.0, 4.0, 1.0, TransitionStyle::Fade)),
            glide: None,
            crossfade_incoming_gain: 1.0,
            outgoing: None,
            pushed_samples: 0,
            speed: speed::SpeedStage::new(1.0),
            target_sample_rate: RATE,
            target_channels: CHANNELS as u16,
            last_device_check: std::time::Instant::now(),
            force_device_rebuild: false,
        };
        let (_playout, mut writer) = timeline_only();
        let mut played = 0usize;
        while session.outgoing.is_none() {
            maybe_start_crossfade(&mut session, &shared, &mut writer);
            if session.outgoing.is_some() {
                break;
            }
            match decode_track_packet(&mut session.current, CHANNELS) {
                PacketStep::Samples(s) => played += shape_chunk(&mut session, &mut writer, s).len(),
                PacketStep::Skip if session.current.eof => panic!("never handed over"),
                _ => {}
            }
        }
        // 6 s to 12 s of the file was played before the overlap began.
        assert!((secs(played) - 6.0).abs() < 0.3, "{}", secs(played));
    }

    #[test]
    fn the_incoming_track_starts_at_the_cue() {
        let a = wav("c_a.wav", 20, &[(0, 16384)]);
        // The first 3 s of the incoming track are a different level: the cue skips them.
        let b = wav("c_b.wav", 20, &[(0, 8192), (3, -16384)]);
        let mut p = plan(12.0, 2.0, 1.0, TransitionStyle::Fade);
        p.incoming_cue_ms = 3_000;
        let r = run(&a, 20, &b, 20, p, 0.0);
        assert!(
            (secs(r.out.len()) - (12.0 + 17.0)).abs() < 0.3,
            "{}",
            secs(r.out.len())
        );
        let last = *r.out.last().unwrap();
        assert!((last - level(-16384)).abs() < 1e-6, "{last}");
        // The overlap's incoming side never plays the skipped 8192 level.
        let overlap = &r.out[r.overlap_start..r.overlap_start + 2 * RATE as usize * CHANNELS];
        // A seek lands on a packet boundary, so the first fraction of a second may start
        // a little early; past it the cue is exact.
        for (i, s) in overlap
            .iter()
            .enumerate()
            .skip(CHANNELS * RATE as usize / 2)
        {
            let p = (i / CHANNELS) as f32 / (2 * RATE) as f32;
            let (ga, gb) = equal_power_gains(p);
            let want = level(16384) * ga + level(-16384) * gb;
            assert!((s - want).abs() < 2e-3, "{i}: {s} vs {want}");
        }
    }

    #[test]
    fn a_plain_fade_is_exactly_todays_equal_power_crossfade() {
        let a = wav("p_a.wav", 20, &[(0, 16384)]);
        let b = wav("p_b.wav", 20, &[(0, -8192)]);
        let r = run(
            &a,
            20,
            &b,
            20,
            plan(16.0, 4.0, 1.0, TransitionStyle::Fade),
            0.0,
        );
        // The handover lands on a packet boundary, so a hair under 4 s of the outgoing track is
        // left; the overlap is whatever is left, as it always was.
        let total = 20 * RATE as usize * CHANNELS - r.overlap_start;
        assert!(total <= 4 * RATE as usize * CHANNELS);
        let overlap = &r.out[r.overlap_start..r.overlap_start + total];
        // The reference: each file decoded on its own, mixed by the engine's one crossfade
        // function. The plain-fade plan must produce exactly that.
        let decode_all = |path: &std::path::Path| {
            let mut t = open(path, 9, 0, 20);
            let mut all = Vec::new();
            while !t.eof {
                if let PacketStep::Samples(s) = decode_track_packet(&mut t, CHANNELS) {
                    all.extend(s);
                }
            }
            all
        };
        let (a_all, b_all) = (decode_all(&a), decode_all(&b));
        let mut expected = b_all[..total].to_vec();
        mix_crossfade(
            &mut expected,
            &a_all[r.overlap_start..r.overlap_start + total],
            1.0,
            0,
            total,
            CHANNELS,
        );
        assert_eq!(overlap, &expected[..]);
        // Only the one equal-power path: nothing else was scheduled or stretched.
        let position = r.playout.lock().timeline.advance(r.out.len(), 1.0);
        assert_eq!(position, r.out.len() as u64 - r.boundary);
    }

    #[test]
    fn a_filter_fade_keeps_the_equal_power_curve_and_closes_the_outgoing_low_pass() {
        // Both tracks DC: a low-pass passes DC, so the level follows the plain curve.
        let a = wav("f_a.wav", 20, &[(0, 16384)]);
        let b = wav("f_b.wav", 20, &[(0, 16384)]);
        let r = run(
            &a,
            20,
            &b,
            20,
            plan(12.0, 4.0, 1.0, TransitionStyle::FilterFade),
            0.0,
        );
        let total = 4 * RATE as usize * CHANNELS;
        let overlap = &r.out[r.overlap_start..r.overlap_start + total];
        for (i, s) in overlap.iter().enumerate().skip(CHANNELS * 800) {
            let frame = i / CHANNELS;
            let (ga, gb) = equal_power_gains(frame as f32 / (total / CHANNELS) as f32);
            let want = level(16384) * (ga + gb);
            assert!((s - want).abs() < 0.01, "{i}: {s} vs {want}");
        }
    }

    #[test]
    fn a_blend_hands_the_bass_across_at_the_swap_point() {
        let a = wav("s_a.wav", 20, &[(0, 16384)]);
        let b = wav("s_b.wav", 20, &[(0, 16384)]);
        let style = TransitionStyle::Blend { bass_swap: 0.5 };
        let r = run(&a, 20, &b, 20, plan(12.0, 4.0, 1.0, style), 0.0);
        let total = 4 * RATE as usize * CHANNELS;
        let overlap = &r.out[r.overlap_start..r.overlap_start + total];
        let cut = 10f32.powf(BASS_CUT_DB_FOR_TEST / 20.0);
        let at = |p: f32| {
            let frame = (p * (total / CHANNELS) as f32) as usize;
            let (ga, gb) = equal_power_gains(p);
            (overlap[frame * CHANNELS], ga, gb)
        };
        // DC is all bass: before the swap the incoming side is cut, after it the outgoing is.
        let (s, ga, gb) = at(0.3);
        let want = level(16384) * (ga + gb * cut);
        assert!((s - want).abs() < 0.01, "before: {s} vs {want}");
        let (s, ga, gb) = at(0.8);
        let want = level(16384) * (ga * cut + gb);
        assert!((s - want).abs() < 0.01, "after: {s} vs {want}");
    }
    const BASS_CUT_DB_FOR_TEST: f32 = -24.0;

    #[test]
    fn a_tempo_match_changes_the_overlap_and_the_position_stays_on_the_timeline() {
        let a = wav("t_a.wav", 20, &[(0, 16384)]);
        let b = wav("t_b.wav", 20, &[(0, 16384)]);
        let flat = run(
            &a,
            20,
            &b,
            20,
            plan(12.0, 4.0, 1.0, TransitionStyle::Fade),
            0.0,
        );
        let fast = run(
            &a,
            20,
            &b,
            20,
            plan(12.0, 4.0, 1.1, TransitionStyle::Fade),
            0.0,
        );
        // Faster incoming audio plays in less time: ~4 s at 1.1x, then a glide back.
        let saved = secs(flat.out.len()) - secs(fast.out.len());
        assert!((0.3..0.9).contains(&saved), "saved {saved}s");
        // The overlap itself is still 4 s of the outgoing track.
        assert_eq!(fast.overlap_start, flat.overlap_start);

        // Once everything pushed has played, the position is on the incoming track's own
        // timeline: everything it decoded is counted once, whatever the stretch did.
        let position = fast.playout.lock().timeline.advance(fast.out.len(), 1.0);
        let decoded = 20 * RATE as u64 * CHANNELS as u64;
        assert!(
            position.abs_diff(decoded) <= 2 * CHANNELS as u64,
            "position {position}, decoded {decoded}"
        );
    }

    #[test]
    fn a_late_preload_degrades_to_a_shorter_fade_from_where_playback_is() {
        let a = wav("l_a.wav", 20, &[(0, 16384)]);
        let b = wav("l_b.wav", 20, &[(0, -16384)]);
        // The handover was due at 5 s, but the preload only arrives at 18 s: 2 s are left.
        let r = run(
            &a,
            20,
            &b,
            20,
            plan(5.0, 6.0, 1.0, TransitionStyle::Fade),
            18.0,
        );
        assert!(
            (secs(r.overlap_start) - 18.0).abs() < 0.3,
            "{}",
            secs(r.overlap_start)
        );
        // It fades over what is left of the outgoing track, never erroring or going silent.
        assert!(
            (secs(r.out.len()) - 38.0).abs() < 0.3,
            "{}",
            secs(r.out.len())
        );
        let last = *r.out.last().unwrap();
        assert!((last - level(-16384)).abs() < 1e-6);
    }

    #[test]
    fn the_app_hears_when_a_transition_is_armed_or_dropped_and_not_otherwise() {
        let (tx, rx) = mpsc::channel();
        let shared = super::tests::shared_sending_to(tx);
        let heard = || rx.try_iter().count();

        shared.publish_armed_transition(false);
        assert_eq!(heard(), 0);
        shared.publish_armed_transition(true);
        assert_eq!(heard(), 1);
        // A re-plan may carry a different transition, so it is news too.
        shared.publish_armed_transition(true);
        assert_eq!(heard(), 1);
        shared.publish_armed_transition(false);
        assert_eq!(heard(), 1);
    }

    #[test]
    fn repositioning_leaves_nothing_of_the_old_position_behind() {
        let a = wav("r_a.wav", 20, &[(0, 16384)]);
        let mut out = super::tests::fake_output(AudioBackendKind::Cpal, RATE, false);
        let shared = test_shared();
        let mut session = DecodeSession {
            current: open(&a, 1, 0, 20),
            next: None,
            transition: None,
            plan: None,
            glide: None,
            crossfade_incoming_gain: 1.0,
            outgoing: None,
            pushed_samples: 4_000,
            speed: speed::SpeedStage::new(1.25),
            target_sample_rate: RATE,
            target_channels: CHANNELS as u16,
            last_device_check: std::time::Instant::now(),
            force_device_rebuild: false,
        };
        session.speed.process(vec![0.5; 4_000], RATE, CHANNELS);
        out.producer.push_slice(&[0.5; 8]);
        out.timeline.adjust(2, 1_000);
        out.playout.lock().timeline.advance(1, 1.25);

        assert!(reposition_session(
            3_000_000_000,
            &mut out,
            &mut session,
            &shared
        ));

        assert_eq!(shared.position.load(Ordering::Relaxed), 3_000_000_000);
        assert_eq!(session.pushed_samples, 0);
        assert!(session.speed.flush().is_empty());
        assert_eq!(out.producer.occupied_len(), 0);
        assert_eq!(out.playout.lock().timeline.played(), 0);
        let three_seconds = 3 * RATE as u64 * CHANNELS as u64;
        assert_eq!(
            out.playout.lock().timeline.advance(4, 1.0),
            three_seconds + 4
        );
    }

    /// The callback can cross a handover before the decode thread next looks.
    #[test]
    fn pausing_just_after_a_handover_parks_the_new_track() {
        let a = wav("h_a.wav", 5, &[(0, 16384)]);
        let mut out = super::tests::fake_output(AudioBackendKind::Cpal, RATE, false);
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(super::tests::shared_sending_to(tx));
        let mut paused_req = None;
        let mut session = DecodeSession {
            current: open(&a, 2, 0, 5),
            next: None,
            transition: None,
            plan: None,
            glide: None,
            crossfade_incoming_gain: 1.0,
            outgoing: None,
            pushed_samples: 2,
            speed: speed::SpeedStage::new(1.0),
            target_sample_rate: RATE,
            target_channels: CHANNELS as u16,
            last_device_check: std::time::Instant::now(),
            force_device_rebuild: false,
        };
        let finished = Track {
            id: 1,
            ..Track::default()
        };
        begin_transition(&mut session, &mut out.timeline, finished);
        out.playout.lock().timeline.advance(4, 1.0);
        shared.position.store(1_000, Ordering::Relaxed);

        handle_decode_command(
            Ok(AudioCommand::Pause(0)),
            &mut out,
            &mut session,
            &shared,
            &mut paused_req,
        );

        assert!(matches!(
            rx.try_recv(),
            Ok(AudioEvent::TrackTransitioned {
                finished_track_id: 1,
                track_id: 2
            })
        ));
        assert!(matches!(rx.try_recv(), Ok(AudioEvent::Paused)));
        let parked = paused_req.expect("paused");
        assert_eq!((parked.track.id, parked.start_nanosec), (2, 1_000));
    }

    #[test]
    fn cue_while_playing_changes_nothing() {
        let a = wav("q_a.wav", 5, &[(0, 16384)]);
        let mut out = super::tests::fake_output(AudioBackendKind::Cpal, RATE, false);
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(super::tests::shared_sending_to(tx));
        shared.position.store(1_234, Ordering::Relaxed);
        let mut paused_req = None;
        let mut session = DecodeSession {
            current: open(&a, 1, 0, 5),
            next: None,
            transition: None,
            plan: None,
            glide: None,
            crossfade_incoming_gain: 1.0,
            outgoing: None,
            pushed_samples: 0,
            speed: speed::SpeedStage::new(1.0),
            target_sample_rate: RATE,
            target_channels: CHANNELS as u16,
            last_device_check: std::time::Instant::now(),
            force_device_rebuild: false,
        };
        let cue = AudioCommand::Cue(PlayRequest {
            track: Track::default(),
            start_nanosec: 9_000,
        });

        handle_decode_command(Ok(cue), &mut out, &mut session, &shared, &mut paused_req);

        assert_eq!(*shared.play_state.lock(), EngineState::Playing);
        assert_eq!(shared.position.load(Ordering::Relaxed), 1_234);
        assert!(paused_req.is_none());
        assert!(rx.try_recv().is_err());
    }

    /// Nothing is opened for a cued track, so no device or file is needed.
    #[test]
    fn cue_while_idle_parks_paused_at_the_requested_position() {
        for (live, expected) in [(false, 5_000_000_000), (true, 0)] {
            let engine = AudioEngine::new();
            let events = engine.take_events().expect("first take");
            let track = Track {
                location: "test://missing".into(),
                live,
                ..Track::default()
            };

            engine.cue(track, 5_000_000_000).unwrap();

            let event = events.recv_timeout(std::time::Duration::from_secs(5));
            assert!(matches!(event, Ok(AudioEvent::Paused)), "{event:?}");
            assert_eq!(engine.current_state(), EngineState::Paused);
            assert_eq!(engine.current_position_nanosec(), expected);
        }
    }

    #[test]
    fn the_glide_returns_to_normal_tempo_without_a_step() {
        // Feed a tone through the glide in 1 s steps and watch how fast it plays.
        let mut glide = speed::RateGlide::new(1.2, 4 * RATE as u64 * CHANNELS as u64);
        let tone: Vec<f32> = (0..RATE as usize)
            .flat_map(|i| {
                let v = (i as f32 / RATE as f32 * 220.0 * std::f32::consts::TAU).sin() * 0.5;
                [v, v]
            })
            .collect();
        let mut ratios = Vec::new();
        for second in 0..16 {
            let (out, done) = glide.process(tone.clone(), second < 3, RATE, CHANNELS);
            if second >= 1 {
                ratios.push(tone.len() as f32 / out.len().max(1) as f32);
            }
            if done {
                break;
            }
        }
        assert!(ratios.first().unwrap() > &1.1, "{ratios:?}");
        // Ends at normal tempo, and each step toward it is small.
        assert!((ratios.last().unwrap() - 1.0).abs() < 0.1, "{ratios:?}");
        for pair in ratios.windows(2) {
            assert!((pair[1] - pair[0]).abs() < 0.12, "a step in {ratios:?}");
        }
    }
}
