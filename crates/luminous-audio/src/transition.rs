//! Handing over from one track to the next: gapless, crossfade and planned transitions.

use crate::{
    decode::DecodeSession,
    output::AudioOutput,
    samples_for_ns, speed,
    timeline::TimelineWriter,
    track::{decode_track_packet, ActiveTrack, PacketStep},
    transition_filter,
    transition_plan::TransitionPlan,
    AudioEvent, AudioShared, Track, PRELOAD_LEAD_NS,
};
use std::sync::atomic::Ordering;

/// A gapless handover in progress: the finished track's tail is still
/// draining from the ring buffer while the next track is being decoded
/// behind it.
pub(super) struct PendingTransition {
    /// [`TimelineWriter::has_started`] ticket for the next track's first sample.
    pub(super) ticket: u64,
    pub(super) finished: Track,
}

/// The outgoing track of an auto-crossfade (#1238). Once the crossfade
/// starts, the incoming track becomes `DecodeSession::current` and this
/// track's remaining audio is mixed into it on the decode thread — the
/// output callback only ever sees the already-mixed stream.
pub(super) struct CrossfadeTail {
    pub(super) track: ActiveTrack,
    /// Overlap length in interleaved output samples.
    pub(super) total: usize,
    /// Interleaved samples of the overlap already mixed.
    pub(super) mixed: usize,
    /// Pre-scale for the tail: its own loudness gain over the incoming
    /// track's. The output callback applies the incoming track's gain to the
    /// mixed stream, so this keeps the tail at its own normalized level.
    pub(super) gain: f32,
    /// Decoded tail samples not yet consumed by a mix (packets from the two
    /// tracks don't line up).
    pub(super) fifo: Vec<f32>,
    /// Filter sweep / bass handover shaping the overlap; `None` for a plain fade.
    pub(super) filters: Option<transition_filter::TransitionFilters>,
}

