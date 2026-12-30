//! The open output stream: building it, and rebuilding it when the device or settings change.

#[cfg(target_os = "linux")]
use crate::device::is_virtual_default_device;
use crate::{
    decode::{reposition_session, DecodeSession},
    device::{
        chosen_device_missing, get_default_device_name, is_tracking_default, resolve_cpal_device,
        ResolvedDevice,
    },
    renderer::OutputRenderer,
    samples_for_ns,
    sink::{AudioBackendKind, AudioOutputConfig, AudioSink, OutputFallbackReason},
    timeline::{self, SharedPlayout, TimelineWriter},
    transition::settled_position,
    AudioEvent, AudioShared, EngineState, OutputDescriptor, PlayRequest,
};
use ringbuf::{traits::Split, HeapRb};
use std::sync::{atomic::Ordering, mpsc, Arc};

/// The rate to reopen an output at for a track at `track_rate`, or `None` to
/// keep it. Only a bit-perfect sink follows the track's rate, and only when it
/// isn't already running at it (`opened_rate`) and wasn't already asked for it
/// (`requested_rate`: a device that couldn't do it got the closest rate it
/// could, and keeps it). Decided on the sink actually open, so a bit-perfect
/// backend that fell back to shared output doesn't retry on every rate change.
pub(super) fn rate_switch(
    open_backend: AudioBackendKind,
    requested_rate: u32,
    opened_rate: u32,
    track_rate: u32,
) -> Option<u32> {
    (open_backend != AudioBackendKind::Cpal
        && track_rate != requested_rate
        && track_rate != opened_rate)
        .then_some(track_rate)
}

/// The CPAL output stream + its ring buffer, opened once and reused for the
/// lifetime of the decode thread. Rebuilding the native WASAPI/CPAL
/// device+stream on every track change is expensive, and after enough
/// rebuilds — observed at roughly a dozen track changes, even spaced well
/// apart, not just rapid bursts — it can wedge the OS audio subsystem
/// entirely, hanging inside `build_output_stream`/`stream.play()` with no
/// timeout and taking the whole player down with it (every playback command
/// funnels through this same thread). Track changes now clear/reseed this
/// same buffer and use `Stream::play()`/`pause()` instead of dropping and
/// rebuilding the stream.
pub(super) struct AudioOutput {
    pub(super) sink: Box<dyn AudioSink>,
    pub(super) producer: ringbuf::HeapProd<f32>,
    /// The callback's side of the ring buffer and position.
    pub(super) playout: SharedPlayout,
    pub(super) timeline: TimelineWriter,
    pub(super) sample_rate: u32,
    pub(super) channels: u16,
    pub(super) device_name: Option<String>,
    pub(super) backend_name: String,
    /// Set when the configured backend failed and this is the shared-output
    /// stand-in: what was asked for, and why it couldn't be had.
    pub(super) fallback: Option<(AudioBackendKind, OutputFallbackReason)>,
    /// Set when the chosen device wasn't connected (see
    /// `chosen_device_missing`) and this output is on the system default
    /// instead; `check_and_rebuild_output` switches back once the chosen
    /// device returns.
    pub(super) stands_in: bool,
    /// The rate this output was opened for. A bit-perfect device may not run
    /// at it (`sample_rate` is what it got); remembering the request keeps a
    /// rate the device can't do from reopening it on every track.
    pub(super) requested_rate: u32,
}

impl AudioOutput {
    /// Drop everything queued and put the current track at `position_ns`, so
    /// the next samples pushed are heard from there.
    pub(super) fn restart(&mut self, shared: &AudioShared, position_ns: u64) {
        let samples = samples_for_ns(position_ns, self.sample_rate, self.channels);
        // Held throughout: the callback sees all of the restart or none of it.
        let mut playout = self.playout.lock();
        self.timeline.restart(&mut playout, samples);
        shared.cancel_loudness_switch();
        shared.position.store(position_ns, Ordering::Relaxed);
    }

    /// The rate to reopen this output at so a track at `track_rate` plays at
    /// its own rate, or `None` to keep it as it is.
    pub(super) fn rate_switch_for(&self, track_rate: u32) -> Option<u32> {
        rate_switch(
            self.sink.backend(),
            self.requested_rate,
            self.sample_rate,
            track_rate,
        )
    }

