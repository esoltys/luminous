import { invoke } from "@tauri-apps/api/core";
import { announceCoverRepair } from "$lib/utils/coverRepairNotice";
import { open } from "@tauri-apps/plugin-dialog";
import { getVersion } from "@tauri-apps/api/app";
import { stripEnclosingQuotes } from "../utils/filterParser";
import { createEventScope } from "../utils/eventScope";
import { artistMatchesQuery, parseArtistQuery } from "../utils/artistQuery";
import { collectUniqueValues } from "../utils/multiValue";
import { i18n } from "./i18n.svelte";
import { showError } from "../utils/actionError";
import { updateModalStore } from "./updateModal.svelte";
import { appSettingsStore } from "./appSettings.svelte";
import type {
  AlbumArtRetrievalResult,
  Song,
  MusicDirectory,
  LibraryStats,
  DbSchemaStatus,
  ScanProgress,
  ScanReason,
  ScanPhase,
  BatchProgress,
  AlbumItem,
  AlbumProfile,
  AlbumDetailsRetrievalResult,
  ArtistItem,
  ArtistProfile,
  ArtistDetailsRetrievalResult,
  ArtistImageRetrievalResult,
  ExtendedArtworkResponse,
  LibrarySnapshot,
  RecentSearchItem,
  QueuePopulationMode,
  WebDavServer,
  WebDavSyncProgressPayload,
  SubsonicServer,
  SubsonicSyncProgressPayload,
  TagBatchProgressPayload,
  ArtworkSweepProgressPayload,
  MassRemovalIncident,
  FolderSearchResult,
} from "../types";
import { isOneDrivePath, parseSubsonicPath } from "../utils/remoteSource";
import { onedriveMusicStore } from "./onedriveMusic.svelte";
import {
  applySongStats,
  type SongStatsPayload,
  applyAlbumStats,
  type AlbumStatsPayload,
} from "../utils/stats";
import { navigationStore } from "./navigation.svelte";
import { playlistsStore } from "./playlists.svelte";
import { tagsStore } from "./tags.svelte";
import { toastStore } from "./toast.svelte";
import { resolveDisplayPath } from "./displayPath.svelte";
import { tasksStore } from "./tasks.svelte";
import { prefs } from "./prefs.svelte";
import {
  MAX_RECENT_SEARCHES,
  MAX_SEARCH_SUGGESTIONS_PER_CATEGORY,
  TOAST_DURATION_MS,
} from "../constants";
import { ALBUM_KEY_SEPARATOR, albumKey, sameAlbum } from "$lib/utils/albumKey";
import { firstRunSkipped } from "$lib/utils/firstRunSkipped";
import { matchWebDavPath } from "../webdavDisplay";

const libraryToasts = toastStore.channel("library");

const SONGS_ADDED = { summaryKey: "settings.importFinishedToast" };

/** Watcher batches arrive seconds apart while a tagger saves file by file; let them settle. */
const WATCHER_SONGS_UPDATED = {
  summaryKey: "settings.batchProcessingDoneToast",
  durationMs: TOAST_DURATION_MS,
  settleMs: 2000,
};

export interface VisibleColumns {
  // Core columns (on by default)
  track: boolean;
  title: boolean;
  artist: boolean;
  album: boolean;
  // Optional metatag columns
  album_artist: boolean;
  artist_tag: boolean;
  bitdepth: boolean;
  bitrate: boolean;
  bpm: boolean;
  channels: boolean;
  composer: boolean;
  filesize: boolean;
  format: boolean;
  genre: boolean;
  grouping: boolean;
  initial_key: boolean;
  musicbrainz_id: boolean;
  path: boolean;
  samplerate: boolean;
  year: boolean;
  originalyear: boolean;
  // Luminous-derived columns
  actions: boolean;
  added: boolean;
  duration: boolean;
  lastplayed: boolean;
  library: boolean;
  playcount: boolean;
  rating: boolean;
  skipcount: boolean;
}

/**
 * Saved pixel widths for song-table columns, keyed by `VisibleColumns` property name.
 * Only columns that have been explicitly resized have an entry; others fall back to
 * their compile-time defaults.  A single shared map is used for all four table views
 * (Collection, AlbumDetail, Playlist, AutoPlaylist).
 */
type ColumnWidths = Partial<Record<keyof VisibleColumns, number>>;

/** Fallback for a failed extended-artwork fetch (#98/#759) — an empty result
 * rather than throwing, so callers (cover-stack badge, artist visuals) can
 * treat "scan failed" the same as "nothing found" without their own
 * try/catch. */
const EMPTY_EXTENDED_ARTWORK: ExtendedArtworkResponse = {
  count: 0,
  primary_uri: null,
  artist_portrait_uri: null,
  band_logo_uri: null,
  fanart_uri: null,
  items: [],
};

export function getDirectoryDisplayName(dir: MusicDirectory): string {
  if (dir.nickname && dir.nickname.trim().length > 0) {
    return dir.nickname.trim();
  }
  const cleanPath = dir.path.replace(/[\\/]+$/, "");
  const lastSegment = cleanPath.split(/[\\/]/).pop();
  return lastSegment && lastSegment.trim().length > 0 ? lastSegment.trim() : dir.path;
}

export function resolveScanLibraryName(
  payload: ScanProgress,
  directories: MusicDirectory[],
): string {
  if (payload.directory_name && payload.directory_name.trim().length > 0) {
    return payload.directory_name.trim();
  }
  if (payload.directory_id !== undefined) {
    const matched = directories.find((d) => d.id === payload.directory_id);
    if (matched) return getDirectoryDisplayName(matched);
  }
  if (payload.current_path) {
    const matched = directories.find((d) => {
      const normDir = d.path.replace(/\\/g, "/").toLowerCase();
      const normCur = payload.current_path!.replace(/\\/g, "/").toLowerCase();
      return normCur.startsWith(normDir);
    });
    if (matched) return getDirectoryDisplayName(matched);
    const parent = payload.current_path
      .replace(/[\\/][^\\/]+$/, "")
      .split(/[\\/]/)
      .pop();
    if (parent && parent.trim().length > 0) {
      return parent.trim();
    }
  }
  if (directories.length === 1) {
    return getDirectoryDisplayName(directories[0]);
  }
  return i18n.t("tasks.libraryScan", {}, "Library");
}

export function getScanPhaseLabel(phase: ScanPhase): string {
  switch (phase) {
    case "discovering":
      return i18n.t("tasks.scanPhaseDiscovering", {}, "discovering files");
    case "reading_tags":
      return i18n.t("tasks.scanPhaseReadingTags", {}, "reading tags");
    case "checking_missing":
      return i18n.t("tasks.scanPhaseCheckingMissing", {}, "checking missing tracks");
    case "resolving_artwork":
      return i18n.t("tasks.scanPhaseResolvingArtwork", {}, "resolving artwork");
    case "updating":
    default:
      return i18n.t("tasks.scanPhaseUpdating", {}, "updating library");
  }
}

/**
 * Task id of a batch tag save (the album/multi-song tag editor and the album
 * profile editor start it; this store's `tag-batch-progress` listener reports
 * its progress). The backend doesn't serialize batch writes, so both editors
 * refuse to start one while this task is active.
 */
export const ALBUM_TAG_SAVE_TASK_ID = "album-tag-save";

/** Whether `path` is `directory` or inside it, ignoring case and separator style. */
function isWithinDirectory(path: string, directory: string): boolean {
  const normalize = (p: string) => p.replace(/\\/g, "/").toLowerCase();
  const file = normalize(path);
  const root = normalize(directory);
  return file === root || file.startsWith(root.endsWith("/") ? root : root + "/");
}

