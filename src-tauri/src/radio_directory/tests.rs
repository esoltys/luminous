use super::{mirror::*, probe::*, stations::*, *};
use crate::db::Database;
use crate::APP_USER_AGENT;
use luminous_remote::radiobrowser::{RadioBrowserClient, RadioBrowserStation};
use rusqlite::{params, Connection};
use std::sync::Arc;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn test_db() -> (tempfile::TempDir, Arc<Database>) {
    let dir = tempfile::Builder::new()
        .prefix("luminous_radio_dir_test_")
        .tempdir()
        .unwrap();
    let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
    (dir, db)
}

#[allow(clippy::too_many_arguments)]
fn sample_station_json(
    uuid: &str,
    changeuuid: &str,
    name: &str,
    tags: &str,
    country: &str,
    countrycode: &str,
    language: &str,
    codec: &str,
    bitrate: i32,
    hls: i32,
    clickcount: i32,
    lastcheckok: i32,
    changetime: &str,
) -> serde_json::Value {
    serde_json::json!({
        "stationuuid": uuid,
        "changeuuid": changeuuid,
        "name": name,
        "url_resolved": format!("https://stream.example/{uuid}.mp3"),
        "homepage": format!("https://example.com/{uuid}"),
        "favicon": "",
        "tags": tags,
        "country": country,
        "countrycode": countrycode,
        "language": language,
        "codec": codec,
        "bitrate": bitrate,
        "hls": hls,
        "votes": 10,
        "clickcount": clickcount,
        "lastcheckok": lastcheckok,
        "lastchangetime_iso8601": changetime
    })
}

