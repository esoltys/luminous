use crate::AppState;
use std::collections::HashMap;
use tauri::State;

/// Fire-and-forget by design: a failed preference write is nothing the UI
/// can act on, so it's logged here instead of rejecting the invoke() and
/// forcing every caller into a try/catch it can only console.error in.
/// (The `Result` is a Tauri requirement for async commands borrowing State —
/// this command always returns `Ok`.)
#[tauri::command]
pub async fn set_app_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    let key_for_log = key.clone();
    let result = crate::db::run_blocking(&state.db, move |conn| {
        crate::sync::persist_and_record_setting(conn, &key, &value)?;
        Ok(())
    })
    .await;
    if let Err(e) = result {
        log::error!("Failed to persist app setting '{key_for_log}': {e}");
    }
    Ok(())
}

/// Typed UI preferences. The schema (keys, value domains, defaults) lives
/// here rather than being implied by whatever strings the frontend happens
/// to write into the app_state KV table. Storage stays one KV row per field
/// for backwards compatibility with existing databases.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct UiPreferences {
    pub rating_style: String,
    pub seekbar_mode: String,
    pub fanart_api_key: String,
    pub albums_view_mode: String,
    pub artists_view_mode: String,
    pub playlists_auto_view_mode: String,
    pub playlists_custom_view_mode: String,
    pub genre_view_mode: String,
    pub genre_cards_view_mode: String,
    /// Cards/Rows layout of Home > Pinned (#1620).
    pub pinned_view_mode: String,
    /// Cards/Rows layout of Home > Mixes (#2296).
    pub mixes_view_mode: String,
    /// Cards/Rows layout of Internet Radio > Saved stations (#2209).
    pub radio_saved_view_mode: String,
    /// Cards/Rows layout of Internet Radio > Station Playlists (#2470).
    pub radio_station_lists_view_mode: String,
    /// Cards/Compact/Rows layout shared by the release sections (Albums, EPs,
    /// Compilations) of the artist view (#1620).
    pub artist_releases_view_mode: String,
    /// Cards/Compact/Rows layout of the "Playlists featuring" section in the
    /// artist view (#2934).
    pub artist_playlists_view_mode: String,
    pub genre_sort_field: String,
    pub genre_sort_asc: bool,
    pub week_start: String,
    /// Which fanart.tv artist image types "Retrieve Artist Image" and the
    /// artist view's automatic batch fetch (#1276). Unchecking one also hides
    /// an already-fetched image of that type; local files are always shown.
    pub fanart_fetch_photo: bool,
    pub fanart_fetch_logo: bool,
    pub fanart_fetch_background: bool,
    /// Which fanart.tv album image types the album view fetches automatically
    /// (#1277); the same hiding rule as the artist types above applies.
    pub fanart_fetch_album_cover: bool,
    pub fanart_fetch_disc_art: bool,
    /// Save album covers and artist portraits directly into music folders as
    /// sidecar files (`cover.jpg`/`artist.jpg`, #1274). Off by default.
    pub save_artwork_to_folders: bool,
    /// Estimate BPM and key for songs missing those tags by analysing the audio in the
    /// background (#1943). Off by default: it reads every such song once, which is costly on
    /// large libraries and network drives.
    pub detect_tempo_and_key: bool,
    /// Discover artists outside the library on Home and in the info sidebar (#2297).
    pub discover_enabled: bool,
    /// Verify audio file integrity and lossless provenance in the background (#2189).
    /// Off by default: decoding every track once is costly on large or external libraries.
    /// Manual context-menu verification stays available regardless of this setting.
    pub verify_audio_integrity_and_provenance: bool,
    /// Compute cross-machine `aud:<sha256>` sync keys in the background (#2880).
    /// Off by default until a sync service is enabled; `ensure_song_sync_key`
    /// still computes keys on demand when needed.
    pub background_sync_key_hashing: bool,
    /// Which families of system-generated auto-playlists the library keeps (#2131). A family that is
    /// off has its playlists deleted and is not regenerated (`PlaylistManager::family_enabled`).
    /// All on by default, so existing libraries are unchanged.
    pub auto_playlists_genre: bool,
    pub auto_playlists_decade: bool,
    pub auto_playlists_artist_tag: bool,
    pub auto_playlists_bpm: bool,
    pub auto_playlists_language: bool,
    pub auto_playlists_country: bool,
    pub auto_playlists_daypart: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            rating_style: "heart".into(),
            seekbar_mode: "waveform".into(),
            fanart_api_key: String::new(),
            albums_view_mode: "cards".into(),
            artists_view_mode: "compact".into(),
            playlists_auto_view_mode: "cards".into(),
            playlists_custom_view_mode: "cards".into(),
            genre_view_mode: "genre".into(),
            genre_cards_view_mode: "cards".into(),
            pinned_view_mode: "cards".into(),
            mixes_view_mode: "compact".into(),
            radio_saved_view_mode: "rows".into(),
            radio_station_lists_view_mode: "compact".into(),
            artist_releases_view_mode: "cards".into(),
            artist_playlists_view_mode: "cards".into(),
            genre_sort_field: "name".into(),
            genre_sort_asc: true,
            week_start: "sunday".into(),
            fanart_fetch_photo: true,
            fanart_fetch_logo: true,
            fanart_fetch_background: true,
            fanart_fetch_album_cover: true,
            fanart_fetch_disc_art: true,
            save_artwork_to_folders: false,
            detect_tempo_and_key: false,
            discover_enabled: true,
            verify_audio_integrity_and_provenance: false,
            background_sync_key_hashing: false,
            auto_playlists_genre: true,
            auto_playlists_decade: true,
            auto_playlists_artist_tag: true,
            auto_playlists_bpm: true,
            auto_playlists_language: true,
            auto_playlists_country: true,
            auto_playlists_daypart: true,
        }
    }
}

