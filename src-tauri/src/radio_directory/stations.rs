//! Stations the user keeps: the `songs` and `radio_saved` rows behind them, and their sync.

use super::{mirror::*, *};
use crate::user_error::UserError;
use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

/// Default number of recently played/opened unreferenced station rows kept by
/// [`gc_unreferenced_stations`] (#2004).
pub const DEFAULT_RECENT_STATION_TAIL: usize = 20;

/// Canonical `radio://<stationuuid>` path stored on materialized `songs` rows.
pub fn station_uri(stationuuid: &str) -> String {
    format!("{}{}", crate::media_source::RADIO_URI_SCHEME, stationuuid)
}

/// Extracts `<stationuuid>` from a `radio://<stationuuid>` URI.
pub fn parse_station_uuid(location: &str) -> Option<&str> {
    location
        .strip_prefix(crate::media_source::RADIO_URI_SCHEME)
        .map(str::trim)
        .filter(|uuid| !uuid.is_empty())
}

/// Resolves the current `url_resolved` stream URL for `stationuuid` from the
/// local `radio_directory` mirror.
pub fn resolve_station_stream_url(conn: &Connection, stationuuid: &str) -> Result<Option<String>> {
    let url: Option<String> = conn
        .query_row(
            "SELECT NULLIF(TRIM(url_resolved), '') FROM radio_directory WHERE stationuuid = ?1 LIMIT 1",
            params![stationuuid],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(url)
}

/// Normalizes comma- or semicolon-delimited station tags into Luminous's
/// canonical `; `-delimited `songs.genre` format, trimming whitespace and
/// deduplicating case-insensitively while preserving first-seen casing.
pub(crate) fn station_tags_to_genre(tags: &str) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    let mut values = Vec::new();
    for part in tags.split([',', ';']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_lowercase()) {
            values.push(trimmed.to_string());
        }
    }
    (!values.is_empty()).then(|| crate::models::join_multi_value(&values))
}

/// Materialises a directory station as a `songs` row (`source = RadioBrowser`,
/// `path = radio://<stationuuid>`) so the Queue, playlists, and pins treat it as
/// a normal playable item (#2004). Idempotent: updates station metadata if the
/// row already exists.
pub fn materialize_station(conn: &Connection, stationuuid: &str) -> Result<crate::models::Song> {
    let uri = station_uri(stationuuid);
    let Some(station) = get_station_by_uuid(conn, stationuuid)? else {
        // If a saved/recent station was pruned from `radio_directory` upstream,
        // fall back to its already-materialized `songs` row when present.
        let sql = format!(
            "SELECT {} FROM songs WHERE path = ?1 LIMIT 1",
            crate::collection::SONG_SELECT_COLS
        );
        return conn
            .query_row(&sql, params![uri], crate::collection::row_to_song)
            .map_err(|_| anyhow::anyhow!("Radio station '{stationuuid}' not found in directory"));
    };
    let now = crate::clock::unix_now();
    let bitrate = (station.bitrate > 0).then_some(station.bitrate);
    let genre = station_tags_to_genre(&station.tags);
    let homepage = (!station.homepage.trim().is_empty()).then_some(station.homepage.as_str());
    let favicon_trimmed = station.favicon.trim();
    let favicon = (!favicon_trimmed.is_empty()
        && !favicon_trimmed.eq_ignore_ascii_case("null")
        && !favicon_trimmed.eq_ignore_ascii_case("undefined"))
    .then_some(favicon_trimmed);
    let artist = (!station.country.trim().is_empty()).then_some(station.country.as_str());

    let existing_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM songs WHERE path = ?1 LIMIT 1",
            params![uri],
            |r| r.get(0),
        )
        .optional()?;

    if let Some(song_id) = existing_id {
        conn.execute(
            "UPDATE songs SET
                source = ?1,
                filetype = ?2,
                url = ?3,
                stream_url = ?4,
                title = ?5,
                artist = ?6,
                genre = ?7,
                bitrate = ?8,
                length_nanosec = NULL,
                art_manual = COALESCE(?9, NULLIF(art_manual, 'null')),
                mtime = ?10,
                unavailable = 0
             WHERE id = ?11",
            params![
                crate::models::SongSource::RADIO_BROWSER_ID,
                crate::models::FileType::Stream as i32,
                homepage,
                station.url_resolved,
                station.name,
                artist,
                genre,
                bitrate,
                favicon,
                now,
                song_id,
            ],
        )?;
    } else {
        conn.execute(
            "INSERT INTO songs (
                source, filetype, path, url, stream_url, title, artist, genre,
                bitrate, length_nanosec, art_manual, mtime, unavailable
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                ?9, NULL, ?10, ?11, 0
             )",
            params![
                crate::models::SongSource::RADIO_BROWSER_ID,
                crate::models::FileType::Stream as i32,
                uri,
                homepage,
                station.url_resolved,
                station.name,
                artist,
                genre,
                bitrate,
                favicon,
                now,
            ],
        )?;
    }

    let sql = format!(
        "SELECT {} FROM songs WHERE path = ?1 LIMIT 1",
        crate::collection::SONG_SELECT_COLS
    );
    let song = conn.query_row(&sql, params![uri], crate::collection::row_to_song)?;
    Ok(song)
}

