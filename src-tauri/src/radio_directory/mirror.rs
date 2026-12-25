//! The Radio Browser mirror: sync into `radio_directory`, search and facets.

use super::*;
use crate::db::Database;
use crate::remote_scheduler::{RemoteKind, SyncGuard};
use crate::user_error::UserError;
use anyhow::Result;
use luminous_audio::{can_play_stream, plays_at_reduced_quality};
use luminous_remote::radiobrowser::{
    RadioBrowserClient, RadioBrowserFacetEntry, RadioBrowserStation, StationsPage,
    DEFAULT_CHANGED_LIMIT, DEFAULT_STATION_PAGE_SIZE, RADIO_BROWSER_ATTRIBUTION_URL,
};
use rusqlite::{params, Connection, OptionalExtension, ToSql};
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Default)]
pub(crate) struct DirectoryMetaRow {
    pub opted_in: bool,
    pub last_synced_at: Option<i64>,
    pub last_full_sync_at: Option<i64>,
    pub last_change_uuid: Option<String>,
    pub last_error: Option<String>,
}

pub(crate) fn load_meta(conn: &Connection) -> Result<DirectoryMetaRow> {
    let row = conn
        .query_row(
            "SELECT opted_in, last_synced_at, last_full_sync_at, last_change_uuid, last_error
             FROM radio_directory_meta WHERE id = 1",
            [],
            |r| {
                Ok(DirectoryMetaRow {
                    opted_in: r.get::<_, i32>(0)? != 0,
                    last_synced_at: r.get(1)?,
                    last_full_sync_at: r.get(2)?,
                    last_change_uuid: r.get(3)?,
                    last_error: r.get(4)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default();
    Ok(row)
}

/// Returns true if the user has opted in to downloading and syncing the Radio Browser index.
pub fn is_opted_in(conn: &Connection) -> bool {
    load_meta(conn).map(|m| m.opted_in).unwrap_or(false)
}

/// Computes the current [`RadioDirectoryStatus`] from the database and scheduler state.
pub fn get_status(
    conn: &Connection,
    next_auto_sync_at: Option<i64>,
    sync_in_progress: bool,
) -> Result<RadioDirectoryStatus> {
    let meta = load_meta(conn)?;

    let mut stmt = conn.prepare(
        "SELECT codec, hls, COUNT(*) FROM radio_directory WHERE lastcheckok = 1 GROUP BY codec, hls",
    )?;
    let groups = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i32>(1)? != 0,
            r.get::<_, i64>(2)? as usize,
        ))
    })?;

    let mut station_count = 0usize;
    let mut playable_station_count = 0usize;
    for group in groups {
        let (codec, hls, count) = group?;
        station_count += count;
        if can_play_stream(&codec, hls) {
            playable_station_count += count;
        }
    }

    Ok(RadioDirectoryStatus {
        opted_in: meta.opted_in,
        station_count,
        playable_station_count,
        last_synced_at: meta.last_synced_at,
        last_full_sync_at: meta.last_full_sync_at,
        next_auto_sync_at,
        sync_in_progress,
        last_error: meta.last_error,
        attribution_url: RADIO_BROWSER_ATTRIBUTION_URL.to_string(),
    })
}

