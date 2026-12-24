//! Decides what the transition between two tracks should be (#2763, epic #2761).
//!
//! The decision-making core of Automix, kept pure: it reads two tracks' edge analyses
//! ([`crate::edges`]) and returns a [`TransitionPlan`], with no I/O, no PCM and no engine state, so
//! every choice can be tested from numbers alone and the engine stays free of transition policy.
//!
//! There is no failure result. Missing or weak analysis is what selects the plain fade, so callers
//! never branch on "could not plan", and the worst case is today's crossfade.
//!
//! Ambition drops in explicit tiers as confidence falls, rather than one algorithm doing beat
//! arithmetic on unreliable data:
//!
//! 1. **Blend**: both beat grids are confident and the tempos can be matched by stretching the
//!    incoming track within [`RATE_RANGE`]. Overlap of 8 or 16 beats starting on a bar boundary of
//!    the outgoing grid, cueing the incoming track on its own first beat.
//! 2. **FilterFade**: at least one confident grid, but not both, or tempos too far apart. Beat
//!    aligned, no tempo change.
//! 3. **Fade**: everything else. Still skips trailing silence and a silent lead-in when the edges
//!    are known.
//!
//! The analysis finds beats, not downbeats, so a "bar" here is four beats counted from the grid's
//! anchor beat. Every threshold is a starting value to tune by listening.

use crate::edges::{BeatGrid, EdgeAnalysis, TrackEdges, EDGE_WINDOW_SECONDS};
use luminous_audio::{TransitionPlan, TransitionStyle, MAX_AUTO_CROSSFADE_SECS};

/// One track as the planner sees it: its edges if analysed, and the facts that limit what a
/// transition may do.
#[derive(Debug, Clone, Copy)]
pub struct TransitionTrack<'a> {
    pub duration_ms: u32,
    pub edges: Option<&'a TrackEdges>,
}

/// Shorter tracks always get a plain fade.
const MIN_TRACK_MS: u32 = 45_000;
const EDGE_WINDOW_MS: u32 = EDGE_WINDOW_SECONDS as u32 * 1000;
/// Beat confidence needed on both sides to beat-match.
const BLEND_CONFIDENCE: f32 = 0.55;
/// Beat confidence needed on one side to align a fade to the beat.
const FILTER_CONFIDENCE: f32 = 0.2;
/// Playback-rate window for the incoming track. Slowing material down smears audibly sooner than
/// speeding it up, so the window leans fast.
const RATE_RANGE: (f32, f32) = (0.9, 1.25);
/// Blend overlap lengths, longest first.
const BLEND_BEATS: [f32; 2] = [16.0, 8.0];
const BEATS_PER_BAR: f32 = 4.0;
/// Where the low end hands over, as a share of the overlap.
const BASS_SWAP: f32 = 0.5;
/// Shortest overlap worth planning around; a shorter room is a plain fade.
const MIN_OVERLAP_MS: u32 = 1_000;

fn max_overlap_ms() -> u32 {
    (MAX_AUTO_CROSSFADE_SECS * 1000.0) as u32
}

/// Today's crossfade expressed as a plan, so the engine has one path: the last `fade_ms` of the
/// outgoing track under the start of the incoming one.
pub fn plain_fade(out_duration_ms: u32, fade_ms: u32) -> TransitionPlan {
    let overlap_ms = fade_ms.min(out_duration_ms).min(max_overlap_ms());
    TransitionPlan {
        handover_at_ms: out_duration_ms - overlap_ms,
        incoming_cue_ms: 0,
        overlap_ms,
        incoming_rate: 1.0,
        style: TransitionStyle::Fade,
    }
}