    /// The rate to reopen this output at before starting a track at
    /// `track_rate` afresh, or `None` to reuse it. An output whose stream has
    /// errored is dead whatever its rate, so it always reopens, at the track's
    /// rate as if there were no output; otherwise only a rate switch reopens
    /// it. The error check can't be left to `check_and_rebuild_output`: that
    /// runs only inside the decode loop, which Pause and Stop leave, so an
    /// error landing while idle (sleep/resume, a device change) is first seen
    /// here, when playback starts again.
    pub(super) fn reopen_rate_for(&self, track_rate: u32) -> Option<u32> {
        if self.sink.is_errored() {
            Some(track_rate)
        } else {
            self.rate_switch_for(track_rate)
        }
    }

    /// Make this the output `AudioEngine::output_info` describes, and report
    /// a backend fallback if it is one.
    pub(super) fn publish(&self, shared: &AudioShared) {
        let hardware_volume = self.sink.has_hardware_volume();
        *shared.output.write() = OutputDescriptor {
            sample_rate: self.sample_rate,
            channels: self.channels,
            device_name: self.device_name.clone(),
            backend_name: self.backend_name.clone(),
            bypasses_mixer: self.sink.backend().bypasses_mixer(),
            fell_back: self.fallback.is_some(),
            format: self.sink.output_format(),
            hardware_volume,
        };
        // With the device doing the volume the callback must not scale the samples too.
        shared
            .skip_software_volume
            .store(hardware_volume, Ordering::Release);
        if let Some((requested, reason)) = self.fallback {
            shared.emit(AudioEvent::OutputFallback { requested, reason });
        }
    }
}

/// The configured backend that couldn't be opened, and why.
pub(super) type Fallback = (AudioBackendKind, OutputFallbackReason);