#[tokio::test]
async fn first_sync_pages_full_directory_and_populates_fts_and_facets() {
    let (_dir, db) = test_db();
    let server = MockServer::start().await;

    // Before first sync: not opted in, empty mirror
    {
        let conn = db.pool.get().unwrap();
        let status = get_status(&conn, None, false).unwrap();
        assert!(!status.opted_in);
        assert_eq!(status.station_count, 0);
    }

    // Page 1 (limit=2 -> full page, triggers page 2)
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .and(query_param("hidebroken", "true"))
        .and(query_param("offset", "0"))
        .and(query_param("limit", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-jazz-ca",
                "chg-1",
                "Jazz FM91 Toronto",
                "jazz,smooth jazz",
                "Canada",
                "CA",
                "english",
                "MP3",
                192,
                0,
                500,
                1,
                "2026-11-10T10:00:00Z"
            ),
            sample_station_json(
                "s-metal-fi",
                "chg-2",
                "Radio Rock Helsinki",
                "folk metal,metal,rock",
                "Finland",
                "FI",
                "finnish",
                "FLAC",
                1000,
                0,
                300,
                1,
                "2026-11-12T10:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    // Page 2 (limit=2 -> returns 1 item, ends pagination)
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .and(query_param("hidebroken", "true"))
        .and(query_param("offset", "2"))
        .and(query_param("limit", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-flv-us",
                "chg-3",
                "Unsupported FLV Stream",
                "jazz,news",
                "United States",
                "US",
                "english",
                "FLV",
                64,
                1,
                900,
                1,
                "2026-11-11T10:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    let client = RadioBrowserClient::with_servers(vec![server.uri()], RADIO_BROWSER_USER_AGENT);
    let mut progress_events = Vec::new();
    let stats = sync_with_client(&db, &client, 2, 100, 1_700_000_000, |p| {
        progress_events.push(p);
    })
    .await
    .expect("initial full sync succeeds");

    assert_eq!(stats.mode, "full");
    assert_eq!(stats.upserted, 3);
    assert_eq!(stats.total_stations, 3);
    assert!(progress_events.last().unwrap().done);

    let conn = db.pool.get().unwrap();
    let status = get_status(&conn, Some(1_700_086_400), false).unwrap();
    assert!(status.opted_in);
    assert_eq!(status.station_count, 3);
    assert_eq!(status.playable_station_count, 2);
    assert_eq!(status.last_synced_at, Some(1_700_000_000));
    assert_eq!(status.last_full_sync_at, Some(1_700_000_000));

    // chg-2 had the newest timestamp ("2026-11-12T10:00:00Z")
    let meta = load_meta(&conn).unwrap();
    assert_eq!(meta.last_change_uuid.as_deref(), Some("chg-2"));

    // Playable filter hides the unsupported station by default
    let playable_jazz = query_stations(
        &conn,
        &RadioDirectoryQuery {
            tag: Some("jazz".to_string()),
            hide_unsupported: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(playable_jazz.len(), 1);
    assert_eq!(playable_jazz[0].stationuuid, "s-jazz-ca");

    // Including unsupported returns the FLV station too, ordered by clickcount DESC
    let all_jazz = query_stations(
        &conn,
        &RadioDirectoryQuery {
            tag: Some("jazz".to_string()),
            hide_unsupported: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(all_jazz.len(), 2);
    assert_eq!(all_jazz[0].stationuuid, "s-flv-us");

    // FTS5 search matches prefix on name/tags/country
    let fts_results = query_stations(
        &conn,
        &RadioDirectoryQuery {
            search: Some("helsin folk".to_string()),
            hide_unsupported: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(fts_results.len(), 1);
    assert_eq!(fts_results[0].stationuuid, "s-metal-fi");

    // Local facet counts respect hide_unsupported
    let facets = compute_local_facets(&conn, true, 50).unwrap();
    assert_eq!(facets.countries.len(), 2);
    assert_eq!(
        facets
            .tags
            .iter()
            .find(|t| t.name == "jazz")
            .map(|t| t.stationcount),
        Some(1)
    );
}

/// #2199: a full page with a row that normalisation drops is still a full page, so the
/// next page is fetched, at the raw offset.
#[tokio::test]
async fn full_sync_keeps_paging_when_normalisation_drops_a_row() {
    let (_dir, db) = test_db();
    let server = MockServer::start().await;

    let station = |uuid: &str, chg: &str| {
        sample_station_json(
            uuid,
            chg,
            uuid,
            "pop",
            "Canada",
            "CA",
            "english",
            "MP3",
            128,
            0,
            1,
            1,
            "2026-11-10T10:00:00Z",
        )
    };
    let mut urlless = station("s-no-url", "chg-2");
    urlless["url_resolved"] = serde_json::json!("");

    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .and(query_param("offset", "0"))
        .and(query_param("limit", "2"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!([station("s-a", "chg-1"), urlless])),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .and(query_param("offset", "2"))
        .and(query_param("limit", "2"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([station("s-b", "chg-3")])),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = RadioBrowserClient::with_servers(vec![server.uri()], RADIO_BROWSER_USER_AGENT);
    let stats = sync_with_client(&db, &client, 2, 100, 1_700_000_000, |_| {})
        .await
        .expect("full sync succeeds");

    assert_eq!(stats.mode, "full");
    assert_eq!(stats.upserted, 2);
    assert_eq!(stats.total_stations, 2);
    let conn = db.pool.get().unwrap();
    assert!(get_station_by_uuid(&conn, "s-b").unwrap().is_some());
    drop(conn);
    server.verify().await;
}

/// #2199: a mirror whose change cursor was dropped by migration 94 gets a full resync,
/// even though it was synced recently.
#[test]
fn recent_mirror_without_change_cursor_gets_full_resync() {
    let meta = DirectoryMetaRow {
        opted_in: true,
        last_synced_at: Some(1_700_000_000),
        last_full_sync_at: Some(1_700_000_000),
        last_change_uuid: None,
        last_error: None,
    };
    assert_eq!(
        choose_sync_plan(&meta, 1_700_000_100, 10_017),
        SyncPlan::Full
    );
}

#[tokio::test]
async fn incremental_sync_updates_changed_and_evicts_newly_broken_stations() {
    let (_dir, db) = test_db();
    let server = MockServer::start().await;

    // Seed initial state from 1 day ago
    let t0 = 1_700_000_000i64;
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-1",
                "chg-1",
                "Station One",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                100,
                1,
                "2026-11-10T10:00:00Z"
            ),
            sample_station_json(
                "s-2",
                "chg-2",
                "Station Two",
                "pop",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                50,
                1,
                "2026-11-11T10:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    let client = RadioBrowserClient::with_servers(vec![server.uri()], RADIO_BROWSER_USER_AGENT);
    sync_with_client(&db, &client, 10, 100, t0, |_| {})
        .await
        .unwrap();

    // Incremental sync 1 day later: s-1 updated its bitrate, s-2 became broken (lastcheckok=0), s-3 added
    Mock::given(method("GET"))
        .and(path("/json/stations/changed"))
        .and(query_param("lastchangeuuid", "chg-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            { "changeuuid": "chg-3", "stationuuid": "s-1", "name": "Station One HD" },
            { "changeuuid": "chg-4", "stationuuid": "s-2", "name": "Station Two" },
            { "changeuuid": "chg-5", "stationuuid": "s-3", "name": "Station Three" }
        ])))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/json/stations/byuuid"))
        .and(query_param("uuids", "s-1,s-2,s-3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-1",
                "chg-3",
                "Station One HD",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                320,
                0,
                150,
                1,
                "2026-11-12T10:00:00Z"
            ),
            sample_station_json(
                "s-2",
                "chg-4",
                "Station Two",
                "pop",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                50,
                0,
                "2026-11-12T11:00:00Z"
            ),
            sample_station_json(
                "s-3",
                "chg-5",
                "Station Three",
                "ambient",
                "Germany",
                "DE",
                "german",
                "OGG",
                192,
                0,
                80,
                1,
                "2026-11-12T12:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    let t1 = t0 + 86_400;
    let stats = sync_with_client(&db, &client, 10, 100, t1, |_| {})
        .await
        .expect("incremental sync succeeds");

    assert_eq!(stats.mode, "incremental");
    assert_eq!(stats.upserted, 2);
    assert_eq!(stats.removed, 1);
    assert_eq!(stats.total_stations, 2);

    let conn = db.pool.get().unwrap();
    let s1 = get_station_by_uuid(&conn, "s-1").unwrap().unwrap();
    assert_eq!(s1.name, "Station One HD");
    assert_eq!(s1.bitrate, 320);
    assert!(get_station_by_uuid(&conn, "s-2").unwrap().is_none());
    assert!(get_station_by_uuid(&conn, "s-3").unwrap().is_some());
    assert_eq!(
        load_meta(&conn).unwrap().last_change_uuid.as_deref(),
        Some("chg-5")
    );
}

#[tokio::test]
async fn falls_back_to_full_resync_when_last_sync_is_older_than_30_day_window() {
    let (_dir, db) = test_db();
    let server = MockServer::start().await;

    let t0 = 1_700_000_000i64;
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-old",
                "chg-old",
                "Old Station",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                10,
                1,
                "2026-10-01T10:00:00Z"
            ),
            sample_station_json(
                "s-survivor",
                "chg-surv",
                "Survivor Station",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                20,
                1,
                "2026-10-02T10:00:00Z"
            )
        ])))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let client = RadioBrowserClient::with_servers(vec![server.uri()], RADIO_BROWSER_USER_AGENT);
    sync_with_client(&db, &client, 10, 100, t0, |_| {})
        .await
        .unwrap();

    // 31 days later: s-old is gone from the directory, s-survivor remains, s-fresh added.
    // `/json/stations/changed` is NOT even called because `now - last_synced_at > 25 days`.
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-survivor",
                "chg-surv-2",
                "Survivor Station",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                25,
                1,
                "2026-11-15T10:00:00Z"
            ),
            sample_station_json(
                "s-fresh",
                "chg-fresh",
                "Fresh Station",
                "jazz",
                "Canada",
                "CA",
                "english",
                "MP3",
                256,
                0,
                40,
                1,
                "2026-11-16T10:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    let t_expired = t0 + 31 * 86_400;
    let stats = sync_with_client(&db, &client, 10, 100, t_expired, |_| {})
        .await
        .expect("full resync fallback succeeds");

    assert_eq!(stats.mode, "full");
    assert_eq!(stats.upserted, 2);
    assert_eq!(stats.removed, 1); // s-old pruned!
    assert_eq!(stats.total_stations, 2);

    let conn = db.pool.get().unwrap();
    assert!(get_station_by_uuid(&conn, "s-old").unwrap().is_none());
    assert!(get_station_by_uuid(&conn, "s-survivor").unwrap().is_some());
    assert!(get_station_by_uuid(&conn, "s-fresh").unwrap().is_some());
}

#[tokio::test]
async fn falls_back_to_full_resync_when_server_ignores_unknown_change_uuid() {
    let (_dir, db) = test_db();
    let server = MockServer::start().await;

    // Initial sync at 2026-11-10T10:00:00Z (1794304800)
    let t0 = "2026-11-10T10:00:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second();
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-1",
                "chg-1",
                "Station One",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                10,
                1,
                "2026-11-10T10:00:00Z"
            )
        ])))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let client = RadioBrowserClient::with_servers(vec![server.uri()], RADIO_BROWSER_USER_AGENT);
    sync_with_client(&db, &client, 10, 100, t0, |_| {})
        .await
        .unwrap();

    // 2 days later, we attempt incremental sync with `lastchangeuuid=chg-1`,
    // but the server had a DB restore and doesn't recognize `chg-1`, so it dumps
    // changes starting from 20 days earlier ("2026-10-20T00:00:00Z").
    Mock::given(method("GET"))
        .and(path("/json/stations/changed"))
        .and(query_param("lastchangeuuid", "chg-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            {
                "changeuuid": "chg-ancient",
                "stationuuid": "s-1",
                "name": "Station One Ancient",
                "lastchangetime_iso8601": "2026-10-20T00:00:00Z"
            }
        ])))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/json/stations/byuuid"))
        .and(query_param("uuids", "s-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-1",
                "chg-ancient",
                "Station One Ancient",
                "rock",
                "Canada",
                "CA",
                "english",
                "MP3",
                128,
                0,
                10,
                1,
                "2026-10-20T00:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    // Full resync fallback endpoint
    Mock::given(method("GET"))
        .and(path("/json/stations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            sample_station_json(
                "s-2",
                "chg-2",
                "Station Two Rebuilt",
                "jazz",
                "Canada",
                "CA",
                "english",
                "MP3",
                256,
                0,
                50,
                1,
                "2026-11-12T10:00:00Z"
            )
        ])))
        .mount(&server)
        .await;

    let t1 = t0 + 2 * 86_400;
    let stats = sync_with_client(&db, &client, 10, 100, t1, |_| {})
        .await
        .expect("falls back to full resync when server dumps old change history");

    assert_eq!(stats.mode, "full");
    assert_eq!(stats.total_stations, 1);
    let conn = db.pool.get().unwrap();
    assert!(get_station_by_uuid(&conn, "s-1").unwrap().is_none());
    assert!(get_station_by_uuid(&conn, "s-2").unwrap().is_some());
}

