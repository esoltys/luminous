import { collectionStore } from "./collection.svelte";
import { playlistsStore } from "./playlists.svelte";
import { toastStore } from "./toast.svelte";
import { i18n } from "./i18n.svelte";
import { sameAlbum, albumKey as computeAlbumKey } from "$lib/utils/albumKey";
import { isStationList, isSystemAutoPlaylist } from "../utils/playlist";
import { appSettingsStore } from "./appSettings.svelte";
import { radioStore } from "./radio.svelte";
import type { FileNavigationTarget, FileSource, Playlist } from "../types";

const ACTIVE_TABS = [
  "home",
  "collection",
  "playlists",
  "files",
  "radio",
  "settings",
  "lyrics",
  "stats",
  "organize",
  "help",
  "support",
] as const;
export type ActiveTab = (typeof ACTIVE_TABS)[number];
const DEFAULT_ACTIVE_TAB: ActiveTab = "collection";
/** Fallback when a persisted `active_tab` was removed or renamed in an update. */
const MISSING_TAB_FALLBACK: ActiveTab = "home";

const ACTIVE_SUB_TABS = ["songs", "albums", "artists", "genres"] as const;
export type ActiveSubTab = (typeof ACTIVE_SUB_TABS)[number];
const DEFAULT_ACTIVE_SUB_TAB: ActiveSubTab = "songs";

const SETTINGS_TABS = [
  "general",
  "system",
  "sources",
  "integrations",
  "themes",
  "equalizer",
  "about",
] as const;
export type SettingsTab = (typeof SETTINGS_TABS)[number];
const DEFAULT_SETTINGS_TAB: SettingsTab = "about";

type SettingsTarget =
  | "loudness"
  | "detect-tempo-key"
  | "background-sync-key"
  /** Open that kind's card on the Sources page. */
  | `source-${"folder" | "webdav" | "subsonic" | "onedrive"}`
  /** Open the card and that server's edit dialog. */
  | `password-${"webdav" | "subsonic"}-${number}`;

/** Which grid is shown under the Playlists tab (mirrors `ActiveSubTab` for Collection). */
const PLAYLISTS_SUB_TABS = ["auto", "custom"] as const;
type PlaylistsSubTab = (typeof PLAYLISTS_SUB_TABS)[number];
const DEFAULT_PLAYLISTS_SUB_TAB: PlaylistsSubTab = "custom";

function isOneOf<T extends string>(value: unknown, allowed: readonly T[]): value is T {
  return typeof value === "string" && (allowed as readonly string[]).includes(value);
}

function normalizeTab<T extends string>(
  value: string | null | undefined,
  allowed: readonly T[],
  fallback: T,
): T {
  return isOneOf(value, allowed) ? value : fallback;
}

/** Looks up a legacy tab rename without matching inherited Object.prototype keys. */
function mapLegacyTab<T extends string>(
  raw: string,
  legacyMap?: Readonly<Record<string, T>>,
): string {
  return legacyMap && Object.hasOwn(legacyMap, raw) ? legacyMap[raw] : raw;
}

/** Reads a persisted tab key from localStorage, normalizing unknown values and
 * rewriting the key when a legacy or removed value was replaced. */
function readPersistedTab<T extends string>(
  key: string,
  allowed: readonly T[],
  fallback: T,
  legacyMap?: Readonly<Record<string, T>>,
): T | null {
  const raw = localStorage.getItem(key);
  if (raw === null) return null;
  const normalized = normalizeTab(mapLegacyTab(raw, legacyMap), allowed, fallback);
  if (normalized !== raw) {
    localStorage.setItem(key, normalized);
  }
  return normalized;
}

const LEGACY_SETTINGS_TABS: Readonly<Record<string, SettingsTab>> = {
  folders: "sources",
};

/** An auto-playlist reference (Favourites, Recently Added, genre, decade, BPM,
 * Missing Metadata, or the genre-less "No Genre" group), for the auto-playlist
 * detail view. */
export interface AutoPlaylistRef {
  kind:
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
  /** Kind-specific selector: curated tag name (genre / artist_tag), decade,
   * bpm spec suffix (e.g. "60-90" or "150-"), canonical language code, or
   * uppercase ISO 3166-1 alpha-2 country code. */
  selector?: string;
  /** For materialized kinds: the backing (dynamic_enabled) playlist row id. */
  playlistId?: number;
  /** For materialized kinds: when this playlist's songs were last (re)generated. */
  updated?: number;
}

/** Where the Files view is: a folder of a source, as folder names from its root. */
interface FilesLocation {
  source: FileSource;
  path: string[];
  /** The entry selected on arriving at `path`, by listed name (View in Files,
   * #1883). Dropped by any move to another folder; later clicks don't update it. */
  selectedName?: string;
  /** On a device: its Files or Sync tab (#839). Sync when absent. */
  deviceTab?: DeviceTab;
}

export type DeviceTab = "files" | "sync";
export const DEFAULT_DEVICE_TAB: DeviceTab = "sync";

export type SidebarSection = "library" | "playlists" | "files" | "radio";

