//! Rules shared by the weekly charts (Top albums, Top stations): where a week
//! begins, which week a chart shows, and how an entry's movement is named.

/// Whether the user's `week_start` setting begins weeks on Sunday (the default).
pub(crate) fn week_starts_sunday(conn: &rusqlite::Connection) -> bool {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = 'week_start'",
        [],
        |row| row.get::<_, String>(0),
    )
    .map(|v| v == "sunday")
    .unwrap_or(true)
}

/// The calendar week containing `now`, as seen in the user's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChartWeek {
    /// The week's first calendar date, encoded as that date's UTC midnight.
    /// A time-zone-independent key for `album_chart_history` (so the prior
    /// week is always exactly seven days earlier, across DST) that
    /// the frontend renders as a date with `timeZone: "UTC"`.
    pub(crate) period_start: i64,
    /// The instant the week began: local midnight on that first date. Plays
    /// at or after this count toward the week.
    pub(crate) starts_at: i64,
}

/// Round `now` down to the most recent Sunday or Monday (per `start_sunday`)
/// on the local calendar of `tz`. Using the UTC calendar instead rolls the
/// chart into next week early (or late) by the zone's UTC offset.
pub(crate) fn chart_week(now: i64, start_sunday: bool, tz: &jiff::tz::TimeZone) -> ChartWeek {
    use jiff::{civil, Span, Timestamp};
    // An unrepresentable `now` falls back to the epoch's calendar day.
    let today = Timestamp::from_second(now)
        .map(|ts| tz.to_datetime(ts).date())
        .unwrap_or_else(|_| civil::date(1970, 1, 1));
    let weekday = today.weekday();
    let days_back = if start_sunday {
        weekday.to_sunday_zero_offset()
    } else {
        weekday.to_monday_zero_offset()
    };
    let first_day = today
        .checked_sub(Span::new().days(i64::from(days_back)))
        .unwrap_or(today);
    let period_start =
        crate::clock::day_start_in_tz(first_day, &jiff::tz::TimeZone::UTC).unwrap_or(0);
    let starts_at = crate::clock::day_start_in_tz(first_day, tz).unwrap_or(period_start);
    ChartWeek {
        period_start,
        starts_at,
    }
}

/// The week a chart shows, with its entries as ranked by `rank(from, to)`
/// over plays in `[from, to)`: the running week (#2480), so the chart follows
/// what's playing now. While the running week has nothing to chart, as early
/// on its first day, it shows the last completed week instead, so a new week
/// doesn't start with an empty chart. When neither has entries, the result is
/// last week with none.
pub(crate) fn charted_week<T, E>(
    now: i64,
    start_sunday: bool,
    tz: &jiff::tz::TimeZone,
    mut rank: impl FnMut(i64, i64) -> Result<Vec<T>, E>,
) -> Result<(ChartWeek, Vec<T>), E> {
    let current = chart_week(now, start_sunday, tz);
    let ranked = rank(current.starts_at, i64::MAX)?;
    if !ranked.is_empty() {
        return Ok((current, ranked));
    }
    let last = chart_week(current.starts_at - 1, start_sunday, tz);
    let ranked = rank(last.starts_at, current.starts_at)?;
    Ok((last, ranked))
}

/// How a chart entry at `rank` moved since the week before: "new", "reentry"
/// (off last week's chart but on an earlier one), "rising", "falling" or
/// "steady". The frontend words each of these.
pub(crate) fn chart_movement(
    rank: i32,
    previous_rank: Option<i32>,
    charted_before: bool,
) -> &'static str {
    match previous_rank {
        None if charted_before => "reentry",
        None => "new",
        Some(prev) if prev > rank => "rising",
        Some(prev) if prev < rank => "falling",
        Some(_) => "steady",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week_of(now: i64, start_sunday: bool, offset_hours: i32) -> (i64, i64) {
        let tz = jiff::tz::TimeZone::fixed(jiff::tz::offset(offset_hours as i8));
        let w = chart_week(now, start_sunday, &tz);
        (w.period_start, w.starts_at)
    }

    #[test]
    fn test_chart_week_rounds_down_to_monday() {
        // Wed 2024-01-10 12:00:00 UTC -> Mon 2024-01-08.
        assert_eq!(
            week_of(1_704_888_000, false, 0),
            (1_704_672_000, 1_704_672_000)
        );
        // Exactly a Monday midnight is its own week start.
        assert_eq!(
            week_of(1_704_672_000, false, 0),
            (1_704_672_000, 1_704_672_000)
        );
        // Sun 2024-01-14 23:59:59 UTC is still the same week as the above Monday.
        assert_eq!(
            week_of(1_705_276_799, false, 0),
            (1_704_672_000, 1_704_672_000)
        );
    }

    #[test]
    fn test_chart_week_rounds_down_to_sunday() {
        // Sun 2024-01-07 00:00:00 UTC is its own (Sunday-based) week start.
        assert_eq!(
            week_of(1_704_585_600, true, 0),
            (1_704_585_600, 1_704_585_600)
        );
        // Wed 2024-01-10 12:00:00 UTC -> Sun 2024-01-07.
        assert_eq!(
            week_of(1_704_888_000, true, 0),
            (1_704_585_600, 1_704_585_600)
        );
        // Sat 2024-01-13 23:59:59 UTC is still the same Sunday-based week.
        assert_eq!(
            week_of(1_705_190_399, true, 0),
            (1_704_585_600, 1_704_585_600)
        );
    }

    #[test]
    fn test_chart_week_uses_local_calendar_west_of_utc() {
        // Sat 2026-09-26 22:34 at UTC-7 is already Sun 2026-09-27 05:34 UTC,
        // but the local week (Sunday-based) still began Sun 2026-09-20.
        let now = 1_790_487_240; // 2026-09-27T05:34:00Z
        let sep_20 = 1_789_862_400; // 2026-09-20T00:00:00Z
        assert_eq!(week_of(now, true, -7), (sep_20, sep_20 + 7 * 3600));
    }

    #[test]
    fn test_charted_week_prefers_the_running_week() {
        let utc = jiff::tz::TimeZone::UTC;
        let monday = 1_704_672_000; // Mon 2024-01-08 00:00 UTC
        let last_monday = monday - 7 * 86_400;
        let now = monday + 3_600;
        let ranked_in = |weeks: &[i64]| {
            let weeks = weeks.to_vec();
            move |from: i64, _to: i64| -> Result<Vec<i64>, ()> {
                Ok(weeks.iter().copied().filter(|w| *w == from).collect())
            }
        };

        let (week, items) =
            charted_week(now, false, &utc, ranked_in(&[last_monday, monday])).unwrap();
        assert_eq!((week.starts_at, items), (monday, vec![monday]));

        // An empty running week falls back to last week, even if that's empty.
        let (week, items) = charted_week(now, false, &utc, ranked_in(&[last_monday])).unwrap();
        assert_eq!((week.starts_at, items), (last_monday, vec![last_monday]));
        let (week, items) = charted_week(now, false, &utc, ranked_in(&[])).unwrap();
        assert_eq!((week.starts_at, items), (last_monday, vec![]));
    }

    #[test]
    fn test_chart_week_uses_local_calendar_east_of_utc() {
        // Sat 2026-09-26 15:00 UTC is already Sun 2026-09-27 01:00 at UTC+10,
        // so a new Sunday-based week has begun locally.
        let now = 1_790_434_800; // 2026-09-26T15:00:00Z
        let sep_27 = 1_790_467_200; // 2026-09-27T00:00:00Z
        assert_eq!(week_of(now, true, 10), (sep_27, sep_27 - 10 * 3600));
    }
}
