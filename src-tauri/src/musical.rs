//! Detected tempo and key: storage rules and the background worker (#1943).
//!
//! Detection is opt-in (`detect_tempo_and_key`, off by default): neither the background worker nor
//! the waveform decode computes anything for it until the user turns it on. Turning it off stops
//! new detection but keeps values already filled in.
//!
//! `songs.bpm` and `songs.initial_key` hold whatever the file's tags say. Detection only ever
//! *fills gaps*: a value a tag (or the user) supplied is never overwritten. The
//! `song_musical_analysis` table remembers which values were detected, so the Tag Editor can show
//! them as estimates, and which file version was analysed, so each file is analysed once.
//! Saving tags from the Tag Editor makes the song user-curated (see [`mark_user_curated`]): its
//! values, including deliberately empty ones, are left alone by detection until its file changes
//! on disk.

use crate::db::Database;
use crate::models::local_song_where;
use luminous_analysis::MusicalAnalysis;
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Whether the user has turned on tempo/key detection (Settings → General). Off by default, since
/// it reads every song missing those tags once.
pub fn detection_enabled(conn: &Connection) -> bool {
    crate::commands::settings::read_bool_pref(conn, "detect_tempo_and_key", false)
}

/// Bump when the estimators change enough that earlier results should be recomputed.
pub const MUSICAL_ANALYSIS_VERSION: i64 = 4;

/// Which of a song's values were detected rather than tagged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DetectedFlags {
    pub bpm: bool,
    pub key: bool,
}

/// The flags for a song, `false`/`false` if it was never analysed or its file changed since
/// (a rescan may have replaced the detected values with the file's own tags).
pub fn detected_flags(conn: &Connection, song_id: i64) -> rusqlite::Result<DetectedFlags> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT a.bpm_detected, a.key_detected FROM song_musical_analysis a
                 JOIN songs s ON s.id = a.song_id
                 WHERE a.song_id = ?1 AND {fresh}",
                fresh = crate::db::sql_stamp_fresh("a")
            ),
            params![song_id],
            |row| {
                Ok(DetectedFlags {
                    bpm: row.get::<_, i64>(0)? != 0,
                    key: row.get::<_, i64>(1)? != 0,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

/// Stores `analysis` for the song: fills `bpm` / `initial_key` where the song has no value (or
/// where its value is an earlier detection) and records the analysis, so the song is not
/// analysed again until its file changes. An analysis with nothing in it is still recorded.
pub fn record_analysis(
    conn: &Connection,
    song_id: i64,
    analysis: &MusicalAnalysis,
) -> rusqlite::Result<()> {
    if is_curated(conn, song_id)? {
        return Ok(());
    }
    let previous = detected_flags(conn, song_id)?;

    let bpm_written = match analysis.bpm {
        Some(bpm) => {
            conn.execute(
                "UPDATE songs SET bpm = ?1 WHERE id = ?2 AND (bpm IS NULL OR bpm <= 0 OR ?3)",
                params![bpm, song_id, previous.bpm],
            )? > 0
        }
        None => false,
    };
    let key_written = match &analysis.key {
        Some(key) => {
            conn.execute(
                "UPDATE songs SET initial_key = ?1
                 WHERE id = ?2 AND (initial_key IS NULL OR TRIM(initial_key) = '' OR ?3)",
                params![key.standard(), song_id, previous.key],
            )? > 0
        }
        None => false,
    };

    upsert_marker(
        conn,
        song_id,
        false,
        DetectedFlags {
            // A value detected earlier and not re-estimated this time is still a detection.
            bpm: bpm_written || (previous.bpm && analysis.bpm.is_none()),
            key: key_written || (previous.key && analysis.key.is_none()),
        },
    )
}

/// The user has set (or deliberately cleared) this song's tags: whatever is there is theirs, and
/// detection must not fill or replace it. Call after any Tag Editor save.
pub fn mark_user_curated(conn: &Connection, song_id: i64) -> rusqlite::Result<()> {
    upsert_marker(conn, song_id, true, DetectedFlags::default())
}

/// Whether the user's own tags for this song are current (set on its present file version).
fn is_curated(conn: &Connection, song_id: i64) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT a.curated FROM song_musical_analysis a JOIN songs s ON s.id = a.song_id
                 WHERE a.song_id = ?1 AND {fresh}",
                fresh = crate::db::sql_stamp_fresh("a")
            ),
            params![song_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(0)
        != 0)
}

/// [`mark_user_curated`] for a song identified by path; a path not in the library is a no-op.
pub fn mark_user_curated_by_path(conn: &Connection, path: &str) {
    let id: Option<i64> = conn
        .query_row("SELECT id FROM songs WHERE path = ?1", params![path], |r| {
            r.get(0)
        })
        .optional()
        .unwrap_or(None);
    if let Some(id) = id {
        let _ = mark_user_curated(conn, id);
    }
}

/// Clears the tempo/key of `song` that were detected rather than tagged, so writing the song's
/// tags back to its file never turns an estimate into a tag the user didn't choose.
pub fn strip_detected(conn: &Connection, song: &mut crate::models::Song) {
    let flags = detected_flags(conn, song.id).unwrap_or_default();
    if flags.bpm {
        song.bpm = None;
    }
    if flags.key {
        song.initial_key = None;
    }
}

fn upsert_marker(
    conn: &Connection,
    song_id: i64,
    curated: bool,
    flags: DetectedFlags,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO song_musical_analysis
            (song_id, mtime, filesize, version, bpm_detected, key_detected, curated)
         VALUES (?1, (SELECT mtime FROM songs WHERE id = ?1), (SELECT filesize FROM songs WHERE id = ?1), ?2, ?3, ?4, ?5)
         ON CONFLICT(song_id) DO UPDATE SET
            mtime = excluded.mtime,
            filesize = excluded.filesize,
            version = excluded.version,
            bpm_detected = excluded.bpm_detected,
            key_detected = excluded.key_detected,
            curated = excluded.curated",
        params![
            song_id,
            MUSICAL_ANALYSIS_VERSION,
            flags.bpm as i64,
            flags.key as i64,
            curated as i64
        ],
    )?;
    Ok(())
}