const SIDEBAR_SECTIONS: readonly SidebarSection[] = ["library", "playlists", "files", "radio"];
const COLLAPSED_SECTIONS_KEY = "navigation_collapsedSections";

/** A snapshot of "where the user is" for Back/Forward navigation history. */
interface NavigationView {
  activeTab: ActiveTab;
  activeSubTab: ActiveSubTab;
  playlistsSubTab: PlaylistsSubTab;
  selectedArtistName: string | null;
  selectedAlbumName: string | null;
  selectedAlbumKey: string | null;
  selectedPlaylistId: number | null;
  selectedAutoPlaylist: AutoPlaylistRef | null;
  selectedMixKey: string | null;
  filesLocation: FilesLocation | null;
}

/** A history entry: a view, plus the text filtering it when it was left. */
interface HistoryEntry {
  view: NavigationView;
  search: string;
  filesFilter: string;
}

/** Names the folder a Files location shows, whichever entry or device tab is up. */
function folderKey(location: FilesLocation | null): string {
  if (!location) return "";
  const { source, path } = location;
  const storage = source.kind === "device" ? (source.storage ?? "") : "";
  return JSON.stringify([source.kind, source.id, storage, path]);
}

const MAX_HISTORY = 50;

export class NavigationStore {
  private _activeTab = $state<ActiveTab>(DEFAULT_ACTIVE_TAB);
  private _activeSubTab = $state<ActiveSubTab>(DEFAULT_ACTIVE_SUB_TAB);
  private _playlistsSubTab = $state<PlaylistsSubTab>(DEFAULT_PLAYLISTS_SUB_TAB);

  private readCollapsedSections(): Set<SidebarSection> {
    const parsed = appSettingsStore.getJson<unknown>(COLLAPSED_SECTIONS_KEY, []);
    if (!Array.isArray(parsed)) return new Set();
    return new Set(
      parsed.filter(
        (item): item is SidebarSection =>
          typeof item === "string" && (SIDEBAR_SECTIONS as readonly string[]).includes(item),
      ),
    );
  }

  /** Whether an expandable sidebar section is currently expanded (all sections default to true). */
  isSectionExpanded(section: SidebarSection): boolean {
    return !this.readCollapsedSections().has(section);
  }

  /** Toggles an expandable sidebar section and persists the state across sessions. */
  toggleSection(section: SidebarSection): void {
    const next = this.readCollapsedSections();
    if (next.has(section)) {
      next.delete(section);
    } else {
      next.add(section);
    }
    const collapsed = SIDEBAR_SECTIONS.filter((s) => next.has(s));
    appSettingsStore.setJson(COLLAPSED_SECTIONS_KEY, collapsed);
  }

  get activeTab() {
    return this._activeTab;
  }
  set activeTab(val) {
    this._activeTab = val;
    if (typeof window !== "undefined") {
      localStorage.setItem("navigation_activeTab", val);
    }
    this.scheduleRecordHistory();
  }

  get activeSubTab() {
    return this._activeSubTab;
  }
  set activeSubTab(val) {
    this._activeSubTab = val;
    if (typeof window !== "undefined") {
      localStorage.setItem("navigation_activeSubTab", val);
    }
    this.scheduleRecordHistory();
  }

  get playlistsSubTab() {
    return this._playlistsSubTab;
  }
  set playlistsSubTab(val) {
    this._playlistsSubTab = val;
    if (typeof window !== "undefined") {
      localStorage.setItem("navigation_playlistsSubTab", val);
    }
    this.scheduleRecordHistory();
  }

  // Default matches the first tab in SettingsView.svelte.
  private _settingsSubTab = $state<SettingsTab>(DEFAULT_SETTINGS_TAB);
  get settingsSubTab() {
    return this._settingsSubTab;
  }
  set settingsSubTab(val: SettingsTab) {
    this._settingsSubTab = val;
    if (typeof window !== "undefined") {
      localStorage.setItem("navigation_settingsSubTab", val);
    }
  }

  /**
   * Applies the Settings tab saved by the previous session. Called once at startup,
   * before any navigation can happen, so a later `openSettings(tab)` is always an
   * explicit request that nothing overrides. Unknown values are ignored unless the
   * current value is itself invalid, in which case it resets to the default; "folders"
   * is the legacy name of "sources".
   */
  restoreSettingsSubTab(saved: string | undefined) {
    const mapped = saved ? mapLegacyTab(saved, LEGACY_SETTINGS_TABS) : undefined;
    if (isOneOf(mapped, SETTINGS_TABS)) {
      this.settingsSubTab = mapped;
    } else if (!isOneOf(this._settingsSubTab, SETTINGS_TABS)) {
      this.settingsSubTab = DEFAULT_SETTINGS_TAB;
    }
  }

