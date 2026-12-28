//! The UI preferences kept in `app_state`: their keys, values and defaults.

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
    /// The day weeks begin on, in effect now. The frontend resolves `week_start_choice` for the
    /// user's language and saves the result here, so the weekly charts need no locale data.
    pub week_start: String,
    /// "default" (follow the language), "sunday", "monday" or "saturday" (#3401).
    pub week_start_choice: String,
    /// How numeric dates read: "default" (follow the language), "iso", "dmy" or "mdy" (#3401).
    pub date_format: String,
    /// "default" (follow the language), "12" or "24" hour clock (#3401).
    pub time_format: String,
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
            week_start_choice: "default".into(),
            date_format: "default".into(),
            time_format: "default".into(),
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
    pub(crate) fn fields(&mut self) -> [(&'static str, &mut String, &'static [&'static str]); 20] {
        const RATING: &[&str] = &["heart", "stars", "both"];
        const SEEKBAR: &[&str] = &["waveform", "bands"];
        const VIEW: &[&str] = &["cards", "compact", "rows"];
        const GENRE_VIEW: &[&str] = &["genre", "tags"];
        const GENRE_SORT: &[&str] = &["name", "count"];
        const WEEK_START: &[&str] = &["sunday", "monday", "saturday"];
        const WEEK_START_CHOICE: &[&str] = &["default", "sunday", "monday", "saturday"];
        const DATE_FORMAT: &[&str] = &["default", "iso", "dmy", "mdy"];
        const TIME_FORMAT: &[&str] = &["default", "12", "24"];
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
            (
                "week_start_choice",
                &mut self.week_start_choice,
                WEEK_START_CHOICE,
            ),
            ("date_format", &mut self.date_format, DATE_FORMAT),
            ("time_format", &mut self.time_format, TIME_FORMAT),
        ]
    }

    /// Bool fields, persisted as a literal "true"/"false" string the same
    /// way the FadeSettings bools are — not part of `fields()` since they
    /// aren't domain-checked Strings.
    pub(crate) fn bool_fields(&mut self) -> [(&'static str, &mut bool); 18] {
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

/// Turns background `sync_key` hashing on, for a sync or backup that needs the
/// keys to match songs across PCs.
pub fn enable_background_sync_key_hashing(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO app_state (key, value) VALUES ('background_sync_key_hashing', 'true')
         ON CONFLICT(key) DO UPDATE SET value = 'true'",
        [],
    )?;
    Ok(())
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
    prefs.fanart_api_key =
        crate::secrets::read(conn, crate::secrets::Secret::FanartApiKey).unwrap_or_default();
    // Before there was a choice, every profile that saved any preference stored "sunday", so only
    // "monday" shows that the user picked a day (#3401).
    if read("week_start_choice").is_none() && prefs.week_start == "monday" {
        prefs.week_start_choice = "monday".into();
    }
    prefs
}

/// Whether `value` is what `key` reads as before anyone saves it, so writing or
/// publishing it would carry no choice of the user's. Always `false` for keys
/// whose default only the frontend knows.
pub(crate) fn is_default_setting(key: &str, value: &str) -> bool {
    default_setting(key).is_some_and(|default| default == value)
}

pub(crate) fn default_setting(key: &str) -> Option<String> {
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

/// Stores a setting another PC sent.
pub(crate) fn apply_synced_setting(
    conn: &rusqlite::Connection,
    key: &str,
    value: &serde_json::Value,
) -> rusqlite::Result<()> {
    let value = match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
        rusqlite::params![key, value],
    )?;
    // An older peer only knows crossfade on or off, so carry that switch into the
    // stored mode, which otherwise wins over it. Turning on keeps Automix; with
    // no stored mode the switch itself is still what's read.
    if key == "crossfade_auto_enabled" {
        let sql = if value == "true" {
            "UPDATE app_state SET value = 'crossfade'
             WHERE key = 'crossfade_auto_mode' AND value = 'off'"
        } else {
            "UPDATE app_state SET value = 'off' WHERE key = 'crossfade_auto_mode'"
        };
        conn.execute(sql, [])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded_with(rows: &[(&str, &str)]) -> UiPreferences {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute(
            "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT)",
            [],
        )
        .unwrap();
        for (key, value) in rows {
            conn.execute(
                "INSERT INTO app_state (key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )
            .unwrap();
        }
        load_ui_preferences(&conn)
    }

    #[test]
    fn a_week_start_saved_before_there_was_a_choice_counts_only_if_monday() {
        let choice = |rows: &[(&str, &str)]| loaded_with(rows).week_start_choice;
        assert_eq!(choice(&[("week_start", "monday")]), "monday");
        assert_eq!(choice(&[("week_start", "sunday")]), "default");
        assert_eq!(
            choice(&[("week_start", "monday"), ("week_start_choice", "default")]),
            "default"
        );
    }
}