class CollectionStore {
  directories = $state<MusicDirectory[]>([]);
  webdavServers = $state<WebDavServer[]>([]);
  subsonicServers = $state<SubsonicServer[]>([]);
  private events = createEventScope(import.meta.hot);
  stats = $state<LibraryStats>({
    total_songs: 0,
    total_artists: 0,
    total_albums: 0,
    total_duration_nanosec: 0,
    total_filesize_bytes: 0,
    album_art_bytes: 0,
    artist_art_bytes: 0,
    thumbnail_bytes: 0,
  });
  /** False until the first refreshStats() resolves — `stats.total_songs` starts at 0
   *  before that, so code gating on "library is empty" must wait for this to avoid
   *  treating "not loaded yet" as "confirmed empty" (e.g. flashing the sidebar/tab
   *  to an empty-library state on every launch before real stats arrive). */
  statsLoaded = $state<boolean>(false);
  /** False until the first library snapshot (songs, albums, artists) has been
   *  applied, or has failed. Until then empty `songs`/`albums`/`artists` mean
   *  "still loading", not "no library" — on a large library that first read
   *  can take a while, and LibraryWelcome shows a loading state meanwhile
   *  instead of offering to create a library (#1968). */
  libraryLoaded = $state<boolean>(false);
  /** Set once at startup. When `db_access` is `blocked`, the library looking
   *  empty isn't real emptiness — this build can't read data written by whatever
   *  newer build last touched the database. LibraryWelcome swaps its message
   *  based on this instead of the normal "add a folder" copy; `read_only` shows
   *  ReadOnlyLibraryBanner. */
  dbSchemaStatus = $state<DbSchemaStatus | null>(null);
  isScanning = $state<boolean>(false);
  scanProgress = $state<ScanProgress | null>(null);

  /** Quarantined mass-removal safeguard incidents (#1582) */
  activeMassRemovalIncident = $state<MassRemovalIncident | null>(null);
  pendingMassRemovals = $state<MassRemovalIncident[]>([]);

  // Cached collections
  songs = $state<Song[]>([]);
  albums = $state<AlbumItem[]>([]);
  artists = $state<ArtistItem[]>([]);
  artistProfiles = $state<Record<string, ArtistProfile>>({});
  albumProfiles = $state<Record<string, AlbumProfile>>({});
  /** On-demand extended-artwork cache (#98/#759), keyed by song id — unlike
   * `artistProfiles`, this is never bulk-loaded: scanning every song's album
   * folder eagerly would be far too expensive, so entries are fetched lazily
   * by `getExtendedArtworkForSong()` and kept here so the same song showing
   * up in multiple places (e.g. a cover-stack re-rendering) doesn't re-scan
   * the filesystem every time. */
  extendedArtworkBySong = $state<Record<number, ExtendedArtworkResponse>>({});
  /** Bumped when a fanart.tv album cover arrives (#1277), so covers showing
   * the "no art" placeholder re-resolve and pick up the fallback, and by
   * `rescanSongs` (#1755). It's also part of every `luminous-art://` cover URL
   * (`coverRequestUrl`), so a cover rewritten under the same name reloads. */
  coverArtVersion = $state(0);
  /** The disc-art toggle {@link extendedArtworkBySong} was scanned under —
   * fanart.tv disc art is in the scan only while it's on (#1277). */
  private extendedArtworkDiscPref: boolean | null = null;
  /** Same idea as {@link extendedArtworkBySong}, keyed by lowercased artist
   * name (matching `artistProfiles`' key convention) via
   * `getExtendedArtworkForArtist()`. */
  extendedArtworkByArtist = $state<Record<string, ExtendedArtworkResponse>>({});
  /** In-flight extended-artwork fetches, so concurrent callers for the same
   * key (e.g. `ArtistCard` and `TopNavigation` rendering the same artist at
   * once) share one backend call instead of each firing their own. */
  private extendedArtworkFetches = new Map<string, Promise<ExtendedArtworkResponse>>();
  private refreshLibraryPromise: Promise<void> | null = null;
  private queuedRefreshLibraryPromise: Promise<void> | null = null;
  private activeHydrationId = 0;
  searchResults = $state<Song[]>([]);
  folderSearchResults = $state<FolderSearchResult[]>([]);
  searchQuery = $state<string>("");
  searchLoading = $state<boolean>(false);

  get recentSearches(): RecentSearchItem[] {
    return appSettingsStore.getJson<RecentSearchItem[]>("luminous_recent_searches", []);
  }
  set recentSearches(value: RecentSearchItem[]) {
    appSettingsStore.setJson("luminous_recent_searches", value);
  }

  private static readonly DEFAULT_VISIBLE_COLUMNS: VisibleColumns = {
    // Core columns on by default
    track: true,
    title: true,
    artist: true,
    album: true,
    // Optional metatag columns
    album_artist: false,
    artist_tag: false,
    bitdepth: false,
    bitrate: false,
    bpm: false,
    channels: false,
    composer: false,
    filesize: false,
    format: true,
    genre: false,
    grouping: false,
    initial_key: false,
    musicbrainz_id: false,
    path: false,
    samplerate: false,
    year: true,
    originalyear: false,
    // Luminous-derived columns
    actions: true,
    added: false,
    duration: true,
    lastplayed: false,
    library: false,
    playcount: false,
    rating: true,
    skipcount: false,
  };

  visibleColumns = $state<VisibleColumns>({
    ...CollectionStore.DEFAULT_VISIBLE_COLUMNS,
    ...appSettingsStore.getJson<Partial<VisibleColumns>>("luminous_visible_columns", {}),
  });

  toggleColumn(column: keyof VisibleColumns) {
    this.visibleColumns[column] = !this.visibleColumns[column];
    appSettingsStore.setJson("luminous_visible_columns", this.visibleColumns);
  }

  columnWidths = $state<ColumnWidths>(
    appSettingsStore.getJson<ColumnWidths>("luminous_column_widths", {}),
  );

  setColumnWidth(column: keyof VisibleColumns, widthPx: number) {
    this.columnWidths[column] = widthPx;
    appSettingsStore.setJson("luminous_column_widths", this.columnWidths);
  }

  resetColumnWidth(column: keyof VisibleColumns) {
    delete this.columnWidths[column];
    appSettingsStore.setJson("luminous_column_widths", this.columnWidths);
  }

  isSmartBuilderOpen = $state<boolean>(false);
  smartBuilderRules = $state<Array<{ field: string; op: string; value: string }>>([]);
  smartBuilderEditing = $state<{
    id: number;
    name: string;
    populationMode?: QueuePopulationMode;
  } | null>(null);

  openSmartBuilder(
    rules?: Array<{ field: string; op: string; value: string }>,
    editing?: { id: number; name: string; populationMode?: QueuePopulationMode },
  ) {
    this.smartBuilderRules = rules || [];
    this.smartBuilderEditing = editing ?? null;
    this.isSmartBuilderOpen = true;
    navigationStore.activeTab = "playlists";
    navigationStore.playlistsSubTab = "custom";
  }

  closeSmartBuilder() {
    this.isSmartBuilderOpen = false;
    this.smartBuilderRules = [];
    this.smartBuilderEditing = null;
  }

  watchFoldersRealtime = $state<boolean>(true);
  scanOnStartup = $state<boolean>(false);
  lastScanTime = $state<string | null>(null);

