//! The decode thread: it takes commands, decodes into the ring buffer and reports events.

use crate::{
    output::{
        build_output_on_fresh_thread, bypasses_system_volume, check_and_rebuild_output,
        park_without_output, AudioOutput, DeviceCheckOutcome,
    },
    resample::Resampler,
    speed,
    track::{decode_track_packet, forward_stream_title, shape_chunk, ActiveTrack, PacketStep},
    transition::{
        advance_transition_and_preload_signal, begin_transition, maybe_start_transition,
        settled_position, TransitionState,
    },
    AudioCommand, AudioEvent, AudioShared, EngineState, PlayRequest, Track,
};
use ringbuf::traits::{Observer, Producer};
use std::sync::{atomic::Ordering, mpsc, Arc};

/// Mutable state that lives for the duration of one track's inner `'decode`
/// loop iteration in [`decode_thread`]. Kept separate from `output:
/// Option<AudioOutput>` because the output stream is reassigned wholesale on
/// device rebuild while these fields mutate in place — bundling both would
/// force simultaneous partial-borrows of one struct across the extracted
/// helpers below.
pub(super) struct DecodeSession {
    /// The handover to the next track, from preload to the end of its overlap.
    pub(super) transit: TransitionState,
    pub(super) current: ActiveTrack,
    /// Samples pushed to the ring buffer since it was last restarted: the
    /// stream clock (see [`timeline`]) of the next sample pushed.
    pub(super) pushed_samples: u64,
    /// Playback speed stage (#2142). `pushed_samples` counts what goes into
    /// it (timeline samples), not what comes out.
    pub(super) speed: speed::SpeedStage,
    pub(super) target_sample_rate: u32,
    pub(super) target_channels: u16,
    pub(super) last_device_check: std::time::Instant,
    pub(super) force_device_rebuild: bool,
}

pub(super) enum CmdOutcome {
    Continue,
    BreakDecode,
    RequeuePlay(PlayRequest),
    /// Fading out before a pause or stop: see [`Halt`].
    Halt(Halt),
}

/// A pause or stop whose fade-out is still being rendered. Until it is carried out the decode
/// loop keeps the ring fed and takes no further commands.
pub(super) struct Halt {
    /// Where to resume from; `None` for a stop.
    resume: Option<PlayRequest>,
    /// Give up waiting here, in case the output has stopped asking for audio.
    deadline: std::time::Instant,
}

impl Halt {
    /// The fade has been rendered, something else took the gain over, or time is up.
    pub(super) fn is_due(&self, shared: &AudioShared) -> bool {
        !shared.fade_gain.is_ramping() || std::time::Instant::now() >= self.deadline
    }

    pub(super) fn carry_out(
        self,
        out: &AudioOutput,
        shared: &AudioShared,
        paused_req: &mut Option<PlayRequest>,
    ) {
        let _ = out.sink.pause();
        shared.fade_gain.set(1.0);
        match self.resume {
            Some(resume) => {
                *shared.play_state.lock() = EngineState::Paused;
                shared.emit(AudioEvent::Paused);
                *paused_req = Some(resume);
            }
            None => {
                *shared.play_state.lock() = EngineState::Stopped;
                shared.emit(AudioEvent::Stopped);
            }
        }
    }
}

/// Extra time a fade is given to be rendered before the halt goes ahead anyway.
const FADE_GRACE: std::time::Duration = std::time::Duration::from_millis(200);

/// Pauses or stops now, or once a `fade_ms` fade-out has played.
fn halt_after_fade(
    resume: Option<PlayRequest>,
    fade_ms: u32,
    out: &AudioOutput,
    shared: &AudioShared,
    paused_req: &mut Option<PlayRequest>,
) -> CmdOutcome {
    let fade = std::time::Duration::from_millis(u64::from(fade_ms));
    let halt = Halt {
        resume,
        deadline: std::time::Instant::now() + fade + FADE_GRACE,
    };
    if fade_ms == 0 {
        // Straight to the sink, so an instant pause stays bit-identical up to that point.
        halt.carry_out(out, shared, paused_req);
        return CmdOutcome::BreakDecode;
    }
    shared.fade_gain.ramp_to(0.0, u64::from(fade_ms));
    CmdOutcome::Halt(halt)
}