  /**
   * Applies saved navigation tabs from backend `app_settings` at startup.
   * Unknown or removed `active_tab` falls back to `"home"`, `active_sub_tab`
   * falls back to `"songs"`, and `active_settings_tab` keeps the current valid
   * tab (or resets to `"about"` if the current tab is invalid).
   * Returns `migratedSettingsTab` when a legacy setting name was rewritten so
   * the caller can persist it back to the backend.
   */
  restoreFromSettings(settings: Record<string, string>): {
    migratedSettingsTab: SettingsTab | null;
  } {
    let migratedSettingsTab: SettingsTab | null = null;

    if (settings.active_tab) {
      if (settings.active_tab === "equalizer") {
        this.activeTab = "settings";
        this.settingsSubTab = "equalizer";
        migratedSettingsTab = "equalizer";
      } else {
        this.activeTab = normalizeTab(settings.active_tab, ACTIVE_TABS, MISSING_TAB_FALLBACK);
      }
    }

    if (migratedSettingsTab === null) {
      const savedSettingsTab = settings.active_settings_tab;
      if (savedSettingsTab && Object.hasOwn(LEGACY_SETTINGS_TABS, savedSettingsTab)) {
        migratedSettingsTab = LEGACY_SETTINGS_TABS[savedSettingsTab];
      }
      this.restoreSettingsSubTab(savedSettingsTab);
    }

    if (settings.active_sub_tab) {
      this.activeSubTab = normalizeTab(
        settings.active_sub_tab,
        ACTIVE_SUB_TABS,
        DEFAULT_ACTIVE_SUB_TAB,
      );
    }

    return { migratedSettingsTab };
  }

  private _settingsTarget = $state<SettingsTarget | null>(null);

  /** Returns `true` and clears the pending deep-link target when it matches `target`. */
  consumeSettingsTarget(target: SettingsTarget): boolean {
    if (this._settingsTarget !== target) return false;
    this._settingsTarget = null;
    return true;
  }

  openSettings(tab: SettingsTab = "general", target?: SettingsTarget) {
    this._settingsTarget = target ?? null;
    this.settingsSubTab = tab;
    this.activeTab = "settings";
  }

  private _selectedArtistName = $state<string | null>(null);
  private _selectedAlbumName = $state<string | null>(null);
  private _selectedAlbumKey = $state<string | null>(null);
  /** Song IDs of the currently open album (not persisted, not part of history).
   * Used by `reconcile()` to follow the same tracks when a metadata edit changes
   * the album's title, artist, or compilation key. */
  private _selectedAlbumSongIds: number[] = [];

  /** Records the song IDs loaded for the currently open album so `reconcile()`
   * can keep the view open if a rescan changes the album's key or title. */
  setSelectedAlbumSongIds(songIds: number[]) {
    this._selectedAlbumSongIds = [...songIds];
  }
  private _selectedPlaylistId = $state<number | null>(null);
  private _selectedAutoPlaylist = $state<AutoPlaylistRef | null>(null);
  private _selectedMixKey = $state<string | null>(null);

  /** Selected mix key ("on_repeat", "rewind", "daily:1"..) for MixDetailView (rendered inside HomeView). */
  get selectedMixKey() {
    return this._selectedMixKey;
  }
  set selectedMixKey(val) {
    this._selectedMixKey = val;
    if (typeof window !== "undefined") {
      if (val !== null) localStorage.setItem("navigation_selectedMixKey", val);
      else localStorage.removeItem("navigation_selectedMixKey");
    }
    this.scheduleRecordHistory();
  }

  /** Selected real playlist for the Playlist Detail view (rendered inside PlaylistsCollectionView). */
  get selectedPlaylistId() {
    return this._selectedPlaylistId;
  }
  set selectedPlaylistId(val) {
    this._selectedPlaylistId = val;
    if (typeof window !== "undefined") {
      if (val !== null) localStorage.setItem("navigation_selectedPlaylistId", String(val));
      else localStorage.removeItem("navigation_selectedPlaylistId");
    }
    if (val !== null && playlistsStore.activePlaylistId !== val) {
      playlistsStore.selectPlaylist(val);
    }
    this.scheduleRecordHistory();
  }

  /** Selected auto-playlist for the read-only Auto-Playlist Detail view. */
  get selectedAutoPlaylist() {
    return this._selectedAutoPlaylist;
  }
  set selectedAutoPlaylist(val) {
    this._selectedAutoPlaylist = val;
    if (typeof window !== "undefined") {
      if (val) localStorage.setItem("navigation_selectedAutoPlaylist", JSON.stringify(val));
      else localStorage.removeItem("navigation_selectedAutoPlaylist");
    }
    this.scheduleRecordHistory();
  }

  /** Selected artist for the Artist Detail view (rendered inside CollectionView). */
  get selectedArtistName() {
    return this._selectedArtistName;
  }
  set selectedArtistName(val) {
    this._selectedArtistName = val;
    if (typeof window !== "undefined") {
      // "" is the Unknown artist, a real page to come back to.
      if (val !== null) localStorage.setItem("navigation_selectedArtistName", val);
      else localStorage.removeItem("navigation_selectedArtistName");
    }
    this.scheduleRecordHistory();
  }