  constructor() {
    appSettingsStore.onChange(() => {
      this.visibleColumns = {
        ...CollectionStore.DEFAULT_VISIBLE_COLUMNS,
        ...appSettingsStore.getJson<Partial<VisibleColumns>>("luminous_visible_columns", {}),
      };
      this.columnWidths = appSettingsStore.getJson<ColumnWidths>("luminous_column_widths", {});
    });
    this.init();
  }

  private async init() {
    try {
      await Promise.all([
        this.refreshDirectories(),
        this.refreshWebDavServers(),
        this.refreshSubsonicServers(),
        this.refreshDbSchemaStatus(),
        this.refreshStats(),
      ]);
      await this.refreshLibrary();

      // Load scanning settings from backend settings
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      if (settings) {
        if (settings.watch_folders_realtime !== undefined) {
          this.watchFoldersRealtime = settings.watch_folders_realtime !== "false";
        }
        if (settings.scan_on_startup !== undefined) {
          this.scanOnStartup = settings.scan_on_startup === "true";
        }
        if (settings.last_scan_time) {
          this.lastScanTime = settings.last_scan_time;
        }

        // New-version detection (#2691) — persists `launched_version` on every
        // release and opens the UpdateModal only when upgrading from a
        // previously recorded version (never on first run).
        let appVersion = "";
        try {
          appVersion = await getVersion();
        } catch {
          /* not in Tauri context */
        }
        // LUMINOUS_SKIP_FIRST_RUN skips both the modal and the record, so the profile stays untouched.
        if (appVersion && settings.launched_version !== appVersion && !(await firstRunSkipped())) {
          invoke("set_app_setting", { key: "launched_version", value: appVersion });
          if (settings.launched_version) {
            void updateModalStore.showForVersion(appVersion, i18n.currentLocale);
          }
        }
      }

      await this.events.listen<ScanProgress>("scan-progress", (event) => {
        this.scanProgress = event.payload;
        this.isScanning = event.payload.phase !== "done";

        const libraryName = resolveScanLibraryName(event.payload, this.directories);
        const scanTaskId = "library-scan";

        if (event.payload.phase !== "done" && !event.payload.silent) {
          const phaseName = getScanPhaseLabel(event.payload.phase);
          const label = `${libraryName}: ${phaseName}`;

          if (!tasksStore.isTaskActive(scanTaskId)) {
            tasksStore.startTask({
              id: scanTaskId,
              taskName: libraryName,
              label,
              total: Number(event.payload.total) || undefined,
              contextName: libraryName,
            });
          }
          tasksStore.updateTask(scanTaskId, {
            label,
            current: Number(event.payload.scanned),
            total: Number(event.payload.total) || undefined,
            contextName: libraryName,
          });
        }

        if (event.payload.phase === "done") {
          if (!event.payload.silent || tasksStore.isTaskActive(scanTaskId)) {
            const doneLabel = `${libraryName}: ${i18n.t("tasks.libraryScanDone", {}, "Library refreshed")}`;
            tasksStore.completeTask(scanTaskId, doneLabel);
          }
          const nowStr = new Date().toLocaleString();
          this.lastScanTime = nowStr;
          this.refreshDirectories();
          const songCountBeforeRefresh = this.stats.total_songs;
          this.refreshStats().then(() => {
            const added = this.stats.total_songs - songCountBeforeRefresh;
            // A `silent` scan is a watcher-triggered catch-up rescan (overflow
            // recovery, or a newly-appeared directory), not an explicit user
            // action — the watcher's own batch-processing toast already
            // covers this same filesystem activity, so skip this toast to
            // avoid a second, less-accurate "songs added" notification (#233).
            if (!event.payload.silent) {
              libraryToasts.report(SONGS_ADDED, added);
              libraryToasts.report(
                {
                  summaryKey: "collection.externalChangesToast",
                  vars: { name: libraryName },
                  variant: "info",
                },
                event.payload.external_changes ?? 0,
              );
            }
          });
          this.refreshLibrary();

          // The backend persists last_scan_time, resyncs the live playback
          // queue (a scan can repoint a moved file's path or drop a
          // genuinely missing one out from under an already-queued track),
          // and rebuilds genre/decade/BPM auto-playlists (which otherwise
          // only regenerate on their own 24h staleness window) in one call.
          (async () => {
            try {
              await invoke("finish_scan", { lastScanTime: nowStr });
              await playlistsStore.refreshPlaylists();
            } catch (err) {
              console.error("Failed to finish scan sync:", err);
            }
          })();
        }
      });

      // Listen to library changed events (e.g. from background directory watcher,
      // or a song getting flagged unavailable after a failed play).
      // refreshLibrary() also reloads artist and album profiles.
      await this.events.listen("library-changed", () => {
        this.refreshStats();
        this.refreshLibrary();
        this.refreshDirectories();
        this.refreshWebDavServers();
        this.refreshSubsonicServers();
        tagsStore.load().catch((err) => {
          console.error("Failed to refresh tags after library change:", err);
        });
        tagsStore.loadArtistTags().catch((err) => {
          console.error("Failed to refresh artist tags after library change:", err);
        });
        invoke("refresh_playback_queue").catch((err) => {
          console.error("Failed to refresh playback queue after library change:", err);
        });
      });

      // The backend filled a blank artist country in from MusicBrainz (#2095); the
      // payload is the profile's key. Refresh just that profile so the Info sidebar
      // and the artist editor see it without a full library reload.
      await this.events.listen<string>("artist-profile-changed", (event) => {
        this.refreshArtistProfile(event.payload).catch((err) => {
          console.error("Failed to refresh artist profile after a country fill:", err);
        });
      });

      // Track file-watcher batches (#233, #1087, #1746) in tasksStore so they stay visible
      // in the persistent task tracker. Reusing one task ID keeps a single live progress
      // toast; when a batch completes, its toast gives way to a "N songs updated" report,
      // so rapid sequential batches (e.g. Picard saving an album one file at a time) add up
      // into one Library changes notification instead of a stack of completions (#2424).
      const WATCHER_TASK_ID = "watcher-batch";

      await this.events.listen<BatchProgress>("batch-processing-started", (event) => {
        const { total_count } = event.payload;
        tasksStore.startTask({
          id: WATCHER_TASK_ID,
          label: i18n.t("settings.batchProcessingToast", { current: 0, total: total_count }),
          taskName: i18n.t("tasks.processingSongs", {}, "Processing songs"),
          total: total_count,
        });
      });

      await this.events.listen<BatchProgress>("batch-processing-progress", (event) => {
        const { current_count, total_count } = event.payload;
        tasksStore.updateTask(WATCHER_TASK_ID, {
          label: i18n.t("settings.batchProcessingToast", {
            current: current_count,
            total: total_count,
          }),
          current: current_count,
          total: total_count,
        });
      });

      await this.events.listen<BatchProgress>("batch-processing-completed", (event) => {
        const { total_count } = event.payload;
        tasksStore.completeQuietly(
          WATCHER_TASK_ID,
          i18n.plural("settings.batchProcessingDoneToast", total_count),
        );
        libraryToasts.report(WATCHER_SONGS_UPDATED, total_count);
      });

      // Track WebDAV synchronization (#682, #1083, #1087)
      await this.events.listen<WebDavSyncProgressPayload>("webdav-sync-progress", (event) => {
        const { server_id, server_name, current_count, added, updated, errors, done, daily_check } =
          event.payload;
        if (event.payload.cover_repair) announceCoverRepair(server_name);
        const taskId = `webdav-sync-${server_id}`;
        if (done) {
          const summary = i18n.t(
            "settings.webdavSyncComplete",
            {
              added,
              updated,
              errors,
            },
            `Sync complete: ${added} added, ${updated} updated, ${errors} errors`,
          );
          tasksStore.completeTask(taskId, `${server_name}: ${summary}`);
          this.refreshWebDavServers();
        } else {
          const label = daily_check
            ? i18n.t(
                "tasks.syncingWebdavDaily",
                { name: server_name, count: current_count },
                `Daily full check of ${server_name} (${current_count} items)...`,
              )
            : current_count > 0
              ? i18n.t(
                  "tasks.syncingWebdavCount",
                  { name: server_name, count: current_count },
                  `Syncing ${server_name} (${current_count} items)...`,
                )
              : i18n.t("tasks.syncingWebdav", { name: server_name }, `Syncing ${server_name}...`);

          if (!tasksStore.isTaskActive(taskId)) {
            tasksStore.startTask({
              id: taskId,
              label,
              contextName: server_name,
            });
          } else {
            tasksStore.updateTask(taskId, {
              label,
              current: current_count,
            });
          }
        }
      });

      // Track OpenSubsonic synchronization (#916) — Sync Now and auto-sync
      // both report here, so either shows up in the task tray.
      await this.events.listen<SubsonicSyncProgressPayload>("subsonic-sync-progress", (event) => {
        const { serverId, serverName, currentCount, stats, done, error } = event.payload;
        const taskId = `subsonic-sync-${serverId}`;
        if (done) {
          // An auto-sync that fails before its first progress event still
          // needs a task to fail.
          if (!tasksStore.isTaskActive(taskId))
            tasksStore.startTask({ id: taskId, label: serverName, contextName: serverName });
          if (error) {
            tasksStore.failTask(
              taskId,
              i18n.t("settings.subsonicSyncFailed", { name: serverName, error }),
            );
          } else {
            tasksStore.completeTask(
              taskId,
              `${serverName}: ${i18n.t("settings.subsonicSyncComplete", { ...stats })}`,
            );
          }
          this.refreshSubsonicServers();
          return;
        }
        const label =
          currentCount > 0
            ? i18n.t("tasks.syncingWebdavCount", { name: serverName, count: currentCount })
            : i18n.t("tasks.syncingWebdav", { name: serverName });
        if (!tasksStore.isTaskActive(taskId)) {
          tasksStore.startTask({ id: taskId, label, contextName: serverName });
        } else {
          tasksStore.updateTask(taskId, { label, current: currentCount });
        }
      });

      // Track batch tag edits (#1087)
      await this.events.listen<TagBatchProgressPayload>("tag-batch-progress", (event) => {
        const { current, total, title, done } = event.payload;
        if (done) {
          tasksStore.completeTask(
            ALBUM_TAG_SAVE_TASK_ID,
            i18n.t("tasks.albumTagsSaved", { album: title }, `Saved tags for ${title}`),
          );
        } else {
          if (!tasksStore.isTaskActive(ALBUM_TAG_SAVE_TASK_ID)) {
            tasksStore.startTask({
              id: ALBUM_TAG_SAVE_TASK_ID,
              label: i18n.t("tasks.savingTags", {}, "Saving tags…"),
              total,
            });
          }
          tasksStore.updateTask(ALBUM_TAG_SAVE_TASK_ID, {
            current,
            total,
          });
        }
      });

      // Track artwork sidecar sweep (#1274)
      await this.events.listen<ArtworkSweepProgressPayload>("artwork-sweep-progress", (event) => {
        const { current, total, done } = event.payload;
        const taskId = "artwork-sweep";
        if (done) {
          if (tasksStore.isTaskActive(taskId)) {
            tasksStore.completeTask(taskId, i18n.plural("settings.artworkSweepSuccess", current));
          }
        } else {
          const label = i18n.t(
            "tasks.exportingArtworkCount",
            { current, total },
            `Exporting artwork (${current}/${total})…`,
          );
          if (!tasksStore.isTaskActive(taskId)) {
            tasksStore.startTask({
              id: taskId,
              label,
              total,
            });
          }
          tasksStore.updateTask(taskId, {
            label,
            current,
            total,
            progress: total > 0 ? current / total : 0,
          });
        }
      });

      // Keep cached song rows in sync with rating/playcount changes made
      // anywhere in the app (player bar, other views, scrobble bumps).
      await this.events.listen<SongStatsPayload>("song-stats-changed", (event) => {
        for (const list of [this.songs, this.searchResults]) {
          const song = list.find((s) => s.id === event.payload.song_id);
          if (song) applySongStats(song, event.payload);
        }
      });

      // Keep cached album rows in sync with ratings set from other views
      // (Album Detail view, other Collection grid instances).
      await this.events.listen<AlbumStatsPayload>("album-stats-changed", (event) => {
        const album = this.albums.find((a) => sameAlbum(a.album, event.payload.album));
        if (album) applyAlbumStats(album, event.payload);
      });

      // Listen for mass-removal safeguard events (#1582)
      await this.events.listen<MassRemovalIncident>("mass-removal-detected", (event) => {
        this.handleMassRemovalDetected(event.payload);
      });

      invoke<MassRemovalIncident[]>("get_pending_mass_removals")
        .then((incidents) => {
          if (Array.isArray(incidents)) {
            for (const inc of incidents) {
              this.handleMassRemovalDetected(inc);
            }
          }
        })
        .catch((err) => {
          console.error("Failed to load pending mass removals:", err);
        });

      if (this.scanOnStartup) {
        this.startScan(false, "startup");
      }
    } catch (err) {
      console.error("Failed to initialize CollectionStore:", err);
    }
  }

