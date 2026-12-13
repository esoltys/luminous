//! Allowlist of portable application settings synced across machines (#2800).
//!
//! Machine-local settings (library folders, window geometry, tray/autostart,
//! device sync targets, per-device EQ) and server/API credentials
//! (`fanart_api_key`, Last.fm/ListenBrainz tokens, WebDAV/Subsonic secrets)
//! are intentionally excluded.

/// Keys in `app_state` that are safe and meaningful to sync across PCs.
pub const SYNCABLE_SETTING_KEYS: &[&str] = &[
    "rating_style",
    "seekbar_mode",
    "albums_view_mode",
    "artists_view_mode",
    "playlists_auto_view_mode",
    "playlists_custom_view_mode",
    "genre_view_mode",
    "genre_cards_view_mode",
    "pinned_view_mode",
    "mixes_view_mode",
    "radio_saved_view_mode",
    "radio_station_lists_view_mode",
    "artist_releases_view_mode",
    "genre_sort_field",
    "genre_sort_asc",
    "week_start",
    "fanart_fetch_photo",
    "fanart_fetch_logo",
    "fanart_fetch_background",
    "theme",
    "language",
    "replaygain_mode",
    "replaygain_preamp",
    "fade_enabled",
    "fade_duration_ms",
    "crossfade_enabled",
    "crossfade_duration_ms",
    "gapless_enabled",
];

/// Returns `true` if `key` is in the portable settings allowlist.
pub fn is_syncable_setting_key(key: &str) -> bool {
    SYNCABLE_SETTING_KEYS.contains(&key)
}