/// [`materialize_station`], then drops the station rows nothing refers to any more.
pub fn materialize_station_and_gc(
    conn: &Connection,
    stationuuid: &str,
) -> Result<crate::models::Song> {
    let song = materialize_station(conn, stationuuid)?;
    // Clearing out old rows can wait; the station the caller asked for is ready.
    let _ = gc_unreferenced_stations(conn, DEFAULT_RECENT_STATION_TAIL, Some(song.id));
    Ok(song)
}

/// Garbage-collects unreferenced `RadioBrowser` station rows from `songs` (#2004).
/// Keeps any row referenced by `playlist_items` (including the Queue),
/// `pinned_items` (a song pin by id, a station pin by uuid, #2010), `radio_saved`,
/// `protected_song_id` (if active), and the `keep_recent` most
/// recently played/materialized rows.
pub fn gc_unreferenced_stations(
    conn: &Connection,
    keep_recent: usize,
    protected_song_id: Option<i64>,
) -> Result<usize> {
    let sources_sql = &*crate::models::LIVE_STREAM_SOURCES_SQL;
    let sql = format!(
        "DELETE FROM songs
         WHERE source IN ({sources_sql})
           AND id != COALESCE(?1, -1)
           AND id NOT IN (
               SELECT song_id FROM playlist_items WHERE song_id IS NOT NULL
           )
           AND CAST(id AS TEXT) NOT IN (
               SELECT ref_key FROM pinned_items WHERE item_type = 'song'
           )
           AND path NOT IN (
               SELECT ?3 || stationuuid FROM radio_saved
           )
           AND id NOT IN (
               SELECT id FROM songs
               WHERE source IN ({sources_sql})
               ORDER BY COALESCE(lastplayed, mtime, added, 0) DESC, id DESC
               LIMIT ?2
           )"
    );
    let deleted = conn.execute(
        &sql,
        params![
            protected_song_id,
            keep_recent as i64,
            crate::media_source::RADIO_URI_SCHEME,
        ],
    )?;
    Ok(deleted)
}