/// Opens the configured bit-perfect backend (ASIO, WASAPI exclusive or ALSA
/// hardware) with its ring buffer, retuning the EQ to its format. `None` when
/// the configured backend is shared output or doesn't exist on this platform;
/// `Err` with the reason when it couldn't be opened.
#[cfg(any(windows, target_os = "linux"))]
pub(super) fn open_bit_perfect(
    shared: &Arc<AudioShared>,
    config: &AudioOutputConfig,
    requested_rate: u32,
) -> Option<Result<AudioOutput, Fallback>> {
    let backend = config.backend;
    if backend == AudioBackendKind::Cpal {
        return None;
    }

    // Two seconds of stereo at the highest rate the device may open at: the
    // request, or its mix rate (at most 192 kHz on real hardware).
    let ring_rate = requested_rate.max(192_000) as usize;
    let (producer, consumer) = HeapRb::<f32>::new(ring_rate * 2 * 2).split();
    let (playout, timeline) = timeline::playout(consumer);

    // Only WASAPI exclusive can stand in for a missing device.
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut stands_in = false;
    let opened: Result<Box<dyn AudioSink>, crate::sink::OpenError> = match backend {
        #[cfg(windows)]
        AudioBackendKind::Asio => crate::asio::build_asio_sink(
            config.device_id.as_deref(),
            shared,
            Arc::clone(&playout),
            requested_rate,
        )
        .map(|sink| Box::new(sink) as Box<dyn AudioSink>)
        .map_err(|message| crate::sink::OpenError {
            reason: OutputFallbackReason::Unavailable,
            message,
        }),
        #[cfg(windows)]
        AudioBackendKind::WasapiExclusive => {
            // Exclusive mode shares the CPAL endpoint ids, so the same lookup
            // (falling back to the default when the device is gone) applies.
            use cpal::traits::DeviceTrait;
            let host = cpal::default_host();
            resolve_cpal_device(&host, config.device_id.as_deref())
                .and_then(|resolved| {
                    let endpoint_id = resolved
                        .device
                        .id()
                        .map(|id| id.id().to_string())
                        .map_err(|e| format!("Output endpoint has no id: {e}"))?;
                    stands_in = resolved.stands_in;
                    Ok((endpoint_id, resolved.name))
                })
                .map_err(|message| crate::sink::OpenError {
                    reason: OutputFallbackReason::Unavailable,
                    message,
                })
                .and_then(|(endpoint_id, name)| {
                    crate::wasapi::build_exclusive_sink(
                        endpoint_id,
                        requested_rate,
                        name,
                        shared,
                        Arc::clone(&playout),
                    )
                })
                .map(|sink| Box::new(sink) as Box<dyn AudioSink>)
        }
        #[cfg(target_os = "linux")]
        AudioBackendKind::Alsa => crate::alsa_direct::build_alsa_sink(
            config.device_id.as_deref(),
            requested_rate,
            shared,
            Arc::clone(&playout),
        )
        .map(|sink| Box::new(sink) as Box<dyn AudioSink>),
        // A bit-perfect backend this platform doesn't have.
        _ => return None,
    };
    Some(
        opened
            .map(|sink| {
                let sample_rate = sink.sample_rate();
                let channels = sink.channels();
                shared
                    .equalizer
                    .lock()
                    .update_format(sample_rate, channels as usize);
                AudioOutput {
                    device_name: sink.device_name(),
                    backend_name: sink.backend().to_string(),
                    sink,
                    producer,
                    playout,
                    timeline,
                    sample_rate,
                    channels,
                    fallback: None,
                    stands_in,
                    requested_rate,
                }
            })
            .map_err(|e| {
                log::warn!(
                    "{backend} unavailable ({}), falling back to shared output",
                    e.message
                );
                (backend, e.reason)
            }),
    )
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(super) fn open_bit_perfect(
    _shared: &Arc<AudioShared>,
    _config: &AudioOutputConfig,
    _requested_rate: u32,
) -> Option<Result<AudioOutput, Fallback>> {
    None
}

/// Opens the configured backend. The bit-perfect backends (ASIO, WASAPI
/// exclusive, ALSA hardware) open at `requested_rate` or the closest rate the
/// device takes (44.1 kHz when `None`); shared output runs at the system mix
/// rate. When a bit-perfect backend can't be opened, falls back to shared CPAL output (on the same
/// endpoint where there is one) and records why in `AudioOutput::fallback`.
pub(super) fn build_output(
    shared: &Arc<AudioShared>,
    requested_rate: Option<u32>,
) -> Result<AudioOutput, String> {
    use cpal::traits::{DeviceTrait, StreamTrait};

    let requested_rate = requested_rate.unwrap_or(crate::sink::DEFAULT_BIT_PERFECT_RATE);
    let output_cfg = shared.output_config.read().clone();
    let fallback = match open_bit_perfect(shared, &output_cfg, requested_rate) {
        Some(Ok(output)) => return Ok(output),
        Some(Err(fallback)) => Some(fallback),
        None => None,
    };

    let host = cpal::default_host();
    let ResolvedDevice {
        device,
        name: device_name,
        stands_in,
    } = resolve_cpal_device(&host, output_cfg.shared_device_id())?;
    // Shared output only looked for its own device. A bit-perfect fallback's
    // chosen device may be on another backend's list (an ALSA `hw:` PCM), so
    // ask that backend: one still connected (in use, no usable format) isn't
    // standing in, since its device appearing wouldn't cure it.
    let stands_in = stands_in || (fallback.is_some() && chosen_device_missing(&output_cfg));
    let default_config = device
        .default_output_config()
        .map_err(|e| format!("Failed to get default output config: {e}"))?;
    let mut config = default_config.config();

    // Request a buffer size clamped to the device's supported range to prevent underruns
    config.buffer_size = match default_config.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            cpal::BufferSize::Fixed(4096.clamp(*min, *max))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    };

    let target_sample_rate = config.sample_rate;
    let target_channels = config.channels;

    {
        let mut eq = shared.equalizer.lock();
        eq.update_format(target_sample_rate, target_channels as usize);
    }

    // Buffer capacity based on target device format (approx. 2 seconds of audio)
    let buffer_capacity = target_sample_rate as usize * target_channels as usize * 2;
    let rb = HeapRb::<f32>::new(buffer_capacity);
    let (prod, cons) = rb.split();

    // The decode thread locks the playout to restart it on seek or track
    // change; the audio callback only ever `try_lock`s it.
    let (playout, timeline) = timeline::playout(cons);

    // Scratch sized for the whole ring buffer, far larger than any single
    // callback burst (CPAL may not honour the fixed buffer size).
    let mut renderer = OutputRenderer::new(
        Arc::clone(shared),
        Arc::clone(&playout),
        target_sample_rate,
        target_channels,
        buffer_capacity,
    );

    let stream_error_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let err_flag_cpal = Arc::clone(&stream_error_flag);

    let stream = device
        .build_output_stream(
            config,
            move |output: &mut [f32], _| renderer.render(output),
            move |err| {
                if is_fatal_cpal_error(&err) {
                    log::error!("CPAL stream fatal error: {err}");
                    err_flag_cpal.store(true, Ordering::Relaxed);
                } else {
                    log::warn!("CPAL stream non-fatal glitch: {err}");
                }
            },
            None,
        )
        .map_err(|e| format!("CPAL stream build failed: {e}"))?;

    // Start paused — nothing decoded yet. The caller starts it once a track
    // is actually ready to play. Some ALSA backends (e.g. the "pulse" plugin,
    // used when routing through PulseAudio/WSLg) don't support pausing a
    // stream that hasn't started, so a failure here is expected and harmless
    // — log it instead of surfacing a spurious error to the frontend.
    if let Err(e) = stream.pause() {
        log::warn!(
            "CPAL stream pause at startup failed (harmless if unsupported by this backend): {e}"
        );
    }

    let cpal_sink = crate::sink::CpalSink::new(
        stream,
        target_sample_rate,
        target_channels,
        device_name.clone(),
        stream_error_flag,
    );

    Ok(AudioOutput {
        sink: Box::new(cpal_sink),
        producer: prod,
        playout,
        timeline,
        sample_rate: target_sample_rate,
        channels: target_channels,
        device_name,
        backend_name: AudioBackendKind::Cpal.to_string(),
        fallback,
        stands_in,
        requested_rate,
    })
}