pub(super) enum EofOutcome {
    NotEof,
    ContinueDecode,
    BreakDecode,
}

pub(super) enum DecodeStepOutcome {
    Decoded,
    ContinueDecode,
    BreakDecode,
}

pub(super) fn decode_thread(cmd_rx: mpsc::Receiver<AudioCommand>, shared: Arc<AudioShared>) {
    // The persistent output stream/ring buffer — built lazily on the first
    // track this thread ever plays, then kept alive for every subsequent
    // track, pause, and resume. See `AudioOutput` above.
    let mut output: Option<AudioOutput> = None;

    let mut current_req = None;
    let mut paused_req: Option<PlayRequest> = None;

    'main: loop {
        let (mut req, mut resume_fade_ms) = match current_req.take() {
            Some(r) => (r, 0u32),
            None => {
                match cmd_rx.recv() {
                    Ok(AudioCommand::Play(r)) => {
                        paused_req = None;
                        (r, 0u32)
                    }
                    Ok(AudioCommand::Cue(r)) => {
                        cue_paused(output.as_mut(), &shared, &mut paused_req, r);
                        continue;
                    }
                    Ok(AudioCommand::Resume(fade_ms)) => {
                        if let Some(r) = paused_req.take() {
                            let cur_pos = shared.position.load(Ordering::Relaxed);
                            (
                                PlayRequest {
                                    track: r.track,
                                    start_nanosec: cur_pos,
                                },
                                fade_ms,
                            )
                        } else {
                            continue;
                        }
                    }
                    Ok(AudioCommand::Stop(_)) => {
                        if let Some(out) = output.as_ref() {
                            let _ = out.sink.pause();
                        }
                        paused_req = None;
                        shared.position.store(0, Ordering::Relaxed);
                        {
                            let mut s = shared.play_state.lock();
                            *s = EngineState::Stopped;
                        }
                        shared.emit(AudioEvent::Stopped);
                        continue;
                    }
                    Ok(AudioCommand::RebuildOutput) => {
                        let requested_rate = output.as_ref().map(|o| o.requested_rate);
                        if let Some(old_out) = output.take() {
                            let _ = old_out.sink.pause();
                        }
                        match build_output_on_fresh_thread(&shared, requested_rate) {
                            Ok(new_out) => {
                                new_out.publish(&shared);
                                output = Some(new_out);
                                shared.emit(AudioEvent::PipelineChanged);
                            }
                            Err(e) => {
                                log::warn!("Rebuilding output stream failed: {e}");
                            }
                        }
                        continue;
                    }
                    // A seek on a cued (restored at startup, never resumed)
                    // track only moves the start point — `Resume` above
                    // opens the track from `shared.position`. Seeking a live
                    // track is a no-op (#2002).
                    Ok(AudioCommand::SeekTo(target_ns)) if paused_req.is_some() => {
                        if paused_req.as_ref().is_some_and(|r| r.track.live) {
                            continue;
                        }
                        match output.as_mut() {
                            Some(out) => out.restart(&shared, target_ns),
                            None => shared.position.store(target_ns, Ordering::Relaxed),
                        }
                        continue;
                    }
                    Ok(AudioCommand::SyncHardwareVolume) => {
                        if let Some(out) = output.as_ref() {
                            out.sink.set_hardware_volume(shared.current_volume());
                        }
                        continue;
                    }
                    // Nothing is playing, so there is no ring buffer to
                    // restart: the next track starts at this speed.
                    Ok(AudioCommand::SetSpeed(speed)) => {
                        shared.speed.store(speed.to_bits(), Ordering::Relaxed);
                        continue;
                    }
                    Ok(_) => continue, // Ignore other commands when stopped
                    Err(_) => break,   // Channel disconnected
                }
            }
        };

        // Coalesce a burst of rapid Play requests (e.g. mashing "skip") into
        // just the last one, so a burst of clicks decodes/discards at most
        // one superseded track instead of several in a row.
        loop {
            match cmd_rx.try_recv() {
                Ok(AudioCommand::Play(newer)) => {
                    req = newer;
                    resume_fade_ms = 0;
                }
                Ok(AudioCommand::Stop(_)) => {
                    if let Some(out) = output.as_ref() {
                        let _ = out.sink.pause();
                    }
                    paused_req = None;
                    shared.position.store(0, Ordering::Relaxed);
                    {
                        let mut s = shared.play_state.lock();
                        *s = EngineState::Stopped;
                    }
                    shared.emit(AudioEvent::Stopped);
                    continue 'main;
                }
                Ok(AudioCommand::SyncHardwareVolume) => {
                    if let Some(out) = output.as_ref() {
                        out.sink.set_hardware_volume(shared.current_volume());
                    }
                }
                Ok(AudioCommand::SetSpeed(speed)) => {
                    shared.speed.store(speed.to_bits(), Ordering::Relaxed);
                }
                // Pause/Resume/SeekTo/Preload target a track that hasn't
                // started playing yet at this point — nothing to apply.
                Ok(_) => {}
                Err(_) => break,
            }
        }

        // Ensure a live persistent output stream exists (built lazily on the
        // first track this thread ever plays; reused for every track after,
        // unless its stream errored while idle or a bit-perfect one must
        // reopen at this track's rate — see `AudioOutput::reopen_rate_for`).
        // Built on a fresh thread — `output` can already be `None` here after
        // a mid-session device-change rebuild (see `check_and_rebuild_output`),
        // and re-touching COM on `decode_thread`'s own long-lived OS thread a
        // second time risks the same RPC_E_CHANGED_MODE wedge #624 fixed.
        let current = match start_on_output(&mut output, &shared, req.track, req.start_nanosec) {
            Ok(Readied {
                track,
                lost_system_volume: false,
            }) => track,
            // Same guard as `DeviceCheckOutcome::PauseOnLouder`: the level
            // jump waits for the user to press play again.
            Ok(Readied {
                track,
                lost_system_volume: true,
            }) => {
                log::info!(
                    "Output reopened without system volume: cueing paused until playback resumes"
                );
                let req = PlayRequest {
                    track: track.spec,
                    start_nanosec: req.start_nanosec,
                };
                cue_paused(output.as_mut(), &shared, &mut paused_req, req);
                continue;
            }
            Err(StartFailure::Track(message)) => {
                shared.emit(AudioEvent::Error { message });
                continue;
            }
            Err(StartFailure::NoOutput(track, message)) => {
                let req = PlayRequest {
                    track,
                    start_nanosec: req.start_nanosec,
                };
                park_without_output(&shared, &mut paused_req, req, message);
                continue;
            }
        };
        let out = output.as_mut().unwrap();
        let target_sample_rate = out.sample_rate;
        let target_channels = out.channels;
        let track_id = current.spec.id;

        // Clear whatever was left in the buffer from the previous track and
        // start counting from this track's start offset.
        out.restart(&shared, current.start_ns);
        shared.transition_armed.store(false, Ordering::Relaxed);
        shared.visualizer.restart_scope();

        if resume_fade_ms > 0 {
            shared.ramp_fade_gain(0.0, 1.0, resume_fade_ms);
        } else {
            shared.reset_fade_gain();
        }

        if let Err(e) = out.sink.play() {
            shared.emit(AudioEvent::Error {
                message: format!("Audio stream play failed: {e}"),
            });
            continue;
        }

        {
            let mut s = shared.play_state.lock();
            *s = EngineState::Playing;
        }
        *shared.input_info.write() = Some(current.input_info.clone());
        shared.emit(AudioEvent::Playing { track_id });

        let mut session = DecodeSession {
            current,
            transit: TransitionState::default(),
            pushed_samples: 0,
            speed: speed::SpeedStage::new(f32::from_bits(shared.speed.load(Ordering::Relaxed))),
            target_sample_rate,
            target_channels,
            last_device_check: std::time::Instant::now(),
            force_device_rebuild: false,
        };

        let mut halting: Option<Halt> = None;
        'decode: loop {
            if let Some(halt) = halting.take() {
                let out = output.as_mut().expect("a halting track has an output");
                if halt.is_due(&shared) {
                    halt.carry_out(out, &shared, &mut paused_req);
                    break 'decode;
                }
                halting = Some(halt);
                // Keep the ring fed, but leave the end of the track for after the halt.
                let fed = !session.current.eof
                    && matches!(
                        decode_one_packet(out, &mut session, &shared),
                        DecodeStepOutcome::Decoded
                    );
                if !fed {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                continue 'decode;
            }

            match check_and_rebuild_output(&mut output, &mut session, &shared) {
                DeviceCheckOutcome::Ok => {}
                DeviceCheckOutcome::BreakDecode => break 'decode,
                DeviceCheckOutcome::OutputLost(lost_req, message) => {
                    park_without_output(&shared, &mut paused_req, lost_req, message);
                    break 'decode;
                }
                DeviceCheckOutcome::PauseOnLouder(req) => {
                    shared.position.store(req.start_nanosec, Ordering::Relaxed);
                    *shared.play_state.lock() = EngineState::Paused;
                    paused_req = Some(req);
                    shared.emit(AudioEvent::Paused);
                    break 'decode;
                }
            }

            let out = output.as_mut().unwrap();

            match handle_decode_command(
                cmd_rx.try_recv(),
                out,
                &mut session,
                &shared,
                &mut paused_req,
            ) {
                CmdOutcome::Continue => {}
                CmdOutcome::BreakDecode => break 'decode,
                CmdOutcome::RequeuePlay(new_req) => {
                    current_req = Some(new_req);
                    break 'decode;
                }
                CmdOutcome::Halt(halt) => {
                    halting = Some(halt);
                    continue 'decode;
                }
            }

            advance_transition_and_preload_signal(out, &mut session, &shared);
            forward_stream_title(&session.current, &shared);

            maybe_start_transition(&mut session, &shared, &mut out.timeline);

            match handle_eof(out, &mut session, &shared) {
                EofOutcome::NotEof => {}
                EofOutcome::ContinueDecode => continue 'decode,
                EofOutcome::BreakDecode => break 'decode,
            }

            match decode_one_packet(out, &mut session, &shared) {
                DecodeStepOutcome::Decoded => {}
                DecodeStepOutcome::ContinueDecode => continue 'decode,
                DecodeStepOutcome::BreakDecode => break 'decode,
            }
        }
    }
}