/// Gives a playlist's stations that have lost their `songs` row a new one, for
/// those the directory still knows. The `songs_ai_playlist_relink` trigger
/// attaches the items to it.
pub(crate) fn restore_missing_station_songs(conn: &Connection, playlist_id: i64) -> Result<()> {
    let urls = conn
        .prepare(
            "SELECT DISTINCT url FROM playlist_items
             WHERE playlist_id = ?1 AND song_id IS NULL AND url LIKE 'radio://%'",
        )?
        .query_map(params![playlist_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for uuid in urls.iter().filter_map(|url| parse_station_uuid(url)) {
        if get_station_by_uuid(conn, uuid)?.is_some() {
            materialize_station(conn, uuid)?;
        }
    }
    Ok(())
}

/// The sync form of a station in `radio_directory`; `None` when the directory
/// has no such station.
pub(super) fn directory_station_snapshot(
    conn: &Connection,
    stationuuid: &str,
) -> Result<Option<luminous_sync::RadioStationSnapshot>> {
    let text = |v: Option<String>| v.filter(|s| !s.is_empty());
    let custom_cover_hash = crate::custom_cover::current(
        conn,
        &crate::custom_cover::CoverTarget::RadioStation {
            uuid: stationuuid.to_string(),
        },
    )?;
    Ok(conn
        .query_row(
            "SELECT name, url_resolved, homepage, favicon, country, tags, codec, hls, language
             FROM radio_directory WHERE stationuuid = ?1",
            params![stationuuid],
            |r| {
                let codec = text(r.get(6)?);
                // The HLS flag qualifies the codec, so it is only sent with one.
                let hls = match codec {
                    Some(_) => Some(r.get::<_, i32>(7)? != 0),
                    None => None,
                };
                Ok(luminous_sync::RadioStationSnapshot {
                    name: r.get(0)?,
                    stream_url: r.get(1)?,
                    homepage: text(r.get(2)?),
                    favicon: text(r.get(3)?),
                    country: text(r.get(4)?),
                    tags: crate::sync::parse_radio_tags(
                        &r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    ),
                    custom_cover_hash: custom_cover_hash.clone(),
                    codec,
                    hls,
                    language: text(r.get(8)?),
                })
            },
        )
        .optional()?)
}

/// The sync form of a radio station: the live `radio_directory` entry first,
/// else the station's materialized `songs` row (custom stations are never in
/// the directory, and pruned directory stations may only remain in `songs`).
pub(crate) fn station_snapshot(
    conn: &Connection,
    stationuuid: &str,
) -> Result<Option<luminous_sync::RadioStationSnapshot>> {
    if let Some(found) = directory_station_snapshot(conn, stationuuid)? {
        return Ok(Some(found));
    }
    let custom_cover_hash = crate::custom_cover::current(
        conn,
        &crate::custom_cover::CoverTarget::RadioStation {
            uuid: stationuuid.to_string(),
        },
    )?;
    Ok(conn
        .query_row(
            // `materialize_station` keeps the country in `artist` and the
            // favicon in `art_manual`.
            "SELECT title, stream_url, url, genre, artist, art_manual
             FROM songs WHERE path = ?1 LIMIT 1",
            params![station_uri(stationuuid)],
            |r| {
                Ok(luminous_sync::RadioStationSnapshot {
                    name: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    stream_url: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    homepage: r.get::<_, Option<String>>(2)?,
                    favicon: r
                        .get::<_, Option<String>>(5)?
                        .filter(|f| luminous_metadata::playlist::is_http_url(f)),
                    country: r
                        .get::<_, Option<String>>(4)?
                        .filter(|c| !c.trim().is_empty()),
                    tags: crate::sync::parse_radio_tags(
                        &r.get::<_, Option<String>>(3)?
                            .unwrap_or_default()
                            .replace(';', ","),
                    ),
                    custom_cover_hash: custom_cover_hash.clone(),
                    // A `songs` row keeps no codec, HLS flag or language.
                    codec: None,
                    hls: None,
                    language: None,
                })
            },
        )
        .optional()?)
}

/// The `radio_directory.tags` form: trimmed tags separated by a bare comma,
/// which tag filtering and the facet counts rely on.
pub(super) fn directory_tags(tags: &[String]) -> String {
    let tags: Vec<&str> = tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();
    tags.join(",")
}

/// Writes a synced station into `radio_directory`, without saving it to the
/// user's stations.
///
/// The codec, HLS flag and language are written only when the snapshot knows
/// them: a snapshot from a peer that predates those fields (#3286) leaves this
/// PC's own values, if any, in place. A station that never had a codec keeps
/// a blank one, which `luminous_audio::can_play_stream` treats as unknown.
pub(crate) fn upsert_synced_directory_station(
    conn: &Connection,
    stationuuid: &str,
    snap: &luminous_sync::RadioStationSnapshot,
) -> Result<()> {
    let codec = snap
        .codec
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    // The HLS flag qualifies the codec, so it travels with it.
    let hls = codec.and(snap.hls).map(i32::from);
    let language = snap
        .language
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty());
    conn.execute(
        "INSERT INTO radio_directory
             (stationuuid, name, url_resolved, homepage, favicon, country, tags,
              codec, hls, language, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, COALESCE(?8, ''), COALESCE(?9, 0),
                 COALESCE(?10, ''), ?11)
         ON CONFLICT(stationuuid) DO UPDATE SET
             name = excluded.name,
             url_resolved = excluded.url_resolved,
             homepage = excluded.homepage,
             favicon = excluded.favicon,
             country = excluded.country,
             tags = excluded.tags,
             codec = COALESCE(?8, radio_directory.codec),
             hls = COALESCE(?9, radio_directory.hls),
             language = COALESCE(?10, radio_directory.language),
             updated_at = excluded.updated_at",
        params![
            stationuuid,
            snap.name,
            snap.stream_url,
            snap.homepage.as_deref().unwrap_or(""),
            snap.favicon.as_deref().unwrap_or(""),
            snap.country.as_deref().unwrap_or(""),
            directory_tags(&snap.tags),
            codec,
            hls,
            language,
            crate::clock::unix_now(),
        ],
    )?;
    Ok(())
}

/// Ensures a synced playlist's station has a `songs` row under the same
/// `radio://` id as on the PC it came from. A station this PC already knows is
/// left as it is.
pub(crate) fn ensure_synced_station(
    conn: &Connection,
    stationuuid: &str,
    snap: &luminous_sync::RadioStationSnapshot,
) -> Result<()> {
    let uri = station_uri(stationuuid);
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM songs WHERE path = ?1)",
        params![uri],
        |r| r.get(0),
    )?;
    if exists || !luminous_metadata::playlist::is_http_url(&snap.stream_url) {
        return Ok(());
    }
    if stationuuid.starts_with(CUSTOM_STATION_UUID_PREFIX) {
        insert_custom_station(
            conn,
            &uri,
            snap.homepage.as_deref(),
            &snap.stream_url,
            &snap.name,
            station_tags_to_genre(&snap.tags.join(",")),
        )?;
    } else {
        if get_station_by_uuid(conn, stationuuid)?.is_none() {
            upsert_synced_directory_station(conn, stationuuid, snap)?;
        }
        materialize_station(conn, stationuuid)?;
    }
    Ok(())
}

