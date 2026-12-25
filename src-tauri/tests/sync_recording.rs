use luminous_lib::db::Database;
use luminous_lib::eq_store;
use luminous_lib::models::{AlbumProfile, ArtistProfile, PlayContext, SongSource};
use luminous_lib::pins;
use luminous_lib::playlist::PlaylistManager;
use luminous_lib::profiles;
use luminous_lib::radio_directory;
use luminous_lib::stats;
use luminous_lib::sync;
use luminous_lib::sync::export::{
    export_initial_state, export_next_batch, is_initial_export_completed,
};
use luminous_lib::sync::preferences::publish_preferences;
use luminous_lib::sync::settings_allowlist::is_syncable_setting_key;
use luminous_sync::{LocalChange, SyncPayload};
use rusqlite::params;
use std::sync::Arc;
use tempfile::TempDir;

fn open_test_db() -> (TempDir, Arc<Database>) {
    let dir = TempDir::new().unwrap();
    let db = Arc::new(Database::new(dir.path().to_path_buf()).unwrap());
    (dir, db)
}

fn insert_song(
    conn: &rusqlite::Connection,
    path: &str,
    title: &str,
    artist: &str,
    album: &str,
    sync_key: Option<&str>,
    source: SongSource,
) -> i64 {
    conn.execute(
        "INSERT INTO songs (path, title, artist, album, album_key, source, sync_key, unavailable)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
        params![
            path,
            title,
            artist,
            album,
            format!("{artist}\u{1f}{album}").to_lowercase(),
            source as i32,
            sync_key,
        ],
    )
    .unwrap();
    conn.last_insert_rowid()
}

#[test]
fn disabled_sync_produces_zero_ops() {
    let (_dir, db) = open_test_db();
    let conn = db.pool.get().unwrap();
    let song_id = insert_song(
        &conn,
        "/music/a.flac",
        "Song A",
        "Artist A",
        "Album A",
        Some("aud:1111"),
        SongSource::Collection,
    );

    stats::set_rating(&conn, song_id, 4.5).unwrap();
    stats::record_play(&conn, song_id).unwrap();
    stats::record_skip(&conn, song_id).unwrap();
    pins::pin(&conn, "song", &song_id.to_string()).unwrap();

    assert_eq!(sync::pending_count(&conn).unwrap(), 0);
}