/// Why a track couldn't be readied to play.
pub(super) enum StartFailure {
    /// The track itself couldn't be opened.
    Track(String),
    /// No output could be built for it; carries the track back so it can be
    /// parked and retried on Resume.
    NoOutput(Track, String),
}

/// A track readied by [`start_on_output`].
pub(super) struct Readied {
    /// Decoding for the format the output actually runs at.
    pub(super) track: ActiveTrack,
    /// The output was reopened onto a backend that skips the system volume
    /// the old one went through (see `bypasses_system_volume`), so starting
    /// playback could jump in level: cue the track paused instead of playing.
    pub(super) lost_system_volume: bool,
}

/// Opens `track` at `start_nanosec` and readies a live output to play it:
/// builds one if there is none, and reopens the existing one when
/// [`AudioOutput::reopen_rate_for`] says it can't be reused (its stream
/// errored, or it is bit-perfect at another rate). Only called where playback
/// starts afresh, so nothing queued in the ring buffer is lost.
pub(super) fn start_on_output(
    output: &mut Option<AudioOutput>,
    shared: &Arc<AudioShared>,
    track: Track,
    start_nanosec: u64,
) -> Result<Readied, StartFailure> {
    // The output format isn't settled until the track's rate is known, so
    // open for the current one and retarget below.
    let (rate, channels) = output
        .as_ref()
        .map_or((crate::sink::DEFAULT_BIT_PERFECT_RATE, 2), |o| {
            (o.sample_rate, o.channels)
        });
    let mut active = ActiveTrack::open(
        &shared.open_source,
        track,
        start_nanosec,
        rate,
        channels as usize,
    )
    .map_err(StartFailure::Track)?;

    let reopen_at = match output.as_ref() {
        None => Some(active.src_rate),
        Some(out) => out.reopen_rate_for(active.src_rate),
    };
    let mut lost_system_volume = false;
    if let Some(rate) = reopen_at {
        let old_backend = output.as_ref().map(|o| o.sink.backend());
        if let Some(old_out) = output.take() {
            if old_out.sink.is_errored() {
                log::warn!("Output stream errored while idle: rebuilding it before playing");
            } else {
                log::info!("Reopening the output at {rate} Hz for the next track");
            }
            let _ = old_out.sink.pause();
        }
        let new_out = build_output_on_fresh_thread(shared, Some(rate))
            .map_err(|message| StartFailure::NoOutput(active.spec.clone(), message))?;
        lost_system_volume =
            old_backend.is_some_and(|old| bypasses_system_volume(old, new_out.sink.backend()));
        new_out.publish(shared);
        *output = Some(new_out);
        if old_backend.is_some() {
            shared.emit(AudioEvent::PipelineChanged);
        }
    }
    let out = output.as_ref().expect("output was just built");
    active.retarget(out.sample_rate, out.channels);
    Ok(Readied {
        track: active,
        lost_system_volume,
    })
}

