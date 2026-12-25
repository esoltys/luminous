//! Where playback is on the current track's own timeline (#3266).
//!
//! Positions are counted in interleaved timeline samples. The *stream clock*
//! counts the samples played since the ring buffer was last restarted and only
//! ever increases between restarts. Everything the decode thread wants to happen
//! to the position is an event placed at a stream-clock index, which the output
//! callback applies when playback gets there. So only the callback moves the
//! position, and the two threads share no counter they both write.
//!
//! The one exception is [`TimelineWriter::restart`], which the decode thread
//! runs while holding the [`SharedPlayout`] lock. The callback holds that lock
//! from popping the ring until it has published the position, so a restart can
//! never be followed by an update counting samples from before it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use ringbuf::{
    traits::{Consumer, Observer, Producer, Split},
    HeapCons, HeapProd, HeapRb,
};

/// Most events waiting for playback to reach them. One decoded packet schedules
/// at most one, and the ring holds well under this many packets.
const EVENT_CAPACITY: usize = 512;

#[derive(Clone, Copy)]
enum Change {
    /// Move the position by this much: while a transition tempo-matches the
    /// incoming track, the ring holds audio at another rate than the track's
    /// own timeline (#2764).
    Adjust(i64),
    /// The next track's audio begins here, at this position on its timeline.
    StartTrack(u64),
}

#[derive(Clone, Copy)]
struct Event {
    /// Stream-clock index the change takes effect at.
    at: u64,
    change: Change,
}

/// What the callback has done, readable by the decode thread without the lock.
#[derive(Default)]
struct Progress {
    played: AtomicU64,
    tracks_started: AtomicU64,
}

/// The output callback's side of the output: the ring it plays from and the
/// timeline that playing it advances.
pub(crate) struct Playout {
    pub(crate) ring: HeapCons<f32>,
    pub(crate) timeline: Timeline,
}

pub(crate) type SharedPlayout = Arc<Mutex<Playout>>;

/// The callback's half of the timeline. Nothing here allocates or blocks.
pub(crate) struct Timeline {
    events: HeapCons<Event>,
    progress: Arc<Progress>,
    played: u64,
    /// Position minus stream clock. Signed, and only clamped when read, so a
    /// correction that dips below zero is not lost.
    offset: i64,
    /// Fraction of a timeline sample played but not yet counted.
    carry: f64,
    tracks_started: u64,
}

impl Timeline {
    /// Samples played since the last restart.
    pub(crate) fn played(&self) -> u64 {
        self.played
    }

    /// Count `samples` output samples played at `speed`, apply the events now
    /// reached, and return the position in the current track.
    pub(crate) fn advance(&mut self, samples: usize, speed: f32) -> u64 {
        // Each output sample is `speed` timeline samples.
        let carried = self.carry + samples as f64 * speed as f64;
        let whole = carried.floor();
        self.carry = carried - whole;
        self.played += whole as u64;

        while let Some(&Event { at, change }) = self.events.try_peek() {
            if self.played < at {
                break;
            }
            self.events.try_pop();
            match change {
                Change::Adjust(delta) => self.offset = self.offset.saturating_add(delta),
                Change::StartTrack(position) => {
                    self.offset = position as i64 - at as i64;
                    self.tracks_started += 1;
                }
            }
        }
        self.publish();
        (self.played as i64).saturating_add(self.offset).max(0) as u64
    }

    /// `Release` so that a decode thread seeing a track as started also sees
    /// the position stored before it.
    fn publish(&self) {
        self.progress.played.store(self.played, Ordering::Relaxed);
        self.progress
            .tracks_started
            .store(self.tracks_started, Ordering::Release);
    }
}

/// The decode thread's half of the timeline.
pub(crate) struct TimelineWriter {
    events: HeapProd<Event>,
    progress: Arc<Progress>,
    tracks_scheduled: u64,
    /// Corrections that didn't fit in the queue, sent with the next one.
    deferred: i64,
}

impl TimelineWriter {
    /// Move the position by `delta` when the stream clock reaches `at`. Calls
    /// must be in stream-clock order.
    pub(crate) fn adjust(&mut self, at: u64, delta: i64) {
        let delta = self.deferred + delta;
        // The last slot is kept for a track start, which must not be lost.
        if self.events.vacant_len() > 1 {
            let _ = self.events.try_push(Event {
                at,
                change: Change::Adjust(delta),
            });
            self.deferred = 0;
        } else {
            self.deferred = delta;
        }
    }