  async setWatchFoldersRealtime(enabled: boolean) {
    this.watchFoldersRealtime = enabled;
    await invoke("set_app_setting", { key: "watch_folders_realtime", value: String(enabled) });
  }

  async setScanOnStartup(enabled: boolean) {
    this.scanOnStartup = enabled;
    await invoke("set_app_setting", { key: "scan_on_startup", value: String(enabled) });
  }

  async refreshDirectories() {
    this.directories = await invoke("get_directories");
  }

  async refreshWebDavServers() {
    this.webdavServers = await invoke("list_webdav_servers");
  }

  async refreshSubsonicServers() {
    try {
      this.subsonicServers = await invoke("list_subsonic_servers");
    } catch (err) {
      console.error("Failed to load Subsonic servers:", err);
    }
  }

  async updateDirectoryMetadata(
    id: number,
    metadata: { nickname?: string | null; icon?: string | null; color?: string | null },
  ) {
    await invoke("update_directory_metadata", {
      id,
      nickname: metadata.nickname ?? null,
      icon: metadata.icon ?? null,
      color: metadata.color ?? null,
    });
    await this.refreshDirectories();
  }

  /**
   * Resolves the watched directory for a given song file path by finding the
   * longest matching directory root. Normalizes path separators and casing.
   * Falls back to a synthesized directory-shaped badge for a WebDAV song
   * (#682) — those live in `webdavServers`, not `directories`, since they're
   * not local filesystem paths at all.
   */
  getDirectoryForPath(path: string | null | undefined): MusicDirectory | undefined {
    if (!path) return undefined;
    let bestMatch: MusicDirectory | undefined = undefined;
    let longestPrefix = 0;
    for (const dir of this.directories) {
      if (isWithinDirectory(path, dir.path)) {
        if (dir.path.length > longestPrefix) {
          longestPrefix = dir.path.length;
          bestMatch = dir;
        }
      }
    }
    if (bestMatch) return bestMatch;

    return (
      this.getWebDavServerForPath(path) ??
      this.getSubsonicServerForPath(path) ??
      this.getOneDriveForPath(path)
    );
  }