/// Parks `req` without playing it: the engine is `Paused` at its start, so
/// Resume starts it from there. An output, if there already is one, is
/// emptied and paused.
pub(super) fn cue_paused(
    out: Option<&mut AudioOutput>,
    shared: &AudioShared,
    paused_req: &mut Option<PlayRequest>,
    req: PlayRequest,
) {
    match out {
        Some(out) => {
            let _ = out.sink.pause();
            out.restart(shared, req.start_nanosec);
        }
        None => shared.position.store(req.start_nanosec, Ordering::Relaxed),
    }
    *shared.play_state.lock() = EngineState::Paused;
    *paused_req = Some(req);
    shared.emit(AudioEvent::Paused);
}

/// Opens the queued next track for a handover from the current one, or
/// `None` when there can be none: it failed to open, or it needs the output
/// at another rate (see `rate_switch`). Either way the current track then
/// drains, the engine reports `TrackFinished`, and the player's `Play` opens
/// the next track (at its own rate).
pub(super) fn open_preload(
    out: &AudioOutput,
    session: &DecodeSession,
    shared: &AudioShared,
    preq: PlayRequest,
) -> Option<ActiveTrack> {
    match ActiveTrack::open(
        &shared.open_source,
        preq.track,
        preq.start_nanosec,
        session.target_sample_rate,
        session.target_channels as usize,
    ) {
        Ok(t) if out.rate_switch_for(t.src_rate).is_some() => {
            log::debug!("Next track is at {} Hz: no seamless handover", t.src_rate);
            None
        }
        Ok(t) => {
            log::debug!("Preloaded next track {}", t.spec.id);
            Some(t)
        }
        Err(e) => {
            log::warn!("Preloading the next track failed: {e}");
            None
        }
    }
}

