//! Pure DB/query logic backing the user-curated "Pinned" Home shelf (#222).
//! Kept separate from the `#[tauri::command]` wrappers in `commands::pins`
//! so it's unit-testable against a plain `Connection`/`CollectionScanner`
//! rather than a full Tauri `AppState` — mirrors the `stats.rs` /
//! `commands::stats` split.

use crate::collection::{row_to_song, CollectionScanner, SONG_SELECT_COLS};
use crate::models::{AlbumItem, ArtistItem, AutoPlaylistItem, Playlist, Song};
use anyhow::Result;
use rusqlite::{params, Connection};

/// Pins `(item_type, ref_key)` at the front of the list (position 0),
/// shifting every existing pin back by one — a newly pinned item is the one
/// the user just acted on, so it should be the most reachable, not buried at
/// the end of a long row. Re-pinning an already-pinned item is a no-op
/// (its existing position is left alone).
pub fn pin(conn: &Connection, item_type: &str, ref_key: &str) -> Result<()> {
    let already_pinned: bool = conn
        .query_row(
            "SELECT 1 FROM pinned_items WHERE item_type = ?1 AND ref_key = ?2",
            params![item_type, ref_key],
            |_| Ok(()),
        )
        .is_ok();
    if already_pinned {
        return Ok(());
    }

    let pinned_at = crate::clock::unix_now();
    conn.execute("UPDATE pinned_items SET position = position + 1", [])?;
    conn.execute(
        "INSERT INTO pinned_items (item_type, ref_key, position, pinned_at) VALUES (?1, ?2, 0, ?3)",
        params![item_type, ref_key, pinned_at],
    )?;
    if let Some(item_key) = crate::sync::resolve_pinned_sync_key(conn, item_type, ref_key) {
        crate::sync::record_best_effort(
            conn,
            luminous_sync::LocalChange::SetPinnedItem {
                kind: item_type.to_string(),
                item_key,
                pinned: true,
            },
        );
    }
    Ok(())
}

pub fn unpin(conn: &Connection, item_type: &str, ref_key: &str) -> Result<()> {
    let changed = conn.execute(
        "DELETE FROM pinned_items WHERE item_type = ?1 AND ref_key = ?2",
        params![item_type, ref_key],
    )?;
    if changed > 0 {
        if let Some(item_key) = crate::sync::resolve_pinned_sync_key(conn, item_type, ref_key) {
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetPinnedItem {
                    kind: item_type.to_string(),
                    item_key,
                    pinned: false,
                },
            );
        }
    }
    Ok(())
}

/// Deletes `pinned_items` rows for playlists whose `playlists` row no longer
/// exists. Song pins are left alone so temporarily unavailable songs can
/// self-heal on a later scan.
pub fn prune_orphan_playlist_pins(conn: &Connection) -> Result<usize> {
    let removed = conn.execute(
        "DELETE FROM pinned_items
         WHERE item_type = 'playlist'
           AND ref_key NOT IN (SELECT CAST(id AS TEXT) FROM playlists)",
        [],
    )?;
    Ok(removed)
}

/// Every pinned `(item_type, ref_key)`, in display order.
pub fn pinned_refs(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt =
        conn.prepare("SELECT item_type, ref_key FROM pinned_items ORDER BY position ASC")?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

/// Persists `order` (the full new pin sequence) by diffing it against the
/// current `position` values and updating only the rows that moved —
/// mirrors `reorder_playlist_items_batch`'s load/diff/update style.
pub fn reorder(conn: &Connection, order: &[(String, String)]) -> Result<()> {
    let current: Vec<(String, String, i64)> = {
        let mut stmt = conn.prepare("SELECT item_type, ref_key, position FROM pinned_items")?;
        let rows: Vec<(String, String, i64)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .filter_map(|r| r.ok())
            .collect();
        rows
    };

    let mut any_changed = false;
    for (new_pos, (item_type, ref_key)) in order.iter().enumerate() {
        let new_pos = new_pos as i64;
        let changed = current
            .iter()
            .find(|(t, k, _)| t == item_type && k == ref_key)
            .map(|(_, _, old_pos)| *old_pos != new_pos)
            .unwrap_or(false);
        if changed {
            conn.execute(
                "UPDATE pinned_items SET position = ?1 WHERE item_type = ?2 AND ref_key = ?3",
                params![new_pos, item_type, ref_key],
            )?;
            any_changed = true;
        }
    }
    if any_changed {
        let sync_order = crate::sync::resolve_pinned_sync_order(conn)?;
        if !sync_order.is_empty() {
            crate::sync::record_best_effort(
                conn,
                luminous_sync::LocalChange::SetPinnedOrder { order: sync_order },
            );
        }
    }
    Ok(())
}

pub const PINNED_DEFAULTS_APPLIED_KEY: &str = "pinned_defaults_applied";

pub const DEFAULT_PINNED_ITEMS: [(&str, &str); 1] = [("auto_playlist", "favourites")];

/// Whether this install has had its chance to seed [`DEFAULT_PINNED_ITEMS`].
pub fn defaults_applied(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT 1 FROM app_state WHERE key = ?1",
        params![PINNED_DEFAULTS_APPLIED_KEY],
        |_| Ok(()),
    )
    .is_ok()
}