  /** Selected album for the Album Detail view (rendered inside CollectionView). */
  get selectedAlbumName() {
    return this._selectedAlbumName;
  }
  set selectedAlbumName(val) {
    if (val !== this._selectedAlbumName) {
      this._selectedAlbumSongIds = [];
    }
    this._selectedAlbumName = val;
    if (val === null) {
      this._selectedAlbumKey = null;
      if (typeof window !== "undefined") {
        localStorage.removeItem("navigation_selectedAlbumKey");
      }
    }
    if (typeof window !== "undefined") {
      if (val) localStorage.setItem("navigation_selectedAlbumName", val);
      else localStorage.removeItem("navigation_selectedAlbumName");
    }
    this.scheduleRecordHistory();
  }

  /** Selected album's composite key (effective_artist\u{1f}folded_album) (#1932). */
  get selectedAlbumKey() {
    return this._selectedAlbumKey;
  }
  set selectedAlbumKey(val) {
    if (val !== this._selectedAlbumKey) {
      this._selectedAlbumSongIds = [];
    }
    this._selectedAlbumKey = val;
    if (typeof window !== "undefined") {
      if (val) localStorage.setItem("navigation_selectedAlbumKey", val);
      else localStorage.removeItem("navigation_selectedAlbumKey");
    }
    this.scheduleRecordHistory();
  }

  /** Updates the selected album's name and composite key together so they
   * cannot drift out of sync. When `replaceHistory` is true, updates the
   * current history entry in place instead of pushing a new one and keeps
   * `_selectedAlbumSongIds` intact for the renamed release. */
  private setSelectedAlbum(
    name: string | null,
    key: string | null,
    { replaceHistory = false } = {},
  ) {
    this._selectedAlbumName = name;
    this._selectedAlbumKey = name === null ? null : key;
    if (!replaceHistory) {
      this._selectedAlbumSongIds = [];
    }
    if (typeof window !== "undefined") {
      if (name) localStorage.setItem("navigation_selectedAlbumName", name);
      else localStorage.removeItem("navigation_selectedAlbumName");
      if (name && key) localStorage.setItem("navigation_selectedAlbumKey", key);
      else localStorage.removeItem("navigation_selectedAlbumKey");
    }
    if (replaceHistory) {
      const current = this.history[this.historyIndex];
      if (current) {
        current.view = {
          ...current.view,
          selectedAlbumName: this._selectedAlbumName,
          selectedAlbumKey: this._selectedAlbumKey,
        };
      }
    } else {
      this.scheduleRecordHistory();
    }
  }

  /** Retargets the open album view after its title, artist, or compilation flag
   * changed, keeping the tracked song IDs and replacing the current history
   * entry so Back doesn't keep a dead pre-rename entry. */
  retargetAlbum(name: string, key: string | null) {
    this.setSelectedAlbum(name, key, { replaceHistory: true });
  }

  private _filesLocation = $state<FilesLocation | null>(null);

  /** The folder the Files view shows; null is the Files overview. */
  get filesLocation() {
    return this._filesLocation;
  }
  set filesLocation(val) {
    const folderChanged = folderKey(val) !== folderKey(this._filesLocation);
    // Records the departing folder's filter, so this comes before clearing it.
    this.scheduleRecordHistory();
    this._filesLocation = val;
    if (folderChanged) this.filesFilter = "";
    if (typeof window !== "undefined") {
      if (val) localStorage.setItem("navigation_filesLocation", JSON.stringify(val));
      else localStorage.removeItem("navigation_filesLocation");
    }
  }

  /** Instant filter text for the folder open in the Files view (#1886). Lives
   * here, not in `filesStore`, so history can keep it per view. */
  filesFilter = $state("");

  /** Opens the Files view at a folder of `source`, or the overview without one. */
  viewFiles(source?: FileSource, path: string[] = []) {
    this.activeTab = "files";
    this.filesLocation = source ? { source, path } : null;
  }

  /**
   * Opens the Files view at a song's or album's place (from `locate_song_in_files`
   * / `locate_album_in_files`), with its file selected and marked as just arrived
   * at. When the target moved and this is only the nearest folder still there,
   * says so in a toast.
   */
  openInFiles(target: FileNavigationTarget) {
    const { source, path, selectedName, exact } = target;
    this.activeTab = "files";
    this.filesLocation = selectedName ? { source, path, selectedName } : { source, path };
    this.pendingFilesArrival = selectedName;
    if (!exact) toastStore.show(i18n.t("files.movedShowingNearest"), "info");
  }

  /** Opens a device's view at `tab`, keeping the storage and folder it was last at. */
  viewDevice(id: string, tab: DeviceTab = DEFAULT_DEVICE_TAB) {
    const here = this._filesLocation;
    const same = here?.source.kind === "device" && here.source.id === id;
    this.activeTab = "files";
    this.filesLocation = same
      ? { ...here, deviceTab: tab }
      : { source: { kind: "device", id }, path: [], deviceTab: tab };
  }

  // Back/Forward navigation history. Snapshots are coalesced via a microtask
  // so that a single user action touching several fields in sequence (e.g.
  // viewArtist() setting activeTab/activeSubTab/selectedArtistName) records
  // one history entry instead of one per field write.
  private history = $state<HistoryEntry[]>([]);
  private _supportTarget = $state<"addons" | null>(null);