    /// The next track's audio begins at stream clock `at`, `position` samples
    /// into its timeline. Returns the ticket to pass to
    /// [`TimelineWriter::has_started`]. One may be pending at a time.
    pub(crate) fn start_track(&mut self, at: u64, position: u64) -> u64 {
        // Corrections still owed belong to the track this one replaces.
        self.deferred = 0;
        let pushed = self.events.try_push(Event {
            at,
            change: Change::StartTrack(position),
        });
        debug_assert!(pushed.is_ok(), "a slot is reserved for the track start");
        self.tracks_scheduled += 1;
        self.tracks_scheduled
    }

    /// Whether playback has reached the track start `ticket` stands for, the
    /// position included.
    pub(crate) fn has_started(&self, ticket: u64) -> bool {
        self.progress.tracks_started.load(Ordering::Acquire) >= ticket
    }

    /// Samples played since the last restart, as last published by the callback.
    #[cfg(test)]
    pub(crate) fn played(&self) -> u64 {
        self.progress.played.load(Ordering::Relaxed)
    }

    /// Empty the ring and the event queue and count from zero again, with the
    /// current track `position` samples in. `playout` is this writer's own,
    /// locked by the caller.
    pub(crate) fn restart(&mut self, playout: &mut Playout, position: u64) {
        while playout.ring.try_pop().is_some() {}
        let timeline = &mut playout.timeline;
        while timeline.events.try_pop().is_some() {}
        timeline.played = 0;
        timeline.offset = position as i64;
        timeline.carry = 0.0;
        timeline.tracks_started = self.tracks_scheduled;
        timeline.publish();
        self.deferred = 0;
    }
}

/// The playout around `ring`, and the writer that schedules its events.
pub(crate) fn playout(ring: HeapCons<f32>) -> (SharedPlayout, TimelineWriter) {
    let (producer, consumer) = HeapRb::<Event>::new(EVENT_CAPACITY).split();
    let progress = Arc::new(Progress::default());
    let playout = Playout {
        ring,
        timeline: Timeline {
            events: consumer,
            progress: Arc::clone(&progress),
            played: 0,
            offset: 0,
            carry: 0.0,
            tracks_started: 0,
        },
    };
    let writer = TimelineWriter {
        events: producer,
        progress,
        tracks_scheduled: 0,
        deferred: 0,
    };
    (Arc::new(Mutex::new(playout)), writer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new() -> (SharedPlayout, TimelineWriter) {
        playout(HeapRb::<f32>::new(16).split().1)
    }

    fn advance(playout: &SharedPlayout, samples: usize) -> u64 {
        playout.lock().timeline.advance(samples, 1.0)
    }

    #[test]
    fn a_correction_below_zero_reads_as_zero_and_is_not_lost() {
        let (playout, mut writer) = new();
        writer.adjust(10, -40);
        assert_eq!(advance(&playout, 10), 0);
        assert_eq!(advance(&playout, 20), 0);
        assert_eq!(advance(&playout, 20), 10);
    }

    #[test]
    fn corrections_wait_for_their_sample() {
        let (playout, mut writer) = new();
        writer.adjust(100, 5);
        assert_eq!(advance(&playout, 99), 99);
        assert_eq!(advance(&playout, 1), 105);
    }

    /// A handover after a seek: the old track's offset must not leak into the
    /// new one, whether it starts before or after the boundary's own index.
    #[test]
    fn a_track_start_sets_the_position_in_either_direction() {
        for start in [10, 5_000] {
            let (playout, mut writer) = new();
            writer.restart(&mut playout.lock(), 90_000);
            writer.adjust(50, 7);
            let ticket = writer.start_track(100, start);
            writer.adjust(120, -3);

            assert_eq!(advance(&playout, 99), 90_000 + 99 + 7);
            assert!(!writer.has_started(ticket));
            assert_eq!(advance(&playout, 11), start + 10);
            assert!(writer.has_started(ticket));
            assert_eq!(advance(&playout, 10), start + 20 - 3);
        }
    }

    #[test]
    fn a_restart_forgets_the_clock_events_and_fraction() {
        let (playout, mut writer) = new();
        playout.lock().timeline.advance(3, 1.5);
        writer.adjust(10, 100);
        writer.start_track(20, 0);
        writer.restart(&mut playout.lock(), 1_000);

        assert_eq!(writer.played(), 0);
        assert_eq!(playout.lock().timeline.advance(3, 1.5), 1_004);
        assert_eq!(advance(&playout, 100), 1_104);
        let ticket = writer.start_track(200, 0);
        assert!(!writer.has_started(ticket), "tickets keep counting");
    }

    #[test]
    fn a_full_queue_defers_corrections_and_still_takes_a_track_start() {
        let (playout, mut writer) = new();
        for _ in 0..EVENT_CAPACITY + 20 {
            writer.adjust(1, 1);
        }
        let ticket = writer.start_track(2, 500);
        assert_eq!(advance(&playout, 2), 500);
        assert!(writer.has_started(ticket));
    }
}