#[test]
fn materialize_station_is_idempotent_and_gc_preserves_refs_and_tail() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();

    let stations: Vec<RadioBrowserStation> = (1..=5)
        .map(|i| RadioBrowserStation {
            stationuuid: format!("uuid-{i}"),
            changeuuid: format!("c-{i}"),
            name: format!("Station {i}"),
            url_resolved: format!("https://resolved.example/{i}.mp3"),
            homepage: "https://example.org".into(),
            favicon: String::new(),
            tags: "ambient,chill".into(),
            country: "Canada".into(),
            countrycode: "CA".into(),
            language: "english".into(),
            codec: "MP3".into(),
            bitrate: 192,
            hls: false,
            votes: 10,
            clickcount: 20,
            lastcheckok: true,
            lastchangetime_iso8601: None,
        })
        .collect();
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(&tx, &stations, 1000).unwrap();
    tx.commit().unwrap();

    let s1 = materialize_station(&conn, "uuid-1").unwrap();
    assert_eq!(s1.source, crate::models::SongSource::RadioBrowser);
    assert_eq!(s1.filetype, crate::models::FileType::Stream);
    assert_eq!(s1.path.as_deref(), Some("radio://uuid-1"));
    assert_eq!(s1.length_nanosec, None);

    // Idempotent re-materialize returns the same row id.
    let s1_again = materialize_station(&conn, "uuid-1").unwrap();
    assert_eq!(s1_again.id, s1.id);

    let s2 = materialize_station(&conn, "uuid-2").unwrap();
    let s3 = materialize_station(&conn, "uuid-3").unwrap();
    let s4 = materialize_station(&conn, "uuid-4").unwrap();
    let s5 = materialize_station(&conn, "uuid-5").unwrap();

    // Reference s1 via a playlist, and s2 via pinned_items.
    conn.execute(
        "INSERT INTO playlists (id, name, dynamic_enabled) VALUES (10, 'Radio Favs', 0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO playlist_items (playlist_id, position, uuid, type, song_id) VALUES (10, 0, 'item-1', 0, ?1)",
        params![s1.id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO pinned_items (item_type, ref_key, position, pinned_at) VALUES ('song', ?1, 0, 1000)",
        params![s2.id.to_string()],
    )
    .unwrap();

    // Keep tail of 1 most recent (s5) + protected s3; s4 should be GC'd, while s1, s2, s3, s5 survive.
    let deleted = gc_unreferenced_stations(&conn, 1, Some(s3.id)).unwrap();
    assert_eq!(deleted, 1);

    let surviving_ids: Vec<i64> = {
        let mut stmt = conn
            .prepare("SELECT id FROM songs WHERE source = ?1 ORDER BY id")
            .unwrap();
        stmt.query_map(params![crate::models::SongSource::RADIO_BROWSER_ID], |r| {
            r.get(0)
        })
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
    };
    assert_eq!(surviving_ids, vec![s1.id, s2.id, s3.id, s5.id]);
    let _ = s4;
}

#[test]
fn saved_station_survives_prune_and_gc_then_drops_when_gone() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let station = |uuid: &str| RadioBrowserStation {
        stationuuid: uuid.into(),
        changeuuid: format!("c-{uuid}"),
        name: format!("Station {uuid}"),
        url_resolved: format!("https://stream.example/{uuid}.mp3"),
        homepage: "https://example.org".into(),
        favicon: String::new(),
        tags: "jazz".into(),
        country: "Canada".into(),
        countrycode: "CA".into(),
        language: "english".into(),
        codec: "MP3".into(),
        bitrate: 128,
        hls: false,
        votes: 1,
        clickcount: 1,
        lastcheckok: true,
        lastchangetime_iso8601: None,
    };
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(&tx, &[station("uuid-p")], 1000).unwrap();
    tx.commit().unwrap();

    save_station(&conn, "uuid-p").unwrap();

    // Live directory metadata wins while the station is listed.
    let live = find_station(&conn, "uuid-p").unwrap().unwrap();
    assert_eq!(live.codec, "MP3");
    assert_eq!(live.countrycode, "CA");

    // Saving keeps its fallback row out of GC, even with no tail to spare.
    assert_eq!(gc_unreferenced_stations(&conn, 0, None).unwrap(), 0);

    // Pruned upstream: resolves from the materialized row instead.
    conn.execute(
        "DELETE FROM radio_directory WHERE stationuuid = 'uuid-p'",
        [],
    )
    .unwrap();
    let fallback = find_station(&conn, "uuid-p").unwrap().unwrap();
    assert_eq!(fallback.name, "Station uuid-p");
    assert_eq!(fallback.url_resolved, "https://stream.example/uuid-p.mp3");

    // Gone everywhere: it no longer resolves, without an error.
    conn.execute("DELETE FROM songs WHERE path = 'radio://uuid-p'", [])
        .unwrap();
    assert!(find_station(&conn, "uuid-p").unwrap().is_none());
    assert!(find_station(&conn, "  ").unwrap().is_none());
}