/// Determines whether a CPAL stream error represents a fatal stream breakdown
/// requiring the audio engine to tear down and rebuild the stream.
///
/// Transient conditions like `Xrun` (buffer underrun/overrun) and `RealtimeDenied`
/// (advisory scheduling notice) are recoverable or non-fatal glitches that the host
/// audio backend continues streaming through. Tearing down and rebuilding the stream
/// on such transient hiccups causes audible dropouts, resampler resets, and can trap
/// playback in an underrun/rebuild loop (#1800).
pub(crate) fn is_fatal_cpal_error(err: &cpal::Error) -> bool {
    !matches!(
        err.kind(),
        cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
    )
}

/// Runs `build_output` on a brand-new, short-lived OS thread instead of the
/// caller's own thread. Used only for stream *rebuilds* (device switch /
/// stream error) — see #619: once `decode_thread`'s long-lived OS thread has
/// built and torn down a WASAPI stream for one device, re-querying
/// `default_output_config()` on that same thread for a *different* device can
/// fail with `RPC_E_CHANGED_MODE`. A fresh thread has no such history, so its
/// first COM touch (via cpal's own thread-local guard) starts clean.
/// `cpal::Stream` is `Send + Sync`, so the built `AudioOutput` can safely be
/// handed back to the caller. Bounded by a timeout so a wedged WASAPI call on
/// the scratch thread can't hang `decode_thread` — see the wedge risk
/// documented on `AudioOutput` above.
pub(super) fn build_output_on_fresh_thread(
    shared: &Arc<AudioShared>,
    requested_rate: Option<u32>,
) -> Result<AudioOutput, String> {
    let shared = Arc::clone(shared);

    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("luminous-audio-rebuild".into())
        .spawn(move || {
            let result = build_output(&shared, requested_rate);
            let _ = tx.send(result);
        });

    if let Err(e) = spawned {
        return Err(format!("Failed to spawn audio rebuild thread: {e}"));
    }

    rx.recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or_else(|_| Err("Timed out rebuilding audio output stream".to_string()))
}

pub(super) enum DeviceCheckOutcome {
    Ok,
    BreakDecode,
    /// The output couldn't be rebuilt; park this request (the interrupted
    /// track at its current position) via `park_without_output`.
    OutputLost(PlayRequest, String),
    /// The rebuilt output skips the system volume the old one went through
    /// (see `bypasses_system_volume`): pause on it with this request, so
    /// the jump in level waits for the user to press play.
    PauseOnLouder(PlayRequest),
}

/// Whether moving playback from `old` to `new` drops the system volume out
/// of the path: shared output goes through the OS mixer's volume, the
/// bit-perfect backends don't, so the same signal can come out far louder.
pub(super) fn bypasses_system_volume(old: AudioBackendKind, new: AudioBackendKind) -> bool {
    !old.bypasses_mixer() && new.bypasses_mixer()
}