pub(super) fn is_change_batch_fresh(
    oldest_iso8601: Option<&str>,
    last_synced_at: Option<i64>,
) -> bool {
    let (Some(iso), Some(last_synced)) = (oldest_iso8601, last_synced_at) else {
        return true;
    };
    let Ok(ts) = iso.parse::<jiff::Timestamp>() else {
        return true;
    };
    // Allow 1 day of clock skew/overlap; if the server returned changes more than 24h
    // older than our last sync, it ignored our `lastchangeuuid` and dumped its 30-day history.
    ts.as_second() >= last_synced.saturating_sub(86_400)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SyncPlan {
    Incremental,
    Full,
}

pub(super) fn choose_sync_plan(meta: &DirectoryMetaRow, now: i64, existing_rows: i64) -> SyncPlan {
    if existing_rows == 0 {
        return SyncPlan::Full;
    }
    let Some(last_synced) = meta.last_synced_at else {
        return SyncPlan::Full;
    };
    let Some(ref change_uuid) = meta.last_change_uuid else {
        return SyncPlan::Full;
    };
    if change_uuid.trim().is_empty() {
        return SyncPlan::Full;
    }
    if now.saturating_sub(last_synced) > MAX_INCREMENTAL_SYNC_AGE_SECS {
        return SyncPlan::Full;
    }
    SyncPlan::Incremental
}

pub(super) fn upsert_stations_tx(
    tx: &rusqlite::Transaction<'_>,
    stations: &[RadioBrowserStation],
    updated_at: i64,
) -> Result<(usize, usize)> {
    let mut upsert_stmt = tx.prepare(
        "INSERT INTO radio_directory (
            stationuuid, name, url_resolved, homepage, favicon, tags,
            country, countrycode, language, codec, bitrate, hls,
            votes, clickcount, lastcheckok, changeuuid, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11, ?12,
            ?13, ?14, ?15, ?16, ?17
         )
         ON CONFLICT(stationuuid) DO UPDATE SET
            name         = excluded.name,
            url_resolved = excluded.url_resolved,
            homepage     = excluded.homepage,
            favicon      = excluded.favicon,
            tags         = excluded.tags,
            country      = excluded.country,
            countrycode  = excluded.countrycode,
            language     = excluded.language,
            codec        = excluded.codec,
            bitrate      = excluded.bitrate,
            hls          = excluded.hls,
            votes        = excluded.votes,
            clickcount   = excluded.clickcount,
            lastcheckok  = excluded.lastcheckok,
            changeuuid   = excluded.changeuuid,
            updated_at   = excluded.updated_at",
    )?;
    let mut delete_stmt = tx.prepare("DELETE FROM radio_directory WHERE stationuuid = ?1")?;

    let mut upserted = 0usize;
    let mut removed = 0usize;
    for s in stations {
        if !s.lastcheckok {
            removed += delete_stmt.execute(params![s.stationuuid])?;
            continue;
        }
        upsert_stmt.execute(params![
            s.stationuuid,
            s.name,
            s.url_resolved,
            s.homepage,
            s.favicon,
            s.tags,
            s.country,
            s.countrycode,
            s.language,
            s.codec,
            s.bitrate,
            i32::from(s.hls),
            s.votes,
            s.clickcount,
            i32::from(s.lastcheckok),
            s.changeuuid,
            updated_at,
        ])?;
        upserted += 1;
    }
    Ok((upserted, removed))
}