#[test]
fn recent_stations_lists_only_played_stations_most_recent_first() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    // Rows created the way an imported station list creates them (#2279).
    let groove =
        upsert_stream_station(&conn, "http://ice.example/groove", Some("Groove"), None).unwrap();
    let drone =
        upsert_stream_station(&conn, "http://ice.example/drone", Some("Drone"), None).unwrap();
    upsert_stream_station(&conn, "http://ice.example/lush", Some("Lush"), None).unwrap();
    assert!(list_recent_stations(&conn, 10, false).unwrap().is_empty());

    record_station_play(&conn, drone.id, 1_000).unwrap();
    record_station_play(&conn, groove.id, 2_000).unwrap();

    let names: Vec<String> = list_recent_stations(&conn, 10, false)
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, vec!["Groove", "Drone"]);
}

#[test]
fn record_station_play_leaves_library_tracks_alone() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    conn.execute(
        "INSERT INTO songs (path, title, source) VALUES ('C:/Music/a.flac', 'A', ?1)",
        params![crate::models::SongSource::LocalFile as i32],
    )
    .unwrap();
    let id = conn.last_insert_rowid();

    record_station_play(&conn, id, 1_000).unwrap();

    let lastplayed: Option<i64> = conn
        .query_row("SELECT lastplayed FROM songs WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(lastplayed, None);
}

#[test]
fn note_station_started_records_play_only_when_real_and_gcs_unreferenced() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();

    let mut ids = Vec::new();
    for i in 0..(DEFAULT_RECENT_STATION_TAIL + 2) {
        let song = upsert_stream_station(
            &conn,
            &format!("http://ice.example/s{i}"),
            Some(&format!("Station {i}")),
            None,
        )
        .unwrap();
        conn.execute(
            "UPDATE songs SET mtime = ?1 WHERE id = ?2",
            params![1_000 + i as i64, song.id],
        )
        .unwrap();
        ids.push(song.id);
    }

    let oldest_id = ids[0];
    let second_oldest_id = ids[1];

    // A non-real start protects `oldest_id` and GCs excess unreferenced stations
    // without stamping `lastplayed`.
    note_station_started(&conn, oldest_id, false);
    let lastplayed: Option<i64> = conn
        .query_row(
            "SELECT lastplayed FROM songs WHERE id = ?1",
            [oldest_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(lastplayed, None);
    let second_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM songs WHERE id = ?1",
            [second_oldest_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(second_exists, 0);

    // A real start records `lastplayed` and keeps the station alive.
    note_station_started(&conn, oldest_id, true);
    let lastplayed: Option<i64> = conn
        .query_row(
            "SELECT lastplayed FROM songs WHERE id = ?1",
            [oldest_id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(lastplayed.is_some());
}

#[test]
fn save_unsave_and_recent_stations_round_trip_with_pruned_fallback() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();

    let stations = vec![
        RadioBrowserStation {
            stationuuid: "uuid-a".into(),
            changeuuid: "c-a".into(),
            name: "Station A".into(),
            url_resolved: "https://stream.example/uuid-a.mp3".into(),
            homepage: "https://example.com/uuid-a".into(),
            favicon: String::new(),
            tags: "jazz".into(),
            country: "Canada".into(),
            countrycode: "CA".into(),
            language: "english".into(),
            codec: "MP3".into(),
            bitrate: 128,
            hls: false,
            votes: 10,
            clickcount: 50,
            lastcheckok: true,
            lastchangetime_iso8601: Some("2026-06-01T00:00:00Z".into()),
        },
        RadioBrowserStation {
            stationuuid: "uuid-b".into(),
            changeuuid: "c-b".into(),
            name: "Station B".into(),
            url_resolved: "https://stream.example/uuid-b.aac".into(),
            homepage: "https://example.com/uuid-b".into(),
            favicon: String::new(),
            tags: "rock".into(),
            country: "Germany".into(),
            countrycode: "DE".into(),
            language: "german".into(),
            codec: "FLV".into(),
            bitrate: 192,
            hls: false, // FLV -> unsupported
            votes: 10,
            clickcount: 30,
            lastcheckok: true,
            lastchangetime_iso8601: Some("2026-06-01T00:00:00Z".into()),
        },
    ];
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(&tx, &stations, 1000).unwrap();
    tx.commit().unwrap();

    // Save both (idempotent), verify hide_unsupported filtering.
    save_station(&conn, "uuid-a").unwrap();
    save_station(&conn, "uuid-a").unwrap();
    save_station(&conn, "uuid-b").unwrap();

    let playable_saved = list_saved_stations(&conn, true).unwrap();
    assert_eq!(playable_saved.len(), 1);
    assert_eq!(playable_saved[0].stationuuid, "uuid-a");

    let all_saved = list_saved_stations(&conn, false).unwrap();
    assert_eq!(all_saved.len(), 2);

    // Saving isn't playing: Recents stays empty until a station plays (#2279).
    assert!(list_recent_stations(&conn, 10, false).unwrap().is_empty());
    for uuid in ["uuid-a", "uuid-b"] {
        let song_id: i64 = conn
            .query_row(
                "SELECT id FROM songs WHERE path = ?1",
                params![station_uri(uuid)],
                |r| r.get(0),
            )
            .unwrap();
        record_station_play(&conn, song_id, 5_000).unwrap();
    }
    let recent = list_recent_stations(&conn, 10, true).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].stationuuid, "uuid-a");

    // Country facet -> query_stations round-trip
    let facets = compute_local_facets(&conn, true, 50).unwrap();
    let canada = facets
        .countries
        .iter()
        .find(|c| c.name == "Canada")
        .unwrap();
    assert_eq!(canada.code.as_deref(), Some("CA"));
    let ca_stations = query_stations(
        &conn,
        &RadioDirectoryQuery {
            countrycode: canada.code.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ca_stations.len(), 1);
    assert_eq!(ca_stations[0].stationuuid, "uuid-a");

    // Cross-linked facets: filtering by CA narrows languages to CA's languages while keeping all countries selectable.
    let ca_facets = compute_filtered_facets(
        &conn,
        &RadioDirectoryQuery {
            countrycode: Some("CA".into()),
            hide_unsupported: false,
            ..Default::default()
        },
        50,
    )
    .unwrap();
    assert_eq!(ca_facets.languages.len(), 1);
    assert_eq!(ca_facets.languages[0].name, "english");
    assert_eq!(ca_facets.countries.len(), 2);

    // Prune uuid-a from radio_directory; saved + materialize still resolve via songs fallback,
    // and GC keeps uuid-a because it is saved.
    conn.execute(
        "DELETE FROM radio_directory WHERE stationuuid = 'uuid-a'",
        [],
    )
    .unwrap();
    let deleted = gc_unreferenced_stations(&conn, 0, None).unwrap();
    assert_eq!(deleted, 0);

    let fallback_saved = list_saved_stations(&conn, true).unwrap();
    assert_eq!(fallback_saved.len(), 1);
    assert_eq!(fallback_saved[0].name, "Station A");

    let rematerialized = materialize_station(&conn, "uuid-a").unwrap();
    assert_eq!(rematerialized.title.as_deref(), Some("Station A"));

    unsave_station(&conn, "uuid-a").unwrap();
    unsave_station(&conn, "uuid-a").unwrap();
    unsave_station(&conn, "uuid-b").unwrap();
    assert!(list_saved_stations(&conn, false).unwrap().is_empty());

    // list_radio_playlist_ids executes cleanly against the real playlists schema.
    let pl_ids = list_radio_playlist_ids(&conn).unwrap();
    assert!(pl_ids.is_empty());
}

#[test]
fn reorder_saved_stations_persists_custom_order_and_new_saves_prepend() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(
        &tx,
        &[
            search_station("uuid-1", "One", "jazz", "MP3", 128),
            search_station("uuid-2", "Two", "rock", "MP3", 128),
            search_station("uuid-3", "Three", "pop", "MP3", 128),
        ],
        1000,
    )
    .unwrap();
    tx.commit().unwrap();

    save_station(&conn, "uuid-1").unwrap();
    save_station(&conn, "uuid-2").unwrap();
    let initial: Vec<String> = list_saved_stations(&conn, false)
        .unwrap()
        .into_iter()
        .map(|s| s.stationuuid)
        .collect();
    assert_eq!(initial, vec!["uuid-2", "uuid-1"]);

    reorder_saved_stations(&conn, &["uuid-1".into(), "uuid-2".into()]).unwrap();
    let reordered: Vec<String> = list_saved_stations(&conn, false)
        .unwrap()
        .into_iter()
        .map(|s| s.stationuuid)
        .collect();
    assert_eq!(reordered, vec!["uuid-1", "uuid-2"]);

    // Saving a new station puts it at the front without disturbing the rest.
    save_station(&conn, "uuid-3").unwrap();
    let after_new: Vec<String> = list_saved_stations(&conn, false)
        .unwrap()
        .into_iter()
        .map(|s| s.stationuuid)
        .collect();
    assert_eq!(after_new, vec!["uuid-3", "uuid-1", "uuid-2"]);
}

fn search_station(
    uuid: &str,
    name: &str,
    tags: &str,
    codec: &str,
    clickcount: i32,
) -> RadioBrowserStation {
    RadioBrowserStation {
        stationuuid: uuid.into(),
        changeuuid: format!("c-{uuid}"),
        name: name.into(),
        url_resolved: format!("https://resolved.example/{uuid}.mp3"),
        homepage: String::new(),
        favicon: String::new(),
        tags: tags.into(),
        country: "Canada".into(),
        countrycode: "CA".into(),
        language: "english".into(),
        codec: codec.into(),
        bitrate: 128,
        hls: false,
        votes: 0,
        clickcount,
        lastcheckok: true,
        lastchangetime_iso8601: None,
    }
}

fn seed_search_directory(conn: &mut Connection, stations: &[RadioBrowserStation]) {
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(&tx, stations, 1000).unwrap();
    tx.execute(
        "INSERT INTO radio_directory_meta (id, opted_in) VALUES (1, 1)
         ON CONFLICT(id) DO UPDATE SET opted_in = 1",
        [],
    )
    .unwrap();
    tx.commit().unwrap();
}

#[test]
fn search_stations_ranks_name_matches_before_tag_matches_then_popularity() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    seed_search_directory(
        &mut conn,
        &[
            // Tag-only match, by far the most popular: still ranks below name matches.
            search_station("tag-only", "Smooth Lounge", "jazz,lounge", "MP3", 9000),
            search_station("name-small", "Jazz Corner", "", "MP3", 5),
            search_station("name-big", "Radio Jazzy Nights", "", "MP3", 400),
            search_station("no-match", "Rock Hits", "rock", "MP3", 10_000),
        ],
    );

    let uuids: Vec<String> = search_stations(&conn, "jazz", 10)
        .unwrap()
        .into_iter()
        .map(|s| s.stationuuid)
        .collect();
    assert_eq!(uuids, vec!["name-big", "name-small", "tag-only"]);

    // Every token must match; country and language are searchable too.
    let multi = search_stations(&conn, "jaz canad", 10).unwrap();
    assert_eq!(multi.len(), 3);
    assert!(search_stations(&conn, "jazz germany", 10)
        .unwrap()
        .is_empty());
}