/// The best transition the evidence supports. `fade_ms` is the plain-fade length used whenever a
/// more ambitious style isn't justified.
///
/// Every plan built from edge analysis stays inside the outgoing track's last 30 s and the incoming track's first 30 s,
/// ends before the outgoing track's `music_end_ms`, cues no later than one bar past the incoming
/// `music_start_ms`, and never overlaps for longer than the engine supports. The plain-fade fallback
/// (no usable analysis, or no room) is exempt from the placement rules: it is today's crossfade,
/// cued at 0 and ending with the track.
pub fn plan_transition(
    out: &TransitionTrack,
    inc: &TransitionTrack,
    fade_ms: u32,
) -> TransitionPlan {
    let plain = plain_fade(out.duration_ms, fade_ms);
    if fade_ms == 0 || out.duration_ms < MIN_TRACK_MS || inc.duration_ms < MIN_TRACK_MS {
        return plain;
    }
    let (Some(out_edges), Some(inc_edges)) = (out.edges, inc.edges) else {
        return plain;
    };
    let Some(room) = Room::new(out, out_edges, inc, inc_edges) else {
        return plain;
    };
    let out_grid = usable_grid(&out_edges.outro, FILTER_CONFIDENCE);
    let inc_grid = usable_grid(&inc_edges.intro, FILTER_CONFIDENCE);

    if let (Some(og), Some(ig)) = (out_grid, inc_grid) {
        if og.confidence >= BLEND_CONFIDENCE && ig.confidence >= BLEND_CONFIDENCE {
            if let Some(plan) = blend(&room, og.grid, ig.grid) {
                return plan;
            }
        }
    }
    if out_grid.is_some() || inc_grid.is_some() {
        if let Some(plan) = filter_fade(
            &room,
            out_grid.map(|g| g.grid),
            inc_grid.map(|g| g.grid),
            fade_ms,
        ) {
            return plan;
        }
    }
    fade(&room, fade_ms).unwrap_or(plain)
}

/// The stretches of each track a transition may use.
struct Room {
    /// Earliest handover on the outgoing track (30 s from its end).
    out_lo: u32,
    /// Latest end of the overlap: the end of the outgoing music, before any fade-out tail.
    out_hi: u32,
    /// First audible moment of the incoming track.
    music_start: u32,
    /// The incoming material the overlap may consume must end by here.
    in_hi: u32,
}

impl Room {
    fn new(
        out: &TransitionTrack,
        out_edges: &TrackEdges,
        inc: &TransitionTrack,
        inc_edges: &TrackEdges,
    ) -> Option<Self> {
        let room = Self {
            out_lo: out.duration_ms.saturating_sub(EDGE_WINDOW_MS),
            out_hi: out_edges.music_end_ms.min(out.duration_ms),
            music_start: inc_edges.music_start_ms,
            in_hi: EDGE_WINDOW_MS.min(inc.duration_ms),
        };
        (room.out_hi >= room.out_lo + MIN_OVERLAP_MS && room.music_start < room.in_hi)
            .then_some(room)
    }

    /// Whether an overlap of `overlap_ms`, cued at `cue_ms` and consuming the incoming track at
    /// `rate`, fits in the incoming track's first 30 s.
    fn incoming_fits(&self, cue_ms: u32, overlap_ms: u32, rate: f32) -> bool {
        cue_ms as f32 + overlap_ms as f32 * rate <= self.in_hi as f32
    }

    fn longest_overlap(&self) -> u32 {
        (self.out_hi - self.out_lo).min(max_overlap_ms())
    }
}

#[derive(Clone, Copy)]
struct ConfidentGrid {
    grid: BeatGrid,
    confidence: f32,
}

fn usable_grid(edge: &EdgeAnalysis, min_confidence: f32) -> Option<ConfidentGrid> {
    let grid = edge.beat_grid?;
    (edge.beat_confidence >= min_confidence && grid.period_ms > 0.0).then_some(ConfidentGrid {
        grid,
        confidence: edge.beat_confidence,
    })
}

/// The rate at which the incoming track must play to match the outgoing tempo, if that is within
/// [`RATE_RANGE`]. Tempos are folded by octaves first, so 70 BPM matches 140 BPM at 1.0.
fn match_rate(out_bpm: f32, inc_bpm: f32) -> Option<f32> {
    [0.5f32, 1.0, 2.0]
        .iter()
        .map(|octave| out_bpm * octave / inc_bpm)
        .filter(|r| (RATE_RANGE.0..=RATE_RANGE.1).contains(r))
        .min_by(|a, b| a.ln().abs().total_cmp(&b.ln().abs()))
}

/// The latest start on the grid's `step_beats` lattice, inside the outgoing room, whose overlap of
/// `overlap_ms` still ends by the end of the music. `None` when the room has no such start.
fn latest_start(room: &Room, grid: &BeatGrid, step_beats: f32, overlap_ms: u32) -> Option<u32> {
    let latest = room.out_hi.checked_sub(overlap_ms)?;
    let step = grid.period_ms * step_beats;
    let k = ((latest as f32 - grid.anchor_ms) / step).floor();
    let start = grid.anchor_ms + k * step;
    (start >= room.out_lo as f32).then(|| start.round() as u32)
}