/// Inserts `stationuuid` into `radio_saved` (idempotent) at the front of the
/// custom order so newly pinned stations appear first just like `saved_at DESC`
/// did before #2209.
pub(super) fn insert_saved_station(conn: &Connection, stationuuid: &str) -> Result<()> {
    let now = crate::clock::unix_now();
    conn.execute(
        "INSERT OR IGNORE INTO radio_saved (stationuuid, saved_at, position)
         VALUES (?1, ?2, COALESCE((SELECT MIN(position) - 1 FROM radio_saved), 0))",
        params![stationuuid, now],
    )?;
    Ok(())
}

/// Applies another PC's saved station: its metadata, then the saved entry.
pub(crate) fn apply_synced_saved_station(
    conn: &Connection,
    stationuuid: &str,
    snap: &luminous_sync::RadioStationSnapshot,
) -> Result<()> {
    upsert_synced_saved_station(conn, stationuuid, snap)?;
    insert_saved_station(conn, stationuuid)
}

/// Persists a synced saved station's metadata in its proper backing table:
/// custom stations (`CUSTOM_STATION_UUID_PREFIX`) live in `songs`, while
/// directory stations live in `radio_directory` with a materialized fallback
/// `songs` row so they survive directory prunes. Unlike `ensure_synced_station`
/// (insert-if-missing for playlist hydration), this overwrites existing
/// metadata so winning LWW `SetRadioStation` ops propagate edits. Non-HTTP
/// stream URLs are ignored.
pub(super) fn upsert_synced_saved_station(
    conn: &Connection,
    stationuuid: &str,
    snap: &luminous_sync::RadioStationSnapshot,
) -> Result<()> {
    if !luminous_metadata::playlist::is_http_url(&snap.stream_url) {
        return Ok(());
    }
    if stationuuid.starts_with(CUSTOM_STATION_UUID_PREFIX) {
        let uri = station_uri(stationuuid);
        let genre = station_tags_to_genre(&snap.tags.join(","));
        let updated =
            update_custom_row(conn, &uri, &snap.name, &snap.stream_url, genre.as_deref())?;
        conn.execute(
            "UPDATE songs SET url = ?1 WHERE path = ?2 AND source = ?3",
            params![
                snap.homepage.as_deref(),
                uri,
                crate::models::SongSource::STREAM_ID
            ],
        )?;
        if updated == 0 {
            insert_custom_station(
                conn,
                &uri,
                snap.homepage.as_deref(),
                &snap.stream_url,
                &snap.name,
                genre,
            )?;
        }
    } else {
        upsert_synced_directory_station(conn, stationuuid, snap)?;
        materialize_station(conn, stationuuid)?;
    }
    Ok(())
}

