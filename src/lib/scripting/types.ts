// The scripting contract: everything an external caller of window.__LUMINOUS_SCRIPT__
// needs, in one file with no imports so another repo can vendor it as is.
// Versioning policy (semver): adding a method bumps minor; removing or renaming one,
// changing its signature, or changing when it resolves bumps major.
// contract-history.json records each version's methods, and contract.test.ts checks
// the bumps against it and that the app-type copies below haven't drifted.
// Signature and resolve-condition changes are only caught in review.

/** Version of this contract. Callers pass their vendored copy to `connect()`. */
export const SCRIPT_API_VERSION = "1.6.0";

/** What `connect()` resolves with: the running app's version and every method it offers. */
export interface ScriptContract {
  version: string;
  /** Dotted method paths, e.g. "screens.setSort" or "dialogs.welcome.show". */
  capabilities: string[];
}

// Copies of app types, checked against the originals in contract.test.ts.
export type ScriptTab =
  | "home"
  | "collection"
  | "playlists"
  | "files"
  | "radio"
  | "settings"
  | "lyrics"
  | "stats"
  | "organize"
  | "help"
  | "support";
export type ScriptSubTab = "songs" | "albums" | "artists" | "genres";
export type ScriptSettingsTab =
  "general" | "system" | "sources" | "integrations" | "themes" | "equalizer" | "about";
export type ScriptAutoPlaylistKind =
  | "favourites"
  | "recently_added"
  | "most_played"
  | "history"
  | "genre"
  | "decade"
  | "bpm"
  | "no_genre"
  | "artist_tag"
  | "missing_metadata"
  | "missing_musicbrainz"
  | "daypart"
  | "language"
  | "country";
/** A song-table column key. */
export type ScriptSongColumn =
  | "track"
  | "title"
  | "artist"
  | "album"
  | "album_artist"
  | "artist_tag"
  | "bitdepth"
  | "bitrate"
  | "bpm"
  | "channels"
  | "composer"
  | "filesize"
  | "format"
  | "genre"
  | "grouping"
  | "initial_key"
  | "musicbrainz_id"
  | "path"
  | "samplerate"
  | "year"
  | "originalyear"
  | "actions"
  | "added"
  | "duration"
  | "lastplayed"
  | "library"
  | "playcount"
  | "rating"
  | "skipcount";
/** A BCP 47 UI locale tag such as "fr-CA"; `setLocale` rejects tags the app doesn't ship. */
export type ScriptLocale = string;

/** The song fields the contract promises; the app's real songs carry more. */
export interface ScriptSong {
  id: number;
  title?: string | null;
  artist?: string | null;
  album?: string | null;
  album_artist?: string | null;
  track?: number | null;
  disc?: number | null;
  year?: number | null;
  genre?: string | null;
  length_nanosec?: number | null;
}

export type ScriptPlayState = "stopped" | "playing" | "paused";

/** An internet radio station, identified by its Radio Browser uuid. */
export interface ScriptStation {
  uuid: string;
  name: string;
  homepage?: string;
  /** Comma-separated directory tags, e.g. "jazz,smooth jazz". */
  tags?: string;
  country?: string;
  /** Stream bitrate in kbps, when the directory lists one. */
  bitrate?: number;
}

/** The playback fields the contract promises; the app's real snapshot carries more. */
export interface ScriptPlaybackState {
  state: ScriptPlayState;
  current_song?: ScriptSong | null;
  /** Set while a radio station is the current item (since 1.5); `current_song` is its stand-in row. */
  current_station?: ScriptStation;
  playlist_id?: number | null;
  position_nanosec: number;
  volume: number;
}

/**
 * Filter or target criteria for playing a song via the scripting API.
 */
export interface PlaySongSelector {
  id?: number;
  title?: string;
  artist?: string;
}

/**
 * Navigation controller surface.
 * High-level intent-based navigation that resolves once view and state updates settle.
 */
export interface ScriptNavigationApi {
  /**
   * Navigates to a top-level tab and optional sub-tab.
   */
  to(tab: ScriptTab, subTab?: ScriptSubTab | "auto" | "custom"): Promise<void>;

  /**
   * Navigates to an album detail view by name, optionally focusing a specific song.
   */
  album(albumName: string, focusSongId?: number): Promise<void>;