/// Initializes default pins for new installs (#1149):
/// If defaults have not yet been applied and the user has nothing pinned to Home,
/// pins Favourite Songs ("favourites") once only.
/// If the user already had pinned items or if this has already run, leaves existing
/// pins intact and records that defaults were applied so unpinning everything
/// does not re-add defaults on next launch.
pub fn init_default_pins(conn: &Connection) -> Result<()> {
    if defaults_applied(conn) {
        return Ok(());
    }

    let existing_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM pinned_items", [], |r| r.get(0))
        .unwrap_or(0);

    if existing_count == 0 {
        let now = crate::clock::unix_now();
        for (idx, (item_type, ref_key)) in DEFAULT_PINNED_ITEMS.iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO pinned_items (item_type, ref_key, position, pinned_at) VALUES (?1, ?2, ?3, ?4)",
                params![item_type, ref_key, idx as i64, now],
            )?;
        }
    }

    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, 'true')",
        params![PINNED_DEFAULTS_APPLIED_KEY],
    )?;

    Ok(())
}

/// Resolves a pinned song reference against live data — `None` (not an
/// error) when the id doesn't parse or the song no longer exists/is
/// unavailable, so a stale pin is silently dropped by the caller.
pub fn resolve_song(conn: &Connection, ref_key: &str) -> Result<Option<Song>> {
    let Ok(song_id) = ref_key.parse::<i64>() else {
        return Ok(None);
    };
    let sql = format!("SELECT {SONG_SELECT_COLS} FROM songs WHERE id = ?1 AND unavailable = 0");
    Ok(conn.query_row(&sql, params![song_id], row_to_song).ok())
}

/// Finds the album entry (from `get_albums()`'s output) matching `ref_key`.
///
/// When `ref_key` is a composite `album_key` (`"{artist}\u{1f}{title}"`),
/// matches exclusively against `AlbumItem::album_key` (folded) so same-title
/// albums by different artists remain disambiguated. Otherwise (legacy bare
/// album titles), falls back to matching `AlbumItem::album` via `album_key`.
pub fn find_album<'a>(albums: &'a [AlbumItem], ref_key: &str) -> Option<&'a AlbumItem> {
    let key = crate::album_key::fold_key(ref_key);
    if key.is_empty() {
        return None;
    }
    let is_composite = key.contains(crate::album_key::COMPOSITE_KEY_SEPARATOR);
    albums.iter().find(|a| {
        let candidate = if is_composite {
            a.album_key.as_deref()
        } else {
            a.album.as_deref()
        };
        candidate.is_some_and(|value| crate::album_key::fold_key(value) == key)
    })
}

/// Finds the artist entry (from `get_artists()`'s output) matching `ref_key`,
/// case-insensitively — `get_artists` groups artists `COLLATE NOCASE` (#295),
/// so an exact-case match could miss a pin whose stored casing drifted from
/// the group's chosen display casing.
pub fn find_artist<'a>(artists: &'a [ArtistItem], ref_key: &str) -> Option<&'a ArtistItem> {
    artists.iter().find(|a| {
        a.name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(ref_key))
    })
}

/// Splits an auto-playlist ref_key into its kind and (for genre/decade/bpm/
/// artist_tag) selector — e.g. `"genre:Rock"` -> `("genre", Some("Rock"))`,
/// `"favourites"` -> `("favourites", None)`. Split on the *first* colon only,
/// so a selector value that itself contains a colon is preserved intact.
fn parse_auto_playlist_ref(ref_key: &str) -> (&str, Option<&str>) {
    match ref_key.split_once(':') {
        Some((kind, selector)) => (kind, Some(selector)),
        None => (ref_key, None),
    }
}