/// Records a `SetRadioStation` sync op if `stationuuid` is currently saved in
/// `radio_saved` and has a snapshot. Failures are logged rather than returned.
pub(crate) fn record_saved_station_sync_best_effort(conn: &Connection, stationuuid: &str) {
    let saved: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM radio_saved WHERE stationuuid = ?1)",
            params![stationuuid],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !saved {
        return;
    }
    match station_snapshot(conn, stationuuid) {
        Ok(Some(snapshot)) => {
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetRadioStation {
                    station_uuid: stationuuid.to_string(),
                    station: Some(snapshot),
                },
            );
        }
        Ok(None) => {}
        Err(e) => {
            log::warn!("Failed to snapshot radio station for sync: {e}");
        }
    }
}

/// Saves a station in `radio_saved` (idempotent) and materializes its fallback
/// `songs` row if present in `radio_directory` so it survives directory prunes (#2005).
pub fn save_station(conn: &Connection, stationuuid: &str) -> Result<()> {
    let uuid = stationuuid.trim();
    if uuid.is_empty() {
        return Ok(());
    }
    insert_saved_station(conn, uuid)?;
    let _ = materialize_station(conn, uuid);
    // A station neither table knows has nothing another PC could play.
    if let Some(snapshot) = station_snapshot(conn, uuid)? {
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::SetRadioStation {
                station_uuid: uuid.to_string(),
                station: Some(snapshot),
            },
        );
    }
    Ok(())
}

/// Resolves one station by uuid the way the saved list does: live
/// `radio_directory` metadata first, else the materialized `songs` row, else
/// `None` so a stale reference is dropped silently (#2010).
pub fn find_station(conn: &Connection, stationuuid: &str) -> Result<Option<RadioDirectoryStation>> {
    let uuid = clean_station_uuid(stationuuid);
    let uuid = uuid.as_str();
    if uuid.is_empty() {
        return Ok(None);
    }
    let sql = format!(
        "SELECT ?2, {JOINED_STATION_COLS}
         FROM (SELECT 1)
         LEFT JOIN radio_directory rd ON rd.stationuuid = ?2
         LEFT JOIN songs s ON s.path = (?1 || ?2)
         LIMIT 1"
    );
    let station = conn
        .query_row(
            &sql,
            params![crate::media_source::RADIO_URI_SCHEME, uuid],
            |row| station_from_joined_row(row, uuid.to_string(), true),
        )
        .optional()?
        .flatten();
    Ok(station)
}

/// Removes a station from `radio_saved` (idempotent) (#2005).
pub fn unsave_station(conn: &Connection, stationuuid: &str) -> Result<()> {
    let uuid = stationuuid.trim();
    let changed = conn.execute(
        "DELETE FROM radio_saved WHERE stationuuid = ?1",
        params![uuid],
    )?;
    if changed > 0 {
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::SetRadioStation {
                station_uuid: uuid.to_string(),
                station: None,
            },
        );
    }
    Ok(())
}

pub(super) fn station_from_joined_row(
    row: &rusqlite::Row<'_>,
    stationuuid: String,
    require_song_fallback: bool,
) -> rusqlite::Result<Option<RadioDirectoryStation>> {
    if row.get::<_, Option<String>>(1)?.is_some() {
        let unavailable = row.get::<_, Option<i32>>(26)?.unwrap_or(0) != 0;
        return decode_dir_station(row, 1, unavailable).map(Some);
    }

    let song_title: Option<String> = row.get(18)?;
    let song_stream_url: Option<String> = row.get(19)?;
    if require_song_fallback && song_title.is_none() && song_stream_url.is_none() {
        return Ok(None);
    }

    // A `songs` row keeps no codec, so the station is judged as one whose codec
    // is unknown, by the same rule as every directory row.
    let codec = String::new();
    let hls = false;
    Ok(Some(RadioDirectoryStation {
        stationuuid,
        name: song_title.unwrap_or_default(),
        url_resolved: song_stream_url.unwrap_or_default(),
        homepage: row.get::<_, Option<String>>(20)?.unwrap_or_default(),
        favicon: row.get::<_, Option<String>>(21)?.unwrap_or_default(),
        tags: row.get::<_, Option<String>>(22)?.unwrap_or_default(),
        country: row.get::<_, Option<String>>(23)?.unwrap_or_default(),
        countrycode: String::new(),
        language: String::new(),
        playable: luminous_audio::can_play_stream(&codec, hls),
        reduced_quality: luminous_audio::plays_at_reduced_quality(&codec, hls),
        codec,
        bitrate: luminous_remote::radiobrowser::normalize_bitrate_kbps(
            row.get::<_, Option<i32>>(24)?.unwrap_or(0),
        ),
        hls,
        votes: 0,
        clickcount: 0,
        lastcheckok: true,
        changeuuid: String::new(),
        updated_at: row.get::<_, Option<i64>>(25)?.unwrap_or(0),
        unavailable: row.get::<_, Option<i32>>(26)?.unwrap_or(0) != 0,
    }))
}