  /**
   * Navigates to an artist detail view by name.
   */
  artist(artistName: string): Promise<void>;

  /**
   * Navigates to a playlist detail view by ID or auto-playlist kind.
   */
  playlist(target: number | ScriptAutoPlaylistKind): Promise<void>;

  /**
   * Opens the settings view on a specific section.
   */
  settings(section?: ScriptSettingsTab): Promise<void>;
}

/**
 * Playback controller surface.
 * Provides intent-based playback methods backed by real backend event synchronization.
 */
export interface ScriptPlaybackApi {
  /**
   * Plays a song by ID or by title/artist search selector.
   * Resolves when the backend confirms playback state is 'playing' for that song.
   */
  play(target: number | PlaySongSelector): Promise<ScriptSong>;

  /**
   * Plays an internet radio station by uuid, or by name from the downloaded station
   * directory (exact name first, then the best search match), replacing the Queue as
   * the Radio tab does. Rejects for a station the audio engine can't play.
   * Resolves when the backend confirms that station is playing.
   */
  playStation(target: string | { name: string }): Promise<ScriptStation>;

  /**
   * Pauses active playback, resolving when paused.
   */
  pause(): Promise<void>;

  /**
   * Resumes playback, resolving when playing.
   */
  resume(): Promise<void>;

  /**
   * Seeks to a position in seconds, resolving once the position is registered.
   */
  seek(positionSeconds: number): Promise<void>;

  /**
   * Returns current playback state snapshot.
   */
  status(): ScriptPlaybackState;
}

/**
 * Appearance and layout controller surface.
 */
export interface ScriptAppearanceApi {
  /**
   * Applies active theme by ID (e.g. 'system', 'dynamic-artwork', 'ruby-red').
   */
  setTheme(themeId: string): Promise<void>;

  /**
   * Configures color scheme override.
   */
  setColorScheme(scheme: "light" | "dark" | "system"): Promise<void>;

  /**
   * Updates the active UI locale.
   */
  setLocale(locale: ScriptLocale): Promise<void>;

  /**
   * Configures layout parameters (sidebar visibility/width, right panel visibility, immersive mode).
   */
  setLayout(layout: {
    sidebarOpen?: boolean;
    rightPanelOpen?: boolean;
    sidebarWidth?: number;
    miniplayer?: boolean;
    immersive?: boolean;
    immersiveView?: "cover" | "visualizer";
  }): Promise<void>;
}

/**
 * Dialogs, modals, and overlays controller surface.
 */
export interface ScriptDialogsApi {
  /**
   * Opens the Keyboard Shortcuts modal.
   */
  openShortcuts(): Promise<void>;

  /**
   * Opens the single-song tag editor modal for the given song ID.
   */
  openTagEditor(songId: number): Promise<void>;

  /**
   * Closes any open top-level modal or dialog.
   */
  closeAll(): Promise<void>;

  /**
   * Dismisses every toast on screen, whatever language its text is in.
   */
  dismissToasts(): Promise<void>;

  /**
   * Pauses or resumes toast notifications (dismissing any visible toasts when paused).
   */
  setToastsPaused(paused: boolean): Promise<void>;

  /**
   * First-run welcome screen controls.
   */
  welcome: {
    show(): void;
    dismiss(): void;
  };

  /**
   * Guided walkthrough tour controls.
   */
  walkthrough: {
    start(): void;
    stop(): void;
    next(): void;
  };
}

/**
 * Event-driven synchronization and timing helpers.
 */
export interface ScriptWaitApi {
  /**
   * Waits for a real Tauri backend event to fire with an optional predicate.
   * Automatically unregisters listener on receipt or timeout.
   */
  forEvent<T = unknown>(
    eventName: string,
    predicate?: (payload: T) => boolean,
    timeoutMs?: number,
  ): Promise<T>;

  /**
   * Waits until a synchronous predicate over store state returns true.
   */
  forState(predicate: () => boolean, timeoutMs?: number): Promise<void>;

  /**
   * Waits for Svelte microtasks, ticks, and layout renders to settle.
   */
  settled(): Promise<void>;