  /** Returns `true` and clears the pending deep-link target when it matches `target`. */
  consumeSupportTarget(target: "addons"): boolean {
    if (this._supportTarget !== target) return false;
    this._supportTarget = null;
    return true;
  }

  /** Opens Supporting Luminous, at its add-ons when `target` says so. */
  openSupport(target?: "addons") {
    this._supportTarget = target ?? null;
    this.activeTab = "support";
  }

  private historyIndex = $state(-1);
  private isNavigatingHistory = false;
  private historyRecordScheduled = false;

  /** Whether Library/Organize/Stats/Lyrics have anything to show: they stay
   * hidden until the library has songs (and while stats are still loading,
   * so they don't flicker out on startup). Read by the sidebar and by the
   * layout's guard that bounces a stranded tab back to Home. */
  get libraryTabsAvailable(): boolean {
    return !collectionStore.statsLoaded || collectionStore.stats.total_songs > 0;
  }

  /** Whether the sidebar's Playlists section has anything to show: library
   * songs, or a custom playlist. Station lists don't count — they live on
   * My Radio. Playlists not loaded yet (no Queue row) count as available, so
   * a restored Playlists tab isn't bounced before they arrive. */
  get playlistsTabAvailable(): boolean {
    return (
      this.libraryTabsAvailable ||
      playlistsStore.playlists.length === 0 ||
      playlistsStore.customPlaylists.length > 0
    );
  }

  /** Whether the active tab has nothing to show and no sidebar entry to
   * reach it, so the layout bounces it back to Home. A station list open on
   * the Playlists tab (from My Radio) is never stranded: a radio-only user
   * with no library or playlists of their own still opens it (#2279, #2479). */
  get activeTabStranded(): boolean {
    switch (this.activeTab) {
      case "collection":
      case "lyrics":
        return !this.libraryTabsAvailable;
      case "playlists": {
        const open = playlistsStore.playlists.find((p) => p.id === this.selectedPlaylistId);
        return !this.playlistsTabAvailable && !(open && isStationList(open));
      }
      default:
        return false;
    }
  }

  get canGoBack(): boolean {
    return this.historyIndex > 0;
  }
  get canGoForward(): boolean {
    return this.historyIndex < this.history.length - 1;
  }

  private snapshotView(): NavigationView {
    return {
      activeTab: this._activeTab,
      activeSubTab: this._activeSubTab,
      playlistsSubTab: this._playlistsSubTab,
      selectedArtistName: this._selectedArtistName,
      selectedAlbumName: this._selectedAlbumName,
      selectedAlbumKey: this._selectedAlbumKey,
      selectedPlaylistId: this._selectedPlaylistId,
      selectedAutoPlaylist: this._selectedAutoPlaylist,
      selectedMixKey: this._selectedMixKey,
      filesLocation: this._filesLocation,
    };
  }

  /** Notes the text filtering the view being left on its history entry. */
  private stampCurrentEntry() {
    const current = this.history[this.historyIndex];
    if (!current) return;
    current.search = collectionStore.searchQuery;
    current.filesFilter = this.filesFilter;
  }

  /** Called on every navigation. The first call of a batch stamps the departing
   * entry, so it must come before anything clears the search or filter. */
  private scheduleRecordHistory() {
    if (this.isNavigatingHistory || this.historyRecordScheduled) return;
    this.stampCurrentEntry();
    this.historyRecordScheduled = true;
    queueMicrotask(() => {
      this.historyRecordScheduled = false;
      this.recordHistory();
    });
  }

  /** Clears the search for a move to another view, which starts unfiltered;
   * Back brings it back. */
  leaveSearch() {
    this.scheduleRecordHistory();
    collectionStore.searchQuery = "";
    collectionStore.searchResults = [];
  }

  // The constructor passes `search` because it can't read `collectionStore`:
  // that module imports this one, and may not have finished loading.
  private recordHistory(search = collectionStore.searchQuery) {
    const view = this.snapshotView();
    const current = this.history[this.historyIndex];
    // Typing alone adds no entry: only a different view does.
    if (current && JSON.stringify(current.view) === JSON.stringify(view)) return;

    const truncated = this.history.slice(0, this.historyIndex + 1);
    truncated.push({ view, search, filesFilter: this.filesFilter });
    if (truncated.length > MAX_HISTORY) truncated.shift();
    this.history = truncated;
    this.historyIndex = truncated.length - 1;
  }

