/**
 * Default replies for Tauri `invoke()` commands when no backend is running.
 *
 * Vitest (`vitest.setup.ts`) and Storybook (`.storybook/preview.ts`) both fake
 * the backend from this one table, so a component behaves the same in a test
 * and in a story. The replies describe an empty, freshly set-up library — a
 * stopped player, a playlist list holding only the built-in Queue (the backend
 * always bootstraps it), no songs — rather than realistic data; a test or story
 * that needs data supplies its own reply for that command.
 *
 * Contract: `ipcFixture` returns `undefined` only for a command with no fixture.
 * A fixture never replies `undefined` (commands whose real reply is "nothing"
 * reply `null`), so callers can tell "unknown command" from "empty reply" and
 * pick their own policy for it: Vitest replies `null`, Storybook logs an error.
 */

const EMPTY_LIST_COMMANDS = [
  "get_songs",
  "get_all_artist_profiles",
  "get_custom_covers",
  "get_all_album_profiles",
  "get_audio_output_devices",
  "get_languages_overview",
  "get_directories",
  "list_webdav_servers",
  "get_favourite_songs",
  "get_recently_added_songs",
  "get_recently_played_songs",
  "get_songs_by_artist",
  "get_songs_by_album",
  "get_songs_by_genre",
  "get_songs_by_ids",
  // The song lists behind each auto playlist kind (AutoPlaylistCard's cover stack).
  "get_songs_by_decade",
  "get_songs_by_bpm",
  "get_songs_by_curated_tag",
  "get_songs_by_artist_tag",
  "get_songs_by_language",
  "get_songs_by_artist_country",
  "get_songs_missing_metadata",
  "get_songs_missing_musicbrainz_id",
  "search_songs",
  "get_playlists_by_artist",
  "get_compilations_by_artist",
  "get_playlist_tracks",
  "get_most_played_songs",
  "get_pending_mass_removals",
  "list_subsonic_servers",
  "get_stats_exclusions",
  "list_file_sources",
  "get_connected_devices",
  "get_pinned_items",
  "get_artist_events",
  "get_featured_albums",
  "get_mixes",
  "get_mix_songs",
  "get_recently_added",
  "get_suggested_library_folders",
  "get_top_albums",
];

type Fixture = (args: Record<string, unknown>) => unknown;

const FIXTURES: Record<string, Fixture> = {
  get_playback_state: () => ({
    state: "stopped",
    current_song: null,
    playlist_id: null,
    playlist_item_uuid: null,
    position_nanosec: 0,
    volume: 1.0,
    shuffle_mode: "off",
    repeat_mode: "off",
    stop_after_current: false,
  }),
  set_volume: (args) => args.volume,
  validate_playlist_name: () => ({ valid: true, reason: null }),
  get_ui_preferences: () => ({
    rating_style: "heart",
    seekbar_mode: "waveform",
    albums_view_mode: "cards",
    artists_view_mode: "cards",
    playlists_auto_view_mode: "cards",
    playlists_custom_view_mode: "cards",
    save_artwork_to_folders: false,
  }),
  open_and_play: () => ({ played: 1, skipped: 0, station_lists: [] }),
  add_paths_to_queue: () => ({ added: 1, skipped: 0, station_lists: [] }),
  is_shift_key_held: () => false,
  get_supported_extensions: () => ({
    audio: ["mp3", "flac"],
    playlists: ["m3u", "pls"],
    images: ["jpg", "png"],
  }),
  get_custom_cover_art: () => null,
  get_audio_output_settings: () => ({ backend: "cpal", device_id: null }),
  get_fanart_key_status: () => ({
    has_env_key: false,
    has_build_key: false,
    has_custom_key: false,
  }),
  get_tags_overview: () => ({ tags: [], graph: [], no_genre_count: 0 }),
  get_playlists: () => [
    {
      id: 1,
      name: "Queue",
      dynamic_enabled: false,
      created: 0,
      updated: 0,
      track_count: 0,
      is_queue: true,
    },
  ],
  get_library_snapshot: () => ({ songs: [], albums: [], artists: [], total_songs: 0 }),
  get_library_stats: () => ({
    song_count: 0,
    album_count: 0,
    artist_count: 0,
    total_duration_nanosec: 0,
  }),
  get_db_schema_status: () => ({ is_ready: true, schema_version: 1 }),
  get_artist_profile: () => null,
  // No cover on disk and none found online: CoverArt shows its placeholder.
  get_cover_art_uri: () => null,
  fetch_remote_cover: () => null,
  // No artist folder images (portrait, logo, fanart) on disk.
  get_extended_artwork_for_artist: () => ({
    count: 0,
    primary_uri: null,
    artist_portrait_uri: null,
    band_logo_uri: null,
    fanart_uri: null,
    items: [],
  }),
  get_provenance_verdicts: () => ({}),
  // Not analysed yet: the seek bar draws its plain track.
  get_waveform_data: () => null,
  get_musicbrainz_auth_state: () => ({ is_logged_in: false }),
  get_all_app_settings: () => ({}),
  // Persistence-only write: the real command is fire-and-forget too.
  set_app_setting: () => null,
  // Tray and window labels pushed on every locale change; fire-and-forget.
  set_native_labels: () => null,
  // What `getVersion()` asks for. No version, so collectionStore's new-version
  // check (which runs as soon as the store loads) stays out of stories and tests.
  "plugin:app|version": () => null,
  fetch_release_highlights: () => ({
    version: "",
    bullets: [],
    release_url: "https://github.com/esoltys/luminous/releases",
  }),
  // Nothing playing, so no output pipeline to describe yet.
  get_audio_pipeline_info: () => null,
  // The mini spectrum turns the backend's spectrum feed on and off as it mounts.
  set_spectrum_enabled: () => null,
  get_startup_file: () => null,
  get_song_context: () => null,
  get_song_integrity: () => null,
  get_song_provenance: () => null,
  get_discover_recommendations: () => ({ items: [], online_enabled: false, updated_at: null }),
  get_artist_discover_recommendations: () => ({
    items: [],
    online_enabled: false,
    updated_at: null,
  }),
  ...Object.fromEntries(EMPTY_LIST_COMMANDS.map((cmd): [string, Fixture] => [cmd, () => []])),
};

/** The default reply for `cmd`, or `undefined` when no fixture covers it. */
export function ipcFixture(cmd: string, args: unknown): unknown {
  return FIXTURES[cmd]?.((args ?? {}) as Record<string, unknown>);
}