#[test]
fn search_stations_caps_results_and_counts_only_playable_stations() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let mut stations: Vec<RadioBrowserStation> = (0..30)
        .map(|i| search_station(&format!("ok-{i}"), &format!("Ambient {i}"), "", "MP3", i))
        .collect();
    // Unplayable rows (a codec the engine can't decode) are the most popular, so
    // they'd fill the cap if the playable filter ran after it.
    stations.extend((0..5).map(|i| {
        search_station(
            &format!("wma-{i}"),
            &format!("Ambient X {i}"),
            "",
            "WMA",
            99_999,
        )
    }));
    seed_search_directory(&mut conn, &stations);

    let five = search_stations(&conn, "ambient", 5).unwrap();
    assert_eq!(five.len(), 5);
    assert!(five.iter().all(|s| s.playable));
    assert_eq!(five[0].stationuuid, "ok-29");

    // The backend clamps whatever the caller asks for.
    let capped = search_stations(&conn, "ambient", 1_000).unwrap();
    assert_eq!(capped.len(), MAX_STATION_SEARCH_RESULTS);
    assert_eq!(search_stations(&conn, "ambient", 0).unwrap().len(), 1);
}

#[test]
fn search_stations_reads_the_local_mirror_offline_and_is_empty_when_not_opted_in() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let stations = [search_station("s1", "Folk Roots", "folk", "MP3", 1)];
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(&tx, &stations, 1000).unwrap();
    tx.commit().unwrap();

    // Rows present but not opted in: no results, no error.
    assert!(search_stations(&conn, "folk", 5).unwrap().is_empty());

    conn.execute(
        "INSERT INTO radio_directory_meta (id, opted_in) VALUES (1, 1)
         ON CONFLICT(id) DO UPDATE SET opted_in = 1",
        [],
    )
    .unwrap();
    // Online lookups off: the search never touches the network, so it still answers.
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('context_enrichment_enabled', 'false')",
        [],
    )
    .unwrap();
    assert!(!crate::network_policy::is_online_enabled(&conn));
    let found = search_stations(&conn, "folk", 5).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].stationuuid, "s1");

    // Punctuation-only input has no searchable words.
    assert!(search_stations(&conn, ":*\"", 5).unwrap().is_empty());
}