#[test]
fn synced_domains_record_expected_ops_and_suppress_guard_works() {
    let (_dir, db) = open_test_db();
    let conn = db.pool.get().unwrap();
    sync::set_enabled(&conn, true).unwrap();

    let song_id = insert_song(
        &conn,
        "/music/a.flac",
        "Song A",
        "Artist A",
        "Album A",
        Some("aud:aaaa"),
        SongSource::Collection,
    );

    // 1. Song rating
    stats::set_rating(&conn, song_id, 4.5).unwrap();
    // 2. Album rating
    stats::set_album_rating(&conn, "artist a\u{1f}album a", 4.0).unwrap();
    // 3. Play + last played
    stats::record_play(&conn, song_id).unwrap();
    // 4. Play history
    stats::record_play_context(&conn, &PlayContext::Song, song_id, 180).unwrap();
    // 5. Skip
    stats::record_skip(&conn, song_id).unwrap();
    // 6. Stats exclusion (song -> 1 op; artist -> 0 ops)
    stats::set_stats_excluded(&conn, "song", &song_id.to_string(), true).unwrap();
    stats::set_stats_excluded(&conn, "artist", "Artist A", true).unwrap();

    // 7. Playlists & Queue (Queue must produce 0 ops)
    let mut pm = PlaylistManager::new(Arc::clone(&db)).unwrap();
    let _queue = pm.queue().unwrap();
    pm.replace_queue(&[song_id]).unwrap();
    let pl = pm.create_playlist("Favorites").unwrap();
    pm.add_songs_to_playlist(pl.id, &[song_id]).unwrap();
    pm.rename_playlist(pl.id, "Top Favorites").unwrap();
    pm.delete_playlist(pl.id).unwrap();

    // 8. Smart playlist
    let smart = pm.create_playlist("Smart Mix").unwrap();
    pm.set_playlist_dynamic_spec(smart.id, r#"{"genre":"rock"}"#)
        .unwrap();

    // 9. Artist profile + tags
    let profile = ArtistProfile {
        artist_key: "Artist A".to_string(),
        tags: vec!["post-rock".to_string()],
        bio: Some("Great band".to_string()),
        country: Some("ca".to_string()),
        ..Default::default()
    };
    profiles::set_artist_profile(&conn, &profile).unwrap();
    profiles::set_artist_mbid(&conn, "Artist A", "mbid-123").unwrap();

    // 10. Album profile
    let album_profile = AlbumProfile {
        album_key: "artist a\u{1f}album a".to_string(),
        artist_key: Some("Artist A".to_string()),
        description: Some("Classic album".to_string()),
        ..Default::default()
    };
    profiles::set_album_profile(&conn, &album_profile).unwrap();

    // 11. Pinned items
    pins::pin(&conn, "artist", "Artist A").unwrap();
    pins::unpin(&conn, "artist", "Artist A").unwrap();

    // 12. EQ presets
    let eq_id = eq_store::create(&conn, "Warm", &[], 1.5).unwrap();
    eq_store::rename(&conn, eq_id, "Warmer").unwrap();
    eq_store::delete(&conn, eq_id).unwrap();

    // 13. Saved radio stations
    conn.execute(
        "INSERT INTO radio_directory (stationuuid, name, url_resolved, updated_at)
         VALUES ('station-uuid-1', 'Station One', 'https://radio.example/live', 0)",
        [],
    )
    .unwrap();
    radio_directory::save_station(&conn, "station-uuid-1").unwrap();
    radio_directory::unsave_station(&conn, "station-uuid-1").unwrap();

    // 14. Suppressed writes produce 0 ops
    let count_before_suppress = sync::pending_count(&conn).unwrap();
    {
        let _guard = sync::SyncSuppressGuard::enter();
        stats::set_rating(&conn, song_id, 5.0).unwrap();
        pins::pin(&conn, "song", &song_id.to_string()).unwrap();
    }
    assert_eq!(sync::pending_count(&conn).unwrap(), count_before_suppress);

    let ops = sync::pending_ops(&conn, 100).unwrap();
    let payloads: Vec<SyncPayload> = ops.into_iter().map(|(_, op)| op.payload).collect();

    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetSongRating { sync_key, rating: Some(9) } if sync_key == "aud:aaaa"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetAlbumRating {
            rating: Some(8),
            ..
        }
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::AddPlays { sync_key, delta: 1 } if sync_key == "aud:aaaa"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetLastPlayed { sync_key, .. } if sync_key == "aud:aaaa"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::AddPlayHistory { sync_key, .. } if sync_key == "aud:aaaa"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::AddSkips { sync_key, delta: 1 } if sync_key == "aud:aaaa"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetStatsExclusion { sync_key, excluded: true } if sync_key == "aud:aaaa"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::PutPlaylist { snapshot, .. } if snapshot.name == "Top Favorites" && snapshot.song_keys == vec!["aud:aaaa".to_string()]
    )));
    assert!(payloads
        .iter()
        .any(|p| matches!(p, SyncPayload::DeletePlaylist { .. })));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::PutSmartPlaylist { snapshot, .. } if snapshot.name == "Smart Mix"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetArtistTag { tag, present: true, .. } if tag == "post-rock"
    )));
    assert!(payloads
        .iter()
        .any(|p| matches!(p, SyncPayload::SetArtistProfileField { .. })));
    assert!(payloads
        .iter()
        .any(|p| matches!(p, SyncPayload::SetAlbumProfileField { .. })));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetPinnedItem { kind, item_key, pinned: true } if kind == "artist" && item_key == "Artist A"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetEqPreset { preset: Some(s), .. } if s.name == "Warmer"
    )));
    assert!(payloads
        .iter()
        .any(|p| matches!(p, SyncPayload::SetEqPreset { preset: None, .. })));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetRadioStation { station_uuid, station: Some(_) } if station_uuid == "station-uuid-1"
    )));
    assert!(payloads.iter().any(|p| matches!(
        p,
        SyncPayload::SetRadioStation { station_uuid, station: None } if station_uuid == "station-uuid-1"
    )));
}

#[test]
fn settings_allowlist_excludes_machine_local_and_secrets() {
    assert!(is_syncable_setting_key("rating_style"));
    assert!(is_syncable_setting_key("active_theme_id"));
    assert!(is_syncable_setting_key("fade_pause_enabled"));
    assert!(is_syncable_setting_key("language_tags"));
    assert!(!is_syncable_setting_key("theme"));
    assert!(!is_syncable_setting_key("fanart_api_key"));
    assert!(!is_syncable_setting_key("default_library_path"));
    assert!(!is_syncable_setting_key("lastfm_session_key"));

    for portable_key in [
        "layout_sidebarOpen",
        "layout_rightPanelPinned",
        "layout_sidebarWidth",
        "layout_lastExpandedSidebarWidth",
        "layout_rightPanelWidth",
        "layout_immersiveMode",
        "layout_immersiveView",
        "layout_isMiniplayer",
        "navigation_collapsedSections",
        "sort_song_field",
        "sort_song_asc",
        "sort_album_field",
        "sort_album_asc",
        "sort_artist_field",
        "sort_artist_asc",
        "luminous_visible_columns",
        "luminous_column_widths",
        "luminous_recent_searches",
        "visualizer_preset",
        "shader_preset_pinned",
        "sort_auto_playlist_field",
        "sort_auto_playlist_asc",
        "sort_custom_playlist_field",
        "sort_custom_playlist_asc",
        "home_discover_view",
        "miniplayer_show_lyrics",
        "stats_range",
    ] {
        assert!(
            is_syncable_setting_key(portable_key),
            "{portable_key} should be syncable"
        );
    }

    for local_geometry_key in [
        "layout_savedWindowWidth",
        "layout_savedWindowHeight",
        "layout_savedWindowX",
        "layout_savedWindowY",
        "layout_miniplayerWidth",
        "layout_miniplayerHeight",
        "layout_miniplayerX",
        "layout_miniplayerY",
    ] {
        assert!(
            !is_syncable_setting_key(local_geometry_key),
            "{local_geometry_key} must stay local"
        );
    }
}