  /**
   * The badge for a song streamed from OneDrive: its picked folder's, or a
   * plain OneDrive badge until the folder map has loaded. The negative ids keep
   * clear of watched directories and the servers above.
   */
  getOneDriveForPath(path: string | null | undefined): MusicDirectory | undefined {
    if (!isOneDrivePath(path)) return undefined;
    const folder = onedriveMusicStore.folderOf(path);
    if (folder) return onedriveMusicStore.badgeOf(folder);
    return {
      id: -2_000_000,
      path: "OneDrive",
      nickname: "OneDrive",
      icon: "cloud",
      color: null,
      is_available: true,
    };
  }

  /**
   * Resolves the OpenSubsonic server a `subsonic://{serverId}/{trackId}` song
   * path belongs to, as a `MusicDirectory`-shaped badge source (see
   * {@link getWebDavServerForPath} for the negative-id convention; Subsonic
   * ids are offset further so they can't collide with a WebDAV server's).
   */
  getSubsonicServerForPath(path: string | null | undefined): MusicDirectory | undefined {
    const parsed = parseSubsonicPath(path);
    if (!parsed) return undefined;
    const server = this.subsonicServers.find((s) => s.id === parsed.serverId);
    if (!server) return undefined;
    return {
      id: -1_000_000 - server.id,
      path: server.url,
      nickname: server.nickname || server.name,
      icon: server.icon || "cloud",
      color: server.color ?? null,
      is_available: server.syncStatus !== "error",
    };
  }

  /**
   * Resolves the WebDAV server a song's playback URL belongs to, for display
   * as a "Library" badge. The stored URL carries embedded `user:pass@`
   * credentials the server's own `url` field doesn't, so those are stripped
   * before comparing. Returns a `MusicDirectory`-shaped object for reuse with
   * `LibraryBadge` — negative `id` keeps it from colliding with a real
   * watched-directory id; nothing acts on that id beyond display.
   */
  getWebDavServerForPath(path: string | null | undefined): MusicDirectory | undefined {
    if (!path) return undefined;
    let bestMatch: { server: WebDavServer; base: string; prefixLength: number } | undefined;

    for (const server of this.webdavServers) {
      const match = matchWebDavPath(path, server.url, server.remotePath);
      if (match.matches) {
        if (!bestMatch || match.prefixLength > bestMatch.prefixLength) {
          bestMatch = { server, base: match.base, prefixLength: match.prefixLength };
        }
      }
    }

    if (!bestMatch) return undefined;
    const { server, base } = bestMatch;

    return {
      id: -server.id,
      path: base,
      nickname: server.nickname?.trim() || server.name,
      icon: server.icon || "cloud",
      color: server.color ?? null,
      is_available: server.syncStatus !== "error",
    };
  }

  /**
   * Resolves all distinct watched directories that contain songs for the specified album name.
   */
  getDirectoriesForAlbum(albumName: string | null | undefined): MusicDirectory[] {
    if (!albumName) return [];
    const matched = new Map<number, MusicDirectory>();
    for (const song of this.songs) {
      if (sameAlbum(song.album, albumName) && song.path) {
        const dir = this.getDirectoryForPath(song.path);
        if (dir) matched.set(dir.id, dir);
      }
    }
    return Array.from(matched.values());
  }

  /**
   * Resolves a representative watched directory for an album item, checking
   * its sample song first, then falling back to an album-name lookup.
   */
  getDirectoryForAlbum(album: AlbumItem): MusicDirectory | undefined {
    if (album.sample_song_id) {
      const song = this.songs.find((s) => s.id === album.sample_song_id);
      if (song?.path) {
        return this.getDirectoryForPath(song.path);
      }
    }
    const dirs = this.getDirectoriesForAlbum(album.album);
    return dirs[0];
  }

  /**
   * True when `path` lives under a watched directory that's currently
   * unreachable (disconnected USB drive, sleeping network share, etc).
   * Distinct from `song.unavailable`, which only flips once the backend has
   * confirmed the file is actually gone — a song on a merely-disconnected
   * drive still reads as "available" there (see collection.rs's
   * find_missing_song_ids doc comment) until a play is attempted or the
   * user un-watches the folder. This lets the UI show a "disconnected"
   * state proactively instead of waiting for a failed play.
   */
  get hasDisconnectedDrives(): boolean {
    return this.directories.some((d) => d.is_available === false);
  }

  isPathOnDisconnectedDrive(path: string | null | undefined): boolean {
    if (!path || !this.hasDisconnectedDrives) return false;
    return this.directories.some(
      (d) => d.is_available === false && isWithinDirectory(path, d.path),
    );
  }

  async refreshStats() {
    this.stats = await invoke("get_library_stats");
    this.statsLoaded = true;
  }

  async refreshDbSchemaStatus() {
    try {
      this.dbSchemaStatus = await invoke<DbSchemaStatus>("get_db_schema_status");
    } catch (err) {
      console.error("Failed to load db schema status:", err);
    }
  }

  refreshLibrary(): Promise<void> {
    if (!this.refreshLibraryPromise) {
      this.refreshLibraryPromise = this.doRefreshLibrary().finally(() => {
        this.refreshLibraryPromise = null;
      });
      return this.refreshLibraryPromise;
    }

    if (!this.queuedRefreshLibraryPromise) {
      this.queuedRefreshLibraryPromise = this.refreshLibraryPromise
        .catch(() => {})
        .then(() => {
          this.queuedRefreshLibraryPromise = null;
          return this.refreshLibrary();
        });
    }
    return this.queuedRefreshLibraryPromise;
  }

  /** Re-reads these songs from disk (tags and cover art, ignoring the mtime
   * skip a normal scan uses) and reloads the library. A rescan rewrites a
   * replaced cover under the same URL, so this bumps `coverArtVersion` to make
   * every cover re-request (#1755).
   * An empty list only reloads. */
  async rescanSongs(songIds: number[]): Promise<void> {
    if (songIds.length > 0) {
      await invoke("rescan_songs", { songIds });
    }
    await this.refreshLibrary();
    this.coverArtVersion++;
  }

  /** Propagates a newly fetched automatic cover filename in memory to the
   * target song, sibling tracks on the same album (without overwriting an
   * existing cover), and the matching `albums` entry (#1823). */
  applyAutomaticCover(songId: number, filename: string) {
    const target = this.songs.find((s) => s.id === songId);
    if (target) {
      target.art_automatic = filename;
      target.art_unset = false;
      if (target.album) {
        for (const s of this.songs) {
          if (!s.art_automatic && !s.art_unset && sameAlbum(s.album, target.album)) {
            s.art_automatic = filename;
          }
        }
        const albumEntry = this.albums.find((a) => sameAlbum(a.album, target.album));
        if (albumEntry) {
          if (!albumEntry.art_automatic) albumEntry.art_automatic = filename;
          if (albumEntry.sample_song_id == null) albumEntry.sample_song_id = songId;
        }
      }
    } else {
      const albumEntry = this.albums.find((a) => a.sample_song_id === songId);
      if (albumEntry && !albumEntry.art_automatic) {
        albumEntry.art_automatic = filename;
      }
    }
    for (const item of playlistsStore.activePlaylistTracks) {
      if (!item.song) continue;
      if (item.song.id === songId) {
        item.song.art_automatic = filename;
        item.song.art_unset = false;
      } else if (
        target?.album &&
        !item.song.art_automatic &&
        !item.song.art_unset &&
        sameAlbum(item.song.album, target.album)
      ) {
        item.song.art_automatic = filename;
      }
    }
  }