/// Core sync routine that accepts any [`RadioBrowserClient`] (live DNS or test mock),
/// a page size, and a progress callback.
pub async fn sync_with_client<F>(
    db: &Arc<Database>,
    client: &RadioBrowserClient,
    page_size: usize,
    changed_limit: usize,
    now: i64,
    mut on_progress: F,
) -> Result<RadioDirectorySyncStats, String>
where
    F: FnMut(RadioDirectorySyncProgress),
{
    let page_size = page_size.max(1);
    let changed_limit = changed_limit.max(1);

    // Mark opted_in = 1 immediately so the user's explicit opt-in is persisted
    // even if the network fails mid-download (allowing retry).
    let (meta, existing_rows) = crate::db::run_blocking(db, |conn| {
        conn.execute(
            "INSERT INTO radio_directory_meta (id, opted_in) VALUES (1, 1)
             ON CONFLICT(id) DO UPDATE SET opted_in = 1",
            [],
        )?;
        let meta = load_meta(conn)?;
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM radio_directory", [], |r| r.get(0))?;
        Ok((meta, count))
    })
    .await
    .map_err(|e| e.to_string())?;

    let initial_plan = choose_sync_plan(&meta, now, existing_rows);

    let result = async {
        if initial_plan == SyncPlan::Incremental {
            let last_uuid = meta.last_change_uuid.clone().unwrap_or_default();
            on_progress(RadioDirectorySyncProgress {
                mode: "incremental".to_string(),
                fetched_stations: 0,
                page: 1,
                done: false,
            });

            match client.fetch_changed_stations(&last_uuid, changed_limit).await {
                Ok(batch)
                    if batch.cursor_valid
                        && is_change_batch_fresh(
                            batch.oldest_change_iso8601.as_deref(),
                            meta.last_synced_at,
                        ) =>
                {
                    let newest_uuid = batch.newest_change_uuid.or(Some(last_uuid));
                    let stations = batch.stations;
                    let fetched_len = stations.len();
                    let stats = crate::db::run_blocking(db, move |conn| {
                        let tx = conn.unchecked_transaction()?;
                        let (upserted, removed) = upsert_stations_tx(&tx, &stations, now)?;
                        tx.execute(
                            "UPDATE radio_directory_meta
                             SET last_synced_at = ?1,
                                 last_change_uuid = COALESCE(?2, last_change_uuid),
                                 last_error = NULL
                             WHERE id = 1",
                            params![now, newest_uuid],
                        )?;
                        let total_stations: i64 = tx.query_row(
                            "SELECT COUNT(*) FROM radio_directory",
                            [],
                            |r| r.get(0),
                        )?;
                        tx.commit()?;
                        Ok(RadioDirectorySyncStats {
                            mode: "incremental".to_string(),
                            upserted,
                            removed,
                            total_stations: total_stations as usize,
                            synced_at: now,
                        })
                    })
                    .await
                    .map_err(|e| e.to_string())?;

                    on_progress(RadioDirectorySyncProgress {
                        mode: "incremental".to_string(),
                        fetched_stations: fetched_len,
                        page: 1,
                        done: true,
                    });
                    return Ok(stats);
                }
                Ok(_) => {
                    log::info!(
                        "Radio Browser incremental sync hit change limit ({changed_limit}); falling back to full resync"
                    );
                }
                Err(e) => {
                    return Err(e);
                }
            }
        }

        // Full paged resync: fetch all pages first, upserting each page with `updated_at = now`.
        // Only after the final page succeeds do we evict rows with `updated_at < now`, ensuring
        // an interrupted download never wipes out an existing mirror.
        let mut offset = 0usize;
        let mut page_num = 0usize;
        let mut total_upserted = 0usize;
        let mut latest_change_uuid: Option<(Option<String>, String)> = None;

        loop {
            page_num += 1;
            // Page on the server's raw row count: normalisation can drop rows, and a full
            // page that lost one is still not the last page (#2199).
            let StationsPage {
                stations: page,
                raw_count,
            } = client.fetch_stations_page(offset, page_size).await?;

            for s in &page {
                if !s.changeuuid.is_empty() {
                    let candidate_ts = s.lastchangetime_iso8601.clone();
                    let should_replace = match &latest_change_uuid {
                        None => true,
                        Some((best_ts, _)) => candidate_ts >= *best_ts,
                    };
                    if should_replace {
                        latest_change_uuid = Some((candidate_ts, s.changeuuid.clone()));
                    }
                }
            }

            if !page.is_empty() {
                let (upserted, _) = crate::db::run_blocking(db, move |conn| {
                    let tx = conn.unchecked_transaction()?;
                    let counts = upsert_stations_tx(&tx, &page, now)?;
                    tx.commit()?;
                    Ok(counts)
                })
                .await
                .map_err(|e| e.to_string())?;
                total_upserted += upserted;
            }

            on_progress(RadioDirectorySyncProgress {
                mode: "full".to_string(),
                fetched_stations: total_upserted,
                page: page_num,
                done: false,
            });

            if raw_count < page_size {
                break;
            }
            offset += raw_count;
        }

        let newest_uuid = latest_change_uuid.map(|(_, uuid)| uuid);
        let stats = crate::db::run_blocking(db, move |conn| {
            let tx = conn.unchecked_transaction()?;
            // Only prune stale rows if we received at least one station (protects against
            // an upstream mirror bug returning an empty 200 array on page 1).
            let removed = if total_upserted > 0 {
                tx.execute(
                    "DELETE FROM radio_directory WHERE updated_at < ?1",
                    params![now],
                )?
            } else {
                0
            };
            tx.execute(
                "UPDATE radio_directory_meta
                 SET opted_in = 1,
                     last_synced_at = ?1,
                     last_full_sync_at = ?1,
                     last_change_uuid = COALESCE(?2, last_change_uuid),
                     last_error = NULL
                 WHERE id = 1",
                params![now, newest_uuid],
            )?;
            let total_stations: i64 =
                tx.query_row("SELECT COUNT(*) FROM radio_directory", [], |r| r.get(0))?;
            tx.commit()?;
            Ok(RadioDirectorySyncStats {
                mode: "full".to_string(),
                upserted: total_upserted,
                removed,
                total_stations: total_stations as usize,
                synced_at: now,
            })
        })
        .await
        .map_err(|e| e.to_string())?;

        on_progress(RadioDirectorySyncProgress {
            mode: "full".to_string(),
            fetched_stations: total_upserted,
            page: page_num,
            done: true,
        });

        Ok(stats)
    }
    .await;

    if let Err(ref err_msg) = result {
        let err_clone = err_msg.clone();
        let _ = crate::db::run_blocking(db, move |conn| {
            conn.execute(
                "UPDATE radio_directory_meta SET last_error = ?1 WHERE id = 1",
                params![err_clone],
            )?;
            Ok(())
        })
        .await;
    }

    result
}