#[test]
fn canonical_radio_tags_and_library_suggestions() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    crate::genre_aliases::set_alias(&mut conn, "pagan metal", "Folk Metal").unwrap();
    conn.execute(
        "INSERT INTO radio_directory
         (stationuuid, name, url_resolved, tags, country, countrycode, language, codec, bitrate, hls, votes, clickcount, lastcheckok, updated_at)
         VALUES
         ('s1', 'Folk 1', 'http://stream.test/1', 'pagan metal,metal', 'Canada', 'CA', 'english', 'MP3', 128, 0, 10, 100, 1, 1000),
         ('s2', 'Folk 2', 'http://stream.test/2', 'folk metal,rock', 'Canada', 'CA', 'english', 'MP3', 128, 0, 5, 50, 1, 1000),
         ('s3', 'Jazz 1', 'http://stream.test/3', 'jazz', 'Canada', 'CA', 'english', 'MP3', 128, 0, 5, 50, 1, 1000)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO songs (title, artist, genre, playcount, path, source, unavailable)
         VALUES ('Song A', 'Artist', 'Folk Metal', 42, '/a.mp3', 1, 0),
                ('Song B', 'Artist', 'Classical', 99, '/b.mp3', 1, 0)",
        [],
    )
    .unwrap();

    let aliases = crate::genre_aliases::GenreAliases::load(&conn).unwrap();
    let tags = get_canonical_radio_tags(&conn, &aliases, true, 50).unwrap();
    let folk = tags
        .iter()
        .find(|t| t.name == "Folk Metal")
        .expect("Folk Metal canonicalized");
    assert_eq!(folk.stationcount, 2);

    let suggestions = suggest_radio_genres_from_library(&conn, &aliases, true, 10).unwrap();
    assert_eq!(suggestions.len(), 1);
    assert_eq!(suggestions[0].name, "Folk Metal");
    assert_eq!(suggestions[0].stationcount, 2);
}

#[test]
fn add_custom_station_persists_separately_from_directory_sync_and_exports() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();

    let added = add_custom_station(
        &conn,
        "My Custom FM",
        "https://custom.example.com/stream%201",
        "indie, folk",
    )
    .unwrap();
    assert!(added.stationuuid.starts_with(CUSTOM_STATION_UUID_PREFIX));
    assert_eq!(added.name, "My Custom FM");
    assert_eq!(added.url_resolved, "https://custom.example.com/stream%201");
    assert_eq!(added.tags, "indie; folk");

    // Directory full sync (and prune) must not touch custom stations.
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(
        &tx,
        &[search_station("dir-1", "Dir FM", "rock", "MP3", 1)],
        1000,
    )
    .unwrap();
    tx.commit().unwrap();
    conn.execute(
        "DELETE FROM radio_directory WHERE stationuuid = 'dir-1'",
        [],
    )
    .unwrap();

    let saved = list_saved_stations(&conn, true).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].stationuuid, added.stationuuid);
    assert_eq!(
        saved[0].url_resolved,
        "https://custom.example.com/stream%201"
    );

    let updated = update_custom_station(
        &conn,
        &added.stationuuid,
        "My Updated FM",
        "https://custom.example.com/hd.aac",
        "jazz",
    )
    .unwrap();
    assert_eq!(updated.name, "My Updated FM");
    assert_eq!(updated.url_resolved, "https://custom.example.com/hd.aac");
    assert_eq!(updated.tags, "jazz");
    assert!(update_custom_station(&conn, "dir-1", "X", "https://x.com/s", "").is_err());
}

#[tokio::test]
async fn resolve_station_url_resolves_pls_and_rejects_html_content_type() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/listen.pls"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            b"[playlist]\nNumberOfEntries=1\nFile1=https://icecast.example.com/live.mp3\nTitle1=Icecast Live\n"
                .to_vec(),
            "audio/x-scpls",
        ))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/bad.pls"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            b"<html>Not Found</html>".to_vec(),
            "text/html; charset=utf-8",
        ))
        .mount(&server)
        .await;

    let client = reqwest::Client::new();
    let resolved =
        resolve_station_url_with_client(&client, &format!("{}/listen.pls", server.uri()))
            .await
            .unwrap();
    assert_eq!(resolved.stream_url, "https://icecast.example.com/live.mp3");
    assert_eq!(resolved.title.as_deref(), Some("Icecast Live"));

    let err = resolve_station_url_with_client(&client, &format!("{}/bad.pls", server.uri()))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Content-Type"));
}

#[tokio::test]
async fn station_requests_identify_themselves_the_way_playback_does() {
    let server = MockServer::start().await;
    let pls = format!("[playlist]\nFile1={}/live.mp3\n", server.uri());
    for (route, body, mime) in [
        ("/listen.pls", pls, "audio/x-scpls"),
        ("/live.mp3", String::new(), "audio/mpeg"),
    ] {
        Mock::given(path(route))
            .and(wiremock::matchers::header("user-agent", APP_USER_AGENT))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, mime))
            .mount(&server)
            .await;
    }
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;

    let url = format!("{}/listen.pls", server.uri());
    let resolved = resolve_station_url(&url, true).await.unwrap();
    assert_eq!(resolved.stream_url, format!("{}/live.mp3", server.uri()));
    let result = test_station_url(&url, true).await.unwrap();
    assert!(result.ok, "{result:?}");
}

#[tokio::test]
async fn test_station_url_reports_stream_headers_and_rejects_errors() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/live.mp3"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "audio/mpeg")
                .insert_header("icy-br", "128")
                .insert_header("icy-name", "Test FM"),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/listen.pls"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(
                format!(
                    "[playlist]\nNumberOfEntries=1\nFile1={}/live.mp3\n",
                    server.uri()
                )
                .into_bytes(),
                "audio/x-scpls",
            ),
        )
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/missing"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/page"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(b"<html>hi</html>".to_vec(), "text/html"),
        )
        .mount(&server)
        .await;

    let client = reqwest::Client::new();

    let ok_res =
        test_station_url_with_client(&client, &format!("{}/listen.pls", server.uri())).await;
    assert!(ok_res.ok);
    assert_eq!(ok_res.status, Some(200));
    assert_eq!(ok_res.resolved_url, format!("{}/live.mp3", server.uri()));
    assert_eq!(ok_res.content_type.as_deref(), Some("audio/mpeg"));
    assert_eq!(ok_res.bitrate, Some(128));
    assert_eq!(ok_res.station_name.as_deref(), Some("Test FM"));
    assert_eq!(ok_res.error, None);

    let err_404 = test_station_url_with_client(&client, &format!("{}/missing", server.uri())).await;
    assert!(!err_404.ok);
    assert_eq!(err_404.status, Some(404));
    assert_eq!(err_404.error.as_deref(), Some("Server returned HTTP 404"));

    let err_html = test_station_url_with_client(&client, &format!("{}/page", server.uri())).await;
    assert!(!err_html.ok);
    assert!(err_html.error.unwrap().contains("HTML"));
}

