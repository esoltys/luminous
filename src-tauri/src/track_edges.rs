//! Stored intro/outro analysis for Automix transitions (#2762, epic #2761).
//!
//! `song_track_edges` holds one serialized [`TrackEdges`] per song and file version, the same way
//! `song_musical_analysis` holds tempo/key. It is filled by the waveform decode the player already
//! does for the current and next track (see `waveform::decode_and_cache`), never by a background
//! reader, so only tracks that are actually about to play are analysed. It never touches
//! `songs.bpm` or `songs.initial_key` and is independent of the tempo/key detection setting.
//!
//! A song with no row, a stale row (its file changed) or a row from an older estimator reads as
//! `None`, which the planner treats exactly like a track that has no pulse: both are the plain
//! crossfade, neither is an error.

use crate::models::CrossfadeMode;
use luminous_analysis::{TrackEdges, EDGE_ANALYSIS_VERSION};
use rusqlite::{params, Connection, OptionalExtension};

/// Whether Automix is on, so upcoming tracks are worth the extra analysis. Off by default. The
/// Automix mode of the automatic crossfade setting (#2765) turns it on.
pub fn analysis_enabled(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = 'crossfade_auto_mode'",
        [],
        |row| row.get::<_, String>(0),
    )
    .is_ok_and(|v| CrossfadeMode::parse(&v) == Some(CrossfadeMode::Automix))
}

/// Whether this song's edges should be analysed now: Automix is on, it has no current analysis,
/// and it is a whole file. The analysis reads the whole file, so it would describe the wrong
/// audio for a CUE-sheet track, which is a slice of one and gets the plain crossfade anyway.
pub fn wanted(conn: &Connection, song_id: i64) -> bool {
    analysis_enabled(conn)
        && !is_cue_slice(conn, song_id).unwrap_or(true)
        && needs_analysis(conn, song_id).unwrap_or(false)
}

fn is_cue_slice(conn: &Connection, song_id: i64) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT COALESCE(beginning_nanosec, 0) > 0 OR COALESCE(end_nanosec, 0) > 0
         FROM songs WHERE id = ?1",
        [song_id],
        |row| row.get(0),
    )
}

/// Stores the analysis for the song's current file version, replacing any earlier one.
pub fn record(conn: &Connection, song_id: i64, edges: &TrackEdges) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO song_track_edges (song_id, mtime, filesize, version, edges)
         VALUES (?1, (SELECT mtime FROM songs WHERE id = ?1), (SELECT filesize FROM songs WHERE id = ?1), ?2, ?3)
         ON CONFLICT(song_id) DO UPDATE SET
            mtime = excluded.mtime,
            filesize = excluded.filesize,
            version = excluded.version,
            edges = excluded.edges",
        params![song_id, EDGE_ANALYSIS_VERSION, serde_json::to_string(edges)?],
    )?;
    Ok(())
}

/// The song's edges, if a current analysis of its current file is stored.
pub fn load(conn: &Connection, song_id: i64) -> rusqlite::Result<Option<TrackEdges>> {
    let json: Option<String> = conn
        .query_row(
            &format!(
                "SELECT a.edges FROM song_track_edges a JOIN songs s ON s.id = a.song_id
                 WHERE a.song_id = ?1 AND a.version = ?2 AND {fresh}",
                fresh = crate::db::sql_stamp_fresh("a")
            ),
            params![song_id, EDGE_ANALYSIS_VERSION],
            |row| row.get(0),
        )
        .optional()?;
    // A row this build cannot read (written by a newer one) is a miss, not an error.
    Ok(json.and_then(|json| serde_json::from_str(&json).ok()))
}

/// Whether the song still lacks a current analysis of its current file.
pub fn needs_analysis(conn: &Connection, song_id: i64) -> rusqlite::Result<bool> {
    Ok(load(conn, song_id)?.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use luminous_analysis::EdgeAnalysis;

    fn setup() -> (tempfile::TempDir, Database, i64) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (path, unavailable, source, mtime, filesize, added)
             VALUES ('/music/a.flac', 0, ?1, 10, 500, 1)",
            params![crate::models::SongSource::LocalFile as i32],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        drop(conn);
        (dir, db, id)
    }

    fn edges() -> TrackEdges {
        let edge = EdgeAnalysis {
            beat_grid: Some(luminous_analysis::BeatGrid {
                anchor_ms: 1_250.0,
                period_ms: 500.0,
            }),
            beat_confidence: 0.9,
            energy: vec![0.1, 0.2],
        };
        TrackEdges {
            duration_ms: 200_000,
            music_start_ms: 1_000,
            intro: edge.clone(),
            music_end_ms: 198_000,
            outro: edge,
        }
    }

    #[test]
    fn a_cue_slice_is_never_analysed() {
        let (_dir, db, id) = setup();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('crossfade_auto_mode', 'automix')",
            [],
        )
        .unwrap();
        assert!(wanted(&conn, id));
        conn.execute(
            "UPDATE songs SET end_nanosec = 90000000000 WHERE id = ?1",
            [id],
        )
        .unwrap();
        assert!(!wanted(&conn, id));
    }

    #[test]
    fn a_stored_analysis_reads_back() {
        let (_dir, db, id) = setup();
        let conn = db.pool.get().unwrap();
        assert!(needs_analysis(&conn, id).unwrap());
        record(&conn, id, &edges()).unwrap();
        assert_eq!(load(&conn, id).unwrap(), Some(edges()));
        assert!(!needs_analysis(&conn, id).unwrap());
    }

    #[test]
    fn a_changed_file_or_older_estimator_needs_a_new_analysis() {
        let (_dir, db, id) = setup();
        let conn = db.pool.get().unwrap();
        record(&conn, id, &edges()).unwrap();

        conn.execute("UPDATE song_track_edges SET version = 0", [])
            .unwrap();
        assert!(needs_analysis(&conn, id).unwrap());

        record(&conn, id, &edges()).unwrap();
        conn.execute("UPDATE songs SET mtime = 11 WHERE id = ?1", params![id])
            .unwrap();
        assert!(needs_analysis(&conn, id).unwrap());
    }

    #[test]
    fn an_unreadable_row_is_a_miss() {
        let (_dir, db, id) = setup();
        let conn = db.pool.get().unwrap();
        record(&conn, id, &edges()).unwrap();
        conn.execute("UPDATE song_track_edges SET edges = '{\"future\":1}'", [])
            .unwrap();
        assert_eq!(load(&conn, id).unwrap(), None);
    }

    #[test]
    fn rows_leave_with_their_song() {
        let (_dir, db, id) = setup();
        let conn = db.pool.get().unwrap();
        record(&conn, id, &edges()).unwrap();
        conn.execute("DELETE FROM songs WHERE id = ?1", params![id])
            .unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM song_track_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn analysis_is_off_until_automix_is_on() {
        let (_dir, db, _) = setup();
        let conn = db.pool.get().unwrap();
        assert!(!analysis_enabled(&conn));
        for (mode, enabled) in [("crossfade", false), ("off", false), ("automix", true)] {
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('crossfade_auto_mode', ?1)",
                [mode],
            )
            .unwrap();
            assert_eq!(analysis_enabled(&conn), enabled, "{mode}");
        }
    }
}