  private applyHistoryEntry({ view, search, filesFilter }: HistoryEntry) {
    this.isNavigatingHistory = true;
    // Before the view changes, so it renders already filtered.
    if (search !== collectionStore.searchQuery) void collectionStore.restoreSearch(search);
    this.activeTab = view.activeTab;
    this.activeSubTab = view.activeSubTab;
    this.playlistsSubTab = view.playlistsSubTab;
    this.selectedArtistName = view.selectedArtistName;
    this.selectedAlbumKey = view.selectedAlbumKey ?? null;
    this.selectedAlbumName = view.selectedAlbumName;
    this.selectedPlaylistId = view.selectedPlaylistId;
    this.selectedAutoPlaylist = view.selectedAutoPlaylist;
    this.selectedMixKey = view.selectedMixKey ?? null;
    this.filesLocation = view.filesLocation;
    this.filesFilter = filesFilter;
    if (view.selectedPlaylistId !== null) {
      playlistsStore.selectPlaylist(view.selectedPlaylistId);
    }
    this.isNavigatingHistory = false;
  }

  goBack() {
    if (!this.canGoBack) return;
    this.stampCurrentEntry();
    this.historyIndex--;
    this.applyHistoryEntry(this.history[this.historyIndex]);
  }

  goForward() {
    if (!this.canGoForward) return;
    this.stampCurrentEntry();
    this.historyIndex++;
    this.applyHistoryEntry(this.history[this.historyIndex]);
  }

  constructor() {
    if (typeof window !== "undefined") {
      const savedTab = readPersistedTab("navigation_activeTab", ACTIVE_TABS, MISSING_TAB_FALLBACK);
      if (savedTab !== null) this._activeTab = savedTab;

      const savedSubTab = readPersistedTab(
        "navigation_activeSubTab",
        ACTIVE_SUB_TABS,
        DEFAULT_ACTIVE_SUB_TAB,
      );
      if (savedSubTab !== null) this._activeSubTab = savedSubTab;

      const savedPlaylistsSubTab = readPersistedTab(
        "navigation_playlistsSubTab",
        PLAYLISTS_SUB_TABS,
        DEFAULT_PLAYLISTS_SUB_TAB,
      );
      if (savedPlaylistsSubTab !== null) this._playlistsSubTab = savedPlaylistsSubTab;

      const savedSettingsSubTab = readPersistedTab(
        "navigation_settingsSubTab",
        SETTINGS_TABS,
        DEFAULT_SETTINGS_TAB,
        LEGACY_SETTINGS_TABS,
      );
      if (savedSettingsSubTab !== null) this._settingsSubTab = savedSettingsSubTab;

      // Restore the last-viewed Album/Artist detail view (mutually
      // exclusive — CollectionView prefers the album when both are set).
      const savedAlbum = localStorage.getItem("navigation_selectedAlbumName");
      if (savedAlbum) this._selectedAlbumName = savedAlbum;

      const savedAlbumKey = localStorage.getItem("navigation_selectedAlbumKey");
      if (savedAlbumKey) this._selectedAlbumKey = savedAlbumKey;

      const savedArtist = localStorage.getItem("navigation_selectedArtistName");
      if (savedArtist !== null) this._selectedArtistName = savedArtist;

      // Restore the last-viewed Playlist/Auto-Playlist detail view (mutually
      // exclusive — PlaylistsCollectionView prefers the real playlist when both are set).
      const savedPlaylistId = localStorage.getItem("navigation_selectedPlaylistId");
      if (savedPlaylistId) this._selectedPlaylistId = parseInt(savedPlaylistId, 10);

      const savedMixKey = localStorage.getItem("navigation_selectedMixKey");
      if (savedMixKey) this._selectedMixKey = savedMixKey;

      const savedAutoPlaylist = localStorage.getItem("navigation_selectedAutoPlaylist");
      if (savedAutoPlaylist) {
        try {
          const parsed = JSON.parse(savedAutoPlaylist) as AutoPlaylistRef & {
            genre?: string;
            artistTag?: string;
            decade?: string;
            bpm?: string;
            language?: string;
            country?: string;
          };
          const selector =
            parsed.selector ??
            parsed.genre ??
            parsed.artistTag ??
            parsed.decade ??
            parsed.bpm ??
            parsed.language ??
            parsed.country;
          this._selectedAutoPlaylist = {
            kind: parsed.kind,
            ...(selector !== undefined ? { selector } : {}),
            ...(parsed.playlistId !== undefined ? { playlistId: parsed.playlistId } : {}),
            ...(parsed.updated !== undefined ? { updated: parsed.updated } : {}),
          };
        } catch (e) {
          console.error("Failed to parse saved selectedAutoPlaylist:", e);
        }
      }

      const savedFilesLocation = localStorage.getItem("navigation_filesLocation");
      if (savedFilesLocation) {
        try {
          this._filesLocation = JSON.parse(savedFilesLocation) as FilesLocation;
        } catch (e) {
          console.error("Failed to parse saved filesLocation:", e);
        }
      }
    }

    // Seed history with the restored (or default) view so Back/Forward
    // have a starting point instead of an empty stack on boot.
    this.recordHistory("");
  }