/// SQL condition (over `songs s` left-joined to `song_musical_analysis a`, with the current
/// version as `?1`) for a song that needs analysing: never analysed, its file changed since, or
/// analysed by an older version, unless the user has curated its tags on this file version.
fn needs_analysis_sql() -> String {
    format!(
        "({stale} OR (a.version != ?1 AND a.curated = 0))",
        stale = crate::db::sql_stamp_stale("a")
    )
}

/// Whether the song still lacks a current analysis (see [`needs_analysis_sql`]).
pub fn needs_analysis(conn: &Connection, song_id: i64) -> rusqlite::Result<bool> {
    conn.query_row(
        &format!(
            "SELECT {needs} FROM songs s
             LEFT JOIN song_musical_analysis a ON a.song_id = s.id
             WHERE s.id = ?2",
            needs = needs_analysis_sql()
        ),
        params![MUSICAL_ANALYSIS_VERSION, song_id],
        |row| row.get(0),
    )
}

/// Longest track the background worker decodes. Decoding buffers the whole file as mono PCM, so
/// long mixes, live sets and audiobooks are left alone (they are still analysed if played, like
/// their waveforms).
const MAX_BACKGROUND_TRACK_SECONDS: i64 = 10 * 60;

/// The songs worth decoding for tempo/key: local songs missing a tempo or key that are not yet
/// analysed, plus songs whose existing tempo or key was detected by an older estimator version
/// (and not user-curated), and short enough to decode in the background. Songs that already carry
/// both tags from file metadata are never decoded for this. Shared by the worker's queue and the
/// remaining-count shown in Settings, so the two cannot disagree.
fn eligible_where_sql() -> String {
    format!(
        "{local_where} AND s.path IS NOT NULL
         AND (s.bpm IS NULL OR s.bpm <= 0
              OR s.initial_key IS NULL OR TRIM(s.initial_key) = ''
              OR a.bpm_detected = 1 OR a.key_detected = 1)
         AND (s.length_nanosec IS NULL OR s.length_nanosec <= {max_nanos})",
        local_where = local_song_where("s"),
        max_nanos = MAX_BACKGROUND_TRACK_SECONDS * 1_000_000_000,
    )
}