  /**
   * Resolves only once all visual inputs for the current view have settled:
   * 1. In-flight navigation and Svelte DOM renders have flushed
   * 2. Waveform or frequency band data for the current track is loaded and drawn
   * 3. Dynamic Artwork colors are extracted and CSS variables applied
   * 4. Artwork and avatar <img> elements are loaded and decoded; one that hasn't loaded
   *    within 2s (such as off-screen lazy artwork) is skipped
   * 5. Double animation frames have painted to the compositor
   *
   * Rejects with the step it was stuck on if that takes longer than `timeoutMs` overall,
   * which it always does while the window is hidden or minimized.
   *
   * @param timeoutMs Maximum time to wait before rejecting (default: 10000ms).
   */
  visualsSettled(timeoutMs?: number): Promise<void>;
}

/** A grid's display mode: full cards, compact single-label cards, or horizontal rows. */
export type ScriptViewMode = "cards" | "compact" | "rows";

/** A grid that can show its items as cards, compact cards, or rows. */
export type ScriptViewSurface =
  | "albums"
  | "artists"
  | "playlistsAuto"
  | "playlistsCustom"
  | "genres"
  | "pinned"
  | "artistReleases"
  | "artistPlaylists";

/**
 * Persistent view preferences scenes need to set without clicking through menus.
 * Every method is idempotent: setting what is already set succeeds without a change.
 */
export interface ScriptViewApi {
  /** Sets the view mode of several grids at once; surfaces not listed are left alone. */
  setViewModes(modes: Partial<Record<ScriptViewSurface, ScriptViewMode>>): Promise<void>;
  setSeekbarMode(mode: "waveform" | "bands"): Promise<void>;
  /** Shows or hides a song-table column by its key (e.g. "initial_key"). */
  setColumnVisible(column: ScriptSongColumn, visible: boolean): Promise<void>;
  /** Switches the Organize view to a custom template pattern. */
  setOrganizeTemplate(template: string): Promise<void>;
  /** Opens the smart-playlist builder on Playlists → Custom, pre-filled with rules. */
  openSmartPlaylistBuilder(
    rules?: Array<{ field: string; op: string; value: string }>,
  ): Promise<void>;
}

/**
 * Component-local states reachable only through the component that owns them.
 * Each rejects with a hint if its screen isn't showing.
 */
export interface ScriptScreensApi {
  /** Sorts the Collection songs, albums or artists view, as its sort menu does. Needs the Collection tab on screen. */
  setSort(
    surface: "songs" | "albums" | "artists",
    field: string,
    ascending: boolean,
  ): Promise<void>;
  /** Types into the top search box as a user would, opening its dropdown. */
  search(query: string): Promise<void>;
  /** Opens the album tag editor from the open album's detail view. */
  openAlbumEditor(): Promise<void>;
  setEqualizerMode(mode: "graphic10" | "parametric"): Promise<void>;
  openEqualizerPresetMenu(): Promise<void>;
  /** Loads a built-in or user equalizer preset by name, as the preset picker does. */
  selectEqualizerPreset(name: string): Promise<void>;
}

/**
 * Target options for window sizing.
 */
export interface ScriptWindowSizeOptions {
  /** Target width in physical pixels. */
  width?: number;
  /** Target height in physical pixels. */
  height?: number;
  /** Target effective display/zoom scale factor (e.g. 1.0 for 100%, 1.5 for 150%). */
  scale?: number;
  /**
   * Whether dimensions specify the inner content area (false by default: sizes the total outer window).
   */
  inner?: boolean;
}

/**
 * Window geometry and display scale controller surface.
 */
export interface ScriptWindowApi {
  /**
   * Resizes the window to the requested dimensions in physical pixels (total outer
   * window by default, or inner client area when `inner: true` is specified), and
   * optionally adjusts the webview zoom scale factor.
   *
   * Calling setSize allows captures to guarantee identical rendered pixel dimensions
   * independent of host display scaling. If scale is omitted, it defaults to the host monitor's
   * native scale factor (zoom = 1.0).
   */
  setSize(options: ScriptWindowSizeOptions): Promise<void>;

  /**
   * Queries the unscaled display DPI scale factor for the monitor hosting the main window
   * (e.g. 1.0 for 100%, 1.5 for 150%, 2.0 for 200%).
   */
  getScale(): Promise<number>;
}