/// Runs a guarded Radio Browser sync (used by both the manual IPC command and
/// `AutoSyncScheduler`'s daily `RemoteKind::RadioBrowser` tick) and emits
/// `radio-directory-sync-progress` and `radio-directory-changed` events.
pub async fn sync_radio_directory_inner(
    app: AppHandle,
    db: Arc<Database>,
) -> Result<RadioDirectorySyncStats, String> {
    if !crate::network_policy::is_online(&db) {
        return Err(UserError::Offline.into());
    }
    let _guard = SyncGuard::acquire(RemoteKind::RadioBrowser, RADIO_BROWSER_SCHEDULER_ID)?;
    let client = RadioBrowserClient::new(RADIO_BROWSER_USER_AGENT);
    let now = crate::clock::unix_now();
    let app_for_progress = app.clone();

    let stats = sync_with_client(
        &db,
        &client,
        DEFAULT_STATION_PAGE_SIZE,
        DEFAULT_CHANGED_LIMIT,
        now,
        move |progress| {
            let _ = app_for_progress.emit(EVENT_RADIO_DIRECTORY_SYNC_PROGRESS, progress);
        },
    )
    .await?;

    let _ = app.emit(EVENT_RADIO_DIRECTORY_CHANGED, &stats);
    Ok(stats)
}

/// Builds an FTS5 prefix-match query string from free-text user input.
/// Strips FTS5 syntax characters so arbitrary user punctuation never causes
/// an SQLite FTS5 syntax error.
pub fn build_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.to_lowercase()))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

pub(super) fn row_to_station(row: &rusqlite::Row<'_>) -> rusqlite::Result<RadioDirectoryStation> {
    decode_dir_station(row, 0, row.get::<_, i32>(17)? != 0)
}

/// Decodes the `radio_directory` columns of [`STATION_SELECT_COLS`] starting at `offset`.
pub(super) fn decode_dir_station(
    row: &rusqlite::Row<'_>,
    offset: usize,
    unavailable: bool,
) -> rusqlite::Result<RadioDirectoryStation> {
    let col = |i: usize| offset + i;
    let codec: String = row.get(col(9))?;
    let hls: bool = row.get::<_, i32>(col(11))? != 0;
    let playable = can_play_stream(&codec, hls);
    let reduced_quality = plays_at_reduced_quality(&codec, hls);
    Ok(RadioDirectoryStation {
        stationuuid: row.get(col(0))?,
        name: row.get(col(1))?,
        url_resolved: row.get(col(2))?,
        homepage: row.get(col(3))?,
        favicon: row.get(col(4))?,
        tags: row.get(col(5))?,
        country: row.get(col(6))?,
        countrycode: row.get(col(7))?,
        language: row.get(col(8))?,
        codec,
        bitrate: luminous_remote::radiobrowser::normalize_bitrate_kbps(row.get(col(10))?),
        hls,
        votes: row.get(col(12))?,
        clickcount: row.get(col(13))?,
        lastcheckok: row.get::<_, i32>(col(14))? != 0,
        changeuuid: row.get(col(15))?,
        updated_at: row.get(col(16))?,
        playable,
        reduced_quality,
        unavailable,
    })
}

pub(super) const STATION_SELECT_COLS: &str =
    "stationuuid, name, url_resolved, homepage, favicon, tags, country, countrycode, language, codec, bitrate, hls, votes, clickcount, lastcheckok, changeuuid, updated_at, EXISTS(SELECT 1 FROM songs s WHERE s.path = ('radio://' || radio_directory.stationuuid) AND s.unavailable = 1)";

/// A station id as stored: ids are lowercase, whatever case a caller typed or pasted.
pub(super) fn clean_station_uuid(stationuuid: &str) -> String {
    stationuuid.trim().to_ascii_lowercase()
}

/// Looks up a single station by `stationuuid` from the local mirror.
pub fn get_station_by_uuid(
    conn: &Connection,
    stationuuid: &str,
) -> Result<Option<RadioDirectoryStation>> {
    let clean = clean_station_uuid(stationuuid);
    if clean.is_empty() {
        return Ok(None);
    }
    let sql = format!("SELECT {STATION_SELECT_COLS} FROM radio_directory WHERE stationuuid = ?1");
    Ok(conn
        .query_row(&sql, params![clean], row_to_station)
        .optional()?)
}