fn candidates_sql(select: &str, tail: &str) -> String {
    format!(
        "SELECT {select} FROM songs s
         LEFT JOIN song_musical_analysis a ON a.song_id = s.id
         WHERE {eligible}
           AND {needs} {tail}",
        eligible = eligible_where_sql(),
        needs = needs_analysis_sql()
    )
}

fn next_song_to_analyze(
    conn: &Connection,
    skipped: &crate::background_reads::Skipped,
) -> rusqlite::Result<Option<(i64, String)>> {
    conn.query_row(
        &candidates_sql(
            "s.id, s.path",
            &format!(
                "AND {} ORDER BY s.added DESC, s.id DESC LIMIT 1",
                skipped.sql_excluding("s.id")
            ),
        ),
        params![MUSICAL_ANALYSIS_VERSION],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

/// Progress of tempo/key detection over eligible local songs.
pub fn progress(conn: &Connection) -> rusqlite::Result<crate::models::BackgroundTaskProgress> {
    conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN {needs} THEN 1 ELSE 0 END), 0)
             FROM songs s
             LEFT JOIN song_musical_analysis a ON a.song_id = s.id
             WHERE {eligible}",
            needs = needs_analysis_sql(),
            eligible = eligible_where_sql(),
        ),
        params![MUSICAL_ANALYSIS_VERSION],
        |row| {
            let total = row.get::<_, i64>(0)?.max(0) as u64;
            let remaining = row.get::<_, i64>(1)?.max(0) as u64;
            Ok(crate::models::BackgroundTaskProgress {
                remaining,
                total,
                ..Default::default()
            })
        },
    )
}

/// How many songs are still waiting for tempo/key detection.
pub fn remaining(conn: &Connection) -> rusqlite::Result<u64> {
    progress(conn).map(|p| p.remaining)
}

/// Background detection progress, emitted as `musical-analysis-progress`.
pub type MusicalAnalysisProgress = crate::models::BackgroundTaskProgress;

/// How often the library views are told about detected values while the worker is busy. Each
/// notice makes the UI reload the library, so this is deliberately infrequent; the final notice
/// when the backlog drains brings everything up to date.
const LIBRARY_REFRESH_INTERVAL: Duration = Duration::from_secs(120);

/// Background tempo/key detection for tracks lacking them, scheduled by
/// `crate::background_reads`. Decoded through the same pass that caches the waveforms, so each
/// file is read once for all of it. A file that can't be decoded is recorded as attempted, so it
/// isn't picked again.
pub struct MusicalReader {
    app: AppHandle,
    db: Arc<Database>,
    /// Songs analysed since the library views were last told.
    unannounced: bool,
    last_announce: Instant,
}

impl MusicalReader {
    pub fn new(app: AppHandle, db: Arc<Database>) -> Self {
        Self {
            app,
            db,
            unannounced: false,
            last_announce: Instant::now(),
        }
    }

    fn announce(&mut self) {
        let _ = self.app.emit("library-changed", ());
        self.unannounced = false;
        self.last_announce = Instant::now();
    }
}