/**
 * Cursor movement and animation options.
 */
export interface ScriptCursorOptions {
  /** Optional transition duration in milliseconds (default: 0 for instant jump). */
  durationMs?: number;
  /** Optional cursor scale multiplier (default: 1.0, e.g. 1.5 or 2.0 for high visibility). */
  scale?: number;
}

/**
 * Overlay cursor controller surface.
 */
export interface ScriptCursorApi {
  /**
   * Shows the simulated cursor pointer, optionally setting its initial position and scale.
   */
  show(position?: { x: number; y: number; scale?: number }): Promise<void>;

  /**
   * Hides the simulated cursor pointer.
   */
  hide(): Promise<void>;

  /**
   * Moves the cursor to explicit viewport coordinates, optionally animating smoothly.
   */
  moveTo(x: number, y: number, options?: ScriptCursorOptions): Promise<void>;

  /**
   * Resolves the bounding box of the matching DOM element and animates the cursor
   * to its optical center.
   *
   * @param selector DOM selector or element query.
   * @param options Animation options including duration in ms and scale.
   */
  pointTo(selector: string, options?: ScriptCursorOptions): Promise<void>;

  /**
   * Triggers a visual click animation (expansion ripple and press effect)
   * at the current or specified cursor position.
   */
  click(position?: { x: number; y: number }): Promise<void>;

  /**
   * Sets the cursor scale multiplier (e.g. 1.5 or 2.0 for oversized high-visibility tutorial mode).
   */
  setScale(scale: number): Promise<void>;

  /**
   * Toggles the spotlight focus effect, dimming surrounding content with a soft radial beam
   * centered on the cursor.
   */
  setSpotlight(enabled: boolean, options?: { radius?: number; opacity?: number }): Promise<void>;
}

/**
 * Caption display options.
 */
export interface ScriptCaptionOptions {
  /** Vertical placement relative to the viewport (default: "bottom"). */
  position?: "top" | "bottom";
  /** Optional header title above the caption text. */
  title?: string;
}

/**
 * Tutorial caption and subtitle overlay controller surface.
 */
export interface ScriptCaptionApi {
  /**
   * Displays a prominent tutorial caption banner on screen.
   */
  show(text: string, options?: ScriptCaptionOptions): Promise<void>;

  /**
   * Hides active caption overlay.
   */
  hide(): Promise<void>;
}

/**
 * Keystroke demonstration overlay controller surface.
 */
export interface ScriptKeystrokeApi {
  /**
   * Displays a visual keyboard shortcut pill (e.g. "Ctrl + K", "Space", "Alt + Enter").
   */
  show(keys: string): Promise<void>;

  /**
   * Hides active keystroke indicator.
   */
  hide(): Promise<void>;
}

/**
 * In-app capture overlay controller surface for tutorials and motion graphics.
 */
export interface ScriptOverlayApi {
  readonly cursor: ScriptCursorApi;
  readonly caption: ScriptCaptionApi;
  readonly keystroke: ScriptKeystrokeApi;

  /**
   * Clears and resets all active overlays (cursor, captions, keystrokes)
   * and detaches temporary DOM elements.
   */
  clear(): Promise<void>;
}

/**
 * Primary scripting API exposed on window.__LUMINOUS_SCRIPT__.
 */
export interface LuminousScriptApi {
  readonly version: string;
  /**
   * The handshake: call once before anything else with the contract version the caller
   * was written against (caret semantics: "1.2" accepts 1.2.0 up to, not including, 2.0.0)
   * and any methods it can't do without. Rejects with a message naming the needed range,
   * the running version and the missing methods; has no side effects.
   */
  connect(requires: string, capabilities?: string[]): Promise<ScriptContract>;
  readonly navigate: ScriptNavigationApi;
  readonly playback: ScriptPlaybackApi;
  readonly appearance: ScriptAppearanceApi;
  readonly dialogs: ScriptDialogsApi;
  readonly view: ScriptViewApi;
  readonly screens: ScriptScreensApi;
  readonly wait: ScriptWaitApi;
  readonly window: ScriptWindowApi;
  readonly overlay: ScriptOverlayApi;
}

declare global {
  interface Window {
    __LUMINOUS_SCRIPT__?: LuminousScriptApi;
  }
}