/// Drives step 2 of one `'decode` iteration: handle exactly one
/// `AudioCommand` variant received via `try_recv()` (or none pending).
pub(super) fn handle_decode_command(
    cmd: Result<AudioCommand, mpsc::TryRecvError>,
    out: &mut AudioOutput,
    session: &mut DecodeSession,
    shared: &Arc<AudioShared>,
    paused_req: &mut Option<PlayRequest>,
) -> CmdOutcome {
    // Read before the command looks at `session`, which this may move on.
    let position_ns = match cmd {
        Ok(_) => settled_position(out, session, shared),
        Err(_) => 0,
    };
    match cmd {
        Ok(AudioCommand::Pause(dur_ms)) => {
            let resume = PlayRequest {
                track: match session.transit.transition.as_ref() {
                    Some(t) => t.finished.clone(),
                    None => session.current.spec.clone(),
                },
                start_nanosec: position_ns,
            };
            halt_after_fade(Some(resume), dur_ms, out, shared, paused_req)
        }
        Ok(AudioCommand::Stop(dur_ms)) => halt_after_fade(None, dur_ms, out, shared, paused_req),
        Ok(AudioCommand::Play(new_req)) => {
            shared.emit(AudioEvent::Stopped);
            CmdOutcome::RequeuePlay(new_req)
        }
        Ok(AudioCommand::SeekTo(target_ns)) => {
            if session.current.spec.live && session.transit.transition.is_none() {
                return CmdOutcome::Continue;
            }
            log::debug!("SeekTo command received. target_ns: {target_ns}");
            if reposition_session(target_ns, out, session, shared) {
                CmdOutcome::Continue
            } else {
                CmdOutcome::BreakDecode
            }
        }
        // Already at this speed (a preset that is already selected): nothing to
        // restart, so no audible hiccup.
        Ok(AudioCommand::SetSpeed(speed))
            if speed == f32::from_bits(shared.speed.load(Ordering::Relaxed)) =>
        {
            CmdOutcome::Continue
        }
        Ok(AudioCommand::SetSpeed(speed)) => {
            // The ring buffer holds audio decoded at the old speed, so
            // restart it at the audible position, then publish the new
            // speed for the output callback (#2142). For a live stream
            // we cannot seek back, so only update the speed stage.
            let keeps_place = session.current.spec.live && session.transit.transition.is_none();
            let outcome = if keeps_place || reposition_session(position_ns, out, session, shared) {
                CmdOutcome::Continue
            } else {
                CmdOutcome::BreakDecode
            };
            session.speed.set_speed(speed);
            shared.speed.store(speed.to_bits(), Ordering::Relaxed);
            outcome
        }
        Ok(AudioCommand::PreloadNext(preq)) => {
            if session.current.spec.live {
                return CmdOutcome::Continue;
            }
            session.transit.next = open_preload(out, session, shared, preq);
            session.transit.plan = None;
            shared.publish_armed_transition(false);
            CmdOutcome::Continue
        }
        Ok(AudioCommand::PreloadNextTransition(mut preq, plan, gain)) => {
            if session.current.spec.live {
                return CmdOutcome::Continue;
            }
            // The cue is a point in the incoming track, on top of its own beginning.
            preq.start_nanosec = preq
                .start_nanosec
                .saturating_add(plan.incoming_cue_ms as u64 * 1_000_000);
            session.transit.next = open_preload(out, session, shared, preq);
            session.transit.plan = session.transit.next.is_some().then_some(plan);
            session.transit.crossfade_incoming_gain = gain;
            shared.publish_armed_transition(session.transit.plan.is_some());
            CmdOutcome::Continue
        }
        Ok(AudioCommand::ClearPreload) => {
            if session.transit.transition.is_none() {
                session.transit.next = None;
                session.transit.plan = None;
                session.current.about_to_finish_sent = false;
                shared.publish_armed_transition(false);
            }
            CmdOutcome::Continue
        }
        Err(mpsc::TryRecvError::Empty) => CmdOutcome::Continue,
        Err(mpsc::TryRecvError::Disconnected) => CmdOutcome::BreakDecode,
        Ok(AudioCommand::Resume(_)) => CmdOutcome::Continue, // already playing
        Ok(AudioCommand::Cue(_)) => CmdOutcome::Continue,    // already playing
        Ok(AudioCommand::RebuildOutput) => {
            session.force_device_rebuild = true;
            CmdOutcome::Continue
        }
        Ok(AudioCommand::SyncHardwareVolume) => {
            out.sink.set_hardware_volume(shared.current_volume());
            CmdOutcome::Continue
        }
    }
}