  private async doRefreshLibrary() {
    const hydrationId = ++this.activeHydrationId;
    const INITIAL_CHUNK = 2000;
    const CHUNK_SIZE = 5000;

    // Fetch artist/album profiles alongside the initial library snapshot so
    // external profile writes aren't delayed behind (or skipped by) snapshot loading.
    const profilesPromise = Promise.all([this.loadArtistProfiles(), this.loadAlbumProfiles()]);

    let snapshot: LibrarySnapshot;
    try {
      snapshot = await invoke<LibrarySnapshot>("get_library_snapshot", {
        limit: INITIAL_CHUNK,
        offset: 0,
      });
    } catch (err) {
      // A failed load ends the loading state rather than leaving it up forever.
      this.libraryLoaded = true;
      throw err;
    } finally {
      await profilesPromise;
    }
    if (hydrationId !== this.activeHydrationId) return;

    this.songs = snapshot.songs ?? [];
    this.albums = snapshot.albums ?? [];
    this.artists = snapshot.artists ?? [];
    this.libraryLoaded = true;

    const total = snapshot.total_songs ?? this.songs.length;
    let offset = this.songs.length;

    while (offset < total && hydrationId === this.activeHydrationId) {
      // Yield to let webview process clicks, animations, and CDP heartbeats
      await new Promise((resolve) => setTimeout(resolve, 0));
      if (hydrationId !== this.activeHydrationId) break;

      const nextChunk = await invoke<Song[]>("get_songs", {
        limit: CHUNK_SIZE,
        offset,
      });
      if (hydrationId !== this.activeHydrationId) break;
      if (!Array.isArray(nextChunk) || nextChunk.length === 0) break;

      this.songs = [...this.songs, ...nextChunk];
      offset += nextChunk.length;
    }
  }

  async loadArtistProfiles() {
    try {
      const profiles = await invoke<ArtistProfile[]>("get_all_artist_profiles");
      const map: Record<string, ArtistProfile> = {};
      if (Array.isArray(profiles)) {
        for (const p of profiles) {
          if (p.artist_key) {
            map[p.artist_key.toLowerCase()] = p;
          }
        }
      }
      this.artistProfiles = map;
    } catch (err) {
      console.error("Failed to load artist profiles:", err);
    }
  }

  /** Keeps a profile fetched elsewhere, so every view reading this artist sees it. */
  cacheArtistProfile(profile: ArtistProfile) {
    this.artistProfiles[profile.artist_key.toLowerCase()] = profile;
  }

  getArtistProfile(artistName: string | null | undefined): ArtistProfile | undefined {
    if (!artistName) return undefined;
    return this.artistProfiles[artistName.toLowerCase()];
  }

  /** Fetches the latest artist profile from SQLite and updates the in-memory
   * cache so callers (e.g. ArtistProfileEditor) see external writes. */
  async refreshArtistProfile(artistName: string): Promise<ArtistProfile | undefined> {
    if (!artistName) return undefined;
    const fresh = await Promise.resolve(
      invoke<ArtistProfile>("get_artist_profile", { artist: artistName }),
    );
    if (fresh?.artist_key) {
      this.artistProfiles = {
        ...this.artistProfiles,
        [fresh.artist_key.toLowerCase()]: fresh,
      };
      return fresh;
    }
    return undefined;
  }

  async saveArtistProfile(profile: ArtistProfile): Promise<ArtistProfile> {
    const saved = await invoke<ArtistProfile>("set_artist_profile", { profile });
    if (saved?.artist_key) {
      this.artistProfiles = {
        ...this.artistProfiles,
        [saved.artist_key.toLowerCase()]: saved,
      };
    }
    return saved;
  }

  /** Artist detail overflow menu's "Retrieve Artist Details" (#1123): fetches
   * MusicBrainz artist relations (Discogs, AllMusic, Wikidata, IMDb, official
   * homepage, social links) and merges them into the artist's curated social
   * link list. */
  async retrieveArtistDetails(artistName: string): Promise<ArtistDetailsRetrievalResult> {
    const result = await invoke<ArtistDetailsRetrievalResult>("retrieve_artist_details", {
      artist: artistName,
    });
    if (result?.profile?.artist_key) {
      this.artistProfiles = {
        ...this.artistProfiles,
        [result.profile.artist_key.toLowerCase()]: result.profile,
      };
    }
    return result;
  }

  /** Artist detail overflow menu's "Retrieve Artist Image" (#1127), also
   * the enrichment batch's image step: fetches whichever image types are
   * enabled in Settings (photo, logo, background — #1276) from fanart.tv,
   * with Wikidata as the photo fallback, caches them, and persists the
   * result onto the artist's profile. `onlyMissing` skips types already
   * attempted. Replaces the cached profile with the one the backend saved,
   * same convention as `retrieveArtistDetails`. */
  async retrieveArtistImage(
    artistName: string,
    options: { onlyMissing?: boolean } = {},
  ): Promise<ArtistImageRetrievalResult> {
    const result = await invoke<ArtistImageRetrievalResult>("retrieve_artist_image", {
      artist: artistName,
      onlyMissing: options.onlyMissing ?? false,
    });
    if (result?.profile) {
      this.artistProfiles = {
        ...this.artistProfiles,
        [artistName.toLowerCase()]: result.profile,
      };
    }
    return result;
  }

  async isContextEnrichmentEnabled(): Promise<boolean> {
    try {
      return await invoke<boolean>("is_context_enrichment_enabled");
    } catch {
      return true;
    }
  }

  async loadAlbumProfiles() {
    try {
      const profiles = await invoke<AlbumProfile[]>("get_all_album_profiles");
      const map: Record<string, AlbumProfile> = {};
      if (Array.isArray(profiles)) {
        for (const p of profiles) {
          if (p.album_key) {
            map[albumKey(p.album_key)] = p;
          }
        }
      }
      this.albumProfiles = map;
    } catch (err) {
      console.error("Failed to load album profiles:", err);
    }
  }

  getAlbumProfile(
    albumName: string | null | undefined,
    albumKeyParam?: string | null,
  ): AlbumProfile | undefined {
    const foldedParam = albumKeyParam ? albumKey(albumKeyParam) : "";
    if (foldedParam) {
      const exact = this.albumProfiles[foldedParam];
      if (exact) return exact;
    }
    if (!albumName) return undefined;
    const folded = albumKey(albumName);
    const direct = this.albumProfiles[folded];
    if (direct) return direct;
    // When the caller gave an explicit composite key for a specific artist+album,
    // don't fall back to a different artist's composite entry with the same title.
    if (foldedParam.includes(ALBUM_KEY_SEPARATOR) || folded.includes(ALBUM_KEY_SEPARATOR)) {
      return undefined;
    }
    const suffix = `${ALBUM_KEY_SEPARATOR}${folded}`;
    const matchedKey = Object.keys(this.albumProfiles).find((k) => k.endsWith(suffix));
    return matchedKey ? this.albumProfiles[matchedKey] : undefined;
  }

  async saveAlbumProfile(profile: AlbumProfile): Promise<AlbumProfile> {
    const saved = await invoke<AlbumProfile>("set_album_profile", { profile });
    if (saved?.album_key) {
      this.albumProfiles = {
        ...this.albumProfiles,
        [albumKey(saved.album_key)]: saved,
      };
    }
    return saved;
  }