#[test]
fn find_station_returns_custom_station_from_songs() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    let added = add_custom_station(
        &conn,
        "SomaFM Indie Pop",
        "https://ice1.somafm.com/indiepop-128-mp3",
        "indie, pop",
    )
    .unwrap();

    let found = find_station(&conn, &added.stationuuid).unwrap().unwrap();
    assert_eq!(found.stationuuid, added.stationuuid);
    assert_eq!(found.name, "SomaFM Indie Pop");
    assert_eq!(
        found.url_resolved,
        "https://ice1.somafm.com/indiepop-128-mp3"
    );
}

#[test]
fn station_tags_to_genre_normalizes_delimiters_trims_and_dedupes() {
    assert_eq!(
        station_tags_to_genre("alternative rock,commercial,vancouver"),
        Some("alternative rock; commercial; vancouver".to_string())
    );
    assert_eq!(
        station_tags_to_genre("  Jazz , jazz ; Ambient , "),
        Some("Jazz; Ambient".to_string())
    );
    assert_eq!(station_tags_to_genre("  , ;  "), None);
    assert_eq!(station_tags_to_genre(""), None);
}

#[test]
fn materialize_station_stores_semicolon_delimited_genre() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let stations = vec![RadioBrowserStation {
        stationuuid: "uuid-cfox".into(),
        changeuuid: "c-1".into(),
        name: "CFOX 99.3".into(),
        url_resolved: "https://cfox.example/stream.mp3".into(),
        homepage: String::new(),
        favicon: String::new(),
        tags: "alternative rock,commercial,vancouver".into(),
        country: "Canada".into(),
        countrycode: "CA".into(),
        language: "english".into(),
        codec: "MP3".into(),
        bitrate: 128,
        hls: false,
        votes: 100,
        clickcount: 200,
        lastcheckok: true,
        lastchangetime_iso8601: None,
    }];
    let tx = conn.transaction().unwrap();
    upsert_stations_tx(&tx, &stations, 1000).unwrap();
    tx.commit().unwrap();

    let song = materialize_station(&conn, "uuid-cfox").unwrap();
    assert_eq!(
        song.genre.as_deref(),
        Some("alternative rock; commercial; vancouver")
    );
}

#[tokio::test]
async fn test_station_url_preserves_hls_m3u8_and_validates_support() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/hls/program.m3u8"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(
                b"#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:10\n\
              #EXT-X-MEDIA-SEQUENCE:1\n#EXT-X-MAP:URI=\"program_init.mp4\"\n\
              #EXTINF:10,\nseg1.m4s\n"
                    .to_vec(),
                "application/vnd.apple.mpegurl",
            ),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/hls/enc.m3u8"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(
                b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n\
              #EXTINF:6,\nseg1.ts\n"
                    .to_vec(),
                "application/vnd.apple.mpegurl",
            ),
        )
        .mount(&server)
        .await;

    let client = reqwest::Client::new();
    let hls_url = format!("{}/hls/program.m3u8", server.uri());
    let ok_res = test_station_url_with_client(&client, &hls_url).await;
    assert!(ok_res.ok, "{ok_res:?}");
    assert_eq!(ok_res.resolved_url, hls_url);
    assert_eq!(
        ok_res.content_type.as_deref(),
        Some("application/vnd.apple.mpegurl")
    );

    let enc_res =
        test_station_url_with_client(&client, &format!("{}/hls/enc.m3u8", server.uri())).await;
    assert!(!enc_res.ok);
    assert!(
        enc_res.error.as_deref().unwrap_or("").contains("encrypted"),
        "{:?}",
        enc_res.error
    );
}

#[test]
fn station_unavailable_reflects_songs_table_across_queries() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let stations = vec![search_station("uuid-off", "Offline FM", "rock", "MP3", 100)];
    seed_search_directory(&mut conn, &stations);
    save_station(&conn, "uuid-off").unwrap();

    let q = RadioDirectoryQuery {
        search: None,
        tag: None,
        tags: Vec::new(),
        countrycode: None,
        language: None,
        codec: None,
        min_bitrate: None,
        hls: None,
        hide_unsupported: true,
        order_by: RadioDirectoryOrder::Clickcount,
        limit: 10,
        offset: 0,
    };
    assert!(!query_stations(&conn, &q).unwrap()[0].unavailable);
    assert!(!list_saved_stations(&conn, true).unwrap()[0].unavailable);

    let song = materialize_station(&conn, "uuid-off").unwrap();
    conn.execute(
        "UPDATE songs SET unavailable = 1, lastplayed = 1700000001 WHERE id = ?1",
        params![song.id],
    )
    .unwrap();

    assert!(query_stations(&conn, &q).unwrap()[0].unavailable);
    assert!(list_saved_stations(&conn, true).unwrap()[0].unavailable);
    assert!(list_recent_stations(&conn, 10, true).unwrap()[0].unavailable);
    assert!(
        find_station(&conn, "uuid-off")
            .unwrap()
            .unwrap()
            .unavailable
    );

    materialize_station(&conn, "uuid-off").unwrap();
    assert!(!query_stations(&conn, &q).unwrap()[0].unavailable);
}