  /** Finds the album that the currently open album's tracked songs now belong
   * to after a metadata edit changed the album key. Returns `"pending"` while
   * chunked library hydration is still loading songs so a large library doesn't
   * prematurely clear an open album whose tracks haven't arrived yet. */
  private resolveRetargetedAlbum(): { album: string; album_key: string | null } | "pending" | null {
    if (this._selectedAlbumSongIds.length === 0) return null;
    const idSet = new Set(this._selectedAlbumSongIds);
    const matchingSongs = collectionStore.songs.filter((s) => idSet.has(s.id));
    if (matchingSongs.length === 0) {
      if (collectionStore.songs.length < collectionStore.stats.total_songs) {
        return "pending";
      }
      return null;
    }

    const counts = new Map<string, number>();
    for (const song of matchingSongs) {
      const key = computeAlbumKey(song.album, song.album_artist || song.artist, song.compilation);
      if (!key) continue;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }

    let winningKey: string | null = null;
    let winningCount = 0;
    for (const [key, count] of counts) {
      if (count > winningCount) {
        winningKey = key;
        winningCount = count;
      }
    }
    // Require a single key or a strict majority so a split album clears cleanly.
    if (!winningKey || winningCount * 2 <= matchingSongs.length) return null;

    const target =
      collectionStore.albums.find((a) => a.album_key === winningKey) ??
      collectionStore.albums.find((a) => sameAlbum(a.album, winningKey));
    return target?.album ? { album: target.album, album_key: target.album_key ?? null } : null;
  }

  /**
   * Reconciles restored or current navigation state against loaded collection
   * and playlist data, dropping stale targets (e.g. an album, artist, or playlist
   * restored from localStorage that does not exist in the current collection).
   * If an open album's key changed while its tracked songs remain in the
   * library, retargets to the refreshed album instead of returning to the grid.
   */
  reconcile() {
    if (collectionStore.statsLoaded && !collectionStore.isScanning) {
      if (this._selectedAlbumKey !== null || this._selectedAlbumName !== null) {
        const albumExists =
          this._selectedAlbumKey !== null
            ? collectionStore.albums.some((a) => a.album_key === this._selectedAlbumKey)
            : collectionStore.albums.some((a) => sameAlbum(a.album, this._selectedAlbumName));
        if (!albumExists) {
          const retargeted = this.resolveRetargetedAlbum();
          if (retargeted === "pending") {
            // Defer until the remaining song chunks arrive.
          } else if (retargeted) {
            this.retargetAlbum(retargeted.album, retargeted.album_key ?? null);
          } else {
            this.setSelectedAlbum(null, null);
          }
        }
      }
      if (this._selectedArtistName !== null) {
        const artistExists = collectionStore.artists.some(
          (a) => a.name?.toLowerCase() === this._selectedArtistName?.toLowerCase(),
        );
        if (!artistExists) {
          this.selectedArtistName = null;
        }
      }
    }
    if (playlistsStore.playlists.length > 0 && this._selectedPlaylistId !== null) {
      const playlistExists = playlistsStore.playlists.some(
        (p) => p.id === this._selectedPlaylistId,
      );
      if (!playlistExists) {
        this.selectedPlaylistId = null;
      }
    }
  }

  /** Opens a genre/tag's auto-playlist detail view (#548) — every Genres-tab
   * card/chip click and every "browse this genre" entry point elsewhere in
   * the app (e.g. a GenreChips chip on a song row) route through here.
   * Resolves the curated tag's materialized playlist row if one exists
   * (`dynamic_spec === "tag:"+tag`); a tag below the auto-playlist song
   * threshold has none yet, so `playlistId` stays undefined and
   * AutoPlaylistDetailView falls back to a direct curated-hierarchy query. */
  private viewKeyedAutoPlaylist(
    kind: "genre" | "artist_tag" | "language",
    specPrefix: string,
    selector: string,
  ) {
    this.leaveSearch();
    this.selectedArtistName = null;
    this.selectedAlbumName = null;
    const expectedSpec = `${specPrefix}${selector}`;
    const playlist = playlistsStore.playlists.find(
      (p) => isSystemAutoPlaylist(p) && p.dynamic_spec === expectedSpec,
    );
    this.viewAutoPlaylist({
      kind,
      selector,
      playlistId: playlist?.id,
      updated: playlist?.updated,
    });
  }

  /** Opens a Mix detail view inside Home (#2295, #2296). */
  viewMix(mixKey: string) {
    this.leaveSearch();
    this.activeTab = "home";
    this.selectedMixKey = mixKey;
  }

  /** Opens a genre tag's auto-playlist detail view. */
  viewGenreTag(tag: string) {
    this.viewKeyedAutoPlaylist("genre", "tag:", tag);
  }

  /** Opens an artist tag's auto-playlist detail view (#962/#956 follow-up). */
  viewArtistTag(tag: string) {
    this.viewKeyedAutoPlaylist("artist_tag", "artisttag:", tag);
  }

  /** Opens a language's auto-playlist detail view. */
  viewLanguage(code: string) {
    this.viewKeyedAutoPlaylist("language", "language:", code);
  }

  /** Searches the whole library for `query` and shows the matching songs,
   * as the top search bar's "search the library" does. */
  searchLibrary(query: string) {
    const q = query.trim();
    if (q) this.showResults("songs", q);
  }