pub(super) const JOINED_STATION_COLS: &str = "
    rd.stationuuid, rd.name, rd.url_resolved, rd.homepage, rd.favicon,
    rd.tags, rd.country, rd.countrycode, rd.language, rd.codec,
    rd.bitrate, rd.hls, rd.votes, rd.clickcount, rd.lastcheckok,
    rd.changeuuid, rd.updated_at,
    s.title, s.stream_url, s.url, s.art_manual, s.genre, s.artist,
    s.bitrate, COALESCE(s.lastplayed, s.mtime, s.added, 0),
    COALESCE(s.unavailable, 0)
";

pub(super) fn collect_joined_stations<I>(
    rows: I,
    hide_unsupported: bool,
) -> Result<Vec<RadioDirectoryStation>>
where
    I: Iterator<Item = rusqlite::Result<Option<RadioDirectoryStation>>>,
{
    let mut stations = Vec::new();
    for item in rows {
        if let Some(st) = item? {
            if !hide_unsupported || st.playable {
                stations.push(st);
            }
        }
    }
    Ok(stations)
}

/// Lists user-saved stations ordered by custom `position ASC`, then `saved_at DESC` (#2005, #2209).
/// Prefers live `radio_directory` metadata and falls back to materialized `songs`
/// metadata if a saved station was pruned upstream.
pub fn list_saved_stations(
    conn: &Connection,
    hide_unsupported: bool,
) -> Result<Vec<RadioDirectoryStation>> {
    let sql = format!(
        "SELECT rs.stationuuid, {JOINED_STATION_COLS}
         FROM radio_saved rs
         LEFT JOIN radio_directory rd ON rd.stationuuid = rs.stationuuid
         LEFT JOIN songs s ON s.path = (?1 || rs.stationuuid)
         ORDER BY rs.position ASC, rs.saved_at DESC, rs.stationuuid ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![crate::media_source::RADIO_URI_SCHEME], |row| {
        let saved_uuid: String = row.get(0)?;
        station_from_joined_row(row, saved_uuid, true)
    })?;
    collect_joined_stations(rows, hide_unsupported)
}