impl crate::background_reads::BackgroundRead for MusicalReader {
    fn name(&self) -> &'static str {
        "tempo/key"
    }

    fn next(
        &mut self,
        conn: &Connection,
        skipped: &crate::background_reads::Skipped,
    ) -> rusqlite::Result<Option<(i64, String)>> {
        // Only grind through the backlog while the user has opted in.
        if !detection_enabled(conn) {
            return Ok(None);
        }
        next_song_to_analyze(conn, skipped)
    }

    fn read(
        &mut self,
        song_id: i64,
        path: &std::path::Path,
    ) -> crate::background_reads::ReadOutcome {
        use crate::background_reads::ReadOutcome;
        if let Err(e) = crate::waveform::analyze_song(&self.db, song_id, path) {
            log::debug!("Musical analysis skipped song {song_id}: {e}");
            // Remember the attempt so an undecodable file is not retried in a loop.
            let recorded = self.db.pool.get().ok().is_some_and(|conn| {
                record_analysis(
                    &conn,
                    song_id,
                    &MusicalAnalysis {
                        bpm: None,
                        key: None,
                    },
                )
                .is_ok()
            });
            if !recorded {
                return ReadOutcome::NothingStored;
            }
        }
        self.unannounced = true;
        if let Some(prog) = self.db.pool.get().ok().and_then(|c| progress(&c).ok()) {
            let _ = self.app.emit("musical-analysis-progress", prog);
        }
        if self.last_announce.elapsed() >= LIBRARY_REFRESH_INTERVAL {
            self.announce();
        }
        ReadOutcome::Stored
    }

    fn caught_up(&mut self) {
        if self.unannounced {
            self.announce();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luminous_analysis::KeySignature;

    fn setup() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        (dir, db)
    }

    fn add_song(db: &Database, bpm: Option<f32>, key: Option<&str>, mtime: i64) -> i64 {
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (path, unavailable, source, bpm, initial_key, mtime, added)
             VALUES (?1, 0, ?2, ?3, ?4, ?5, 1)",
            params![
                format!("/music/{mtime}-{bpm:?}-{key:?}.flac"),
                crate::models::SongSource::LocalFile as i32,
                bpm,
                key,
                mtime
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn values(db: &Database, id: i64) -> (Option<f32>, Option<String>) {
        db.pool
            .get()
            .unwrap()
            .query_row(
                "SELECT bpm, initial_key FROM songs WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    fn found(bpm: f32, key: &str) -> MusicalAnalysis {
        MusicalAnalysis {
            bpm: Some(bpm),
            key: KeySignature::parse(key),
        }
    }

    #[test]
    fn detection_is_off_until_the_user_turns_it_on() {
        let (_dir, db) = setup();
        let conn = db.pool.get().unwrap();
        assert!(!detection_enabled(&conn));
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('detect_tempo_and_key', 'true')",
            [],
        )
        .unwrap();
        assert!(detection_enabled(&conn));
    }

    #[test]
    fn fills_empty_values_and_marks_them_detected() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        record_analysis(&conn, id, &found(120.0, "Am")).unwrap();

        assert_eq!(values(&db, id), (Some(120.0), Some("Am".to_string())));
        assert_eq!(
            detected_flags(&conn, id).unwrap(),
            DetectedFlags {
                bpm: true,
                key: true
            }
        );
        assert!(!needs_analysis(&conn, id).unwrap());
    }

    #[test]
    fn never_overwrites_tagged_values() {
        let (_dir, db) = setup();
        let id = add_song(&db, Some(98.0), Some("8B"), 10);
        let conn = db.pool.get().unwrap();
        record_analysis(&conn, id, &found(120.0, "Am")).unwrap();

        assert_eq!(values(&db, id), (Some(98.0), Some("8B".to_string())));
        assert_eq!(detected_flags(&conn, id).unwrap(), DetectedFlags::default());
    }

    #[test]
    fn fills_only_the_missing_half() {
        let (_dir, db) = setup();
        let id = add_song(&db, Some(98.0), Some("  "), 10);
        let conn = db.pool.get().unwrap();
        record_analysis(&conn, id, &found(120.0, "C")).unwrap();

        assert_eq!(values(&db, id), (Some(98.0), Some("C".to_string())));
        assert_eq!(
            detected_flags(&conn, id).unwrap(),
            DetectedFlags {
                bpm: false,
                key: true
            }
        );
    }

    #[test]
    fn an_empty_analysis_is_recorded_so_it_is_not_repeated() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        assert!(needs_analysis(&conn, id).unwrap());
        record_analysis(
            &conn,
            id,
            &MusicalAnalysis {
                bpm: None,
                key: None,
            },
        )
        .unwrap();

        assert_eq!(values(&db, id), (None, None));
        assert!(!needs_analysis(&conn, id).unwrap());
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default()).unwrap(),
            None
        );
    }

    #[test]
    fn a_changed_file_is_analysed_again() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        record_analysis(&conn, id, &found(120.0, "Am")).unwrap();

        // A rescan picks up a modified file whose tags carry no tempo or key.
        conn.execute(
            "UPDATE songs SET bpm = NULL, initial_key = NULL, mtime = 20 WHERE id = ?1",
            params![id],
        )
        .unwrap();

        assert_eq!(detected_flags(&conn, id).unwrap(), DetectedFlags::default());
        assert!(needs_analysis(&conn, id).unwrap());
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(id)
        );
    }

    /// A song the background runner skipped this session is not offered
    /// again, so a file whose attempt couldn't be recorded isn't re-read in a
    /// loop (#2160).
    #[test]
    fn skipped_songs_are_not_offered() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        let mut skipped = crate::background_reads::Skipped::default();
        skipped.insert(id);
        assert_eq!(next_song_to_analyze(&conn, &skipped).unwrap(), None);
    }

    #[test]
    fn user_curated_songs_are_left_alone() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        record_analysis(&conn, id, &found(120.0, "Am")).unwrap();

        // The user clears the detected tempo in the Tag Editor and saves.
        conn.execute("UPDATE songs SET bpm = NULL WHERE id = ?1", params![id])
            .unwrap();
        mark_user_curated(&conn, id).unwrap();

        assert_eq!(detected_flags(&conn, id).unwrap(), DetectedFlags::default());
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default()).unwrap(),
            None
        );
        // Neither a decode for another reason nor a version bump refills the gap they left.
        record_analysis(&conn, id, &found(130.0, "Am")).unwrap();
        assert_eq!(values(&db, id).0, None);
        conn.execute("UPDATE song_musical_analysis SET version = 0", [])
            .unwrap();
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default()).unwrap(),
            None
        );

        // But a changed file starts over.
        conn.execute("UPDATE songs SET mtime = 99 WHERE id = ?1", params![id])
            .unwrap();
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(id)
        );
    }

    #[test]
    fn remaining_counts_only_what_the_worker_would_analyse() {
        let (_dir, db) = setup();
        add_song(&db, Some(100.0), Some("Am"), 10); // fully tagged: never queued
        let a = add_song(&db, None, None, 11);
        add_song(&db, Some(100.0), None, 12);
        let conn = db.pool.get().unwrap();
        assert_eq!(remaining(&conn).unwrap(), 2);

        record_analysis(&conn, a, &found(120.0, "Am")).unwrap();
        assert_eq!(remaining(&conn).unwrap(), 1);
    }

    #[test]
    fn very_long_tracks_are_not_decoded_in_the_background() {
        let (_dir, db) = setup();
        let long = add_song(&db, None, None, 10);
        let short = add_song(&db, None, None, 11);
        let conn = db.pool.get().unwrap();
        conn.execute(
            "UPDATE songs SET length_nanosec = ?2 WHERE id = ?1",
            params![long, 11 * 60 * 1_000_000_000i64],
        )
        .unwrap();
        conn.execute(
            "UPDATE songs SET length_nanosec = ?2 WHERE id = ?1",
            params![short, 200 * 1_000_000_000i64],
        )
        .unwrap();

        assert_eq!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(short)
        );
        assert_eq!(remaining(&conn).unwrap(), 1);
    }

    #[test]
    fn saving_tags_by_path_makes_the_song_user_curated() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        let path: String = conn
            .query_row("SELECT path FROM songs WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .unwrap();

        mark_user_curated_by_path(&conn, &path);
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default()).unwrap(),
            None
        );
        // An unknown path is a no-op, not an error.
        mark_user_curated_by_path(&conn, "/not/in/the/library.flac");
    }

    #[test]
    fn songs_with_both_tags_are_never_queued() {
        let (_dir, db) = setup();
        add_song(&db, Some(100.0), Some("Am"), 10);
        let missing = add_song(&db, Some(100.0), None, 11);
        let conn = db.pool.get().unwrap();
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(missing)
        );
    }

    #[test]
    fn detected_values_are_stripped_before_writing_tags() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, Some("Gm"), 10);
        let conn = db.pool.get().unwrap();
        record_analysis(&conn, id, &found(120.0, "Am")).unwrap();

        let mut song = conn
            .query_row(
                &format!(
                    "SELECT {} FROM songs WHERE id = ?1",
                    crate::collection::SONG_SELECT_COLS
                ),
                [id],
                crate::collection::row_to_song,
            )
            .unwrap();
        strip_detected(&conn, &mut song);
        assert_eq!(song.bpm, None);
        // The key was tagged, so it stays.
        assert_eq!(song.initial_key.as_deref(), Some("Gm"));
    }

    #[test]
    fn musical_staleness_on_filesize_change() {
        let (_dir, db) = setup();
        let id = add_song(&db, None, None, 10);
        let conn = db.pool.get().unwrap();
        conn.execute(
            "UPDATE songs SET filesize = 5000 WHERE id = ?1",
            params![id],
        )
        .unwrap();

        record_analysis(&conn, id, &found(120.0, "Am")).unwrap();
        assert!(!needs_analysis(&conn, id).unwrap());
        assert_eq!(
            detected_flags(&conn, id).unwrap(),
            DetectedFlags {
                bpm: true,
                key: true
            }
        );

        // Legacy NULL filesize on analysis row stays fresh when mtime matches.
        conn.execute(
            "UPDATE song_musical_analysis SET filesize = NULL WHERE song_id = ?1",
            params![id],
        )
        .unwrap();
        assert!(!needs_analysis(&conn, id).unwrap());

        // Matching filesize is fresh; changed filesize with same mtime invalidates it.
        conn.execute(
            "UPDATE song_musical_analysis SET filesize = 5000 WHERE song_id = ?1",
            params![id],
        )
        .unwrap();
        assert!(!needs_analysis(&conn, id).unwrap());

        conn.execute(
            "UPDATE songs SET filesize = 6000 WHERE id = ?1",
            params![id],
        )
        .unwrap();
        assert!(needs_analysis(&conn, id).unwrap());
        assert_eq!(detected_flags(&conn, id).unwrap(), DetectedFlags::default());
    }

    #[test]
    fn requeues_previously_detected_songs_on_version_bump() {
        let (_dir, db) = setup();
        let detected = add_song(&db, None, None, 10);
        let tagged = add_song(&db, Some(120.0), Some("Cm"), 10);
        let curated = add_song(&db, None, None, 11);
        let conn = db.pool.get().unwrap();

        record_analysis(&conn, detected, &found(88.0, "Am")).unwrap();
        record_analysis(&conn, curated, &found(95.0, "Dm")).unwrap();
        mark_user_curated(&conn, curated).unwrap();

        // Simulate both rows having been written by an earlier MUSICAL_ANALYSIS_VERSION.
        conn.execute(
            "UPDATE song_musical_analysis SET version = ?1",
            params![MUSICAL_ANALYSIS_VERSION - 1],
        )
        .unwrap();

        assert_eq!(remaining(&conn).unwrap(), 1);
        assert_eq!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(detected)
        );
        // Tagged and user-curated tracks are still excluded.
        assert_ne!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(tagged)
        );
        assert_ne!(
            next_song_to_analyze(&conn, &Default::default())
                .unwrap()
                .map(|s| s.0),
            Some(curated)
        );
    }
}