/// Batch-looks up stations by `stationuuid` from the local mirror.
pub fn get_stations_by_uuids(
    conn: &Connection,
    uuids: &[String],
) -> Result<Vec<RadioDirectoryStation>> {
    let mut seen = std::collections::HashSet::new();
    let clean_uuids: Vec<String> = uuids
        .iter()
        .map(|u| u.trim().to_ascii_lowercase())
        .filter(|u| !u.is_empty() && seen.insert(u.clone()))
        .collect();
    if clean_uuids.is_empty() {
        return Ok(Vec::new());
    }
    let mut results = Vec::new();
    for chunk in clean_uuids.chunks(500) {
        let placeholders = (1..=chunk.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {STATION_SELECT_COLS} FROM radio_directory WHERE stationuuid IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(chunk.iter()), row_to_station)?;
        for row in rows {
            results.push(row?);
        }
    }
    Ok(results)
}

/// A query's text filters as they are compared: trimmed, cased like the column, blanks dropped.
struct NormalizedRadioFilters {
    tags: Vec<String>,
    countrycode: Option<String>,
    language: Option<String>,
    codec: Option<String>,
}

impl NormalizedRadioFilters {
    fn new(query: &RadioDirectoryQuery) -> Self {
        let clean = |value: &Option<String>, case: fn(&str) -> String| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(case)
        };
        let mut tags: Vec<String> = Vec::new();
        for raw in query.tag.iter().chain(query.tags.iter()) {
            let tag = raw.trim().to_lowercase();
            if !tag.is_empty() && !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        Self {
            tags,
            countrycode: clean(&query.countrycode, str::to_ascii_uppercase),
            language: clean(&query.language, str::to_lowercase),
            codec: clean(&query.codec, str::to_ascii_uppercase),
        }
    }
}

/// Builds SQL WHERE clauses and bind parameters for `query_stations` and
/// `compute_filtered_facets`. When `include_facets` is false, `countrycode`,
/// `language`, and `codec` are omitted so cross-linked facet counts can be
/// accumulated in a single scan.
pub(super) fn build_where_clauses(
    query: &RadioDirectoryQuery,
    include_facets: bool,
) -> (Vec<String>, Vec<Box<dyn ToSql>>) {
    let mut clauses = vec!["lastcheckok = 1".to_string()];
    let mut bind_params: Vec<Box<dyn ToSql>> = Vec::new();

    if let Some(ref search) = query.search {
        if let Some(fts_expr) = build_fts_query(search) {
            bind_params.push(Box::new(fts_expr));
            let idx = bind_params.len();
            clauses.push(format!(
                "rowid IN (SELECT rowid FROM radio_directory_fts WHERE radio_directory_fts MATCH ?{idx})"
            ));
        }
    }

    let filters = NormalizedRadioFilters::new(query);
    if !filters.tags.is_empty() {
        let mut or_parts = Vec::with_capacity(filters.tags.len());
        for tag in &filters.tags {
            bind_params.push(Box::new(format!("%,{tag},%")));
            let idx = bind_params.len();
            // Earlier versions saved synced stations' tags as "a, b".
            or_parts.push(format!(
                "(',' || REPLACE(tags, ', ', ',') || ',') LIKE ?{idx}"
            ));
        }
        clauses.push(format!("({})", or_parts.join(" OR ")));
    }

    if include_facets {
        if let Some(cc) = filters.countrycode {
            bind_params.push(Box::new(cc));
            let idx = bind_params.len();
            clauses.push(format!("(countrycode = ?{idx} OR UPPER(country) = ?{idx})"));
        }
        if let Some(lang) = filters.language {
            bind_params.push(Box::new(format!("%,{lang},%")));
            let idx = bind_params.len();
            clauses.push(format!("(',' || language || ',') LIKE ?{idx}"));
        }
        if let Some(codec) = filters.codec {
            bind_params.push(Box::new(codec));
            let idx = bind_params.len();
            clauses.push(format!("UPPER(codec) = ?{idx}"));
        }
    }

    if let Some(hls) = query.hls {
        bind_params.push(Box::new(i32::from(hls)));
        let idx = bind_params.len();
        clauses.push(format!("hls = ?{idx}"));
    }

    if let Some(min_br) = query.min_bitrate.filter(|&b| b > 0) {
        bind_params.push(Box::new(min_br));
        let idx = bind_params.len();
        clauses.push(format!("bitrate >= ?{idx}"));
    }

    (clauses, bind_params)
}

