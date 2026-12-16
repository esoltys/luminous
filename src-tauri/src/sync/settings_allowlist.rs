//! Allowlist of portable application settings synced across machines (#2800).
//!
//! Machine-local settings (library folders, window geometry, tray/autostart,
//! device sync targets, per-device EQ) and server/API credentials
//! (`fanart_api_key`, Last.fm/ListenBrainz tokens, WebDAV/Subsonic secrets)
//! are intentionally excluded.

/// Keys in `app_state` that are safe and meaningful to sync across PCs.
///
/// `custom_themes` is intentionally excluded here because it is synced per
/// theme ID via `LocalChange::SetCustomTheme` so concurrent edits across PCs
/// do not clobber each other.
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
    "fanart_fetch_album_cover",
    "fanart_fetch_disc_art",
    "discover_enabled",
    "auto_playlists_genre",
    "auto_playlists_decade",
    "auto_playlists_artist_tag",
    "auto_playlists_bpm",
    "auto_playlists_language",
    "auto_playlists_country",
    "auto_playlists_daypart",
    "active_theme_id",
    "color_scheme_mode",
    "active_overlay_addon_id",
    "language",
    "language_tags",
    "fade_pause_enabled",
    "fade_pause_duration_ms",
    "crossfade_auto_enabled",
    "crossfade_auto_duration_secs",
    "crossfade_suppress_same_album",
    "welcome_seen",
    "walkthrough_completed",
    "walkthrough_seen_steps",
    "context_enrichment_enabled",
    "picard_missing_playlist_enabled",
    // Portable layout & chrome state (#2922); window geometry stays local.
    "layout_sidebarOpen",
    "layout_rightPanelPinned",
    "layout_sidebarWidth",
    "layout_lastExpandedSidebarWidth",
    "layout_rightPanelWidth",
    "layout_immersiveMode",
    "layout_immersiveView",
    "layout_isMiniplayer",
    // Portable navigation, sort, table, and view preferences (#2922).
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
    "sort_auto_playlist_field",
    "sort_auto_playlist_asc",
    "sort_custom_playlist_field",
    "sort_custom_playlist_asc",
    "home_discover_view",
    "miniplayer_show_lyrics",
    "stats_range",
];

/// Returns `true` if `value` is what `key` reads as before anyone saves it, so
/// writing or publishing it would carry no choice of the user's.
pub fn is_default_setting(key: &str, value: &str) -> bool {
    crate::commands::settings::default_setting(key).is_some_and(|d| d == value)
}

/// Returns `true` if `key` is in the portable settings allowlist.
pub fn is_syncable_setting_key(key: &str) -> bool {
    SYNCABLE_SETTING_KEYS.contains(&key)
}