/// Persists a custom display order for saved radio stations (#2209).
/// Unknown UUIDs are ignored; any saved stations omitted from `order` keep
/// their relative order after the explicitly ordered ones.
pub fn reorder_saved_stations(conn: &Connection, order: &[String]) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare("UPDATE radio_saved SET position = ?1 WHERE stationuuid = ?2")?;
        for (idx, uuid) in order.iter().enumerate() {
            stmt.execute(params![idx as i64, uuid.trim()])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Stamps `song_id`'s `lastplayed` with `now` if it is a live station — the
/// only thing that puts a station in Recently Played. Called by the player
/// when a station actually starts playing; a library track is left alone
/// (its plays are recorded through play history and scrobbling instead).
pub fn record_station_play(conn: &Connection, song_id: i64, now: i64) -> Result<()> {
    let sources_sql = &*crate::models::LIVE_STREAM_SOURCES_SQL;
    conn.execute(
        &format!("UPDATE songs SET lastplayed = ?1 WHERE id = ?2 AND source IN ({sources_sql})"),
        params![now, song_id],
    )?;
    Ok(())
}

/// Records a live station play (when `real_play` is true) and prunes
/// unreferenced station rows beyond the recent-station tail.
pub fn note_station_started(conn: &Connection, song_id: i64, real_play: bool) {
    // Only a real start counts as a play: silent commits (`real_play == false`)
    // must not move the station up Recently Played.
    if real_play {
        if let Err(e) = record_station_play(conn, song_id, crate::clock::unix_now()) {
            log::warn!("Failed to record station play for song {song_id}: {e}");
        }
    }
    if let Err(e) = gc_unreferenced_stations(conn, DEFAULT_RECENT_STATION_TAIL, Some(song_id)) {
        log::warn!("Failed to prune unreferenced stations for song {song_id}: {e}");
    }
}

/// Lists the radio stations the user actually played, most recent first
/// (#2005). A station that only has a row — saved, added, imported into a
/// station list or pinned, but never played — isn't listed (#2279).
pub fn list_recent_stations(
    conn: &Connection,
    limit: usize,
    hide_unsupported: bool,
) -> Result<Vec<RadioDirectoryStation>> {
    let limit = limit.clamp(1, 200);
    let prefix_len = crate::media_source::RADIO_URI_SCHEME.len() as i64;
    let sources_sql = &*crate::models::LIVE_STREAM_SOURCES_SQL;
    let sql = format!(
        "SELECT SUBSTR(s.path, ?1 + 1) AS stationuuid, {JOINED_STATION_COLS}
         FROM songs s
         LEFT JOIN radio_directory rd ON rd.stationuuid = SUBSTR(s.path, ?1 + 1)
         WHERE s.source IN ({sources_sql})
           AND s.path LIKE (?2 || '%')
           AND s.lastplayed IS NOT NULL
         ORDER BY s.lastplayed DESC, s.id DESC
         LIMIT ?3"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        params![
            prefix_len,
            crate::media_source::RADIO_URI_SCHEME,
            limit as i64
        ],
        |row| {
            let uuid: String = row.get(0)?;
            station_from_joined_row(row, uuid, false)
        },
    )?;
    collect_joined_stations(rows, hide_unsupported)
}

/// Returns IDs of playlists that contain at least one live-stream station (#2005, #2009).
pub fn list_radio_playlist_ids(conn: &Connection) -> Result<Vec<i64>> {
    let sources_sql = &*crate::models::LIVE_STREAM_SOURCES_SQL;
    let sql = format!(
        "SELECT DISTINCT pi.playlist_id
         FROM playlist_items pi
         JOIN songs s ON s.id = pi.song_id
         WHERE s.source IN ({sources_sql})
         ORDER BY pi.playlist_id ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let ids = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    Ok(ids)
}

/// Prefix used for user-added / imported custom station UUIDs so they never
/// collide with Radio Browser UUIDs (#2009).
pub const CUSTOM_STATION_UUID_PREFIX: &str = "custom-";

/// Finds an existing live-stream `songs` row for `stream_url` or creates a new
/// `SongSource::Stream` row (`path = radio://custom-<uuid>`) so custom and
/// playlist-imported stations play, queue, and exclude from stats/scrobbling
/// uniformly with directory stations (#2009).
pub fn upsert_stream_station(
    conn: &Connection,
    stream_url: &str,
    name: Option<&str>,
    tags: Option<&str>,
) -> Result<crate::models::Song> {
    upsert_stream_station_inner(conn, stream_url, name, tags, false)
}

/// The `songs` row of a custom station, which has no directory entry.
pub(super) fn insert_custom_station(
    conn: &Connection,
    uri: &str,
    homepage: Option<&str>,
    stream_url: &str,
    title: &str,
    genre: Option<String>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO songs (
            source, filetype, path, url, stream_url, title, genre,
            length_nanosec, mtime, unavailable
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, 0)",
        params![
            crate::models::SongSource::STREAM_ID,
            crate::models::FileType::Stream as i32,
            uri,
            homepage,
            stream_url,
            title,
            genre,
            crate::clock::unix_now(),
        ],
    )?;
    Ok(())
}