/// Queries stations from the local `radio_directory` mirror using FTS5 full-text search
/// and optional tag, country, language, codec, bitrate, and playability filters.
pub fn query_stations(
    conn: &Connection,
    query: &RadioDirectoryQuery,
) -> Result<Vec<RadioDirectoryStation>> {
    let (clauses, mut bind_params) = build_where_clauses(query, true);

    const POPULARITY: &str = "clickcount DESC, votes DESC, name COLLATE NOCASE ASC";
    let name_match = match query.order_by {
        RadioDirectoryOrder::Relevance => query.search.as_deref().and_then(build_fts_query),
        _ => None,
    };
    let order_sql = match query.order_by {
        RadioDirectoryOrder::Clickcount => POPULARITY.to_string(),
        RadioDirectoryOrder::Votes => {
            "votes DESC, clickcount DESC, name COLLATE NOCASE ASC".to_string()
        }
        RadioDirectoryOrder::Name => "name COLLATE NOCASE ASC, clickcount DESC".to_string(),
        RadioDirectoryOrder::Bitrate => {
            "bitrate DESC, clickcount DESC, name COLLATE NOCASE ASC".to_string()
        }
        RadioDirectoryOrder::Relevance => match name_match {
            // FTS5 column filter: every token must prefix-match a word of the name.
            Some(expr) => {
                bind_params.push(Box::new(format!("name : ({expr})")));
                let idx = bind_params.len();
                format!(
                    "CASE WHEN rowid IN (SELECT rowid FROM radio_directory_fts WHERE radio_directory_fts MATCH ?{idx}) THEN 0 ELSE 1 END, {POPULARITY}"
                )
            }
            None => POPULARITY.to_string(),
        },
    };

    let sql = format!(
        "SELECT {STATION_SELECT_COLS} FROM radio_directory WHERE {} ORDER BY {order_sql}",
        clauses.join(" AND ")
    );

    let param_refs: Vec<&dyn ToSql> = bind_params.iter().map(|b| b.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(param_refs.as_slice(), row_to_station)?;

    let limit = query.limit.max(1);
    let mut results = Vec::with_capacity(limit.min(512));
    let mut skipped = 0usize;

    for row in rows {
        let station = row?;
        if query.hide_unsupported && !station.playable {
            continue;
        }
        if skipped < query.offset {
            skipped += 1;
            continue;
        }
        results.push(station);
        if results.len() >= limit {
            break;
        }
    }

    Ok(results)
}

/// Hard cap on [`search_stations`] results, whatever the caller asks for.
pub const MAX_STATION_SEARCH_RESULTS: usize = 20;

/// Global-search lookup over the local directory mirror (#2007): prefix match on
/// name, tags, country and language, ranked by [`RadioDirectoryOrder::Relevance`],
/// playable stations only, at most [`MAX_STATION_SEARCH_RESULTS`] rows.
///
/// Reads only the local mirror, so it works offline. Returns no rows (not an error)
/// for a query with no searchable words or when the user hasn't opted in to the
/// directory.
pub fn search_stations(
    conn: &Connection,
    search: &str,
    limit: usize,
) -> Result<Vec<RadioDirectoryStation>> {
    if build_fts_query(search).is_none() || !is_opted_in(conn) {
        return Ok(Vec::new());
    }
    query_stations(
        conn,
        &RadioDirectoryQuery {
            search: Some(search.to_string()),
            order_by: RadioDirectoryOrder::Relevance,
            limit: limit.clamp(1, MAX_STATION_SEARCH_RESULTS),
            ..Default::default()
        },
    )
}

/// Computes local tag, country, language, and codec counts directly from `radio_directory`.
/// When `hide_unsupported` is true, only stations playable by `luminous_audio::can_play_stream`
/// are counted.
pub fn compute_local_facets(
    conn: &Connection,
    hide_unsupported: bool,
    tag_limit: usize,
) -> Result<RadioDirectoryFacets> {
    let query = RadioDirectoryQuery {
        hide_unsupported,
        ..Default::default()
    };
    compute_filtered_facets(conn, &query, tag_limit)
}

/// Computes cross-linked facet counts for `query` in a single scan: each facet
/// (countries, languages, codecs) applies all other active filters except its own
/// dimension so users can still switch values within that dimension (#2005).
pub fn compute_filtered_facets(
    conn: &Connection,
    query: &RadioDirectoryQuery,
    tag_limit: usize,
) -> Result<RadioDirectoryFacets> {
    let (clauses, bind_params) = build_where_clauses(query, false);
    let sql = format!(
        "SELECT tags, country, countrycode, language, codec, hls
         FROM radio_directory
         WHERE {}",
        clauses.join(" AND ")
    );
    let param_refs: Vec<&dyn ToSql> = bind_params.iter().map(|b| b.as_ref()).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(param_refs.as_slice(), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i32>(5)? != 0,
        ))
    })?;

    let NormalizedRadioFilters {
        countrycode: filter_cc,
        language: filter_lang,
        codec: filter_codec,
        ..
    } = NormalizedRadioFilters::new(query);

    let mut tag_counts: HashMap<String, i64> = HashMap::new();
    let mut country_counts: HashMap<String, (String, i64)> = HashMap::new();
    let mut language_counts: HashMap<String, i64> = HashMap::new();
    let mut codec_counts: HashMap<String, i64> = HashMap::new();

    for row in rows {
        let (tags, country, countrycode, language, codec, hls) = row?;
        if query.hide_unsupported && !can_play_stream(&codec, hls) {
            continue;
        }

        let matches_cc = filter_cc.as_ref().is_none_or(|cc| {
            countrycode.eq_ignore_ascii_case(cc) || country.eq_ignore_ascii_case(cc)
        });
        let matches_lang = filter_lang
            .as_ref()
            .is_none_or(|lang| language.split(',').any(|l| l.eq_ignore_ascii_case(lang)));
        let matches_codec = filter_codec
            .as_ref()
            .is_none_or(|c| codec.eq_ignore_ascii_case(c));

        if matches_cc && matches_lang && !codec.is_empty() {
            *codec_counts.entry(codec).or_default() += 1;
        }

        if matches_lang && matches_codec && (!countrycode.is_empty() || !country.is_empty()) {
            let key = if !countrycode.is_empty() {
                countrycode.clone()
            } else {
                country.to_uppercase()
            };
            let entry = country_counts
                .entry(key)
                .or_insert_with(|| (country.clone(), 0));
            if entry.0.is_empty() && !country.is_empty() {
                entry.0 = country;
            }
            entry.1 += 1;
        }

        if matches_cc && matches_codec && !language.is_empty() {
            for lang in language.split(',').filter(|l| !l.is_empty()) {
                *language_counts.entry(lang.to_string()).or_default() += 1;
            }
        }

        if matches_cc && matches_lang && matches_codec && !tags.is_empty() {
            for tag in tags.split(',').filter(|t| !t.is_empty()) {
                *tag_counts.entry(tag.to_string()).or_default() += 1;
            }
        }
    }

    let mut tags = into_sorted_facets(tag_counts, tag_limit);
    let mut countries: Vec<RadioBrowserFacetEntry> = country_counts
        .into_iter()
        .map(|(code, (name, stationcount))| RadioBrowserFacetEntry {
            name: if name.is_empty() { code.clone() } else { name },
            code: Some(code),
            stationcount,
        })
        .collect();
    sort_facet_entries(&mut countries);

    let languages = into_sorted_facets(language_counts, 0);
    let codecs = into_sorted_facets(codec_counts, 0);

    Ok(RadioDirectoryFacets {
        tags: std::mem::take(&mut tags),
        countries,
        languages,
        codecs,
    })
}