#[test]
fn save_station_and_update_custom_station_record_song_backed_sync_ops() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    crate::sync::set_enabled(&conn, true).unwrap();

    let custom = add_custom_station(
        &conn,
        "My Ambient Stream",
        "https://example.com/ambient.mp3",
        "ambient, chill",
    )
    .unwrap();
    let ops = crate::sync::pending_ops(&conn, 10).unwrap();
    assert_eq!(ops.len(), 1);
    match &ops[0].1.payload {
        luminous_sync::SyncPayload::SetRadioStation {
            station_uuid,
            station: Some(snap),
        } => {
            assert_eq!(station_uuid, &custom.stationuuid);
            assert_eq!(snap.name, "My Ambient Stream");
            assert_eq!(snap.stream_url, "https://example.com/ambient.mp3");
            assert_eq!(snap.tags, vec!["ambient", "chill"]);
        }
        other => panic!("expected SetRadioStation on save, got {other:?}"),
    }

    // Editing a saved custom station records an updated SetRadioStation op.
    update_custom_station(
        &conn,
        &custom.stationuuid,
        "My Ambient Stream HD",
        "https://example.com/ambient-hd.mp3",
        "ambient",
    )
    .unwrap();
    let ops = crate::sync::pending_ops(&conn, 10).unwrap();
    assert_eq!(ops.len(), 2);
    match &ops[1].1.payload {
        luminous_sync::SyncPayload::SetRadioStation {
            station_uuid,
            station: Some(snap),
        } => {
            assert_eq!(station_uuid, &custom.stationuuid);
            assert_eq!(snap.name, "My Ambient Stream HD");
            assert_eq!(snap.stream_url, "https://example.com/ambient-hd.mp3");
        }
        other => panic!("expected SetRadioStation on update, got {other:?}"),
    }

    // Editing an unsaved custom station does not record a sync op.
    unsave_station(&conn, &custom.stationuuid).unwrap();
    let count_before = crate::sync::pending_count(&conn).unwrap();
    update_custom_station(
        &conn,
        &custom.stationuuid,
        "Ignored Rename",
        "https://example.com/ambient-hd.mp3",
        "ambient",
    )
    .unwrap();
    assert_eq!(crate::sync::pending_count(&conn).unwrap(), count_before);
}

fn synced_snapshot(tags: &[&str]) -> luminous_sync::RadioStationSnapshot {
    luminous_sync::RadioStationSnapshot {
        name: "KEXP".into(),
        stream_url: "https://example.org/stream".into(),
        homepage: None,
        favicon: Some("https://example.org/icon.png".into()),
        country: Some("US".into()),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        custom_cover_hash: None,
        codec: None,
        hls: None,
        language: None,
    }
}

fn names_tagged(conn: &Connection, tag: &str) -> Vec<String> {
    query_stations(
        conn,
        &RadioDirectoryQuery {
            tag: Some(tag.into()),
            // A synced snapshot carries no codec.
            hide_unsupported: false,
            ..Default::default()
        },
    )
    .unwrap()
    .into_iter()
    .map(|s| s.name)
    .collect()
}

#[test]
fn every_tag_of_a_synced_station_can_be_filtered_on() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    upsert_synced_directory_station(&conn, "u1", &synced_snapshot(&["indie", " rock "])).unwrap();
    assert_eq!(names_tagged(&conn, "rock"), ["KEXP"]);

    // As an earlier version wrote it.
    conn.execute("UPDATE radio_directory SET tags = 'indie, rock'", [])
        .unwrap();
    assert_eq!(names_tagged(&conn, "rock"), ["KEXP"]);
}

#[test]
fn a_synced_station_without_a_codec_is_still_listed_with_unsupported_hidden() {
    // #3286: an older peer sends no codec and this PC's directory lacks the station.
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    apply_synced_saved_station(&conn, "u1", &synced_snapshot(&["indie"])).unwrap();

    let saved = list_saved_stations(&conn, true).unwrap();
    assert_eq!(saved.len(), 1);
    assert!(saved[0].playable);
    let browse = query_stations(
        &conn,
        &RadioDirectoryQuery {
            tag: Some("indie".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(browse.len(), 1, "hide_unsupported is on by default");
}

#[test]
fn a_synced_station_brings_its_codec_hls_flag_and_language() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    let snap = luminous_sync::RadioStationSnapshot {
        codec: Some("AAC".into()),
        hls: Some(true),
        language: Some("english,french".into()),
        ..synced_snapshot(&["indie"])
    };
    upsert_synced_directory_station(&conn, "u1", &snap).unwrap();

    let station = get_station_by_uuid(&conn, "u1").unwrap().unwrap();
    assert_eq!((station.codec.as_str(), station.hls), ("AAC", true));
    assert!(station.playable);
    let french = query_stations(
        &conn,
        &RadioDirectoryQuery {
            language: Some("french".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(french.len(), 1);

    // The snapshot this PC sends on carries the same values.
    let sent = station_snapshot(&conn, "u1").unwrap().unwrap();
    assert_eq!(sent.codec.as_deref(), Some("AAC"));
    assert_eq!(sent.hls, Some(true));
    assert_eq!(sent.language.as_deref(), Some("english,french"));
}

#[test]
fn a_synced_snapshot_without_a_codec_keeps_the_one_this_pc_has() {
    let (_dir, db) = test_db();
    let mut conn = db.pool.get().unwrap();
    let mut known = search_station("u1", "KEXP", "indie", "WMA", 1);
    known.hls = false;
    seed_search_directory(&mut conn, &[known]);

    upsert_synced_directory_station(&conn, "u1", &synced_snapshot(&["indie"])).unwrap();

    let station = get_station_by_uuid(&conn, "u1").unwrap().unwrap();
    assert_eq!(station.codec, "WMA");
    assert_eq!(station.language, "english");
    assert!(
        !station.playable,
        "a known unsupported codec still hides it"
    );
}

#[test]
fn a_station_with_no_directory_codec_sends_none() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    upsert_synced_directory_station(&conn, "u1", &synced_snapshot(&["indie"])).unwrap();

    let sent = station_snapshot(&conn, "u1").unwrap().unwrap();
    assert_eq!((sent.codec, sent.hls, sent.language), (None, None, None));
}

#[test]
fn a_pruned_station_keeps_its_country_and_favicon_in_snapshots() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    upsert_synced_directory_station(&conn, "u1", &synced_snapshot(&["indie"])).unwrap();
    materialize_station(&conn, "u1").unwrap();
    conn.execute("DELETE FROM radio_directory", []).unwrap();

    let snap = station_snapshot(&conn, "u1").unwrap().unwrap();
    assert_eq!(snap.country.as_deref(), Some("US"));
    assert_eq!(
        snap.favicon.as_deref(),
        Some("https://example.org/icon.png")
    );
}

#[test]
fn editing_a_custom_station_marks_it_available_again() {
    let (_dir, db) = test_db();
    let conn = db.pool.get().unwrap();
    let added = add_custom_station(&conn, "Mine", "https://example.org/old", "").unwrap();
    conn.execute("UPDATE songs SET unavailable = 1", [])
        .unwrap();

    update_custom_station(
        &conn,
        &added.stationuuid,
        "Mine",
        "https://example.org/new",
        "",
    )
    .unwrap();

    let unavailable: bool = conn
        .query_row("SELECT unavailable FROM songs", [], |r| r.get(0))
        .unwrap();
    assert!(!unavailable);
}
