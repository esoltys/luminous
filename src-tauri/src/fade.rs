//! Fade/crossfade settings persistence (#79) — read by both the
//! `commands::settings` IPC layer and `Player` directly. Lives here rather
//! than in `commands::settings` so `Player` doesn't have to reach up into
//! the IPC command layer for what's really just a settings read, mirroring
//! `loudness::get_settings`'s equivalent split for loudness normalization.

use crate::db::Database;
use crate::models::{CrossfadeMode, FadeSettings};
use std::collections::HashMap;

pub fn get_fade_settings_from_db(db: &Database) -> Result<FadeSettings, String> {
    let conn = db.pool.get().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT key, value FROM app_state WHERE key LIKE 'fade_%' OR key LIKE 'crossfade_%'",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;

    let mut map = HashMap::new();
    for (k, v) in rows.flatten() {
        map.insert(k, v);
    }

    let defaults = FadeSettings::default();
    Ok(FadeSettings {
        fade_pause_enabled: map
            .get("fade_pause_enabled")
            .map(|v| v == "true")
            .unwrap_or(defaults.fade_pause_enabled),
        fade_pause_duration_ms: map
            .get("fade_pause_duration_ms")
            .and_then(|v| v.parse().ok())
            .unwrap_or(defaults.fade_pause_duration_ms),
        // Settings saved before Automix only have the on/off key: on means Crossfade.
        crossfade_auto_mode: map
            .get("crossfade_auto_mode")
            .and_then(|v| CrossfadeMode::parse(v))
            .or_else(|| {
                map.get("crossfade_auto_enabled")
                    .map(|v| CrossfadeMode::from_legacy_enabled(v == "true"))
            })
            .unwrap_or(defaults.crossfade_auto_mode),
        crossfade_auto_duration_secs: map
            .get("crossfade_auto_duration_secs")
            .and_then(|v| v.parse().ok())
            .unwrap_or(defaults.crossfade_auto_duration_secs),
        crossfade_suppress_same_album: map
            .get("crossfade_suppress_same_album")
            .map(|v| v == "true")
            .unwrap_or(defaults.crossfade_suppress_same_album),
    }
    .clamped())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row that didn't come from the settings UI (hand-edited, migrated,
    /// or written by a future caller) is clamped on load, not applied as-is
    /// (#1249).
    #[test]
    fn out_of_range_rows_are_clamped_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        {
            let conn = db.pool.get().unwrap();
            conn.execute_batch(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES
                   ('fade_pause_duration_ms', '60000'),
                   ('crossfade_auto_duration_secs', '42.5');",
            )
            .unwrap();
        }
        let s = get_fade_settings_from_db(&db).unwrap();
        assert_eq!(s.fade_pause_duration_ms, 1000);
        assert_eq!(s.crossfade_auto_duration_secs, 16.0);
    }

    fn db_with(rows: &[(&str, &str)]) -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        {
            let conn = db.pool.get().unwrap();
            for (k, v) in rows {
                conn.execute(
                    "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
                    [k, v],
                )
                .unwrap();
            }
        }
        (dir, db)
    }

    /// Nobody is moved to Automix: the old on/off key maps to Off and Crossfade.
    #[test]
    fn the_legacy_on_off_key_maps_to_off_and_crossfade() {
        for (legacy, mode) in [
            ("true", CrossfadeMode::Crossfade),
            ("false", CrossfadeMode::Off),
        ] {
            let (_dir, db) = db_with(&[("crossfade_auto_enabled", legacy)]);
            assert_eq!(
                get_fade_settings_from_db(&db).unwrap().crossfade_auto_mode,
                mode
            );
        }
        let (_dir, db) = db_with(&[]);
        assert_eq!(
            get_fade_settings_from_db(&db).unwrap().crossfade_auto_mode,
            CrossfadeMode::Off
        );
    }

    #[test]
    fn the_mode_key_wins_over_the_legacy_key_and_unknown_values_fall_back() {
        let (_dir, db) = db_with(&[
            ("crossfade_auto_mode", "automix"),
            ("crossfade_auto_enabled", "false"),
        ]);
        assert_eq!(
            get_fade_settings_from_db(&db).unwrap().crossfade_auto_mode,
            CrossfadeMode::Automix
        );
        // A value from a newer build is not understood: the legacy key decides.
        let (_dir, db) = db_with(&[
            ("crossfade_auto_mode", "wizard"),
            ("crossfade_auto_enabled", "true"),
        ]);
        assert_eq!(
            get_fade_settings_from_db(&db).unwrap().crossfade_auto_mode,
            CrossfadeMode::Crossfade
        );
    }

    /// What `set_fade_settings` writes reads back as the same mode, and the legacy key stays in
    /// step for older builds.
    #[test]
    fn every_mode_round_trips_through_the_stored_pairs() {
        for mode in [
            CrossfadeMode::Off,
            CrossfadeMode::Crossfade,
            CrossfadeMode::Automix,
        ] {
            let settings = FadeSettings {
                crossfade_auto_mode: mode,
                ..FadeSettings::default()
            };
            let pairs = crate::commands::settings::fade_pairs(&settings);
            let rows: Vec<(&str, String)> = pairs.into_iter().collect();
            let refs: Vec<(&str, &str)> = rows.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let (_dir, db) = db_with(&refs);
            assert_eq!(
                get_fade_settings_from_db(&db).unwrap().crossfade_auto_mode,
                mode
            );
            let legacy = rows
                .iter()
                .find(|(k, _)| *k == "crossfade_auto_enabled")
                .unwrap();
            assert_eq!(legacy.1, (mode != CrossfadeMode::Off).to_string());
        }
    }
}