pub(super) fn sort_facet_entries(entries: &mut [RadioBrowserFacetEntry]) {
    entries.sort_by(|a, b| {
        b.stationcount
            .cmp(&a.stationcount)
            .then_with(|| a.name.cmp(&b.name))
    });
}

pub(super) fn into_sorted_facets(
    counts: HashMap<String, i64>,
    limit: usize,
) -> Vec<RadioBrowserFacetEntry> {
    let mut entries: Vec<RadioBrowserFacetEntry> = counts
        .into_iter()
        .map(|(name, stationcount)| RadioBrowserFacetEntry {
            name,
            code: None,
            stationcount,
        })
        .collect();
    sort_facet_entries(&mut entries);
    if limit > 0 && entries.len() > limit {
        entries.truncate(limit);
    }
    entries
}

/// Aggregates local `radio_directory` tag counts, canonicalizing each station's
/// tags through `GenreAliases::canonical_genres` so followed genres line up
/// with the user's own taxonomy (#2006).
pub fn get_canonical_radio_tags(
    conn: &Connection,
    aliases: &crate::genre_aliases::GenreAliases,
    hide_unsupported: bool,
    limit: usize,
) -> Result<Vec<RadioBrowserFacetEntry>> {
    let mut stmt = conn.prepare(
        "SELECT tags, codec, hls FROM radio_directory WHERE lastcheckok = 1 AND TRIM(tags) != ''",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i32>(2)? != 0,
        ))
    })?;

    // Track counts keyed by lowercased canonical name so case variants merge,
    // keeping the canonical spelling (or first-seen non-aliased spelling).
    let mut counts: HashMap<String, (String, i64)> = HashMap::new();
    for row in rows {
        let (tags_raw, codec, hls) = row?;
        if hide_unsupported && !can_play_stream(&codec, hls) {
            continue;
        }
        // `GenreAliases::canonical_genres` splits on `; ` and deduplicates case-insensitively.
        let normalized_raw = tags_raw.replace(',', "; ");
        for canonical in aliases.canonical_genres(&normalized_raw) {
            let key = canonical.to_lowercase();
            let entry = counts.entry(key).or_insert((canonical, 0));
            entry.1 += 1;
        }
    }

    Ok(into_sorted_facets(counts.into_values().collect(), limit))
}

