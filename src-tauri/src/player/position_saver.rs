//! Saves the playback position without making anyone wait for the database.
//!
//! The position is written from under `AppState.player`'s lock (every second
//! while playing, and on pause, seek and track change), and SQLite allows one
//! writer at a time: a write waiting on a busy database would hold up Play and
//! Pause for as long as `busy_timeout`.

use std::sync::Arc;

use parking_lot::Mutex;

use crate::db::Database;

/// Only the newest position is kept, so writes can't land out of order and a
/// busy database never builds up a backlog. Cheap to clone.
#[derive(Clone)]
pub struct PositionSaver {
    db: Arc<Database>,
    state: Arc<Mutex<State>>,
    /// Held across a write, so [`flush`](Self::flush) waits for one under way.
    writing: Arc<Mutex<()>>,
}

#[derive(Default)]
struct State {
    /// The position still to be written.
    unsaved: Option<u64>,
    /// Whether a task that will write `unsaved` is waiting to start.
    queued: bool,
}

impl PositionSaver {
    pub(super) fn new(db: Arc<Database>) -> Self {
        Self {
            db,
            state: Arc::default(),
            writing: Arc::default(),
        }
    }

    /// Writes `position_nanosec` on a blocking thread and returns at once.
    /// Must be called from within the async runtime.
    pub(super) fn save(&self, position_nanosec: u64) {
        let mut state = self.state.lock();
        state.unsaved = Some(position_nanosec);
        if std::mem::replace(&mut state.queued, true) {
            return;
        }
        let saver = self.clone();
        tokio::task::spawn_blocking(move || saver.flush());
    }

    /// Writes whatever is still unsaved before returning. Blocks for as long as
    /// the database is busy, so it is for quitting, never for under the player
    /// lock.
    pub fn flush(&self) {
        let _writing = self.writing.lock();
        let position = {
            let mut state = self.state.lock();
            state.queued = false;
            state.unsaved.take()
        };
        let Some(position) = position else {
            return;
        };
        if let Err(e) = self.write(position) {
            log::warn!("Failed to save the playback position: {e}");
            // Kept for the next save or flush, unless a newer one arrived.
            self.state.lock().unsaved.get_or_insert(position);
        }
    }

    fn write(&self, position_nanosec: u64) -> anyhow::Result<()> {
        self.db.pool.get()?.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('last_position_nanosec', ?1)",
            [position_nanosec.to_string()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::super::tests::setup_test_db;
    use super::*;
    use crate::audio::AudioEngine;
    use crate::player::Player;

    fn saved(db: &Database) -> Option<String> {
        db.pool
            .get()
            .unwrap()
            .query_row(
                "SELECT value FROM app_state WHERE key = 'last_position_nanosec'",
                [],
                |row| row.get(0),
            )
            .ok()
    }

    /// The library scan once held the write lock for minutes, and Pause waited
    /// out `busy_timeout` saving the position before it touched the audio.
    #[tokio::test]
    async fn pause_and_save_do_not_wait_for_a_busy_database() {
        let (_temp_dir, db) = setup_test_db();
        let db = Arc::new(db);
        let player = Player::new(
            db.clone(),
            Arc::new(tokio::sync::Mutex::new(AudioEngine::new())),
        );

        let writer = db.pool.get().unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let started = Instant::now();
        player.persist_position(1);
        player.pause().await.unwrap();
        player.persist_position(2);
        assert!(started.elapsed() < Duration::from_secs(2));
        writer.execute_batch("ROLLBACK").unwrap();

        player.position_saver().flush();
        assert_eq!(saved(&db).as_deref(), Some("2"));
    }

    #[tokio::test]
    async fn a_failed_write_is_kept_for_the_next_flush() {
        let (_temp_dir, db) = setup_test_db();
        let db = Arc::new(db);
        let saver = PositionSaver::new(db.clone());

        let writer = db.pool.get().unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        saver.save(7);
        // Waits out `busy_timeout` and fails.
        saver.flush();
        writer.execute_batch("ROLLBACK").unwrap();

        saver.flush();
        assert_eq!(saved(&db).as_deref(), Some("7"));
    }
}