/// Move the live session to `target_ns` on the current track: reopen or seek
/// the decoder, drop whatever belongs to the old position and restart `out`.
/// Shared by seeking and by rebuilding the output, so neither can leave state
/// the other clears. `false` when the track couldn't be reopened.
pub(super) fn reposition_session(
    target_ns: u64,
    out: &mut AudioOutput,
    session: &mut DecodeSession,
    shared: &AudioShared,
) -> bool {
    // This cuts any crossfade tail still being mixed in, and any tempo match with it.
    session.transit.outgoing = None;
    session.transit.glide = None;
    shared.visualizer.restart_scope();
    if let Some(t) = session.transit.transition.take() {
        // Mid-handover: the audible position is still in the finished track
        // but its decoder is gone — reopen it fresh at the target. The
        // preload is dropped so AboutToFinish re-arms naturally.
        session.transit.next = None;
        shared.publish_armed_transition(false);
        match ActiveTrack::open(
            &shared.open_source,
            t.finished,
            target_ns,
            session.target_sample_rate,
            session.target_channels as usize,
        ) {
            Ok(t) => session.current = t,
            Err(message) => {
                shared.emit(AudioEvent::Error { message });
                return false;
            }
        }
    } else if !session.current.spec.live {
        let target_time = symphonia::core::units::Time::from_nanos(target_ns as i64);
        let seek_res = session.current.format.seek(
            symphonia::core::formats::SeekMode::Accurate,
            symphonia::core::formats::SeekTo::Time {
                time: target_time,
                track_id: Some(session.current.stream_track_id),
            },
        );
        match seek_res {
            Ok(seeked_to) => {
                session.current.decoder.reset();
                log::info!("Seek successful: {seeked_to:?}");
            }
            Err(e) => {
                log::error!("Seek failed: {e:?}");
            }
        }
    }
    session.current.decoded_pos_ns = target_ns;
    session.current.eof = false;
    for track in std::iter::once(&mut session.current).chain(session.transit.next.as_mut()) {
        track.resampler = Resampler::new(
            track.src_rate,
            session.target_sample_rate,
            session.target_channels as usize,
        );
    }

    out.restart(shared, target_ns);
    session.pushed_samples = 0;
    // Whatever the speed stage buffered belongs to the old position.
    session.speed.reset();
    true
}