#[test]
fn colliding_tag_sync_keys_are_skipped_and_reported() {
    let (_dir, db) = open_test_db();
    let conn = db.pool.get().unwrap();
    sync::set_enabled(&conn, true).unwrap();

    let s1 = insert_song(
        &conn,
        "subsonic://1",
        "Track 1",
        "Artist",
        "Album",
        Some("tag:dup"),
        SongSource::Subsonic,
    );
    let _s2 = insert_song(
        &conn,
        "subsonic://2",
        "Track 1 (alt)",
        "Artist",
        "Album",
        Some("tag:dup"),
        SongSource::Subsonic,
    );

    // Local write succeeds, but sync recording skips the colliding key.
    let stored = stats::set_rating(&conn, s1, 5.0).unwrap();
    assert_eq!(stored, 5.0);
    assert_eq!(sync::pending_count(&conn).unwrap(), 0);

    let collisions = sync::collision_report(&conn).unwrap();
    assert_eq!(collisions.len(), 1);
    assert_eq!(collisions[0].sync_key, "tag:dup");
    assert_eq!(collisions[0].song_ids.len(), 2);
}

#[tokio::test]
async fn initial_export_is_batched_resumable_and_skips_collisions() {
    let (_dir, db) = open_test_db();
    {
        let conn = db.pool.get().unwrap();
        for i in 0..5 {
            let sid = insert_song(
                &conn,
                &format!("/music/s{i}.flac"),
                &format!("Song {i}"),
                "Artist",
                "Album",
                Some(&format!("aud:song{i}")),
                SongSource::Collection,
            );
            stats::set_rating(&conn, sid, 4.0).unwrap();
            stats::record_play(&conn, sid).unwrap();
        }
        // Colliding remote songs
        insert_song(
            &conn,
            "subsonic://1",
            "Dup",
            "A",
            "B",
            Some("tag:collide"),
            SongSource::Subsonic,
        );
        insert_song(
            &conn,
            "subsonic://2",
            "Dup",
            "A",
            "B",
            Some("tag:collide"),
            SongSource::Subsonic,
        );

        pins::pin(&conn, "artist", "Artist").unwrap();
        sync::set_enabled(&conn, true).unwrap();
        assert_eq!(sync::pending_count(&conn).unwrap(), 0);
    }

    // Step 2 batches synchronously (simulating restart mid-export).
    {
        let conn = db.pool.get().unwrap();
        let p1 = export_next_batch(&conn, 2).unwrap().unwrap();
        assert!(!p1.completed);
        let p2 = export_next_batch(&conn, 2).unwrap().unwrap();
        assert!(!p2.completed);
        assert!(!is_initial_export_completed(&conn).unwrap());
    }

    // Resume via async initial export; it completes the remaining domains.
    let mut progress_events = Vec::new();
    let summary = export_initial_state(Arc::clone(&db), 2, |p| progress_events.push(p))
        .await
        .unwrap();
    assert!(!summary.already_completed);
    assert!(progress_events.last().unwrap().completed);
    assert_eq!(summary.collisions.len(), 1);

    let conn = db.pool.get().unwrap();
    assert!(is_initial_export_completed(&conn).unwrap());
    // 5 songs * 3 ops (rating + plays + last_played); preferences wait for the first pull.
    assert_eq!(sync::pending_count(&conn).unwrap(), 15);

    // Then 1 pin + 1 pinned_order; the untouched loudness row is not published.
    publish_preferences(&conn, &Default::default()).unwrap();
    publish_preferences(&conn, &Default::default()).unwrap();
    assert_eq!(sync::pending_count(&conn).unwrap(), 17);

    // Re-running after completion is a no-op.
    let second = export_initial_state(Arc::clone(&db), 2, |_| {})
        .await
        .unwrap();
    assert!(second.already_completed);
    assert_eq!(sync::pending_count(&conn).unwrap(), 17);
}

#[test]
fn non_synced_writes_produce_zero_ops() {
    let (_dir, db) = open_test_db();
    let conn = db.pool.get().unwrap();
    sync::set_enabled(&conn, true).unwrap();

    // Directly recording a merge-output-only variant produces 0 ops.
    sync::record(
        &conn,
        LocalChange::SetTotalPlayCount {
            sync_key: "aud:1".to_string(),
            total_plays: 10,
        },
    )
    .unwrap();
    assert_eq!(sync::pending_count(&conn).unwrap(), 0);
}