/// Where to start the incoming track: its first beat, unless that is more than a bar into the
/// music, in which case the start of the music.
fn incoming_cue(room: &Room, inc_grid: Option<&BeatGrid>) -> u32 {
    let Some(grid) = inc_grid else {
        return room.music_start;
    };
    let beat = grid.beat_at_or_after(room.music_start as f32);
    if beat - room.music_start as f32 <= grid.period_ms * BEATS_PER_BAR {
        beat.round() as u32
    } else {
        room.music_start
    }
}

fn blend(room: &Room, out_grid: BeatGrid, inc_grid: BeatGrid) -> Option<TransitionPlan> {
    let rate = match_rate(out_grid.bpm(), inc_grid.bpm())?;
    let cue = incoming_cue(room, Some(&inc_grid));
    BLEND_BEATS.iter().find_map(|beats| {
        let overlap_ms = (beats * out_grid.period_ms).round() as u32;
        if overlap_ms < MIN_OVERLAP_MS
            || overlap_ms > room.longest_overlap()
            || !room.incoming_fits(cue, overlap_ms, rate)
        {
            return None;
        }
        let handover_at_ms = latest_start(room, &out_grid, BEATS_PER_BAR, overlap_ms)?;
        Some(TransitionPlan {
            handover_at_ms,
            incoming_cue_ms: cue,
            overlap_ms,
            incoming_rate: rate,
            style: TransitionStyle::Blend {
                bass_swap: BASS_SWAP,
            },
        })
    })
}

fn filter_fade(
    room: &Room,
    out_grid: Option<BeatGrid>,
    inc_grid: Option<BeatGrid>,
    fade_ms: u32,
) -> Option<TransitionPlan> {
    // The overlap is the configured fade rounded to whole bars of whichever grid is known.
    let beat_ms = out_grid.or(inc_grid)?.period_ms;
    let bar_ms = beat_ms * BEATS_PER_BAR;
    let cue = incoming_cue(room, inc_grid.as_ref());
    // A single bar much longer than the configured fade would overshoot it, so a plain fade runs.
    if bar_ms > fade_ms as f32 * 1.5 {
        return None;
    }
    let mut bars = (fade_ms as f32 / bar_ms).round().max(1.0);
    // Try ever shorter overlaps: a shorter one can still fit where a longer one does not.
    let (overlap_ms, handover_at_ms) = loop {
        if bars < 1.0 {
            return None;
        }
        let overlap_ms = (bars * bar_ms).round() as u32;
        bars -= 1.0;
        if overlap_ms < MIN_OVERLAP_MS
            || overlap_ms > room.longest_overlap()
            || !room.incoming_fits(cue, overlap_ms, 1.0)
        {
            continue;
        }
        let start = match out_grid {
            Some(grid) => latest_start(room, &grid, 1.0, overlap_ms),
            None => Some(room.out_hi - overlap_ms),
        };
        if let Some(start) = start {
            break (overlap_ms, start);
        }
    };
    Some(TransitionPlan {
        handover_at_ms,
        incoming_cue_ms: cue,
        overlap_ms,
        incoming_rate: 1.0,
        style: TransitionStyle::FilterFade,
    })
}

