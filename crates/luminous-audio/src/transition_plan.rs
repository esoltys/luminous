//! What one automatic track-to-track transition should do (#2763, epic #2761).
//!
//! The engine carries out whatever plan it is given; deciding the plan is policy and lives with
//! the analysis that informs it (`luminous_analysis::plan_transition`). These are the plain
//! values between the two, so the engine never sees analysis types.

/// What a transition will do, in each track's own timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionPlan {
    /// Point in the outgoing track where the overlap begins.
    pub handover_at_ms: u32,
    /// Point in the incoming track where it starts playing.
    pub incoming_cue_ms: u32,
    /// Length of the overlap, measured on the outgoing track.
    pub overlap_ms: u32,
    /// Tempo factor applied to the incoming track during the overlap (1.0 = unchanged), on top of
    /// the user's playback speed.
    pub incoming_rate: f32,
    pub style: TransitionStyle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransitionStyle {
    /// Equal-power fade: today's crossfade.
    Fade,
    /// Beat-aligned fade with a low-pass sweep closing over the outgoing track.
    FilterFade,
    /// Beat-matched blend; the low end hands from outgoing to incoming at `bass_swap` (0..1
    /// through the overlap).
    Blend { bass_swap: f32 },
}