  /** Album detail overflow menu's "Retrieve Album Details": fetches
   * MusicBrainz release-group relations (Discogs, AllMusic, Wikidata, lyrics,
   * other databases) and merges them into the album's curated link list. */
  async retrieveAlbumDetails(
    albumName: string,
    albumKeyParam?: string | null,
  ): Promise<AlbumDetailsRetrievalResult> {
    const result = await invoke<AlbumDetailsRetrievalResult>("retrieve_album_details", {
      album: albumName,
      ...(albumKeyParam ? { albumKey: albumKeyParam } : {}),
    });
    if (result?.profile?.album_key) {
      this.albumProfiles = {
        ...this.albumProfiles,
        [albumKey(result.profile.album_key)]: result.profile,
      };
    }
    // The backend backfills the album's artist's musicbrainz_artist_id as a
    // side effect of this action (#1123) — refresh the cached artist
    // profile too, or the artist page keeps showing it as missing (and
    // "Retrieve Artist Details"/"Retrieve Artist Image" stay disabled) until
    // the whole library's profile cache happens to reload.
    if (result?.artist_profile?.artist_key) {
      this.artistProfiles = {
        ...this.artistProfiles,
        [result.artist_profile.artist_key.toLowerCase()]: result.artist_profile,
      };
    }
    return result;
  }

  /** fanart.tv album cover and disc art (#1277), run after "Retrieve Album
   * Details" and by the album view's automatic enrichment. `onlyMissing`
   * fetches only the types enabled in Settings that haven't been attempted.
   * Replaces the cached profile with the one the backend saved; a new cover
   * bumps `coverArtVersion`, and new disc art drops the extended-artwork
   * cache so cover stacks re-scan and count it. */
  async retrieveAlbumArt(
    albumName: string,
    options: { onlyMissing?: boolean; albumKey?: string | null } = {},
  ): Promise<AlbumArtRetrievalResult> {
    const result = await invoke<AlbumArtRetrievalResult>("retrieve_album_art", {
      album: albumName,
      ...(options.albumKey ? { albumKey: options.albumKey } : {}),
      onlyMissing: options.onlyMissing ?? false,
    });
    if (result?.profile?.album_key) {
      this.albumProfiles = {
        ...this.albumProfiles,
        [albumKey(result.profile.album_key)]: result.profile,
      };
    }
    if (result?.cover_uri) this.coverArtVersion++;
    if (result?.disc_uri) this.extendedArtworkBySong = {};
    return result;
  }

  /** Cached extended-artwork lookup for a song's album (#98/#760) — returns
   * the cached result if already fetched, otherwise scans on demand via
   * `get_extended_artwork_for_song` and caches the result. Concurrent calls
   * for the same `songId` share one in-flight request. Pass `force` to
   * bypass the cache and re-scan — used by the album Rescan action (#867)
   * to pick up cover/back/booklet art the user just added, replaced, or
   * deleted on disk. */
  async getExtendedArtworkForSong(songId: number, force = false): Promise<ExtendedArtworkResponse> {
    const fetchKey = `song:${songId}`;

    // Read synchronously so a caller's $effect re-runs on a toggle.
    const discPref = prefs.fanartFetchDiscArt;
    if (this.extendedArtworkDiscPref !== discPref) {
      if (this.extendedArtworkDiscPref !== null) {
        this.extendedArtworkBySong = {};
        this.extendedArtworkFetches.clear();
      }
      this.extendedArtworkDiscPref = discPref;
    }

    if (!force) {
      const cached = this.extendedArtworkBySong[songId];
      if (cached) return cached;

      const inFlight = this.extendedArtworkFetches.get(fetchKey);
      if (inFlight) return inFlight;
    }

    const promise = invoke<ExtendedArtworkResponse>("get_extended_artwork_for_song", { songId })
      .then((result) => {
        this.extendedArtworkBySong = { ...this.extendedArtworkBySong, [songId]: result };
        return result;
      })
      .catch((err) => {
        console.error("Failed to load extended artwork for song:", err);
        return EMPTY_EXTENDED_ARTWORK;
      })
      .finally(() => {
        this.extendedArtworkFetches.delete(fetchKey);
      });

    this.extendedArtworkFetches.set(fetchKey, promise);
    return promise;
  }

  /** Cached extended-artwork lookup for an artist's portrait/logo/fanart
   * (#98/#761) — same lazy-fetch-and-cache pattern as
   * {@link getExtendedArtworkForSong}, keyed by lowercased artist name to
   * match `artistProfiles`. Pass `force` to bypass the cache and re-scan —
   * used by the artist Rescan action (#867) to pick up a portrait/logo/
   * banner the user just added, replaced, or deleted on disk. */
  async getExtendedArtworkForArtist(
    artistName: string | null | undefined,
    force = false,
  ): Promise<ExtendedArtworkResponse> {
    if (!artistName) return EMPTY_EXTENDED_ARTWORK;
    const key = artistName.toLowerCase();
    const fetchKey = `artist:${key}`;

    if (!force) {
      const cached = this.extendedArtworkByArtist[key];
      if (cached) return cached;

      const inFlight = this.extendedArtworkFetches.get(fetchKey);
      if (inFlight) return inFlight;
    }

    const promise = invoke<ExtendedArtworkResponse>("get_extended_artwork_for_artist", {
      artist: artistName,
    })
      .then((result) => {
        this.extendedArtworkByArtist = { ...this.extendedArtworkByArtist, [key]: result };
        return result;
      })
      .catch((err) => {
        console.error("Failed to load extended artwork for artist:", err);
        return EMPTY_EXTENDED_ARTWORK;
      })
      .finally(() => {
        this.extendedArtworkFetches.delete(fetchKey);
      });

    this.extendedArtworkFetches.set(fetchKey, promise);
    return promise;
  }

  /** Opens a discovered artwork file (a raw filesystem path, not a
   * `luminous-art://` URI) in the OS's default image viewer — the "Open
   * Images" hover action (#760). */
  async openArtworkPath(path: string): Promise<void> {
    await invoke("open_artwork_path", { path });
  }

  async addDirectory(path: string) {
    await invoke("add_directory", { path });
    await this.refreshDirectories();
    this.startScan(false, "folder_added");
  }