/// Drives step 5 of one `'decode` iteration: end-of-track handling — wait
/// out an in-progress transition, start a new one when a preloaded `next`
/// track is ready, or drain the buffer then emit `TrackFinished`.
pub(super) fn handle_eof(
    out: &mut AudioOutput,
    session: &mut DecodeSession,
    shared: &AudioShared,
) -> EofOutcome {
    if !session.current.eof {
        return EofOutcome::NotEof;
    }
    // The incoming track ended inside its own crossfade window (its tagged
    // length overstated it) — nothing left to mix the tail into.
    session.transit.outgoing = None;

    // A tempo match still gliding when the track ends: let out what it holds.
    if let Some(mut glide) = session.transit.glide.take() {
        let held = glide.flush();
        let n = held.len() as u64;
        let held = session.speed.process(
            held,
            session.target_sample_rate,
            session.target_channels as usize,
        );
        push_to_ring(out, &held);
        // These samples belong to input already counted when it went in.
        session.pushed_samples += n;
        out.timeline.adjust(session.pushed_samples, -(n as i64));
    }

    // Whatever the speed stage still holds belongs to this track: play it
    // out before a handover or the drain, then start the next track clean.
    let tail = session.speed.flush();
    if !tail.is_empty() {
        push_to_ring(out, &tail);
    }

    if session.transit.transition.is_some() {
        // Waiting for the boundary to be consumed before the next (already
        // fully decoded) track can take over.
        std::thread::sleep(std::time::Duration::from_millis(10));
        return EofOutcome::ContinueDecode;
    }
    if let Some(n) = session.transit.next.take() {
        // Gapless handover: continue decoding the preloaded track into the
        // same ring buffer — no drain, no pause. Also the fallback when a
        // crossfade never started (the track ended before its tagged length).
        session.transit.plan = None;
        let finished = std::mem::replace(&mut session.current, n).spec;
        begin_transition(session, &mut out.timeline, finished);
        return EofOutcome::ContinueDecode;
    }

    // No preloaded next — classic drain-then-finish path.
    let is_empty = out.producer.occupied_len() == 0;
    if is_empty {
        shared.emit(AudioEvent::TrackFinished {
            track_id: session.current.spec.id,
        });
        let _ = out.sink.pause();
        {
            let mut s = shared.play_state.lock();
            *s = EngineState::Stopped;
        }
        EofOutcome::BreakDecode
    } else {
        // Buffer still has remaining audio, wait for it to be played
        std::thread::sleep(std::time::Duration::from_millis(20));
        EofOutcome::ContinueDecode
    }
}