/// Drives step 1 of one `'decode` iteration: the periodic (~500ms throttled)
/// default-output-device change / stream-error check, rebuilding `output`
/// and reseeking `session.current`/`session.transit.next` onto it when needed.
pub(super) fn check_and_rebuild_output(
    output: &mut Option<AudioOutput>,
    session: &mut DecodeSession,
    shared: &Arc<AudioShared>,
) -> DeviceCheckOutcome {
    let now = std::time::Instant::now();
    let force_rebuild = std::mem::take(&mut session.force_device_rebuild);
    let stream_errored = output
        .as_ref()
        .map(|o| o.sink.is_errored())
        .unwrap_or(false);

    let output_cfg = shared.output_config.read().clone();
    let is_tracking_default = is_tracking_default(&output_cfg);

    let check_due =
        now.duration_since(session.last_device_check) >= std::time::Duration::from_millis(500);

    let (default_changed, new_default_name) =
        if is_tracking_default && (check_due || stream_errored) {
            session.last_device_check = now;
            let current_dev_name = get_default_device_name();
            let old_dev_name = output.as_ref().and_then(|o| o.device_name.clone());
            (current_dev_name != old_dev_name, current_dev_name)
        } else {
            if check_due {
                session.last_device_check = now;
            }
            (false, None)
        };

    #[cfg(not(target_os = "linux"))]
    let _ = &new_default_name;

    // On Linux, PipeWire/PulseAudio reroutes the virtual "default" ALSA stream
    // seamlessly when the default sink changes, so we only need to publish the
    // new device name and notify the app (no stream teardown/glitch).
    #[cfg(target_os = "linux")]
    if default_changed && !force_rebuild && !stream_errored {
        use cpal::traits::HostTrait;
        let is_virtual = cpal::default_host()
            .default_output_device()
            .is_some_and(|d| is_virtual_default_device(&d));
        if is_virtual {
            if let Some(out) = output.as_mut() {
                out.device_name = new_default_name.clone();
                shared.output.write().device_name = new_default_name;
                shared.emit(AudioEvent::PipelineChanged);
                return DeviceCheckOutcome::Ok;
            }
        }
    }

    // Only polled while standing in, so the enumeration costs nothing in the
    // usual case.
    let chosen_returned = check_due
        && output.as_ref().is_some_and(|o| o.stands_in)
        && !chosen_device_missing(&output_cfg);

    if force_rebuild || stream_errored || default_changed || chosen_returned {
        log::info!(
            "Audio output rebuild triggered (forced: {force_rebuild}, errored: {stream_errored}, default_changed: {default_changed}, chosen device returned: {chosen_returned}). Rebuilding audio stream..."
        );

        let cur_pos = match output.as_ref() {
            Some(out) => settled_position(out, session, shared),
            None => shared.position.load(Ordering::Relaxed),
        };
        // Position still belongs to the finished track while a transition
        // is draining, so that's the song to park on a failed rebuild.
        let track_if_lost = match session.transit.transition.as_ref() {
            Some(t) => t.finished.clone(),
            None => session.current.spec.clone(),
        };
        let old_backend = output.as_ref().map(|o| o.sink.backend());
        if let Some(old_out) = output.as_ref() {
            let _ = old_out.sink.pause();
        }
        *output = None;

        match build_output_on_fresh_thread(shared, Some(session.current.src_rate)) {
            Ok(new_out)
                if old_backend
                    .is_some_and(|old| bypasses_system_volume(old, new_out.sink.backend())) =>
            {
                log::info!(
                    "Output moved to {} (no system volume): pausing until playback resumes",
                    new_out.sink.backend()
                );
                new_out.publish(shared);
                *output = Some(new_out);
                shared.emit(AudioEvent::PipelineChanged);
                return DeviceCheckOutcome::PauseOnLouder(PlayRequest {
                    track: track_if_lost,
                    start_nanosec: cur_pos,
                });
            }
            Ok(mut new_out) => {
                new_out.publish(shared);
                session.target_sample_rate = new_out.sample_rate;
                session.target_channels = new_out.channels;

                if !reposition_session(cur_pos, &mut new_out, session, shared) {
                    return DeviceCheckOutcome::BreakDecode;
                }

                if let Err(e) = new_out.sink.play() {
                    shared.emit(AudioEvent::Error {
                        message: format!("Audio sink play failed: {e}"),
                    });
                }
                *output = Some(new_out);
                shared.emit(AudioEvent::PipelineChanged);
            }
            Err(message) => {
                return DeviceCheckOutcome::OutputLost(
                    PlayRequest {
                        track: track_if_lost,
                        start_nanosec: cur_pos,
                    },
                    message,
                );
            }
        }
    }

    DeviceCheckOutcome::Ok
}

/// Parks `req` as a paused track because there is no output to play it on
/// (a device switch or lazy build failed). Afterwards the track sits at
/// `req.start_nanosec` exactly as if the user had paused it, so `Resume`
/// reopens it and retries the output build; a repeated failure parks it
/// again. Emits `Paused` (so the UI, scrobbler and media session update as
/// for any pause) and then `OutputUnavailable`. The caller leaves the decode
/// loop; the player never sees a track error, so nothing is skipped.
pub(super) fn park_without_output(
    shared: &AudioShared,
    paused_req: &mut Option<PlayRequest>,
    req: PlayRequest,
    message: String,
) {
    shared.position.store(req.start_nanosec, Ordering::Relaxed);
    *shared.play_state.lock() = EngineState::Paused;
    *paused_req = Some(req);
    shared.emit(AudioEvent::Paused);
    shared.emit(AudioEvent::OutputUnavailable { message });
}