/// Resolves a pinned auto-playlist reference against live data. Favourites/
/// Recently Added/Most Played/History have no backing playlist row, so their
/// resolution just recomputes the same song list the auto-playlist card/view
/// would show and reports its length. Genre/decade/bpm/artist_tag are
/// materialized (dynamic_enabled) playlist rows, keyed by their stable
/// selector value rather than `Playlist.id` — the row can be dropped and
/// recreated by a sync, but the selector (a genre name, decade, etc.) is what
/// the user actually pinned. Returns `None` (not an error) when the kind is
/// unknown or an empty optional category (most_played/history/genre/decade/etc.)
/// has no songs. Default pins (favourites and daypart) always resolve so new
/// installs and empty collections show their pinned defaults.
pub fn resolve_auto_playlist(
    scanner: &CollectionScanner,
    playlists: &[Playlist],
    ref_key: &str,
) -> Result<Option<AutoPlaylistItem>> {
    let (kind, selector) = parse_auto_playlist_ref(ref_key);

    let virtual_item = |kind: &str, track_count: i32| AutoPlaylistItem {
        kind: kind.to_string(),
        track_count,
        ..Default::default()
    };
    // A singleton kind keyed on the backing row alone (no selector value).
    let row_item = |kind: &str, p: &Playlist| AutoPlaylistItem {
        kind: kind.to_string(),
        playlist_id: Some(p.id),
        updated: Some(p.updated),
        track_count: p.track_count,
        ..Default::default()
    };

    let item = match kind {
        "favourites" => {
            let count = scanner.get_favourite_songs()?.len() as i32;
            Some(virtual_item(kind, count))
        }
        "recently_added" => {
            let count = scanner.get_recently_added_songs(50)?.len() as i32;
            (count > 0).then(|| virtual_item(kind, count))
        }
        "most_played" => {
            let count = scanner.get_most_played_songs(50)?.len() as i32;
            (count > 0).then(|| virtual_item(kind, count))
        }
        "history" => {
            let count = scanner.get_recently_played_songs(100)?.len() as i32;
            (count > 0).then(|| virtual_item(kind, count))
        }
        "missing_metadata" => {
            // Materialized like genre/decade/bpm/artist_tag (a real
            // dynamic_enabled row), but a fixed singleton spec rather than
            // one keyed by a selector value (#367).
            playlists
                .iter()
                .find(|p| {
                    p.dynamic_enabled
                        && p.is_system
                        && p.track_count > 0
                        && p.dynamic_spec.as_deref() == Some("missingmeta")
                })
                .map(|p| row_item(kind, p))
        }
        "missing_musicbrainz" => playlists
            .iter()
            .find(|p| {
                p.dynamic_enabled
                    && p.is_system
                    && p.track_count > 0
                    && p.dynamic_spec.as_deref() == Some("missingmbid")
            })
            .map(|p| row_item(kind, p)),
        "daypart" => {
            // Singleton like "missing_metadata", but resolved by *prefix*
            // rather than exact spec match (#223) — the row's spec changes
            // (new bucket/date/genre) every time the daypart boundary
            // crosses, and the pin must survive that: it's keyed on
            // `Playlist.id`, which never changes, not on the spec's content.
            playlists
                .iter()
                .find(|p| {
                    p.dynamic_enabled
                        && p.is_system
                        && p.dynamic_spec
                            .as_deref()
                            .is_some_and(|s| s.starts_with("daypart:"))
                })
                .map(|p| row_item(kind, p))
                .or_else(|| Some(virtual_item(kind, 0)))
        }
        "genre" | "decade" | "bpm" | "artist_tag" | "language" | "country" => {
            let selector = selector.unwrap_or("").to_string();
            let prefix = match kind {
                "genre" => "tag:",
                "decade" => "decade:",
                "bpm" => "bpmrange:",
                "language" => "language:",
                "country" => "artistcountry:",
                _ => "artisttag:",
            };
            let expected_spec = format!("{prefix}{selector}");
            playlists
                .iter()
                .find(|p| {
                    p.dynamic_enabled
                        && p.is_system
                        && p.track_count > 0
                        && p.dynamic_spec.as_deref() == Some(expected_spec.as_str())
                })
                .map(|p| AutoPlaylistItem {
                    kind: kind.to_string(),
                    selector: Some(selector),
                    playlist_id: Some(p.id),
                    updated: Some(p.updated),
                    track_count: p.track_count,
                })
        }
        _ => None,
    };
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn test_db() -> (Database, std::path::PathBuf) {
        let temp_dir = tempfile::tempdir().unwrap().keep();
        (Database::new(temp_dir.clone()).unwrap(), temp_dir)
    }

    fn insert_song(conn: &Connection, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO songs (path, title, unavailable) VALUES (?1, ?2, 0)",
            params![path, "Test Song"],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn pinned_items_table_has_expected_columns() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();
        let mut stmt = conn.prepare("PRAGMA table_info('pinned_items')").unwrap();
        let cols: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        for expected in ["item_type", "ref_key", "position", "pinned_at"] {
            assert!(
                cols.contains(&expected.to_string()),
                "missing column {expected}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pin_unpin_round_trip_for_each_item_type() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        for item_type in ["song", "album", "artist", "playlist"] {
            pin(&conn, item_type, "ref-1").unwrap();
            assert!(pinned_refs(&conn)
                .unwrap()
                .contains(&(item_type.to_string(), "ref-1".to_string())));

            unpin(&conn, item_type, "ref-1").unwrap();
            assert!(!pinned_refs(&conn)
                .unwrap()
                .contains(&(item_type.to_string(), "ref-1".to_string())));
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pinning_inserts_at_the_front_and_shifts_existing_pins_back() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        pin(&conn, "song", "1").unwrap();
        pin(&conn, "song", "2").unwrap();
        pin(&conn, "song", "3").unwrap();

        // Most recently pinned first.
        assert_eq!(
            pinned_refs(&conn).unwrap(),
            vec![
                ("song".into(), "3".into()),
                ("song".into(), "2".into()),
                ("song".into(), "1".into()),
            ]
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn re_pinning_is_idempotent_and_keeps_original_position() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        pin(&conn, "song", "1").unwrap();
        pin(&conn, "song", "2").unwrap();
        pin(&conn, "song", "1").unwrap(); // re-pin, should be a no-op

        let refs = pinned_refs(&conn).unwrap();
        assert_eq!(refs.len(), 2, "re-pinning must not create a duplicate row");
        assert_eq!(refs[0], ("song".to_string(), "2".to_string()));
        assert_eq!(refs[1], ("song".to_string(), "1".to_string()));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reorder_updates_positions_for_a_partial_reorder() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        pin(&conn, "song", "1").unwrap();
        pin(&conn, "song", "2").unwrap();
        pin(&conn, "song", "3").unwrap();
        assert_eq!(
            pinned_refs(&conn).unwrap(),
            vec![
                ("song".into(), "3".into()),
                ("song".into(), "2".into()),
                ("song".into(), "1".into()),
            ]
        );

        // Explicitly reorder to "3", "1", "2" regardless of the pin order above.
        reorder(
            &conn,
            &[
                ("song".to_string(), "3".to_string()),
                ("song".to_string(), "1".to_string()),
                ("song".to_string(), "2".to_string()),
            ],
        )
        .unwrap();

        assert_eq!(
            pinned_refs(&conn).unwrap(),
            vec![
                ("song".into(), "3".into()),
                ("song".into(), "1".into()),
                ("song".into(), "2".into()),
            ]
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_song_returns_live_data_and_none_for_missing_or_unavailable() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();
        let id = insert_song(&conn, "/tmp/pinned_song.flac");

        let resolved = resolve_song(&conn, &id.to_string()).unwrap();
        assert!(resolved.is_some());
        assert_eq!(resolved.unwrap().id, id);

        // A ref that no longer parses or doesn't exist resolves to None, not an error.
        assert!(resolve_song(&conn, "not-a-number").unwrap().is_none());
        assert!(resolve_song(&conn, "999999").unwrap().is_none());

        // Marking the song unavailable (soft-deleted) also drops it from resolution.
        conn.execute(
            "UPDATE songs SET unavailable = 1 WHERE id = ?1",
            params![id],
        )
        .unwrap();
        assert!(resolve_song(&conn, &id.to_string()).unwrap().is_none());

        let _ = std::fs::remove_dir_all(dir);
    }

    fn test_album_item(artist: &str, album: &str, album_key: Option<&str>) -> AlbumItem {
        AlbumItem {
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            album_key: album_key.map(str::to_string),
            year: None,
            originalyear: None,
            track_count: 10,
            disc_count: 1,
            art_embedded: false,
            art_automatic: None,
            art_manual: None,
            genre: None,
            sample_song_id: None,
            rating: -1.0,
            added: None,
            total_duration_nanosec: 0,
            artist_sort: None,
            albumsort: None,
        }
    }

    #[test]
    fn find_album_matches_composite_key_and_disambiguates_same_title() {
        let sep = crate::album_key::COMPOSITE_KEY_SEPARATOR;
        let kacey_key = format!("kacey musgraves{sep}golden hour");
        let balcony_key = format!("balcony sunrise{sep}golden hour");
        let albums = vec![
            test_album_item("Kacey Musgraves", "Golden Hour", Some(&kacey_key)),
            test_album_item("Balcony Sunrise", "Golden Hour", Some(&balcony_key)),
            test_album_item("No Key Artist", "Golden Hour", None),
        ];

        // Composite ref_key matches the exact artist+title album_key.
        let found = find_album(&albums, &balcony_key).expect("should match second album");
        assert_eq!(found.artist.as_deref(), Some("Balcony Sunrise"));

        // Case and surrounding whitespace are folded on composite keys.
        let unfolded = format!("  Kacey Musgraves{sep}GOLDEN HOUR  ");
        let found_folded = find_album(&albums, &unfolded).expect("should match folded key");
        assert_eq!(found_folded.artist.as_deref(), Some("Kacey Musgraves"));

        // A composite key for an artist not present returns None rather than
        // falling back to a bare-title match on another artist's album.
        let missing_artist = format!("someone else{sep}golden hour");
        assert!(find_album(&albums, &missing_artist).is_none());

        // Bare-title ref_key still matches AlbumItem::album (legacy pins).
        let bare = find_album(&albums, "  golden hour ").expect("bare title should match");
        assert_eq!(bare.artist.as_deref(), Some("Kacey Musgraves"));

        // Empty/whitespace ref_key returns None.
        assert!(find_album(&albums, "   ").is_none());
    }

    #[test]
    fn find_artist_matches_case_insensitively() {
        let artists = vec![ArtistItem {
            name: Some("The War On Drugs".to_string()),
            album_count: 3,
            song_count: 20,
            genre: None,
            sort_artist: Some("War On Drugs, The".to_string()),
            total_playcount: Some(5),
        }];
        assert!(find_artist(&artists, "the war on drugs").is_some());
        assert!(find_artist(&artists, "THE WAR ON DRUGS").is_some());
        assert!(find_artist(&artists, "Someone Else").is_none());
    }

    #[test]
    fn parse_auto_playlist_ref_splits_on_first_colon_only() {
        assert_eq!(parse_auto_playlist_ref("favourites"), ("favourites", None));
        assert_eq!(
            parse_auto_playlist_ref("genre:Rock"),
            ("genre", Some("Rock"))
        );
        // A selector containing its own colon stays intact.
        assert_eq!(
            parse_auto_playlist_ref("bpm:60-90:extra"),
            ("bpm", Some("60-90:extra"))
        );
    }

    fn test_playlist(id: i64, dynamic_spec: &str, track_count: i32) -> Playlist {
        Playlist {
            id,
            name: dynamic_spec.to_string(),
            dynamic_enabled: true,
            dynamic_spec: Some(dynamic_spec.to_string()),
            population_mode: Default::default(),
            last_played_row: None,
            created: 0,
            updated: 42,
            track_count,
            is_queue: false,
            kind: crate::models::PlaylistKind::SystemAuto,
            station_list_spec: None,
            size_limit_bytes: None,
            size_limit_device: None,
            sort_field: None,
            sort_asc: true,
            is_system: true,
            source_path: None,
            source_conflict: false,
        }
    }

    #[test]
    fn resolve_auto_playlist_favourites_reflects_live_favourite_count() {
        let (db, dir) = test_db();
        {
            let conn = db.pool.get().unwrap();
            let id = insert_song(&conn, "/tmp/favourite.flac");
            conn.execute(
                "UPDATE songs SET loved = 1, rating = 5, source = 1 WHERE id = ?1",
                params![id],
            )
            .unwrap();
        }
        let scanner = CollectionScanner::new(std::sync::Arc::new(db));

        let resolved = resolve_auto_playlist(&scanner, &[], "favourites").unwrap();
        let item = resolved.expect("favourites should resolve while a favourite exists");
        assert_eq!(item.kind, "favourites");
        assert_eq!(item.track_count, 1);
        assert_eq!(item.playlist_id, None);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_auto_playlist_virtual_kind_drops_when_empty_except_defaults() {
        let (db, dir) = test_db();
        let scanner = CollectionScanner::new(std::sync::Arc::new(db));

        // No songs at all in the library:
        // favourites and daypart (pinned defaults) resolve with track_count 0 so new installs show them.
        let fav = resolve_auto_playlist(&scanner, &[], "favourites")
            .unwrap()
            .expect("favourites resolves even when empty");
        assert_eq!(fav.kind, "favourites");
        assert_eq!(fav.track_count, 0);

        let daypart = resolve_auto_playlist(&scanner, &[], "daypart")
            .unwrap()
            .expect("daypart resolves even without backing playlist");
        assert_eq!(daypart.kind, "daypart");
        assert_eq!(daypart.track_count, 0);
        assert_eq!(daypart.playlist_id, None);

        // Optional virtual kinds drop when empty.
        assert!(resolve_auto_playlist(&scanner, &[], "most_played")
            .unwrap()
            .is_none());
        assert!(resolve_auto_playlist(&scanner, &[], "history")
            .unwrap()
            .is_none());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_auto_playlist_daypart_uses_backing_playlist_if_present() {
        let (db, dir) = test_db();
        let scanner = CollectionScanner::new(std::sync::Arc::new(db));
        let playlists = vec![test_playlist(42, "daypart:afternoon:2026-09-23", 5)];

        let daypart = resolve_auto_playlist(&scanner, &playlists, "daypart")
            .unwrap()
            .expect("daypart should resolve against backing row");
        assert_eq!(daypart.kind, "daypart");
        assert_eq!(daypart.playlist_id, Some(42));
        assert_eq!(daypart.track_count, 5);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_auto_playlist_materialized_kind_matches_by_selector_not_id() {
        let (db, dir) = test_db();
        let scanner = CollectionScanner::new(std::sync::Arc::new(db));
        let playlists = vec![
            test_playlist(1, "tag:Rock", 12),
            test_playlist(2, "decade:1980s", 4),
            test_playlist(3, "bpmrange:60-90", 7),
            test_playlist(4, "artisttag:Progressive Metal", 3),
            test_playlist(5, "artistcountry:CA", 30),
            test_playlist(6, "language:ja", 26),
        ];

        let genre = resolve_auto_playlist(&scanner, &playlists, "genre:Rock")
            .unwrap()
            .expect("genre:Rock should resolve against playlist id 1");
        assert_eq!(genre.playlist_id, Some(1));
        assert_eq!(genre.selector.as_deref(), Some("Rock"));
        assert_eq!(genre.track_count, 12);

        let decade = resolve_auto_playlist(&scanner, &playlists, "decade:1980s")
            .unwrap()
            .expect("decade:1980s should resolve");
        assert_eq!(decade.selector.as_deref(), Some("1980s"));

        let bpm = resolve_auto_playlist(&scanner, &playlists, "bpm:60-90")
            .unwrap()
            .expect("bpm:60-90 should resolve");
        assert_eq!(bpm.selector.as_deref(), Some("60-90"));

        let artist_tag =
            resolve_auto_playlist(&scanner, &playlists, "artist_tag:Progressive Metal")
                .unwrap()
                .expect("artist_tag:Progressive Metal should resolve");
        assert_eq!(artist_tag.selector.as_deref(), Some("Progressive Metal"));

        // Country and language pins (#2135) resolve through their own spec prefixes.
        let country = resolve_auto_playlist(&scanner, &playlists, "country:CA")
            .unwrap()
            .expect("country:CA should resolve against artistcountry:CA");
        assert_eq!(country.playlist_id, Some(5));
        assert_eq!(country.selector.as_deref(), Some("CA"));
        let language = resolve_auto_playlist(&scanner, &playlists, "language:ja")
            .unwrap()
            .expect("language:ja should resolve");
        assert_eq!(language.selector.as_deref(), Some("ja"));
        assert!(resolve_auto_playlist(&scanner, &playlists, "country:US")
            .unwrap()
            .is_none());

        // A selector that no longer matches any row (renamed/deleted) self-heals to None.
        assert!(resolve_auto_playlist(&scanner, &playlists, "genre:Jazz")
            .unwrap()
            .is_none());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn resolve_auto_playlist_missing_metadata_matches_fixed_spec_with_no_selector() {
        let (db, dir) = test_db();
        let scanner = CollectionScanner::new(std::sync::Arc::new(db));
        let playlists = vec![test_playlist(1, "missingmeta", 3)];

        let item = resolve_auto_playlist(&scanner, &playlists, "missing_metadata")
            .unwrap()
            .expect("missing_metadata should resolve against the singleton row");
        assert_eq!(item.playlist_id, Some(1));
        assert_eq!(item.track_count, 3);
        assert!(item.selector.is_none());

        // Dropped to 0 songs (or the row deleted) self-heals to None.
        let empty_playlists = vec![test_playlist(1, "missingmeta", 0)];
        assert!(
            resolve_auto_playlist(&scanner, &empty_playlists, "missing_metadata")
                .unwrap()
                .is_none()
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn init_default_pins_seeds_moment_mix_and_favourites_when_empty() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        assert_eq!(pinned_refs(&conn).unwrap().len(), 0);

        init_default_pins(&conn).unwrap();

        let refs = pinned_refs(&conn).unwrap();
        assert_eq!(
            refs,
            vec![("auto_playlist".to_string(), "favourites".to_string())]
        );

        let flag: String = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = ?1",
                params![PINNED_DEFAULTS_APPLIED_KEY],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(flag, "true");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn init_default_pins_is_once_only_and_does_not_repin_after_unpin() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        init_default_pins(&conn).unwrap();
        assert_eq!(pinned_refs(&conn).unwrap().len(), 1);

        unpin(&conn, "auto_playlist", "favourites").unwrap();
        assert_eq!(pinned_refs(&conn).unwrap().len(), 0);

        // Calling again must not re-pin defaults
        init_default_pins(&conn).unwrap();
        assert_eq!(pinned_refs(&conn).unwrap().len(), 0);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn init_default_pins_leaves_existing_pins_intact() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        pin(&conn, "album", "Dark Side of the Moon").unwrap();
        assert_eq!(
            pinned_refs(&conn).unwrap(),
            vec![("album".to_string(), "Dark Side of the Moon".to_string())]
        );

        init_default_pins(&conn).unwrap();

        // Must still only have the pre-existing pin
        assert_eq!(
            pinned_refs(&conn).unwrap(),
            vec![("album".to_string(), "Dark Side of the Moon".to_string())]
        );

        let flag: String = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = ?1",
                params![PINNED_DEFAULTS_APPLIED_KEY],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(flag, "true");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn prune_orphan_playlist_pins_removes_only_missing_playlists() {
        let (db, dir) = test_db();
        let conn = db.pool.get().unwrap();

        conn.execute(
            "INSERT INTO playlists (id, name, dynamic_enabled, created, updated)
             VALUES (10, 'Alive', 0, 1, 1)",
            [],
        )
        .unwrap();

        pin(&conn, "playlist", "10").unwrap();
        pin(&conn, "playlist", "999").unwrap(); // orphan playlist pin
        pin(&conn, "song", "888").unwrap(); // unavailable song pin stays

        let removed = prune_orphan_playlist_pins(&conn).unwrap();
        assert_eq!(removed, 1);

        let refs = pinned_refs(&conn).unwrap();
        assert!(refs.contains(&("playlist".to_string(), "10".to_string())));
        assert!(!refs.contains(&("playlist".to_string(), "999".to_string())));
        assert!(refs.contains(&("song".to_string(), "888".to_string())));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleting_playlist_removes_its_pin_without_touching_songs() {
        let (db, dir) = test_db();
        let db = std::sync::Arc::new(db);
        let conn = db.pool.get().unwrap();

        let pm = crate::playlist::PlaylistManager::new(db.clone()).unwrap();
        let pl_id = pm.create_playlist("Temp List").unwrap().id;
        pin(&conn, "playlist", &pl_id.to_string()).unwrap();
        pin(&conn, "song", "42").unwrap();

        pm.delete_playlist(pl_id).unwrap();

        let refs = pinned_refs(&conn).unwrap();
        assert!(!refs.contains(&("playlist".to_string(), pl_id.to_string())));
        assert!(refs.contains(&("song".to_string(), "42".to_string())));

        let _ = std::fs::remove_dir_all(dir);
    }
}