/// Equal-power crossfade gains `(outgoing, incoming)` at progress `p` in
/// `0.0..=1.0`: `cos(p·π/2)` and `sin(p·π/2)`, whose powers always sum to 1
/// so the overlap keeps a constant perceived loudness.
pub(super) fn equal_power_gains(p: f32) -> (f32, f32) {
    let angle = p.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// Mix the outgoing tail `a` into the incoming samples `b` in place, for the
/// part of `b` that falls inside the overlap. `mixed_before` is how many
/// interleaved samples of the `total`-sample overlap were mixed by earlier
/// calls. Missing `a` samples (a tail shorter than its tagged length) count
/// as silence. `a_gain` pre-scales `a` (see `CrossfadeTail::gain`). Returns
/// how many samples of `b` were inside the overlap.
pub(super) fn mix_crossfade(
    b: &mut [f32],
    a: &[f32],
    a_gain: f32,
    mixed_before: usize,
    total: usize,
    channels: usize,
) -> usize {
    let n = b.len().min(total.saturating_sub(mixed_before));
    let total_frames = (total / channels.max(1)).max(1) as f32;
    for (i, sample) in b[..n].iter_mut().enumerate() {
        let frame = (mixed_before + i) / channels.max(1);
        let (ga, gb) = equal_power_gains(frame as f32 / total_frames);
        let a_val = a.get(i).copied().unwrap_or(0.0) * a_gain;
        *sample = a_val * ga + *sample * gb;
    }
    n
}

/// Overlap length (interleaved output samples) for a crossfade of `secs`
/// between an outgoing track with `outgoing_remaining_ns` left to decode and
/// an incoming track of `incoming_len_ns`. Returns 0 — a plain gapless
/// handover — when the crossfade is off, the outgoing end is unknown, or the
/// incoming track is shorter than twice the window (it would be fading out
/// before it had finished fading in). A late start shortens the overlap to
/// whatever of the outgoing track is left rather than cutting its tail.
pub(super) fn crossfade_overlap_samples(
    secs: f32,
    outgoing_remaining_ns: Option<u64>,
    incoming_len_ns: Option<u64>,
    rate: u32,
    channels: u16,
) -> usize {
    if secs.is_nan() || secs <= 0.0 {
        return 0;
    }
    let window_ns = (secs as f64 * 1_000_000_000.0) as u64;
    let Some(remaining) = outgoing_remaining_ns else {
        return 0;
    };
    if incoming_len_ns.is_some_and(|len| len < window_ns.saturating_mul(2)) {
        return 0;
    }
    let ns = window_ns.min(remaining);
    // Whole frames only, so the gain curve stays aligned across channels.
    let frames = samples_for_ns(ns, rate, 1);
    (frames * channels as u64) as usize
}

// ---------------------------------------------------------------------------
// Decode thread — runs on a plain OS thread to avoid Send constraints
// ---------------------------------------------------------------------------

/// Drives steps 3+4 of one `'decode` iteration: complete a pending gapless
/// handover once its boundary has been played, then fire the one-shot
/// `AboutToFinish` signal if the preload window has been entered. Neither
/// original block branches the loop's control flow, so both stay combined
/// here as plain side-effecting steps.
pub(super) fn advance_transition_and_preload_signal(
    out: &AudioOutput,
    session: &mut DecodeSession,
    shared: &AudioShared,
) {
    complete_heard_transition(out, session, shared);

    // "About to finish" signal: fires once per track when the audible
    // position enters the preload window before the end boundary.
    // Suppressed while a handover is draining (the position still belongs
    // to the previous track then).
    if !session.current.about_to_finish_sent && session.transit.transition.is_none() {
        if let Some(about_end) = session.current.about_end_ns {
            let pos = shared.position.load(Ordering::Relaxed);
            if pos + PRELOAD_LEAD_NS >= about_end {
                session.current.about_to_finish_sent = true;
                shared.emit(AudioEvent::AboutToFinish {
                    track_id: session.current.spec.id,
                });
            }
        }
    }
}

/// Complete a pending gapless handover once playback has reached the new
/// track's first sample; the position is already on its timeline by then.
pub(super) fn complete_heard_transition(
    out: &AudioOutput,
    session: &mut DecodeSession,
    shared: &AudioShared,
) {
    let Some(t) = session.transit.transition.as_ref() else {
        return;
    };
    if !out.timeline.has_started(t.ticket) {
        return;
    }
    let finished_track_id = t.finished.id;
    session.transit.transition = None;
    *shared.input_info.write() = Some(session.current.input_info.clone());
    session.current.input_changed = false;
    // A new track is a new programme for the vectorscope's peak hold and
    // loudness history, gapless or not.
    shared.visualizer.restart_scope();
    shared.emit(AudioEvent::TrackTransitioned {
        finished_track_id,
        track_id: session.current.spec.id,
    });
}

/// The playback position, after completing any handover it has already
/// crossed. Without that, a command could pair the new track's position with
/// the finished track. The callback is held off so the two can't drift apart
/// in between.
pub(super) fn settled_position(
    out: &AudioOutput,
    session: &mut DecodeSession,
    shared: &AudioShared,
) -> u64 {
    // Only during a handover: the callback plays silence while it can't lock.
    let _callback_held_off = session
        .transit
        .transition
        .is_some()
        .then(|| out.playout.lock());
    complete_heard_transition(out, session, shared);
    shared.position.load(Ordering::Relaxed)
}

/// Record that `finished` gives way to `session.current` at the next sample
/// pushed.
pub(super) fn begin_transition(
    session: &mut DecodeSession,
    timeline: &mut TimelineWriter,
    finished: Track,
) {
    let position = samples_for_ns(
        session.current.start_ns,
        session.target_sample_rate,
        session.target_channels,
    );
    let ticket = timeline.start_track(session.pushed_samples, position);
    session.transit.transition = Some(PendingTransition { ticket, finished });
}

/// Everything about the next track: what is preloaded, how it will be joined on, and the
/// handover while it runs.
pub(super) struct TransitionState {
    /// The transition requested for the handover into `next`; `None` for a plain gapless
    /// handover.
    pub(super) plan: Option<TransitionPlan>,
    pub(super) next: Option<ActiveTrack>,
    pub(super) transition: Option<PendingTransition>,
    /// The outgoing track while an auto-crossfade overlap is being mixed.
    pub(super) outgoing: Option<CrossfadeTail>,
    /// Tempo match of the incoming track while a transition is playing out and gliding back.
    pub(super) glide: Option<speed::RateGlide>,
    /// Loudness gain of the preloaded crossfade track, applied from the
    /// overlap's first sample.
    pub(super) crossfade_incoming_gain: f32,
}

impl Default for TransitionState {
    fn default() -> Self {
        Self {
            plan: None,
            next: None,
            transition: None,
            outgoing: None,
            glide: None,
            crossfade_incoming_gain: 1.0,
        }
    }
}

impl CrossfadeTail {
    /// Mix the next stretch of a crossfade's outgoing tail into the incoming
    /// samples `b`, decoding more of the tail as needed. A tail that ends or
    /// fails early is mixed as silence, so the incoming track still ramps up
    /// over the whole window. Returns true once the overlap is complete.
    pub(super) fn mix_into(&mut self, b: &mut [f32], channels: usize) -> bool {
        let need = b.len().min(self.total.saturating_sub(self.mixed));
        while self.fifo.len() < need && !self.track.eof {
            match decode_track_packet(&mut self.track, channels) {
                PacketStep::Samples(samples) => self.fifo.extend_from_slice(&samples),
                PacketStep::Skip => {}
                PacketStep::DecoderFailed | PacketStep::ReadFailed(_) => {
                    log::warn!("Crossfade tail decode failed; fading in from silence");
                    self.track.eof = true;
                }
            }
        }
        let avail = self.fifo.len().min(need);
        if let Some(filters) = self.filters.as_mut() {
            // Only the span being mixed: what follows it isn't part of the overlap.
            let inside = b.len().min(self.total.saturating_sub(self.mixed));
            filters.filter_pair(&mut self.fifo[..avail], &mut b[..inside]);
        }
        let n = mix_crossfade(
            b,
            &self.fifo[..avail],
            self.gain,
            self.mixed,
            self.total,
            channels,
        );
        self.fifo.drain(..avail);
        self.mixed += n;
        self.mixed >= self.total
    }
}

/// Gain that keeps a crossfade tail at `old_gain` once the mix is scaled by
/// `new_gain`. A (near-)silent incoming gain leaves the tail unscaled rather
/// than blowing it up.
pub(super) fn tail_gain_ratio(old_gain: f32, new_gain: f32) -> f32 {
    if new_gain > 1e-4 {
        old_gain / new_gain
    } else {
        1.0
    }
}

/// Start an auto-crossfade (#1238) once the current track's decode position
/// enters the crossfade window before its end: the preloaded `next` becomes
/// `current` and the old track is kept as `outgoing`, to be mixed into the
/// incoming audio by `decode_one_packet`. The handover is recorded as a
/// `PendingTransition` at the overlap's start, so the position rebase and
/// `TrackTransitioned` fire exactly as for a gapless handover — just when the
/// crossfade becomes audible. If the overlap works out to zero the preload
/// stays in `next` and `handle_eof` hands over gaplessly.
pub(super) fn maybe_start_transition(
    session: &mut DecodeSession,
    shared: &AudioShared,
    timeline: &mut TimelineWriter,
) {
    let Some(plan) = session.transit.plan else {
        return;
    };
    if session.transit.outgoing.is_some()
        || session.transit.transition.is_some()
        || session.current.eof
    {
        return;
    }
    let Some(next) = session.transit.next.as_ref() else {
        return;
    };
    let Some(about_end) = session.current.about_end_ns else {
        return;
    };
    // The handover point is a position in the outgoing file, the same clock the decoder
    // reports (a CUE-sheet track's beginning is already in it), whatever point playback
    // started from. A preload that arrives after it starts the overlap now.
    let handover_ns = plan.handover_at_ms as u64 * 1_000_000;
    if session.current.decoded_pos_ns < handover_ns {
        return;
    }
    let total = crossfade_overlap_samples(
        plan.overlap_ms as f32 / 1000.0,
        Some(about_end.saturating_sub(session.current.decoded_pos_ns)),
        next.about_end_ns
            .map(|end| end.saturating_sub(next.start_ns)),
        session.target_sample_rate,
        session.target_channels,
    );
    session.transit.plan = None;
    if total == 0 {
        return;
    }
    let Some(incoming) = session.transit.next.take() else {
        return;
    };
    let old = std::mem::replace(&mut session.current, incoming);
    log::debug!(
        "Transition {} -> {} over {} samples: {:?}",
        old.spec.id,
        session.current.spec.id,
        total,
        plan.style
    );
    begin_transition(session, timeline, old.spec.clone());
    // The loudness gain is one global slot applied after mixing: switch it to
    // the incoming track's at the overlap's first sample, and pre-scale the
    // tail so it still plays at its own normalized level.
    let old_gain = shared.loudness_gain.get();
    let new_gain = session.transit.crossfade_incoming_gain;
    shared.schedule_loudness_switch(session.pushed_samples, new_gain);
    let channels = session.target_channels as usize;
    session.transit.glide = rate_glide_for(&plan, session.target_sample_rate, channels);
    session.transit.outgoing = Some(CrossfadeTail {
        track: old,
        total,
        mixed: 0,
        gain: tail_gain_ratio(old_gain, new_gain),
        fifo: Vec::with_capacity(total.min(1 << 16)),
        filters: transition_filter::TransitionFilters::for_plan(
            &plan,
            total,
            session.target_sample_rate,
            channels,
        ),
    });
}

/// The incoming track's tempo match for `plan`, or `None` at normal tempo. It holds the match
/// rate for the overlap, then glides back to 1.0 over as long again (at least two seconds), so
/// the speed never lurches.
pub(super) fn rate_glide_for(
    plan: &TransitionPlan,
    rate: u32,
    channels: usize,
) -> Option<speed::RateGlide> {
    if !plan.incoming_rate.is_finite() || (plan.incoming_rate - 1.0).abs() < 0.001 {
        return None;
    }
    let glide_ms = plan.overlap_ms.max(2_000) as u64;
    let samples = glide_ms * rate as u64 / 1000 * channels as u64;
    Some(speed::RateGlide::new(plan.incoming_rate, samples))
}

// ---------------------------------------------------------------------------
// Resampling & Channel Conversion Helpers
// ---------------------------------------------------------------------------
