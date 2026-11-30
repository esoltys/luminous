//! Radio listening time and the weekly "Top stations" chart (#2470).
//!
//! `radio_listening` holds seconds listened per station per UTC hour, keyed by
//! station uuid rather than `songs.id` so history survives the pruning of
//! unreferenced station rows. It is separate from `play_history`: a live stream
//! has no completed "play", and song stats must not see it.
//!
//! The chart needs no snapshot table: every week is ranked from the raw hours.

use crate::radio_directory::{find_station, RadioDirectoryStation};
use crate::weekly_chart::{chart_movement, chart_week, charted_week, week_starts_sunday};
use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

/// Listening a station needs within a week to chart, so that sampling a
/// stream for a few seconds doesn't count.
const MIN_CHART_SECONDS: i64 = 60;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TopStation {
    pub station: RadioDirectoryStation,
    /// Rank in the week before the charted one, if it charted then.
    pub previous_rank: Option<i32>,
    /// Weeks up to and including the charted one that this station charted.
    pub weeks_on_chart: i32,
    /// As on the album chart; see `weekly_chart::chart_movement`.
    pub movement: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct TopStationsChart {
    /// UTC midnight of the charted week's first date; `None` when empty.
    pub period_start: Option<i64>,
    /// Ranked, most listened first.
    pub items: Vec<TopStation>,
}

/// Adds `seconds` of listening at `now` to the station behind `song_id`.
/// Anything that isn't a station is left alone.
pub fn record_listening(conn: &Connection, song_id: i64, seconds: i64, now: i64) -> Result<()> {
    let sources_sql = &*crate::models::LIVE_STREAM_SOURCES_SQL;
    let scheme = crate::media_source::RADIO_URI_SCHEME;
    conn.execute(
        &format!(
            "INSERT INTO radio_listening (stationuuid, hour_start, seconds)
             SELECT SUBSTR(path, ?1), ?2, ?3 FROM songs
             WHERE id = ?4 AND source IN ({sources_sql}) AND path LIKE (?5 || '%')
             ON CONFLICT (stationuuid, hour_start)
             DO UPDATE SET seconds = seconds + excluded.seconds"
        ),
        params![
            scheme.len() as i64 + 1,
            now - now.rem_euclid(3_600),
            seconds,
            song_id,
            scheme
        ],
    )?;
    Ok(())
}

/// Forgets all station listening, as part of clearing play history.
pub fn clear_listening(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM radio_listening", [])?;
    Ok(())
}

/// The most listened stations of the week `weekly_chart::charted_week` picks
/// (the running week, per the `week_start` setting). Stations that no longer
/// resolve are left out.
pub fn top_stations(
    conn: &Connection,
    limit: usize,
    hide_unsupported: bool,
) -> Result<TopStationsChart> {
    top_stations_at(
        conn,
        limit,
        hide_unsupported,
        crate::clock::unix_now(),
        &crate::clock::local_tz(),
    )
}

fn top_stations_at(
    conn: &Connection,
    limit: usize,
    hide_unsupported: bool,
    now: i64,
    tz: &jiff::tz::TimeZone,
) -> Result<TopStationsChart> {
    let start_sunday = week_starts_sunday(conn);
    let mut stations = HashMap::new();
    let mut rank = |from: i64, to: i64| -> Result<Vec<RadioDirectoryStation>> {
        rank_between(conn, from, to, limit, hide_unsupported, &mut stations)
    };

    let (week, ranked) = charted_week(now, start_sunday, tz, &mut rank)?;
    if ranked.is_empty() {
        return Ok(TopStationsChart::default());
    }

    let first_hour: i64 =
        conn.query_row("SELECT MIN(hour_start) FROM radio_listening", [], |r| {
            r.get(0)
        })?;
    let mut previous_ranks: HashMap<String, i32> = HashMap::new();
    let mut earlier_weeks: HashMap<String, i32> = HashMap::new();
    let mut later_start = week.starts_at;
    let mut weeks_back = 1;
    while later_start > first_hour {
        let earlier = chart_week(later_start - 1, start_sunday, tz);
        for (i, station) in rank(earlier.starts_at, later_start)?
            .into_iter()
            .enumerate()
        {
            if weeks_back == 1 {
                previous_ranks.insert(station.stationuuid.clone(), i as i32 + 1);
            }
            *earlier_weeks.entry(station.stationuuid).or_default() += 1;
        }
        later_start = earlier.starts_at;
        weeks_back += 1;
    }

    let items = ranked
        .into_iter()
        .enumerate()
        .map(|(i, station)| {
            let position = i as i32 + 1;
            let previous_rank = previous_ranks.get(&station.stationuuid).copied();
            let earlier = earlier_weeks
                .get(&station.stationuuid)
                .copied()
                .unwrap_or(0);
            let movement = chart_movement(position, previous_rank, earlier > 0);
            TopStation {
                station,
                previous_rank,
                weeks_on_chart: earlier + 1,
                movement: movement.to_string(),
            }
        })
        .collect();

    Ok(TopStationsChart {
        period_start: Some(week.period_start),
        items,
    })
}

/// The top `limit` displayable stations by time listened in `[from, to)`.
/// `stations` caches lookups across the weeks of one chart.
fn rank_between(
    conn: &Connection,
    from: i64,
    to: i64,
    limit: usize,
    hide_unsupported: bool,
    stations: &mut HashMap<String, Option<RadioDirectoryStation>>,
) -> Result<Vec<RadioDirectoryStation>> {
    let mut stmt = conn.prepare_cached(
        "SELECT stationuuid FROM radio_listening
         WHERE hour_start >= ?1 AND hour_start < ?2
         GROUP BY stationuuid
         HAVING SUM(seconds) >= ?3
         ORDER BY SUM(seconds) DESC, MAX(hour_start) DESC, stationuuid",
    )?;
    let uuids = stmt
        .query_map(params![from, to, MIN_CHART_SECONDS], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut ranked = Vec::new();
    for uuid in uuids {
        if ranked.len() == limit {
            break;
        }
        let station = match stations.get(&uuid) {
            Some(cached) => cached.clone(),
            None => {
                let found = find_station(conn, &uuid)?;
                stations.insert(uuid, found.clone());
                found
            }
        };
        ranked.extend(station.filter(|s| !hide_unsupported || s.playable));
    }
    Ok(ranked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::radio_directory::{gc_unreferenced_stations, upsert_stream_station};

    const DAY: i64 = 86_400;
    /// Monday 2024-01-01 00:00 UTC.
    const MONDAY: i64 = 1_704_067_200;

    fn test_db() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().to_path_buf()).unwrap();
        db.pool
            .get()
            .unwrap()
            .execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('week_start', 'monday')",
                [],
            )
            .unwrap();
        (dir, db)
    }

    fn station(conn: &Connection, name: &str) -> i64 {
        let url = format!("http://ice.example/{name}");
        upsert_stream_station(conn, &url, Some(name), None)
            .unwrap()
            .id
    }

    fn chart(conn: &Connection, now: i64) -> TopStationsChart {
        top_stations_at(conn, 10, false, now, &jiff::tz::TimeZone::UTC).unwrap()
    }

    fn names(chart: &TopStationsChart) -> Vec<&str> {
        chart
            .items
            .iter()
            .map(|i| i.station.name.as_str())
            .collect()
    }

    #[test]
    fn ranks_the_running_week_by_time_listened() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let (short, long, next) = (
            station(&conn, "Short"),
            station(&conn, "Long"),
            station(&conn, "Next"),
        );
        record_listening(&conn, short, 90, MONDAY).unwrap();
        // Accumulates across calls, within an hour and across hours.
        record_listening(&conn, long, 60, MONDAY + 10).unwrap();
        record_listening(&conn, long, 30, MONDAY + 20).unwrap();
        record_listening(&conn, long, 30, MONDAY + DAY).unwrap();

        let top = chart(&conn, MONDAY + 2 * DAY);
        assert_eq!(top.period_start, Some(MONDAY));
        assert_eq!(names(&top), vec!["Long", "Short"]);
        assert_eq!(top.items[0].movement, "new");

        // Once the next week has listening, it is the chart.
        record_listening(&conn, next, 500, MONDAY + 7 * DAY).unwrap();
        let top = chart(&conn, MONDAY + 7 * DAY + 3_600);
        assert_eq!(top.period_start, Some(MONDAY + 7 * DAY));
        assert_eq!(names(&top), vec!["Next"]);
    }

    #[test]
    fn shows_last_week_until_the_running_week_has_something() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let id = station(&conn, "Groove");
        record_listening(&conn, id, 59, MONDAY).unwrap();
        assert_eq!(chart(&conn, MONDAY + DAY), TopStationsChart::default());

        record_listening(&conn, id, 1, MONDAY + 5).unwrap();
        let top = chart(&conn, MONDAY + DAY);
        assert_eq!(top.period_start, Some(MONDAY));
        assert_eq!(names(&top), vec!["Groove"]);

        // A new week with no listening yet still shows the week that ended.
        let top = chart(&conn, MONDAY + 7 * DAY + 3_600);
        assert_eq!(top.period_start, Some(MONDAY));
        assert_eq!(names(&top), vec!["Groove"]);
    }

    #[test]
    fn reports_movement_and_weeks_on_chart() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        let (a, b, c) = (
            station(&conn, "A"),
            station(&conn, "B"),
            station(&conn, "C"),
        );
        // Week 1: C. Week 2: A then B. Week 3: B, A, C.
        record_listening(&conn, c, 100, MONDAY).unwrap();
        record_listening(&conn, a, 200, MONDAY + 7 * DAY).unwrap();
        record_listening(&conn, b, 100, MONDAY + 7 * DAY).unwrap();
        record_listening(&conn, b, 300, MONDAY + 14 * DAY).unwrap();
        record_listening(&conn, a, 200, MONDAY + 14 * DAY).unwrap();
        record_listening(&conn, c, 100, MONDAY + 14 * DAY).unwrap();

        let top = chart(&conn, MONDAY + 15 * DAY);
        let rows: Vec<_> = top
            .items
            .iter()
            .map(|i| {
                (
                    i.station.name.as_str(),
                    i.movement.as_str(),
                    i.previous_rank,
                    i.weeks_on_chart,
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("B", "rising", Some(2), 2),
                ("A", "falling", Some(1), 2),
                ("C", "reentry", None, 2),
            ]
        );
    }

    #[test]
    fn ignores_library_songs_and_drops_stations_that_no_longer_resolve() {
        let (_dir, db) = test_db();
        let conn = db.pool.get().unwrap();
        conn.execute(
            "INSERT INTO songs (path, source) VALUES ('/music/a.flac', 1)",
            [],
        )
        .unwrap();
        record_listening(&conn, conn.last_insert_rowid(), 500, MONDAY).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM radio_listening", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);

        let id = station(&conn, "Gone");
        record_listening(&conn, id, 500, MONDAY).unwrap();
        gc_unreferenced_stations(&conn, 0, None).unwrap();
        assert!(chart(&conn, MONDAY + DAY).items.is_empty());

        // History is keyed by uuid, so pruning the row doesn't erase it.
        let kept: i64 = conn
            .query_row("SELECT SUM(seconds) FROM radio_listening", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 500);
    }
}