impl UiPreferences {
    /// Field ↔ app_state key mapping, shared by load and store so the two
    /// can't drift.
    fn fields(&mut self) -> [(&'static str, &mut String, &'static [&'static str]); 17] {
        const RATING: &[&str] = &["heart", "stars", "both"];
        const SEEKBAR: &[&str] = &["waveform", "bands"];
        const VIEW: &[&str] = &["cards", "compact", "rows"];
        const GENRE_VIEW: &[&str] = &["genre", "tags"];
        const GENRE_SORT: &[&str] = &["name", "count"];
        const WEEK_START: &[&str] = &["sunday", "monday"];
        const ANY: &[&str] = &[];
        [
            ("rating_style", &mut self.rating_style, RATING),
            ("seekbar_mode", &mut self.seekbar_mode, SEEKBAR),
            ("fanart_api_key", &mut self.fanart_api_key, ANY),
            ("albums_view_mode", &mut self.albums_view_mode, VIEW),
            ("artists_view_mode", &mut self.artists_view_mode, VIEW),
            (
                "playlists_auto_view_mode",
                &mut self.playlists_auto_view_mode,
                VIEW,
            ),
            (
                "playlists_custom_view_mode",
                &mut self.playlists_custom_view_mode,
                VIEW,
            ),
            ("genre_view_mode", &mut self.genre_view_mode, GENRE_VIEW),
            (
                "genre_cards_view_mode",
                &mut self.genre_cards_view_mode,
                VIEW,
            ),
            ("pinned_view_mode", &mut self.pinned_view_mode, VIEW),
            ("mixes_view_mode", &mut self.mixes_view_mode, VIEW),
            (
                "radio_saved_view_mode",
                &mut self.radio_saved_view_mode,
                VIEW,
            ),
            (
                "radio_station_lists_view_mode",
                &mut self.radio_station_lists_view_mode,
                VIEW,
            ),
            (
                "artist_releases_view_mode",
                &mut self.artist_releases_view_mode,
                VIEW,
            ),
            (
                "artist_playlists_view_mode",
                &mut self.artist_playlists_view_mode,
                VIEW,
            ),
            ("genre_sort_field", &mut self.genre_sort_field, GENRE_SORT),
            ("week_start", &mut self.week_start, WEEK_START),
        ]
    }

    /// Bool fields, persisted as a literal "true"/"false" string the same
    /// way the FadeSettings bools are — not part of `fields()` since they
    /// aren't domain-checked Strings.
    fn bool_fields(&mut self) -> [(&'static str, &mut bool); 18] {
        [
            ("genre_sort_asc", &mut self.genre_sort_asc),
            ("fanart_fetch_photo", &mut self.fanart_fetch_photo),
            ("fanart_fetch_logo", &mut self.fanart_fetch_logo),
            ("fanart_fetch_background", &mut self.fanart_fetch_background),
            (
                "fanart_fetch_album_cover",
                &mut self.fanart_fetch_album_cover,
            ),
            ("fanart_fetch_disc_art", &mut self.fanart_fetch_disc_art),
            ("save_artwork_to_folders", &mut self.save_artwork_to_folders),
            ("detect_tempo_and_key", &mut self.detect_tempo_and_key),
            ("discover_enabled", &mut self.discover_enabled),
            (
                "verify_audio_integrity_and_provenance",
                &mut self.verify_audio_integrity_and_provenance,
            ),
            (
                "background_sync_key_hashing",
                &mut self.background_sync_key_hashing,
            ),
            ("auto_playlists_genre", &mut self.auto_playlists_genre),
            ("auto_playlists_decade", &mut self.auto_playlists_decade),
            (
                "auto_playlists_artist_tag",
                &mut self.auto_playlists_artist_tag,
            ),
            ("auto_playlists_bpm", &mut self.auto_playlists_bpm),
            ("auto_playlists_language", &mut self.auto_playlists_language),
            ("auto_playlists_country", &mut self.auto_playlists_country),
            ("auto_playlists_daypart", &mut self.auto_playlists_daypart),
        ]
    }
}

/// Reads a single boolean preference from `app_state` without loading all UI preferences.
pub(crate) fn read_bool_pref(conn: &rusqlite::Connection, key: &str, default: bool) -> bool {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = ?1",
        rusqlite::params![key],
        |row| row.get::<_, String>(0),
    )
    .map(|v| v == "true")
    .unwrap_or(default)
}

/// Whether background audio integrity and lossless provenance verification is enabled.
/// Off by default to avoid continuous disk reads on large or external libraries (#2189).
pub fn background_verification_enabled(conn: &rusqlite::Connection) -> bool {
    read_bool_pref(conn, "verify_audio_integrity_and_provenance", false)
}

/// Whether background `sync_key` audio-packet hashing is enabled (#2880).
/// Off by default to avoid silent disk/network I/O on large or external libraries.
pub fn background_sync_key_hashing_enabled(conn: &rusqlite::Connection) -> bool {
    read_bool_pref(conn, "background_sync_key_hashing", false)
}

/// Progress of background `sync_key` audio-packet hashing (#2880),
/// for the Settings → Sources activity card.
#[tauri::command]
pub async fn get_sync_key_hash_progress(
    state: tauri::State<'_, crate::AppState>,
) -> Result<crate::models::BackgroundTaskProgress, String> {
    crate::db::run_blocking(&state.db, |conn| {
        crate::sync_key::progress(conn).map_err(anyhow::Error::from)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Reads every UI preference from `app_state`, falling back to the default
/// for anything unset or out of domain. Also used backend-side where a
/// command has to honour a preference (e.g. the fanart.tv image types).
pub fn load_ui_preferences(conn: &rusqlite::Connection) -> UiPreferences {
    let mut prefs = UiPreferences::default();
    let read = |key: &str| -> Option<String> {
        conn.query_row(
            "SELECT value FROM app_state WHERE key = ?1",
            rusqlite::params![key],
            |row| row.get(0),
        )
        .ok()
    };
    for (key, slot, allowed) in prefs.fields() {
        if let Some(v) = read(key) {
            // An out-of-domain stored value falls back to the default rather
            // than leaking into the UI.
            if allowed.is_empty() || allowed.contains(&v.as_str()) {
                *slot = v;
            }
        }
    }
    for (key, slot) in prefs.bool_fields() {
        if let Some(v) = read(key) {
            *slot = v == "true";
        }
    }
    prefs
}

/// Whether `value` is what `key` reads as before anyone saves it, so writing or
/// publishing it would carry no choice of the user's. Always `false` for keys
/// whose default only the frontend knows.
pub(crate) fn is_default_setting(key: &str, value: &str) -> bool {
    default_setting(key).is_some_and(|default| default == value)
}

fn default_setting(key: &str) -> Option<String> {
    let mut prefs = UiPreferences::default();
    if let Some((_, slot, _)) = prefs.fields().into_iter().find(|f| f.0 == key) {
        return Some(slot.clone());
    }
    if let Some((_, slot)) = prefs.bool_fields().into_iter().find(|f| f.0 == key) {
        return Some(slot.to_string());
    }
    fade_pairs(&crate::models::FadeSettings::default())
        .into_iter()
        .find(|p| p.0 == key)
        .map(|p| p.1)
}

pub(crate) fn fade_pairs(settings: &crate::models::FadeSettings) -> [(&'static str, String); 6] {
    [
        (
            "fade_pause_enabled",
            settings.fade_pause_enabled.to_string(),
        ),
        (
            "fade_pause_duration_ms",
            settings.fade_pause_duration_ms.to_string(),
        ),
        (
            "crossfade_auto_mode",
            settings.crossfade_auto_mode.as_str().to_owned(),
        ),
        // Kept in step for older builds and synced devices that only know on/off.
        (
            "crossfade_auto_enabled",
            settings.crossfade_auto_mode.overlaps().to_string(),
        ),
        (
            "crossfade_auto_duration_secs",
            settings.crossfade_auto_duration_secs.to_string(),
        ),
        (
            "crossfade_suppress_same_album",
            settings.crossfade_suppress_same_album.to_string(),
        ),
    ]
}

#[tauri::command]
pub async fn get_ui_preferences(state: State<'_, AppState>) -> Result<UiPreferences, String> {
    crate::db::run_blocking(&state.db, |conn| Ok(load_ui_preferences(conn)))
        .await
        .map_err(|e| e.to_string())
}

/// Fire-and-forget like [`set_app_setting`] — always `Ok`. Values outside a
/// field's domain are silently replaced with the default on the next load.
#[tauri::command]
pub async fn set_ui_preferences(
    state: State<'_, AppState>,
    mut prefs: UiPreferences,
) -> Result<(), String> {
    let result = crate::db::run_blocking(&state.db, move |conn| {
        for (key, slot, _) in prefs.fields() {
            if let Err(e) = crate::sync::persist_and_record_setting(conn, key, slot.as_str()) {
                log::error!("Failed to persist UI preference '{key}': {e}");
            }
        }
        for (key, slot) in prefs.bool_fields() {
            let val = slot.to_string();
            if let Err(e) = crate::sync::persist_and_record_setting(conn, key, &val) {
                log::error!("Failed to persist UI preference '{key}': {e}");
            }
        }
        Ok(())
    })
    .await;
    if let Err(e) = result {
        log::error!("Failed to persist UI preferences: no DB connection ({e})");
    }
    Ok(())
}

#[tauri::command]
pub async fn get_all_app_settings(
    state: State<'_, AppState>,
) -> Result<HashMap<String, String>, String> {
    crate::db::run_blocking(&state.db, |conn| {
        let mut stmt = conn.prepare("SELECT key, value FROM app_state")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut settings = HashMap::new();
        for (k, v) in rows.flatten() {
            settings.insert(k, v);
        }
        Ok(settings)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Applies the UI-language labels for the tray menu and taskbar buttons.
/// Fire-and-forget like the other persistence-only writes: it only changes
/// native text, so a failure is nothing the caller could act on.
#[tauri::command]
pub fn set_native_labels(app: tauri::AppHandle, labels: crate::native_labels::NativeLabels) {
    crate::native_labels::apply(&app, &labels);
}

/// Reads the in-memory flag `tray.rs` already keeps in sync with the
/// `app_state` row of the same name — no DB round-trip needed for the read.
#[tauri::command]
pub fn get_minimize_to_tray_enabled(state: State<'_, AppState>) -> bool {
    state
        .minimize_to_tray
        .load(std::sync::atomic::Ordering::Relaxed)
}

/// Persists the setting and updates the in-memory flag `tray.rs`'s
/// `CloseRequested` handler reads, so the new value takes effect on the
/// very next window close — not just after a restart.
#[tauri::command]
pub async fn set_minimize_to_tray_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<(), String> {
    state
        .minimize_to_tray
        .store(enabled, std::sync::atomic::Ordering::Relaxed);
    if let Err(e) = crate::db::run_blocking(&state.db, move |conn| {
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('minimize_to_tray', ?1)",
            rusqlite::params![enabled.to_string()],
        )?;
        Ok(())
    })
    .await
    {
        log::error!("Failed to persist minimize_to_tray setting: {e}");
    }
    Ok(())
}

/// Source of truth is the OS registration itself (registry key / LaunchAgent /
/// XDG autostart entry), read via the plugin's manager — no DB shadow copy,
/// so this can never drift from what's actually installed on the system.
/// That read is registry/filesystem I/O, so it runs on the blocking pool
/// rather than inline on the main thread (a sync command would).
#[tauri::command]
pub async fn get_autostart_enabled(app: tauri::AppHandle) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch().is_enabled().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Unlike the fire-and-forget settings writes above, this can genuinely fail
/// (sandboxed install, permissions, a relocated AppImage) — so it returns a
/// real error the frontend awaits and reverts the toggle on, instead of
/// assuming success.
#[tauri::command]
pub async fn set_autostart_enabled(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        if enabled {
            manager.enable()
        } else {
            manager.disable()
        }
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_commit_hash() -> String {
    crate::system_info::COMMIT_HASH.to_string()
}

#[derive(serde::Serialize)]
pub struct DbSchemaStatus {
    pub db_version: i32,
    pub app_version: i32,
    pub db_access: crate::db::DbAccess,
}

/// Tells the frontend what this build may do with the database a newer build
/// last wrote (`DbAccess`): carry on, show a read-only notice, or ask the user
/// to update. Without it a database whose columns changed looks identical to
/// an empty library (queries naming a since-changed column just fail).
#[tauri::command]
pub async fn get_db_schema_status(
    state: State<'_, crate::AppState>,
) -> Result<DbSchemaStatus, String> {
    Ok(DbSchemaStatus {
        db_version: state.db.schema_version,
        app_version: crate::db::CURRENT_SCHEMA_VERSION,
        db_access: state.db.access,
    })
}

/// Bounds of the numeric loudness/fade settings, which the backend clamps
/// to on load and save — the settings UI reads its slider ranges from here
/// rather than retyping them (#1249).
#[tauri::command]
pub fn get_audio_setting_ranges() -> crate::models::AudioSettingRanges {
    crate::models::AUDIO_SETTING_RANGES
}

#[tauri::command]
pub async fn get_fade_settings(
    state: State<'_, AppState>,
) -> Result<crate::models::FadeSettings, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || crate::fade::get_fade_settings_from_db(&db))
        .await
        .map_err(|e| e.to_string())?
}

/// Fire-and-forget for the same reason as [`set_app_setting`] — always `Ok`.
#[tauri::command]
pub async fn set_fade_settings(
    state: State<'_, AppState>,
    settings: crate::models::FadeSettings,
) -> Result<(), String> {
    let settings = settings.clamped();
    let mode = settings.crossfade_auto_mode;
    let result = crate::db::run_blocking(&state.db, move |conn| {
        let pairs = fade_pairs(&settings);
        // The pairs after the two pause-fade ones decide how the next songs meet.
        let replan = pairs.iter().skip(2).any(|(key, value)| {
            let stored: Option<String> = conn
                .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |r| {
                    r.get(0)
                })
                .ok();
            stored.as_deref() != Some(value.as_str())
        });

        for (k, v) in pairs {
            if let Err(e) = crate::sync::persist_and_record_setting(conn, k, &v) {
                log::error!("Failed to persist fade setting '{k}': {e}");
            }
        }
        Ok(replan)
    })
    .await;
    match result {
        Ok(true) => {
            if mode == crate::models::CrossfadeMode::Automix {
                // Analyze the current and next songs now rather than at the handover.
                state.player.lock().await.preload_upcoming_waveforms();
            }
            // Drop a primed next track so the engine asks again under the new settings.
            let _ = state.audio.lock().await.clear_preload();
        }
        Ok(false) => {}
        Err(e) => log::error!("Failed to persist fade settings: {e}"),
    }
    Ok(())
}

/// Opens Windows' Default Apps settings on Luminous's own page (#1265),
/// picking the deep link for however this copy was installed — see
/// `default_apps`. Windows only; the Settings row is hidden elsewhere.
#[tauri::command]
pub async fn open_default_apps_settings(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use tauri_plugin_opener::OpenerExt;
        let target = crate::default_apps::current_target();
        let uri = crate::default_apps::default_apps_uri(&target);
        log::info!("Opening Default Apps settings ({target:?}): {uri}");
        app.opener()
            .open_url(uri, None::<&str>)
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Err("Default Apps settings are only available on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genre_sort_defaults_match_genre_view_defaults() {
        let prefs = UiPreferences::default();
        assert_eq!(prefs.genre_sort_field, "name");
        assert!(prefs.genre_sort_asc);
    }

    #[test]
    fn genre_sort_field_is_mapped_alongside_sibling_genre_view_fields() {
        let mut prefs = UiPreferences::default();
        let mapped = prefs
            .fields()
            .into_iter()
            .find(|(key, _, _)| *key == "genre_sort_field")
            .expect("genre_sort_field must be part of the persisted field mapping");
        assert_eq!(mapped.2, &["name", "count"]);
    }

    fn app_state_conn() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT)")
            .unwrap();
        conn
    }

    #[test]
    fn view_modes_use_expected_defaults_and_reject_unknown_values() {
        let prefs = load_ui_preferences(&app_state_conn());
        assert_eq!(prefs.pinned_view_mode, "cards");
        assert_eq!(prefs.albums_view_mode, "cards");
        assert_eq!(prefs.genre_cards_view_mode, "cards");
        assert_eq!(prefs.mixes_view_mode, "compact");
        assert_eq!(prefs.artists_view_mode, "compact");
        assert_eq!(prefs.radio_saved_view_mode, "rows");
        assert_eq!(prefs.radio_station_lists_view_mode, "compact");
        assert_eq!(prefs.artist_releases_view_mode, "cards");
        assert_eq!(prefs.artist_playlists_view_mode, "cards");

        let conn = app_state_conn();
        conn.execute_batch(
            "INSERT INTO app_state VALUES ('pinned_view_mode', 'rows');
             INSERT INTO app_state VALUES ('albums_view_mode', 'compact');
             INSERT INTO app_state VALUES ('artist_releases_view_mode', 'bogus');
             INSERT INTO app_state VALUES ('artist_playlists_view_mode', 'rows');",
        )
        .unwrap();
        let prefs = load_ui_preferences(&conn);
        assert_eq!(prefs.pinned_view_mode, "rows");
        assert_eq!(prefs.albums_view_mode, "compact");
        assert_eq!(prefs.artist_releases_view_mode, "cards");
        assert_eq!(prefs.artist_playlists_view_mode, "rows");

        let conn = app_state_conn();
        conn.execute_batch("INSERT INTO app_state VALUES ('artist_playlists_view_mode', 'bogus');")
            .unwrap();
        assert_eq!(
            load_ui_preferences(&conn).artist_playlists_view_mode,
            "cards"
        );
    }

    #[test]
    fn every_auto_playlist_family_is_on_by_default() {
        let mut prefs = load_ui_preferences(&app_state_conn());
        let families: Vec<_> = prefs
            .bool_fields()
            .into_iter()
            .filter(|(key, _)| key.starts_with("auto_playlists_"))
            .map(|(_, on)| *on)
            .collect();
        assert_eq!(families.len(), 7);
        assert!(families.iter().all(|on| *on));
    }

    #[test]
    fn fanart_fetches_every_type_by_default() {
        let prefs = load_ui_preferences(&app_state_conn());
        assert!(prefs.fanart_fetch_photo);
        assert!(prefs.fanart_fetch_logo);
        assert!(prefs.fanart_fetch_background);
        assert!(prefs.fanart_fetch_album_cover);
        assert!(prefs.fanart_fetch_disc_art);
        assert!(!prefs.save_artwork_to_folders);
    }

    #[test]
    fn stored_bool_prefs_override_defaults() {
        let conn = app_state_conn();
        conn.execute_batch(
            "INSERT INTO app_state VALUES ('fanart_fetch_logo', 'false');
             INSERT INTO app_state VALUES ('genre_sort_asc', 'false');
             INSERT INTO app_state VALUES ('save_artwork_to_folders', 'true');",
        )
        .unwrap();
        let prefs = load_ui_preferences(&conn);
        assert!(!prefs.fanart_fetch_logo);
        assert!(!prefs.genre_sort_asc);
        assert!(prefs.fanart_fetch_photo);
        assert!(prefs.fanart_fetch_background);
        assert!(prefs.save_artwork_to_folders);
    }

    #[test]
    fn background_verification_defaults_to_off_and_respects_stored_value() {
        let conn = app_state_conn();
        assert!(!load_ui_preferences(&conn).verify_audio_integrity_and_provenance);
        assert!(!background_verification_enabled(&conn));

        conn.execute(
            "INSERT INTO app_state VALUES ('verify_audio_integrity_and_provenance', 'true')",
            [],
        )
        .unwrap();
        assert!(load_ui_preferences(&conn).verify_audio_integrity_and_provenance);
        assert!(background_verification_enabled(&conn));
    }
}