  async addDirectoryDialog(): Promise<boolean> {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: i18n.t("settings.selectMusicDirectory"),
      });
      if (selected && typeof selected === "string") {
        await this.addDirectory(stripEnclosingQuotes(selected));
        return true;
      }
    } catch (err) {
      console.error("Failed to open directory dialog:", err);
    }
    return false;
  }

  /** Asks for a watched folder's new location (drive letter changed, music
   * moved) and re-links it there, keeping every song's id, stats and playlist
   * membership. Returns whether it was relocated. */
  async relocateDirectoryDialog(oldPath: string): Promise<boolean> {
    const selected = await open({
      directory: true,
      multiple: false,
      title: i18n.t("settings.folderLocateDialogTitle"),
    });
    if (!selected || typeof selected !== "string") return false;
    const newPath = stripEnclosingQuotes(selected);
    try {
      const result = await invoke<{ songs_relocated: number }>("relocate_directory", {
        oldPath,
        newPath,
      });
      await this.refreshDirectories();
      const shownPath = await resolveDisplayPath(newPath);
      toastStore.show(
        i18n.plural("settings.folderLocateSuccess", result.songs_relocated, { path: shownPath }),
        "success",
      );
      this.startScan(false, "folder_relocated");
      return true;
    } catch (err) {
      showError(i18n.t("actionErrors.locateFolder"), err);
      return false;
    }
  }

  async removeDirectory(path: string) {
    await invoke("remove_directory", { path });
    await this.refreshDirectories();
    this.startScan(false, "folder_removed");
  }

  /** `reason` only labels the scan in the diagnostics export's timing log. */
  async startScan(force: boolean = false, reason: ScanReason = "manual") {
    this.isScanning = true;
    invoke("scan_directories", { force, reason }).catch((err) => {
      console.error("Failed to scan directories:", err);
      this.isScanning = false;
    });
  }

  handleMassRemovalDetected(incident: MassRemovalIncident) {
    if (!this.pendingMassRemovals.some((p) => p.id === incident.id)) {
      this.pendingMassRemovals.push(incident);
    }
    toastStore.show(
      i18n.plural("safeguard.toastMessage", incident.missing_count, {
        folder: incident.directory_path,
      }),
      "warning",
      0,
      undefined,
      {
        label: i18n.t("safeguard.reviewBtn", {}, "Review"),
        onClick: () => {
          this.activeMassRemovalIncident = incident;
        },
      },
    );
  }

  async resolveActiveMassRemoval(action: "keep" | "prune") {
    const incident = this.activeMassRemovalIncident;
    if (!incident) return;
    this.activeMassRemovalIncident = null;
    this.pendingMassRemovals = this.pendingMassRemovals.filter((p) => p.id !== incident.id);
    try {
      await invoke("resolve_mass_removal", {
        incidentId: incident.id,
        action,
      });
      if (action === "prune") {
        await this.refreshStats();
        await this.refreshLibrary();
      }
    } catch (err) {
      console.error("Failed to resolve mass removal:", err);
    }
  }

  async pruneMissing(force: boolean = false): Promise<{
    deletedSongs: number;
    removedFolders: number;
    mergedDuplicates: number;
    blockedIncident?: MassRemovalIncident;
  }> {
    try {
      const result = await invoke<{
        deleted_songs: number;
        removed_folders: number;
        merged_duplicates: number;
        blocked_incident?: MassRemovalIncident;
      }>("prune_missing_songs", { force });
      await this.refreshStats();
      await this.refreshLibrary();
      return {
        deletedSongs: result.deleted_songs,
        removedFolders: result.removed_folders,
        mergedDuplicates: result.merged_duplicates,
        blockedIncident: result.blocked_incident,
      };
    } catch (err) {
      console.error("Failed to prune missing songs:", err);
      return { deletedSongs: 0, removedFolders: 0, mergedDuplicates: 0 };
    }
  }

  /** Sets the query and fetches the library-wide matches. Never navigates: the
   * open page filters itself by `searchQuery` (#3196). A caller that wants the
   * library's results goes through `navigationStore.searchLibrary`. */
  async search(query: string) {
    this.searchQuery = query;
    if (query.trim() === "") {
      this.searchResults = [];
      this.folderSearchResults = [];
      return;
    }
    this.searchLoading = true;
    try {
      const [results, folders] = await Promise.all([
        invoke<Song[]>("search_songs", { query }),
        invoke<FolderSearchResult[]>("search_source_folders", {
          query,
          limit: MAX_SEARCH_SUGGESTIONS_PER_CATEGORY,
        }).catch(() => [] as FolderSearchResult[]),
      ]);
      this.searchResults = Array.isArray(results) ? results : [];
      this.folderSearchResults = Array.isArray(folders) ? folders : [];
    } catch (err) {
      console.error("Failed to execute search:", err);
      // The previous query's matches must not stand in for this one's.
      this.searchResults = [];
      this.folderSearchResults = [];
    } finally {
      this.searchLoading = false;
    }
  }

  addRecentSearch(item: Omit<RecentSearchItem, "id" | "timestamp">) {
    const cleanTitle = (item.title || "").trim();
    if (!cleanTitle) return;

    const next = [...this.recentSearches];
    // Deduplicate by title + kind
    const existingIndex = next.findIndex(
      (r) => r.kind === item.kind && r.title.toLowerCase() === cleanTitle.toLowerCase(),
    );
    if (existingIndex !== -1) {
      next.splice(existingIndex, 1);
    }

    const newItem: RecentSearchItem = {
      ...item,
      id: `rs_${Date.now()}_${Math.random().toString(36).substring(2, 7)}`,
      title: cleanTitle,
      timestamp: Date.now(),
    };

    next.unshift(newItem);
    this.recentSearches =
      next.length > MAX_RECENT_SEARCHES ? next.slice(0, MAX_RECENT_SEARCHES) : next;
  }

  removeRecentSearch(id: string) {
    this.recentSearches = this.recentSearches.filter((r) => r.id !== id);
  }

  clearRecentSearches() {
    this.recentSearches = [];
  }

  get filteredSongs(): Song[] {
    return this.searchQuery.trim() === "" ? this.songs : this.searchResults;
  }

  get filteredAlbums(): AlbumItem[] {
    const rawQuery = this.searchQuery.trim();
    if (rawQuery === "") return this.albums;

    const structured = parseArtistQuery(rawQuery);
    if (structured) {
      return this.albums.filter((album) =>
        artistMatchesQuery(structured, this.artistProfiles[album.artist?.toLowerCase() ?? ""]),
      );
    }

    const query = rawQuery.toLowerCase();
    return this.albums.filter((album) => {
      if (album.album && album.album.toLowerCase().includes(query)) return true;
      if (album.artist && album.artist.toLowerCase().includes(query)) return true;
      if (album.artist) {
        const profile = this.artistProfiles[album.artist.toLowerCase()];
        if (profile?.tags?.some((t) => t.toLowerCase().includes(query))) return true;
      }
      return false;
    });
  }

  get filteredArtists(): ArtistItem[] {
    const rawQuery = this.searchQuery.trim();
    if (rawQuery === "") return this.artists;

    const structured = parseArtistQuery(rawQuery);
    if (structured) {
      return this.artists.filter((artist) =>
        artistMatchesQuery(structured, this.artistProfiles[artist.name?.toLowerCase() ?? ""]),
      );
    }

    const query = rawQuery.toLowerCase();
    return this.artists.filter((artist) => {
      if (!artist.name) return false;
      if (artist.name.toLowerCase().includes(query)) return true;
      const profile = this.artistProfiles[artist.name.toLowerCase()];
      return profile?.tags?.some((t) => t.toLowerCase().includes(query)) ?? false;
    });
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
  }

  /**
   * Deduplicated, sorted autocomplete lists for multi-value tag fields
   * derived from the current library snapshot. Album artists include track
   * artists so artists who only appear on singles/compilations are offered.
   */
  get tagSuggestions(): { artists: string[]; albumArtists: string[]; composers: string[] } {
    const artistValues: (string | null | undefined)[] = [];
    const albumArtistValues: (string | null | undefined)[] = [];
    const composerValues: (string | null | undefined)[] = [];
    for (const song of this.songs) {
      if (song.artist) {
        artistValues.push(song.artist);
        albumArtistValues.push(song.artist);
      }
      if (song.album_artist) albumArtistValues.push(song.album_artist);
      if (song.composer) composerValues.push(song.composer);
    }
    return {
      artists: collectUniqueValues(artistValues),
      albumArtists: collectUniqueValues(albumArtistValues),
      composers: collectUniqueValues(composerValues),
    };
  }
}

export const collectionStore = new CollectionStore();