/// Drives steps 6+7 of one `'decode` iteration: the ring-buffer-full rate
/// limit, then decoding one packet (CUE end-boundary truncation, channel
/// conversion, resampling, and pushing into the ring buffer).
pub(super) fn decode_one_packet(
    out: &mut AudioOutput,
    session: &mut DecodeSession,
    shared: &AudioShared,
) -> DecodeStepOutcome {
    // Rate limit: if the buffer is full (more than 1.5 seconds of audio), sleep
    let is_full = out.producer.occupied_len()
        > (session.target_sample_rate as usize * session.target_channels as usize * 3 / 2);

    if is_full {
        std::thread::sleep(std::time::Duration::from_millis(20));
        return DecodeStepOutcome::ContinueDecode;
    }

    let channels = session.target_channels as usize;
    let step = decode_track_packet(&mut session.current, channels);
    if session.current.input_changed && session.transit.transition.is_none() {
        session.current.input_changed = false;
        *shared.input_info.write() = Some(session.current.input_info.clone());
        shared.emit(AudioEvent::PipelineChanged);
    }
    let resampled = match step {
        PacketStep::Samples(samples) => samples,
        PacketStep::Skip => return DecodeStepOutcome::ContinueDecode,
        PacketStep::DecoderFailed => return DecodeStepOutcome::BreakDecode,
        PacketStep::ReadFailed(message) => {
            shared.emit(AudioEvent::Error { message });
            return DecodeStepOutcome::BreakDecode;
        }
    };

    let shaped = shape_chunk(session, &mut out.timeline, resampled);
    push_to_ring(out, &shaped);
    DecodeStepOutcome::Decoded
}

/// Push `samples` into the ring buffer, waiting for the output to make room.
pub(super) fn push_to_ring(out: &mut AudioOutput, samples: &[f32]) {
    let mut pushed = 0;
    while pushed < samples.len() {
        let written = out.producer.push_slice(&samples[pushed..]);
        if written == 0 {
            // Ring buffer is full, sleep a bit and try again
            std::thread::sleep(std::time::Duration::from_millis(5));
        } else {
            pushed += written;
        }
    }
}
