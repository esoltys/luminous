//! Fresh releases engine (#2298).
//!
//! Fetches ListenBrainz's keyless fresh-releases feed at most once per day,
//! filters it to releases by artists in the user's library that are not yet
//! owned, ranks by 90-day artist plays and release date, and caches the result
//! in SQLite. Reads from the cache drop releases that have aged past
//! `DEFAULT_FRESH_RELEASES_DAYS`.
//!
//! Separated into a pure, deterministic core (`filter_and_rank_releases`) and
//! a stateful SQLite/network coordinator (`get_for_artist`, `dismiss_release`).

use crate::album_key::fold_key;
use crate::db::Database;
use luminous_remote::fresh_releases::{
    fetch_fresh_releases, FreshReleaseHit, DEFAULT_FRESH_RELEASES_DAYS,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

const DAILY_REFRESH_SECS: i64 = 24 * 60 * 60;
const FETCH_TIMEOUT: Duration = Duration::from_secs(8);
const NINETY_DAYS_SECS: i64 = 90 * 86_400;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FreshReleaseItem {
    pub release_group_mbid: String,
    pub release_mbid: Option<String>,
    pub release_name: String,
    pub artist_key: String,
    pub artist_name: String,
    pub artist_mbid: String,
    pub release_date: String,
    pub primary_type: Option<String>,
    pub artist_plays_90d: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreshReleaseResponse {
    pub items: Vec<FreshReleaseItem>,
    pub online_enabled: bool,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct LibraryArtistInfo {
    pub artist_key: String,
    pub artist_name: String,
    pub plays_90d: u64,
}

#[derive(Debug, Default)]
pub struct LibraryReleaseSnapshot {
    /// Lowercased artist MBID -> library artist metadata + 90-day play count.
    pub artist_by_mbid: HashMap<String, LibraryArtistInfo>,
    /// Lowercased `musicbrainz_release_group_id`s already in the library.
    pub owned_release_group_mbids: HashSet<String>,
    /// Folded `(artist_key, album_title)` pairs already in the library.
    pub owned_albums: HashSet<(String, String)>,
    /// Lowercased `release_group_mbid`s dismissed by the user.
    pub dismissed_mbids: HashSet<String>,
}

/// Filters ListenBrainz fresh releases to unowned, undismissed releases by
/// library artists, deduplicates by `release_group_mbid`, and ranks by 90-day
/// artist plays descending, then `release_date` descending.
pub fn filter_and_rank_releases(
    feed: &[FreshReleaseHit],
    snapshot: &LibraryReleaseSnapshot,
) -> Vec<FreshReleaseItem> {
    let mut seen_rg_mbids = HashSet::new();
    let mut results = Vec::new();

    for hit in feed {
        let rg_mbid = hit.release_group_mbid.trim().to_lowercase();
        if rg_mbid.is_empty() || !seen_rg_mbids.insert(rg_mbid.clone()) {
            continue;
        }
        if snapshot.owned_release_group_mbids.contains(&rg_mbid)
            || snapshot.dismissed_mbids.contains(&rg_mbid)
        {
            continue;
        }

        // Match any credited artist MBID against library artists; if multiple
        // match, pick the one with the highest 90-day play count.
        let best_artist = hit
            .artist_mbids
            .iter()
            .filter_map(|mbid| {
                let norm = mbid.trim().to_lowercase();
                snapshot.artist_by_mbid.get(&norm).map(|info| (norm, info))
            })
            .max_by(|a, b| {
                a.1.plays_90d
                    .cmp(&b.1.plays_90d)
                    .then_with(|| b.1.artist_key.cmp(&a.1.artist_key))
            });

        let Some((matched_mbid, artist_info)) = best_artist else {
            continue;
        };

        let folded_title = fold_key(&hit.release_name);
        if folded_title.is_empty()
            || snapshot
                .owned_albums
                .contains(&(artist_info.artist_key.clone(), folded_title))
        {
            continue;
        }

        results.push(FreshReleaseItem {
            release_group_mbid: rg_mbid,
            release_mbid: hit.release_mbid.clone(),
            release_name: hit.release_name.clone(),
            artist_key: artist_info.artist_key.clone(),
            artist_name: artist_info.artist_name.clone(),
            artist_mbid: matched_mbid,
            release_date: hit.release_date.clone(),
            primary_type: hit.primary_type.clone(),
            artist_plays_90d: artist_info.plays_90d,
        });
    }

    // Deduplicate identical titles per artist deterministically, preferring
    // Albums and earlier release dates.
    results.sort_by(|a, b| {
        b.artist_plays_90d
            .cmp(&a.artist_plays_90d)
            .then_with(|| a.release_date.cmp(&b.release_date))
            .then_with(|| {
                let a_album = a.primary_type.as_deref() == Some("Album");
                let b_album = b.primary_type.as_deref() == Some("Album");
                b_album.cmp(&a_album)
            })
            .then_with(|| a.release_name.cmp(&b.release_name))
    });

    let mut seen_artist_titles = HashSet::new();
    results.retain(|item| {
        seen_artist_titles.insert((item.artist_key.clone(), fold_key(&item.release_name)))
    });

    results
}

fn load_library_snapshot(conn: &Connection, now: i64) -> LibraryReleaseSnapshot {
    let mut snapshot = LibraryReleaseSnapshot::default();
    let ninety_days_ago = now - NINETY_DAYS_SECS;

    // 1. 90-day play counts per artist.
    let mut plays_by_artist: HashMap<String, u64> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT s.artist, COUNT(*) AS recent_plays
         FROM play_history ph
         JOIN songs s ON s.id = ph.song_id
         WHERE ph.played_at >= ?1 AND s.artist IS NOT NULL AND TRIM(s.artist) != ''
         GROUP BY s.artist COLLATE NOCASE",
    ) {
        if let Ok(rows) = stmt.query_map(params![ninety_days_ago], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        }) {
            for (artist, plays) in rows.flatten() {
                let key = fold_key(&artist);
                if !key.is_empty() {
                    plays_by_artist.insert(key, plays.max(0) as u64);
                }
            }
        }
    }

    // 2. Single-pass scan of available songs for artist MBIDs, owned release
    // groups, and folded (artist, album) fallback pairs.
    if let Ok(mut stmt) = conn.prepare(
        "SELECT artist, album_artist, album,
                musicbrainz_artist_id, musicbrainz_album_artist_id,
                musicbrainz_release_group_id
         FROM songs
         WHERE unavailable = 0",
    ) {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        }) {
            for (artist, album_artist, album, mbid, album_mbid, rg_mbid) in rows.flatten() {
                if let (Some(name), Some(id)) = (artist.as_deref(), mbid.as_deref()) {
                    insert_artist_mbid(&mut snapshot.artist_by_mbid, name, id, &plays_by_artist);
                }
                let eff_album_artist = album_artist
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or(artist.as_deref());
                if let (Some(name), Some(id)) = (eff_album_artist, album_mbid.as_deref()) {
                    insert_artist_mbid(&mut snapshot.artist_by_mbid, name, id, &plays_by_artist);
                }

                if let Some(rg) = rg_mbid {
                    let norm = rg.trim().to_lowercase();
                    if !norm.is_empty() {
                        snapshot.owned_release_group_mbids.insert(norm);
                    }
                }
                if let Some(album_title) = album {
                    let folded_album = fold_key(&album_title);
                    if !folded_album.is_empty() {
                        if let Some(a) = artist {
                            let ak = fold_key(&a);
                            if !ak.is_empty() {
                                snapshot.owned_albums.insert((ak, folded_album.clone()));
                            }
                        }
                        if let Some(aa) = album_artist {
                            let aak = fold_key(&aa);
                            if !aak.is_empty() {
                                snapshot.owned_albums.insert((aak, folded_album));
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Artist MBIDs from artist_profiles (fills artists whose files lack MBID tags).
    if let Ok(mut stmt) = conn.prepare(
        "SELECT artist_key, musicbrainz_artist_id
         FROM artist_profiles
         WHERE musicbrainz_artist_id IS NOT NULL AND TRIM(musicbrainz_artist_id) != ''",
    ) {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            for (artist_key, mbid) in rows.flatten() {
                insert_artist_mbid(
                    &mut snapshot.artist_by_mbid,
                    &artist_key,
                    &mbid,
                    &plays_by_artist,
                );
            }
        }
    }

    // 4. Dismissed release groups.
    if let Ok(mut stmt) = conn.prepare("SELECT release_group_mbid FROM fresh_releases_dismissed") {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
            for mbid in rows.flatten() {
                let norm = mbid.trim().to_lowercase();
                if !norm.is_empty() {
                    snapshot.dismissed_mbids.insert(norm);
                }
            }
        }
    }

    snapshot
}

fn insert_artist_mbid(
    map: &mut HashMap<String, LibraryArtistInfo>,
    raw_name: &str,
    raw_mbid: &str,
    plays_by_artist: &HashMap<String, u64>,
) {
    let trimmed_name = raw_name.trim();
    let norm_mbid = raw_mbid.trim().to_lowercase();
    if trimmed_name.is_empty() || norm_mbid.is_empty() {
        return;
    }
    let artist_key = fold_key(trimmed_name);
    let plays_90d = plays_by_artist.get(&artist_key).copied().unwrap_or(0);
    map.entry(norm_mbid).or_insert_with(|| LibraryArtistInfo {
        artist_key,
        artist_name: trimmed_name.to_string(),
        plays_90d,
    });
}

fn read_meta_updated_at(conn: &Connection) -> Option<i64> {
    conn.query_row(
        "SELECT updated_at FROM fresh_releases_meta WHERE id = 1",
        [],
        |row| row.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn has_any_library_artist_mbid(conn: &Connection) -> bool {
    let in_songs: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM songs
                WHERE unavailable = 0
                  AND (
                    (musicbrainz_artist_id IS NOT NULL AND TRIM(musicbrainz_artist_id) != '')
                    OR (musicbrainz_album_artist_id IS NOT NULL AND TRIM(musicbrainz_album_artist_id) != '')
                  )
            )",
            [],
            |row| row.get(0),
        )
        .unwrap_or(false);
    if in_songs {
        return true;
    }
    conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM artist_profiles
            WHERE musicbrainz_artist_id IS NOT NULL AND TRIM(musicbrainz_artist_id) != ''
        )",
        [],
        |row| row.get(0),
    )
    .unwrap_or(false)
}

fn persist_cache(conn: &Connection, items: &[FreshReleaseItem], now: i64) -> Result<(), String> {
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start fresh_releases transaction: {e}"))?;
    tx.execute("DELETE FROM fresh_releases_cache", [])
        .map_err(|e| format!("Failed to clear fresh_releases_cache: {e}"))?;

    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO fresh_releases_cache (
                    release_group_mbid, artist_key, artist_name, artist_mbid,
                    release_mbid, release_name, release_date, primary_type,
                    artist_plays_90d, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )
            .map_err(|e| format!("Failed to prepare fresh_releases insert: {e}"))?;

        for item in items {
            stmt.execute(params![
                item.release_group_mbid,
                item.artist_key,
                item.artist_name,
                item.artist_mbid,
                item.release_mbid,
                item.release_name,
                item.release_date,
                item.primary_type,
                item.artist_plays_90d as i64,
                now,
            ])
            .map_err(|e| format!("Failed to insert fresh release: {e}"))?;
        }
    }

    tx.execute(
        "INSERT INTO fresh_releases_meta (id, updated_at) VALUES (1, ?1)
         ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at",
        params![now],
    )
    .map_err(|e| format!("Failed to update fresh_releases_meta: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Failed to commit fresh_releases_cache: {e}"))?;
    Ok(())
}

/// Whether `release_date` is a valid date more than `DEFAULT_FRESH_RELEASES_DAYS`
/// before `now` (Unix seconds), counted in UTC calendar days. Future, partial and
/// unparseable dates are never expired.
fn is_expired(release_date: &str, now: i64) -> bool {
    let (Ok(released), Ok(timestamp)) = (
        release_date.trim().parse::<jiff::civil::Date>(),
        jiff::Timestamp::from_second(now),
    ) else {
        return false;
    };
    let today = timestamp.to_zoned_datetime(jiff::tz::TimeZone::UTC).date();
    let window = jiff::Span::new().days(i64::from(DEFAULT_FRESH_RELEASES_DAYS));
    released < today.saturating_sub(window)
}

/// Cached releases for `artist_name` that are still fresh at `now` and not
/// dismissed. The only path from the cache to the UI, so age is enforced here:
/// rows keep ageing after a refresh, and may have been fetched with a longer
/// window by an earlier version.
fn read_cached_for_artist(conn: &Connection, artist_name: &str, now: i64) -> Vec<FreshReleaseItem> {
    let key = fold_key(artist_name);
    if key.is_empty() {
        return Vec::new();
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT c.release_group_mbid, c.release_mbid, c.release_name,
                c.artist_key, c.artist_name, c.artist_mbid,
                c.release_date, c.primary_type, c.artist_plays_90d
         FROM fresh_releases_cache c
         LEFT JOIN fresh_releases_dismissed d
           ON d.release_group_mbid = c.release_group_mbid
         WHERE c.artist_key = ?1 AND d.release_group_mbid IS NULL
         ORDER BY c.release_date ASC, c.release_name ASC",
    ) else {
        return Vec::new();
    };

    let Ok(rows) = stmt.query_map(params![key], |row| {
        Ok(FreshReleaseItem {
            release_group_mbid: row.get(0)?,
            release_mbid: row.get(1)?,
            release_name: row.get(2)?,
            artist_key: row.get(3)?,
            artist_name: row.get(4)?,
            artist_mbid: row.get(5)?,
            release_date: row.get(6)?,
            primary_type: row.get(7)?,
            artist_plays_90d: row.get::<_, i64>(8)?.max(0) as u64,
        })
    }) else {
        return Vec::new();
    };

    let mut seen_titles = HashSet::new();
    rows.flatten()
        .filter(|item| !is_expired(&item.release_date, now))
        .filter(|item| seen_titles.insert(fold_key(&item.release_name)))
        .collect()
}

/// Returns undismissed, unowned recent releases for `artist_name`, refreshing
/// the ListenBrainz fresh-releases cache at most once per 24 hours when online.
pub async fn get_for_artist(
    db: &Arc<Database>,
    artist_name: &str,
) -> Result<FreshReleaseResponse, String> {
    let now = crate::clock::unix_now();
    let (online_enabled, updated_at, has_mbids) = crate::db::run_blocking(db, |conn| {
        Ok((
            crate::commands::context::is_online_enabled(conn),
            read_meta_updated_at(conn),
            has_any_library_artist_mbid(conn),
        ))
    })
    .await
    .map_err(|e| e.to_string())?;

    let is_stale = updated_at
        .map(|ts| now - ts >= DAILY_REFRESH_SECS)
        .unwrap_or(true);

    if online_enabled && has_mbids && is_stale {
        if let Ok(client) = reqwest::Client::builder()
            .user_agent(concat!("Luminous/", env!("CARGO_PKG_VERSION")))
            .timeout(FETCH_TIMEOUT)
            .build()
        {
            match fetch_fresh_releases(&client, DEFAULT_FRESH_RELEASES_DAYS).await {
                Ok(feed) => {
                    let _ = crate::db::run_blocking(db, move |conn| {
                        let snapshot = load_library_snapshot(conn, now);
                        let ranked = filter_and_rank_releases(&feed, &snapshot);
                        persist_cache(conn, &ranked, now).map_err(|e| anyhow::anyhow!(e))
                    })
                    .await;
                }
                Err(err) => {
                    log::warn!("Failed to refresh ListenBrainz fresh releases: {err}");
                }
            }
        }
    }

    let artist = artist_name.to_string();
    crate::db::run_blocking(db, move |conn| {
        let items = read_cached_for_artist(conn, &artist, now);
        let updated_at = read_meta_updated_at(conn);
        Ok(FreshReleaseResponse {
            items,
            online_enabled,
            updated_at,
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// Records a dismissal for `release_group_mbid` so it no longer surfaces.
/// Idempotent: dismissing an already-dismissed or unknown MBID succeeds.
pub async fn dismiss_release(db: &Arc<Database>, release_group_mbid: &str) -> Result<(), String> {
    let norm = release_group_mbid.trim().to_lowercase();
    if norm.is_empty() {
        return Ok(());
    }
    let now = crate::clock::unix_now();
    crate::db::run_blocking(db, move |conn| {
        let changed = conn.execute(
            "INSERT OR IGNORE INTO fresh_releases_dismissed (release_group_mbid, dismissed_at)
             VALUES (?1, ?2)",
            params![norm, now],
        )?;
        if changed > 0 {
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetDismissal {
                    dismissal_key: format!("fresh:{norm}"),
                    dismissed: true,
                },
            );
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())
}

/// Dismisses a release group, or brings it back, as another PC did.
pub(crate) fn apply_synced_dismissal(
    conn: &rusqlite::Connection,
    mbid: &str,
    dismissed: bool,
) -> rusqlite::Result<()> {
    let mbid = mbid.trim().to_lowercase();
    if mbid.is_empty() {
        return Ok(());
    }
    if dismissed {
        conn.execute(
            "INSERT OR IGNORE INTO fresh_releases_dismissed (release_group_mbid, dismissed_at)
             VALUES (?1, ?2)",
            rusqlite::params![mbid, crate::clock::unix_now()],
        )?;
    } else {
        conn.execute(
            "DELETE FROM fresh_releases_dismissed WHERE release_group_mbid = ?1",
            rusqlite::params![mbid],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-01T23:00:00Z, the fixed "now" for every test here.
    const NOW: i64 = 1_796_166_000;

    fn cached(rg_mbid: &str, title: &str, date: &str) -> FreshReleaseItem {
        FreshReleaseItem {
            release_group_mbid: rg_mbid.to_string(),
            release_mbid: None,
            release_name: title.to_string(),
            artist_key: "kings of leon".to_string(),
            artist_name: "Kings of Leon".to_string(),
            artist_mbid: "mbid-1".to_string(),
            release_date: date.to_string(),
            primary_type: Some("Album".to_string()),
            artist_plays_90d: 12,
        }
    }

    fn hit(rg_mbid: &str, title: &str, artist_mbid: &str, date: &str) -> FreshReleaseHit {
        FreshReleaseHit {
            release_group_mbid: rg_mbid.to_string(),
            release_mbid: Some(format!("rel-{rg_mbid}")),
            release_name: title.to_string(),
            artist_credit_name: "Artist".to_string(),
            artist_mbids: vec![artist_mbid.to_string()],
            release_date: date.to_string(),
            primary_type: Some("Album".to_string()),
            caa_release_mbid: None,
        }
    }

    #[test]
    fn filters_owned_dismissed_and_ranks_by_plays_then_date() {
        let mut snapshot = LibraryReleaseSnapshot::default();
        snapshot.artist_by_mbid.insert(
            "mbid-1".to_string(),
            LibraryArtistInfo {
                artist_key: "kings of leon".to_string(),
                artist_name: "Kings of Leon".to_string(),
                plays_90d: 40,
            },
        );
        snapshot.artist_by_mbid.insert(
            "mbid-2".to_string(),
            LibraryArtistInfo {
                artist_key: "beach house".to_string(),
                artist_name: "Beach House".to_string(),
                plays_90d: 10,
            },
        );
        snapshot
            .owned_release_group_mbids
            .insert("rg-owned-mbid".to_string());
        snapshot.owned_albums.insert((
            "kings of leon".to_string(),
            "already owned title".to_string(),
        ));
        snapshot.dismissed_mbids.insert("rg-dismissed".to_string());

        let feed = vec![
            hit("rg-owned-mbid", "Owned by MBID", "mbid-1", "2026-11-28"),
            hit(
                "rg-owned-title",
                "Already Owned Title",
                "mbid-1",
                "2026-11-28",
            ),
            hit("rg-dismissed", "Dismissed Album", "mbid-1", "2026-11-28"),
            hit(
                "rg-stranger",
                "Unknown Artist Album",
                "mbid-999",
                "2026-11-28",
            ),
            hit("rg-bh", "Beach House New", "mbid-2", "2026-11-29"),
            hit("rg-kol-older", "KOL Older", "mbid-1", "2026-11-10"),
            hit("rg-kol-newer", "KOL Newer", "mbid-1", "2026-11-25"),
            hit("rg-kol-newer", "KOL Newer Dup", "mbid-1", "2026-11-25"),
            hit("rg-kol-newer-alt-rg", "KOL Newer", "mbid-1", "2026-11-25"),
        ];

        let ranked = filter_and_rank_releases(&feed, &snapshot);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].release_group_mbid, "rg-kol-older");
        assert_eq!(ranked[1].release_group_mbid, "rg-kol-newer");
        assert_eq!(ranked[2].release_group_mbid, "rg-bh");
    }

    #[test]
    fn sqlite_cache_and_dismiss_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = Database::new(dir.path().to_path_buf()).expect("temp db");
        let items = vec![
            cached("rg-1", "New Album", "2026-11-20"),
            cached("rg-2", "New EP", "2026-11-25"),
        ];

        let conn = db.pool.get().expect("conn");
        persist_cache(&conn, &items, NOW).unwrap();
        let loaded = read_cached_for_artist(&conn, "Kings of Leon", NOW);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].release_group_mbid, "rg-1");

        conn.execute(
            "INSERT OR IGNORE INTO fresh_releases_dismissed (release_group_mbid, dismissed_at) VALUES ('rg-2', 1700000001)",
            [],
        )
        .unwrap();
        let after_dismiss = read_cached_for_artist(&conn, "Kings of Leon", NOW);
        assert_eq!(after_dismiss.len(), 1);
        assert_eq!(after_dismiss[0].release_group_mbid, "rg-1");
    }

    #[test]
    fn cached_releases_past_the_window_are_hidden() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = Database::new(dir.path().to_path_buf()).expect("temp db");
        let conn = db.pool.get().expect("conn");
        let items = [
            cached("rg-90d", "Old Single", "2026-09-02"),
            cached("rg-31d", "Just Expired", "2026-10-31"),
            cached("rg-30d", "Last Day", "2026-11-01"),
            cached("rg-reissue-old", "Reissued", "2026-10-01"),
            cached("rg-reissue-new", "Reissued", "2026-11-15"),
            cached("rg-future", "Upcoming", "2027-01-15"),
            cached("rg-undated", "Undated", ""),
            cached("rg-partial", "Partial", "2026-09"),
        ];
        persist_cache(&conn, &items, NOW).unwrap();

        let visible_at = |now| -> HashSet<String> {
            read_cached_for_artist(&conn, "Kings of Leon", now)
                .into_iter()
                .map(|item| item.release_group_mbid)
                .collect()
        };
        let ids = |ids: &[&str]| -> HashSet<String> { ids.iter().map(|s| s.to_string()).collect() };

        assert_eq!(
            visible_at(NOW),
            ids(&[
                "rg-30d",
                "rg-reissue-new",
                "rg-future",
                "rg-undated",
                "rg-partial"
            ])
        );
        // The same rows, unrefreshed, keep ageing.
        assert_eq!(
            visible_at(NOW + 86_400),
            ids(&["rg-reissue-new", "rg-future", "rg-undated", "rg-partial"])
        );
    }
}
