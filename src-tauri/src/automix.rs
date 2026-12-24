//! Chooses how one track hands over to the next (#2765, epic #2761).
//!
//! The player asks [`choose`] for a [`TransitionPlan`] when the engine is about to finish a track.
//! In Crossfade mode the answer is always the plain fade of the configured length. In Automix mode
//! it is whatever `luminous_analysis::plan_transition` makes of the two tracks' stored edge
//! analysis; a track with no analysis (not analysed yet, a CUE-sheet track, a stream) simply gets
//! the plain fade, never an error. Nothing here touches the engine or the database.

use crate::models::{CrossfadeMode, UpcomingTransition, UpcomingTransitionStyle};
use luminous_analysis::{plain_fade, plan_transition, TrackEdges, TransitionTrack};
use luminous_audio::{TransitionPlan, TransitionStyle};

/// One side of a handover.
pub struct Side<'a> {
    /// How long the track plays, from its own beginning to where the engine stops it.
    pub length_ms: u32,
    /// Where the track begins inside its file (a CUE-sheet track's start; 0 for a whole file).
    pub beginning_ms: u32,
    /// Its stored intro/outro analysis, if it has one that applies to what plays.
    pub edges: Option<&'a TrackEdges>,
}

/// Whether the two tracks overlap at all. Same-album suppression applies to both overlapping
/// modes, so an album meant to play through stays gapless.
pub fn wants_overlap(mode: CrossfadeMode, suppress_same_album: bool, same_album: bool) -> bool {
    mode.overlaps() && !(suppress_same_album && same_album)
}

/// What [`choose`] decided.
pub struct Chosen {
    /// What to hand the engine, with the outgoing track's beginning already applied: the engine
    /// places the handover on the outgoing file's own clock.
    pub plan: TransitionPlan,
    /// What the audio pipeline popover shows while the transition is upcoming.
    pub upcoming: UpcomingTransition,
}

pub fn choose(mode: CrossfadeMode, out: &Side, inc: &Side, fade_ms: u32) -> Chosen {
    let mut plan = if mode == CrossfadeMode::Automix {
        plan_transition(
            &TransitionTrack {
                duration_ms: out.length_ms,
                edges: out.edges,
            },
            &TransitionTrack {
                duration_ms: inc.length_ms,
                edges: inc.edges,
            },
            fade_ms,
        )
    } else {
        plain_fade(out.length_ms, fade_ms)
    };
    plan.handover_at_ms = plan.handover_at_ms.saturating_add(out.beginning_ms);

    let matched = matches!(plan.style, TransitionStyle::Blend { .. });
    let bpm = |edges: Option<&TrackEdges>, outro: bool| {
        edges
            .map(|e| if outro { &e.outro } else { &e.intro })
            .and_then(|e| e.beat_grid)
            .map(|g| g.bpm())
    };
    let upcoming = UpcomingTransition {
        style: match plan.style {
            TransitionStyle::Fade => UpcomingTransitionStyle::Crossfade,
            TransitionStyle::FilterFade => UpcomingTransitionStyle::FilterFade,
            TransitionStyle::Blend { .. } => UpcomingTransitionStyle::Blend,
        },
        outgoing_bpm: matched.then(|| bpm(out.edges, true)).flatten(),
        incoming_bpm: matched.then(|| bpm(inc.edges, false)).flatten(),
    };
    Chosen { plan, upcoming }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luminous_analysis::{BeatGrid, EdgeAnalysis};

    const LEN: u32 = 200_000;

    fn edges(bpm: f32, confidence: f32) -> TrackEdges {
        let side = EdgeAnalysis {
            beat_grid: Some(BeatGrid {
                anchor_ms: 300.0,
                period_ms: 60_000.0 / bpm,
            }),
            beat_confidence: confidence,
            energy: Vec::new(),
        };
        TrackEdges {
            duration_ms: LEN,
            music_start_ms: 300,
            intro: side.clone(),
            music_end_ms: LEN - 400,
            outro: side,
        }
    }

    fn side(edges: Option<&TrackEdges>, beginning_ms: u32) -> Side<'_> {
        Side {
            length_ms: LEN,
            beginning_ms,
            edges,
        }
    }

    #[test]
    fn automix_uses_the_planner_and_crossfade_never_does() {
        let (a, b) = (edges(120.0, 0.9), edges(122.0, 0.9));
        let automix = choose(
            CrossfadeMode::Automix,
            &side(Some(&a), 0),
            &side(Some(&b), 0),
            4_000,
        );
        assert!(matches!(automix.plan.style, TransitionStyle::Blend { .. }));
        assert_eq!(automix.upcoming.style, UpcomingTransitionStyle::Blend);
        assert!(automix
            .upcoming
            .outgoing_bpm
            .is_some_and(|b| (b - 120.0).abs() < 0.1));
        assert!(automix
            .upcoming
            .incoming_bpm
            .is_some_and(|b| (b - 122.0).abs() < 0.1));

        // The same tracks in Crossfade mode: today's plain fade, with no tempos to show.
        let plain = choose(
            CrossfadeMode::Crossfade,
            &side(Some(&a), 0),
            &side(Some(&b), 0),
            4_000,
        );
        assert_eq!(plain.plan, plain_fade(LEN, 4_000));
        assert_eq!(plain.upcoming.style, UpcomingTransitionStyle::Crossfade);
        assert_eq!(plain.upcoming.outgoing_bpm, None);
    }

    #[test]
    fn automix_without_analysis_is_the_plain_fade() {
        let a = edges(120.0, 0.9);
        for (out, inc) in [(None, None), (Some(&a), None), (None, Some(&a))] {
            let c = choose(CrossfadeMode::Automix, &side(out, 0), &side(inc, 0), 4_000);
            assert_eq!(c.plan, plain_fade(LEN, 4_000));
            assert_eq!(c.upcoming.style, UpcomingTransitionStyle::Crossfade);
        }
    }

    #[test]
    fn a_weak_grid_gets_a_filter_fade_without_tempos() {
        let (a, b) = (edges(120.0, 0.9), edges(122.0, 0.3));
        let c = choose(
            CrossfadeMode::Automix,
            &side(Some(&a), 0),
            &side(Some(&b), 0),
            4_000,
        );
        assert_eq!(c.upcoming.style, UpcomingTransitionStyle::FilterFade);
        assert_eq!(c.upcoming.outgoing_bpm, None);
    }

    #[test]
    fn the_handover_is_placed_after_a_cue_tracks_beginning() {
        let plain = choose(
            CrossfadeMode::Crossfade,
            &side(None, 0),
            &side(None, 0),
            4_000,
        );
        let cue = choose(
            CrossfadeMode::Crossfade,
            &side(None, 90_000),
            &side(None, 0),
            4_000,
        );
        assert_eq!(cue.plan.handover_at_ms, plain.plan.handover_at_ms + 90_000);
        assert_eq!(cue.plan.overlap_ms, plain.plan.overlap_ms);
    }

    #[test]
    fn same_album_suppression_holds_in_both_overlapping_modes() {
        for mode in [CrossfadeMode::Crossfade, CrossfadeMode::Automix] {
            assert!(wants_overlap(mode, true, false), "{mode:?}");
            assert!(!wants_overlap(mode, true, true), "{mode:?}");
            assert!(wants_overlap(mode, false, true), "{mode:?}");
        }
        assert!(!wants_overlap(CrossfadeMode::Off, false, false));
    }
}