/// A plain fade of the configured length that skips known trailing silence and lead-in.
fn fade(room: &Room, fade_ms: u32) -> Option<TransitionPlan> {
    let overlap_ms = fade_ms.min(room.longest_overlap());
    let cue = room.music_start;
    (overlap_ms >= MIN_OVERLAP_MS.min(fade_ms) && room.incoming_fits(cue, overlap_ms, 1.0)).then(
        || TransitionPlan {
            handover_at_ms: room.out_hi - overlap_ms,
            incoming_cue_ms: cue,
            overlap_ms,
            incoming_rate: 1.0,
            style: TransitionStyle::Fade,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DURATION: u32 = 200_000;

    fn edge(grid: Option<(f32, f32)>, confidence: f32) -> EdgeAnalysis {
        EdgeAnalysis {
            beat_grid: grid.map(|(anchor_ms, bpm)| BeatGrid {
                anchor_ms,
                period_ms: 60_000.0 / bpm,
            }),
            beat_confidence: confidence,
            energy: Vec::new(),
        }
    }

    /// A track whose outro and intro have the given `(anchor_ms, bpm)` grids and confidences.
    fn track(
        music_start_ms: u32,
        music_end_ms: u32,
        intro: (Option<(f32, f32)>, f32),
        outro: (Option<(f32, f32)>, f32),
    ) -> TrackEdges {
        TrackEdges {
            duration_ms: DURATION,
            music_start_ms,
            intro: edge(intro.0, intro.1),
            music_end_ms,
            outro: edge(outro.0, outro.1),
        }
    }

    /// A steady 120 BPM track with confident grids at both ends.
    fn steady(bpm: f32) -> TrackEdges {
        track(
            0,
            DURATION,
            (Some((300.0, bpm)), 0.9),
            (Some((DURATION as f32 - 29_700.0, bpm)), 0.9),
        )
    }

    fn plan(out: &TrackEdges, inc: &TrackEdges, fade_ms: u32) -> TransitionPlan {
        plan_transition(
            &TransitionTrack {
                duration_ms: out.duration_ms,
                edges: Some(out),
            },
            &TransitionTrack {
                duration_ms: inc.duration_ms,
                edges: Some(inc),
            },
            fade_ms,
        )
    }

    /// On the grid `anchor + k * period` within half a millisecond of rounding.
    fn on_grid(ms: u32, grid: &BeatGrid, beats: f32) -> bool {
        let step = grid.period_ms * beats;
        let k = ((ms as f32 - grid.anchor_ms) / step).round();
        (ms as f32 - (grid.anchor_ms + k * step)).abs() <= 1.0
    }

    #[test]
    fn matched_tempos_blend_on_a_bar_boundary() {
        let out = steady(120.0);
        let inc = steady(124.0);
        let p = plan(&out, &inc, 6_000);
        assert!(matches!(p.style, TransitionStyle::Blend { .. }), "{p:?}");
        assert_eq!(p.overlap_ms, 8_000, "16 beats at 120 BPM is 8 s");
        assert!(on_grid(
            p.handover_at_ms,
            &out.outro.beat_grid.unwrap(),
            4.0
        ));
        assert!(
            (p.incoming_rate - 120.0 / 124.0).abs() < 1e-4,
            "{}",
            p.incoming_rate
        );
        // The first beat of the incoming grid, not 0:00.
        assert_eq!(p.incoming_cue_ms, 300);
        assert!(p.handover_at_ms + p.overlap_ms <= DURATION);
    }

    #[test]
    fn a_slow_tempo_blends_over_fewer_beats() {
        // 16 beats at 50 BPM is 19.2 s, over the engine's 16 s; 8 beats is 9.6 s.
        let p = plan(&steady(50.0), &steady(50.0), 6_000);
        assert!(matches!(p.style, TransitionStyle::Blend { .. }), "{p:?}");
        assert_eq!(p.overlap_ms, 9_600);
    }

    #[test]
    fn tempos_out_of_stretch_range_get_a_filter_fade() {
        let p = plan(&steady(120.0), &steady(160.0), 6_000);
        assert_eq!(p.style, TransitionStyle::FilterFade);
        assert_eq!(p.incoming_rate, 1.0);
        // Whole bars of 2 s, started on a beat of the outgoing grid.
        assert_eq!(p.overlap_ms, 6_000);
        assert!(on_grid(
            p.handover_at_ms,
            &steady(120.0).outro.beat_grid.unwrap(),
            1.0
        ));
    }

    #[test]
    fn a_bar_much_longer_than_the_fade_falls_back_to_a_plain_fade() {
        // 60 vs 85 BPM is out of stretch range, and a 4 s bar would double a 2 s fade.
        let p = plan(&steady(60.0), &steady(85.0), 2_000);
        assert_eq!(p.style, TransitionStyle::Fade, "{p:?}");
        assert_eq!(p.overlap_ms, 2_000);
    }

    #[test]
    fn octave_folded_tempos_match() {
        let p = plan(&steady(70.0), &steady(140.0), 6_000);
        assert!(matches!(p.style, TransitionStyle::Blend { .. }), "{p:?}");
        assert!((p.incoming_rate - 1.0).abs() < 1e-4, "{}", p.incoming_rate);
        let p = plan(&steady(140.0), &steady(72.0), 6_000);
        assert!(matches!(p.style, TransitionStyle::Blend { .. }), "{p:?}");
        assert!((p.incoming_rate - 140.0 / 2.0 / 72.0).abs() < 1e-4);
    }

    #[test]
    fn slowing_down_is_limited_more_than_speeding_up() {
        // 120 -> 128 stretches the incoming by 0.94 (fine); 120 -> 140 would need 0.857.
        assert!(matches!(
            plan(&steady(120.0), &steady(128.0), 6_000).style,
            TransitionStyle::Blend { .. }
        ));
        assert_eq!(
            plan(&steady(120.0), &steady(140.0), 6_000).style,
            TransitionStyle::FilterFade
        );
        // 140 -> 120 speeds the incoming up by 1.167 (fine).
        assert!(matches!(
            plan(&steady(140.0), &steady(120.0), 6_000).style,
            TransitionStyle::Blend { .. }
        ));
    }

    #[test]
    fn one_unanalysed_side_is_a_plain_fade() {
        let out = steady(120.0);
        let known = TransitionTrack {
            duration_ms: DURATION,
            edges: Some(&out),
        };
        let unknown = TransitionTrack {
            duration_ms: DURATION,
            edges: None,
        };
        for (a, b) in [(&known, &unknown), (&unknown, &known), (&unknown, &unknown)] {
            assert_eq!(plan_transition(a, b, 6_000), plain_fade(DURATION, 6_000));
        }
    }

    #[test]
    fn the_edge_window_is_the_engines_transition_window() {
        assert_eq!(
            EDGE_WINDOW_SECONDS,
            luminous_audio::TRANSITION_WINDOW_SECS as usize
        );
    }

    #[test]
    fn plain_fade_is_todays_crossfade() {
        let p = plain_fade(180_000, 5_000);
        assert_eq!(p.handover_at_ms, 175_000);
        assert_eq!(p.overlap_ms, 5_000);
        assert_eq!(p.incoming_cue_ms, 0);
        assert_eq!(p.incoming_rate, 1.0);
        assert_eq!(p.style, TransitionStyle::Fade);
        // Never longer than the engine supports or than the track.
        assert_eq!(plain_fade(180_000, 60_000).overlap_ms, 16_000);
        assert_eq!(plain_fade(3_000, 5_000).handover_at_ms, 0);
    }

    #[test]
    fn short_tracks_get_a_plain_fade() {
        let short = TransitionTrack {
            duration_ms: 40_000,
            edges: Some(&steady(120.0)),
        };
        let long_edges = steady(120.0);
        let long = TransitionTrack {
            duration_ms: DURATION,
            edges: Some(&long_edges),
        };
        assert_eq!(
            plan_transition(&short, &long, 4_000),
            plain_fade(40_000, 4_000)
        );
        assert_eq!(
            plan_transition(&long, &short, 4_000),
            plain_fade(DURATION, 4_000)
        );
    }

    #[test]
    fn trailing_silence_is_never_overlapped() {
        // 12 s of silence after the music, and no beats to align to.
        let out = track(0, DURATION - 12_000, (None, 0.0), (None, 0.0));
        let inc = track(0, DURATION, (None, 0.0), (None, 0.0));
        let p = plan(&out, &inc, 6_000);
        assert_eq!(p.style, TransitionStyle::Fade);
        assert_eq!(p.handover_at_ms + p.overlap_ms, DURATION - 12_000);

        // Beat-matched transitions too.
        let out = track(
            0,
            DURATION - 12_000,
            (None, 0.0),
            (Some((DURATION as f32 - 29_700.0, 120.0)), 0.9),
        );
        let p = plan(&out, &steady(120.0), 6_000);
        assert!(matches!(p.style, TransitionStyle::Blend { .. }), "{p:?}");
        assert!(
            p.handover_at_ms + p.overlap_ms <= DURATION - 12_000,
            "{p:?}"
        );
    }

    #[test]
    fn a_silent_lead_in_is_skipped_and_a_beatless_intro_is_not_beat_matched() {
        let out = steady(120.0);
        // 4 s of silence, then a beatless intro: cue at the music, no tempo change.
        let inc = track(4_000, DURATION, (None, 0.0), (None, 0.0));
        let p = plan(&out, &inc, 6_000);
        assert_eq!(p.style, TransitionStyle::FilterFade);
        assert_eq!(p.incoming_cue_ms, 4_000);
        assert_eq!(p.incoming_rate, 1.0);
    }

    #[test]
    fn one_confident_side_aligns_what_it_can() {
        // Only the outgoing side has a grid: aligned handover, cue at the music.
        let inc = track(500, DURATION, (None, 0.0), (None, 0.0));
        let out = steady(120.0);
        let p = plan(&out, &inc, 6_000);
        assert_eq!(p.style, TransitionStyle::FilterFade);
        assert!(on_grid(
            p.handover_at_ms,
            &out.outro.beat_grid.unwrap(),
            1.0
        ));
        assert_eq!(p.incoming_cue_ms, 500);

        // Only the incoming side has a grid: cue on its beat, handover at the end of the music.
        let out = track(0, DURATION - 3_000, (None, 0.0), (None, 0.0));
        let p = plan(&out, &steady(120.0), 6_000);
        assert_eq!(p.style, TransitionStyle::FilterFade);
        assert_eq!(p.incoming_cue_ms, 300);
        assert_eq!(p.handover_at_ms + p.overlap_ms, DURATION - 3_000);
    }

    #[test]
    fn weak_confidence_falls_one_tier_per_step() {
        let mut inc = steady(120.0);
        inc.intro.beat_confidence = 0.4;
        let p = plan(&steady(120.0), &inc, 6_000);
        assert_eq!(p.style, TransitionStyle::FilterFade, "{p:?}");
        inc.intro.beat_confidence = 0.1;
        let mut out = steady(120.0);
        out.outro.beat_confidence = 0.1;
        assert_eq!(plan(&out, &inc, 6_000).style, TransitionStyle::Fade);
    }

    #[test]
    fn a_cue_more_than_a_bar_into_the_music_is_not_used() {
        // First beat of the incoming grid is 3 s after the music starts, more than a 2 s bar.
        let mut inc = steady(120.0);
        inc.intro.beat_grid = Some(BeatGrid {
            anchor_ms: 3_000.0,
            period_ms: 500.0,
        });
        let p = plan(&steady(120.0), &inc, 6_000);
        assert_eq!(p.incoming_cue_ms, 0);
    }

    #[test]
    fn no_fade_means_no_overlap() {
        assert_eq!(
            plan(&steady(120.0), &steady(120.0), 0),
            plain_fade(DURATION, 0)
        );
    }

    /// Whatever the evidence, a plan stays inside the limits it promises.
    #[test]
    fn plans_always_respect_the_placement_rules() {
        let bpms = [60.0, 75.0, 90.0, 120.0, 128.0, 150.0, 199.0];
        let confidences = [0.0, 0.1, 0.3, 0.6, 1.0];
        let ends = [
            DURATION,
            DURATION - 2_000,
            DURATION - 20_000,
            DURATION - 29_000,
        ];
        let starts = [0, 1_500, 12_000, 29_000];
        let fades = [0, 2_000, 6_000, 8_000];
        let mut checked = 0;
        for &out_bpm in &bpms {
            for &inc_bpm in &bpms {
                for &c_out in &confidences {
                    for &c_in in &confidences {
                        for &end in &ends {
                            for &start in &starts {
                                for &fade_ms in &fades {
                                    let out = track(
                                        0,
                                        end,
                                        (None, 0.0),
                                        (Some((DURATION as f32 - 28_000.0, out_bpm)), c_out),
                                    );
                                    let inc = track(
                                        start,
                                        DURATION,
                                        (Some((start as f32 + 700.0, inc_bpm)), c_in),
                                        (None, 0.0),
                                    );
                                    let p = plan(&out, &inc, fade_ms);
                                    let why = format!("{p:?} for {out_bpm}/{inc_bpm} {c_out}/{c_in} end {end} start {start} fade {fade_ms}");
                                    assert!(p.overlap_ms <= max_overlap_ms(), "{why}");
                                    // The plain fallback is today's crossfade and exempt from the
                                    // placement rules, which only constrain planned transitions.
                                    if p != plain_fade(DURATION, fade_ms) {
                                        assert!(p.handover_at_ms + p.overlap_ms <= end, "{why}");
                                        assert!(
                                            p.handover_at_ms >= DURATION - EDGE_WINDOW_MS,
                                            "{why}"
                                        );
                                        assert!(p.incoming_cue_ms <= EDGE_WINDOW_MS, "{why}");
                                        assert!(
                                            p.incoming_cue_ms as f32
                                                + p.overlap_ms as f32 * p.incoming_rate
                                                <= EDGE_WINDOW_MS as f32 + 1.0,
                                            "{why}"
                                        );
                                    }
                                    assert!((0.9..=1.25).contains(&p.incoming_rate), "{why}");
                                    checked += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 10_000);
    }
}