pub(super) fn upsert_stream_station_inner(
    conn: &Connection,
    stream_url: &str,
    name: Option<&str>,
    tags: Option<&str>,
    update_existing_stream: bool,
) -> Result<crate::models::Song> {
    let url = stream_url.trim();
    if !luminous_metadata::playlist::is_http_url(url) {
        anyhow::bail!(UserError::StationUrlInvalid);
    }

    let sources_sql = &*crate::models::LIVE_STREAM_SOURCES_SQL;
    let existing_sql = format!(
        "SELECT {} FROM songs
         WHERE source IN ({sources_sql}) AND (stream_url = ?1 OR path = ?1)
         ORDER BY id ASC LIMIT 1",
        crate::collection::SONG_SELECT_COLS
    );
    if let Some(mut existing) = conn
        .query_row(&existing_sql, params![url], crate::collection::row_to_song)
        .optional()?
    {
        if existing.unavailable {
            conn.execute(
                "UPDATE songs SET unavailable = 0 WHERE id = ?1",
                params![existing.id],
            )?;
            existing.unavailable = false;
        }
        if update_existing_stream && existing.source == crate::models::SongSource::Stream {
            let trimmed_name = name.map(str::trim).filter(|s| !s.is_empty());
            let genre = tags.and_then(station_tags_to_genre);
            let now = crate::clock::unix_now();
            conn.execute(
                "UPDATE songs SET title = COALESCE(?1, title), genre = ?2, mtime = ?3 WHERE id = ?4",
                params![trimmed_name, genre, now, existing.id],
            )?;
            if let Some(t) = trimmed_name {
                existing.title = Some(t.to_string());
            }
            existing.genre = genre;
            existing.mtime = Some(now);
        }
        return Ok(existing);
    }

    let custom_uuid = format!("{CUSTOM_STATION_UUID_PREFIX}{}", uuid::Uuid::new_v4());
    let uri = station_uri(&custom_uuid);
    let title = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(url);
    let genre = tags.and_then(station_tags_to_genre);

    insert_custom_station(conn, &uri, None, url, title, genre)?;

    let fetch_sql = format!(
        "SELECT {} FROM songs WHERE path = ?1 LIMIT 1",
        crate::collection::SONG_SELECT_COLS
    );
    let song = conn.query_row(&fetch_sql, params![uri], crate::collection::row_to_song)?;
    Ok(song)
}

/// Adds a user-defined custom station to `songs` (`SongSource::Stream`) and
/// `radio_saved`, completely separate from `radio_directory` so directory syncs
/// never overwrite it (#2009).
pub fn add_custom_station(
    conn: &Connection,
    name: &str,
    stream_url: &str,
    tags: &str,
) -> Result<RadioDirectoryStation> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        anyhow::bail!(UserError::StationNameMissing);
    }
    let song = upsert_stream_station_inner(conn, stream_url, Some(trimmed_name), Some(tags), true)?;
    let uuid = song
        .path
        .as_deref()
        .and_then(parse_station_uuid)
        .ok_or_else(|| anyhow::anyhow!("Custom station missing radio:// path"))?
        .to_string();

    save_station(conn, &uuid)?;
    find_station(conn, &uuid)?.ok_or_else(|| anyhow::anyhow!("Failed to load saved custom station"))
}

/// Rewrites a custom station's `songs` row, returning how many rows had that path.
fn update_custom_row(
    conn: &Connection,
    uri: &str,
    name: &str,
    stream_url: &str,
    genre: Option<&str>,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE songs
         SET title = ?1, stream_url = ?2, genre = ?3, mtime = ?4, unavailable = 0
         WHERE path = ?5 AND source = ?6",
        params![
            name,
            stream_url,
            genre,
            crate::clock::unix_now(),
            uri,
            crate::models::SongSource::STREAM_ID,
        ],
    )
}

/// Updates an existing user-added custom station's name, stream URL, and tags (#2009).
pub fn update_custom_station(
    conn: &Connection,
    stationuuid: &str,
    name: &str,
    stream_url: &str,
    tags: &str,
) -> Result<RadioDirectoryStation> {
    let uuid = stationuuid.trim();
    if !uuid.starts_with(CUSTOM_STATION_UUID_PREFIX) {
        anyhow::bail!("Only custom stations can be edited");
    }
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        anyhow::bail!(UserError::StationNameMissing);
    }
    let url = stream_url.trim();
    if !luminous_metadata::playlist::is_http_url(url) {
        anyhow::bail!(UserError::StationUrlInvalid);
    }
    let uri = station_uri(uuid);
    let genre = station_tags_to_genre(tags);
    let updated = update_custom_row(conn, &uri, trimmed_name, url, genre.as_deref())?;
    if updated == 0 {
        anyhow::bail!("Custom station '{uuid}' not found");
    }
    record_saved_station_sync_best_effort(conn, uuid);
    find_station(conn, uuid)?
        .ok_or_else(|| anyhow::anyhow!("Failed to load updated custom station"))
}