/// Suggests genres from the user's most-played library tracks that have at
/// least one matching station in `radio_directory` (#2006). Returns entries
/// ordered by library play weight descending, carrying the matching radio
/// station count in `stationcount`.
pub fn suggest_radio_genres_from_library(
    conn: &Connection,
    aliases: &crate::genre_aliases::GenreAliases,
    hide_unsupported: bool,
    limit: usize,
) -> Result<Vec<RadioBrowserFacetEntry>> {
    let radio_tags = get_canonical_radio_tags(conn, aliases, hide_unsupported, 0)?;
    if radio_tags.is_empty() {
        return Ok(Vec::new());
    }
    let radio_by_key: HashMap<String, RadioBrowserFacetEntry> = radio_tags
        .into_iter()
        .map(|entry| (entry.name.to_lowercase(), entry))
        .collect();

    let sql = format!(
        "SELECT genre, SUM(COALESCE(playcount, 0)) AS plays, COUNT(*) AS tracks
         FROM songs
         WHERE {lib_where} AND TRIM(COALESCE(genre, '')) != ''
         GROUP BY genre",
        lib_where = crate::models::library_song_where("")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;

    let mut weights: HashMap<String, (i64, i64)> = HashMap::new();
    for row in rows {
        let (genre_raw, plays, tracks) = row?;
        for canonical in aliases.canonical_genres(&genre_raw) {
            let key = canonical.to_lowercase();
            if !radio_by_key.contains_key(&key) {
                continue;
            }
            let entry = weights.entry(key).or_insert((0, 0));
            entry.0 += plays;
            entry.1 += tracks;
        }
    }

    let mut ranked: Vec<(i64, i64, RadioBrowserFacetEntry)> = weights
        .into_iter()
        .filter_map(|(key, (plays, tracks))| {
            radio_by_key
                .get(&key)
                .cloned()
                .map(|entry| (plays, tracks, entry))
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.stationcount.cmp(&a.2.stationcount))
            .then_with(|| a.2.name.cmp(&b.2.name))
    });
    if limit > 0 && ranked.len() > limit {
        ranked.truncate(limit);
    }
    Ok(ranked.into_iter().map(|(_, _, entry)| entry).collect())
}

/// Tells Radio Browser a station was played, returning the stream URL it answers with.
/// `None` without asking while Offline.
pub async fn report_station_click(
    db: &Arc<Database>,
    stationuuid: &str,
) -> Result<Option<String>, String> {
    let online = crate::db::run_blocking(db, |conn| {
        Ok(crate::network_policy::is_online_enabled(conn))
    })
    .await
    .map_err(|e| e.to_string())?;
    if !online {
        return Ok(None);
    }
    let client = RadioBrowserClient::new(RADIO_BROWSER_USER_AGENT);
    client.report_station_click(stationuuid).await.map(Some)
}