  /** Shows the Artists grid filtered to `query`, e.g. from an artist's tag chip. */
  viewArtistsMatching(query: string) {
    this.showResults("artists", query);
  }

  /** Closes any album or artist page, which would otherwise cover the grid, and
   * searches. */
  private showResults(subTab: "songs" | "artists", query: string) {
    // Records the departing view before its query is replaced.
    this.scheduleRecordHistory();
    this.selectedArtistName = null;
    this.selectedAlbumName = null;
    this.activeTab = "collection";
    this.activeSubTab = subTab;
    void collectionStore.search(query);
  }

  viewArtist(name: string) {
    this.leaveSearch();
    this.selectedAlbumName = null;
    this.activeTab = "collection";
    this.activeSubTab = "artists";
    this.selectedArtistName = name;
  }

  /**
   * Opens the Radio Discover view filtered to the playing station's country.
   * Falls back to `fallbackCountry` (typically `song.artist`) if the station
   * cannot be resolved from the directory.
   */
  viewRadioCountry(stationuuid: string, fallbackCountry?: string | null) {
    this.leaveSearch();
    void radioStore.openDiscoverForStationCountry(stationuuid, fallbackCountry);
    this.activeTab = "radio";
  }

  /** Opens an album's detail view. Pass `focusSongId` (e.g. a song picked
   * from search) to have AlbumDetailView select that track and scroll it into
   * view once the album's tracks load (#1280). Pass `targetAlbumKey` to target an
   * exact release when multiple albums share a title (#1932). */
  viewAlbum(name: string, focusSongId?: number, targetAlbumKey?: string) {
    this.leaveSearch();
    this.selectedArtistName = null;
    this.activeTab = "collection";
    this.activeSubTab = "albums";

    let resolvedKey = targetAlbumKey;
    if (!resolvedKey && focusSongId !== undefined) {
      const song = collectionStore.songs.find((s) => s.id === focusSongId);
      if (song) {
        resolvedKey = computeAlbumKey(
          song.album,
          song.album_artist || song.artist,
          song.compilation,
        );
      }
    }

    const match = resolvedKey
      ? collectionStore.albums.find((a) => a.album_key === resolvedKey)
      : collectionStore.albums.find((a) => sameAlbum(a.album, name));

    // A track's own tag may spell the title differently from the album grid
    // (#1752); open the grid's spelling so the header matches the card.
    this.setSelectedAlbum(match?.album ?? name, resolvedKey ?? match?.album_key ?? null);
    this.pendingFocusSongId = focusSongId ?? null;
  }

  viewPlaylist(id: number) {
    this.leaveSearch();
    this.activeTab = "playlists";
    this.playlistsSubTab = "custom";
    this.selectedAutoPlaylist = null;
    this.selectedPlaylistId = id;
    playlistsStore.selectPlaylist(id);
  }

  /** Opens Radio on My Radio, where saved stations and station lists live. */
  viewMyStations() {
    this.leaveSearch();
    radioStore.subView = "my_stations";
    this.activeTab = "radio";
  }

  /** Deletes a playlist and, if it was selected, leaves it. A station list open
   * on the Playlists tab came from My Radio, so it returns there (#2983). */
  async deletePlaylist(playlist: Playlist) {
    // Read before deleting: the list reloads mid-delete, which can clear the
    // selection or bounce a radio-only user off the Playlists tab.
    const wasSelected = this.selectedPlaylistId === playlist.id;
    const wasOpenStationList =
      wasSelected && this.activeTab === "playlists" && isStationList(playlist);
    await playlistsStore.deletePlaylist(playlist.id);
    if (wasSelected) this.selectedPlaylistId = null;
    if (wasOpenStationList) this.viewMyStations();
  }

  viewAutoPlaylist(ref: AutoPlaylistRef) {
    this.leaveSearch();
    this.activeTab = "playlists";
    this.playlistsSubTab = "auto";
    this.selectedPlaylistId = null;
    this.selectedAutoPlaylist = ref;
  }

  /** One-shot signal (not persisted) telling the playlist detail view to scroll
   * the currently playing song into view once it renders — set when the
   * playbar's Queue button navigates there, so the user lands on their place
   * in the queue instead of the top. Consumed and cleared by the view. */
  pendingScrollToCurrentSong = $state(false);

  requestScrollToCurrentSong() {
    this.pendingScrollToCurrentSong = true;
  }

  /** One-shot signal (not persisted, not part of Back/Forward history) naming
   * the song AlbumDetailView should select and scroll to once it has loaded
   * `selectedAlbumName`'s tracks. Set by `viewAlbum`; consumed and cleared by
   * the view whether or not the song is on that album. */
  pendingFocusSongId = $state<number | null>(null);

  /** One-shot signal (not persisted, not part of Back/Forward history) naming
   * the Files entry `openInFiles` just arrived at, so the browser can mark it.
   * Consumed and cleared by FileBrowser; history and restart re-select the
   * entry through `filesLocation.selectedName` without marking it again. */
  pendingFilesArrival = $state<string | null>(null);
}

export const navigationStore = new NavigationStore();
