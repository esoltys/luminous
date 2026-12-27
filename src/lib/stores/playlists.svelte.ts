import { displayPath } from "./displayPath.svelte";
import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";
import type { Playlist, PlaylistItem, QueuePopulationMode, Song } from "../types";
import { applySongStats, type SongStatsPayload } from "../utils/stats";
import { toastStore } from "./toast.svelte";
import { i18n } from "./i18n.svelte";
import { withFailureToast, showError } from "../utils/actionError";
import { picardStore } from "./picard.svelte";
import { getDaypartBucket } from "../utils/daypart";
import { navigationStore } from "./navigation.svelte";
import { reveal, revealLabel } from "../utils/reveal";
import { isStationList } from "../utils/playlist";

/** How often to check whether the Daypart Mix's local-time bucket has
 * crossed a boundary while the app stays open (#223) — cheap since the
 * backend sync is a no-op unless the bucket actually changed, so a modest
 * interval is fine without needing second-level precision. */
const DAYPART_BOUNDARY_CHECK_INTERVAL_MS = 60_000;

export class PlaylistsStore {
  playlists = $state<Playlist[]>([]);
  activePlaylistId = $state<number | null>(null);
  activePlaylistTracks = $state<PlaylistItem[]>([]);
  private events = createEventScope(import.meta.hot);
  private autoPlaylistCountsDebounce: ReturnType<typeof setTimeout> | undefined;

  /** The playlist explicitly pinned via "Make Active" as the quick-add target
   * used across the app ("Add to {name}"). Distinct from `activePlaylistId`
   * (which just tracks whichever playlist is currently loaded/viewed) so
   * that merely opening a playlist to look at it never changes this. Only
   * `pinPlaylist()` (wired to the "Make Active" button) mutates it. */
  pinnedPlaylistId = $state<number | null>(null);

  /** Live song counts for the virtual (non-materialized) auto-playlists. */
  favouritesCount = $state(0);
  recentlyAddedCount = $state(0);
  mostPlayedCount = $state(0);
  historyCount = $state(0);

  /** The special pinned Queue playlist, always present and never deletable. */
  queuePlaylist = $derived.by((): Playlist | null => {
    return this.playlists.find((p) => p.is_queue) ?? null;
  });

  /** The "Active" playlist id: whatever's explicitly pinned via "Make Active",
   * falling back to the Queue playlist when nothing has been pinned yet. */
  effectivePinnedPlaylistId = $derived.by((): number | null => {
    return this.pinnedPlaylistId ?? this.queuePlaylist?.id ?? null;
  });

  /** The pinned/"Active" playlist ONLY if it is a custom playlist (not an auto/dynamic playlist). */
  activeCustomPlaylist = $derived.by((): Playlist | null => {
    if (this.effectivePinnedPlaylistId === null) return null;
    const pl = this.playlists.find((p) => p.id === this.effectivePinnedPlaylistId);
    return pl && !pl.dynamic_enabled && !isStationList(pl) ? pl : null;
  });

  /** All user-created custom playlists (not dynamic, not queue, not station lists). */
  customPlaylists = $derived.by((): Playlist[] => {
    return this.playlists.filter((p) => !p.dynamic_enabled && !p.is_queue && !isStationList(p));
  });

  constructor() {
    this.init();
  }

  /** The built-in Queue playlist. The backend bootstraps it before the
   * window loads, so it always exists — this only refreshes the local list
   * if the Queue hasn't been fetched yet. */
  async requireQueue(): Promise<Playlist> {
    if (!this.queuePlaylist) await this.refreshPlaylists();
    const queue = this.queuePlaylist;
    if (!queue) throw new Error("built-in Queue playlist missing from backend");
    return queue;
  }

  private async init() {
    try {
      // Keep loaded playlist tracks in sync with rating/playcount changes
      // made anywhere in the app. Coalesce auto-playlist count refreshes
      // so rapid bursts (e.g. Last.fm/ListenBrainz sync or multi-selection edits)
      // don't overwhelm IPC (#1960).
      await this.events.listen<SongStatsPayload>("song-stats-changed", (event) => {
        this.patchLoadedSong(event.payload.song_id, (song) => applySongStats(song, event.payload));
        this.scheduleRefreshAutoPlaylistCounts(300);
      });

      // Cross rows out, and restore them, as playback finds out whether each
      // song can be played (#2978).
      await this.events.listen<{ songId: number; unavailable: boolean }>(
        "song-availability",
        (event) => {
          this.patchLoadedSong(event.payload.songId, (song) => {
            song.unavailable = event.payload.unavailable;
          });
        },
      );

      // The backend reconciles dynamic playlists whenever the library or
      // song stats change (see reconcile_and_sync in playlist.rs) and
      // announces which ones changed — refresh so views reflect the new
      // membership immediately.
      await this.events.listen<number[]>("playlists-changed", async (event) => {
        await this.refreshPlaylists();
        if (
          this.activePlaylistId !== null &&
          Array.isArray(event.payload) &&
          event.payload.includes(this.activePlaylistId)
        ) {
          await this.selectPlaylist(this.activePlaylistId);
        }
        this.scheduleRefreshAutoPlaylistCounts(300);
      });

      // A file-backed playlist and its file both changed (#2280): nothing is
      // written until the user keeps one side, from the playlist's banner.
      await this.events.listen<{ playlistId: number; name: string }>(
        "playlist-file-conflict",
        (event) => this.announceFileConflict(event.payload.playlistId, event.payload.name),
      );

      // Library changes (rescans, deletions) alter Recently Added and Favourites
      // count totals (#1960).
      await this.events.listen("library-changed", () => {
        this.scheduleRefreshAutoPlaylistCounts(500);
      });

      await this.refreshPlaylists();
      // Conflicts found before this window was listening (the startup write pass).
      for (const p of this.playlists) {
        if (p.source_conflict) this.announceFileConflict(p.id, p.name);
      }
      this.refreshAutoPlaylistCounts();
      const queuePl = await this.requireQueue();

      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      if (settings && settings.pinned_playlist_id) {
        const pinnedId = parseInt(settings.pinned_playlist_id, 10);
        if (!isNaN(pinnedId) && this.playlists.some((p) => p.id === pinnedId)) {
          this.pinnedPlaylistId = pinnedId;
        }
      }

      if (settings && settings.active_playlist_id) {
        const plId = parseInt(settings.active_playlist_id, 10);
        if (!isNaN(plId) && this.playlists.some((p) => p.id === plId)) {
          await this.selectPlaylist(plId);
          return;
        }
      }
      await this.selectPlaylist(queuePl.id);
    } catch (err) {
      console.error("Failed to initialize PlaylistsStore:", err);
    }
    this.startDaypartBoundaryWatch();
  }

  /** Updates a song in place in every loaded row that holds it; a playlist can
   * list the same song more than once. */
  private patchLoadedSong(songId: number, patch: (song: Song) => void) {
    for (const item of this.activePlaylistTracks) {
      if (item.song?.id === songId) patch(item.song);
    }
  }

  private lastKnownDaypartBucket = getDaypartBucket();
  private daypartBoundaryTimer: ReturnType<typeof setInterval> | null = null;

  /** Genre/decade/BPM/artist-tag auto-playlists only need to resync on a
   * scan or an explicit refresh — the Daypart Mix (#223) also needs to
   * resync at exact clock boundaries even while the app just sits open
   * (e.g. left on the Home page across Morning -> Afternoon), which none of
   * those call sites cover. `sync_all_auto_playlists` is cheap to call
   * redundantly (the daypart sync is a same-bucket no-op otherwise), so
   * this just re-checks the current bucket periodically and resyncs only
   * when it actually changed — mirrors `updaterStore`'s own periodic-check
   * timer for its own unrelated concern. */
  private startDaypartBoundaryWatch() {
    if (this.daypartBoundaryTimer) return;
    this.daypartBoundaryTimer = setInterval(async () => {
      const bucket = getDaypartBucket();
      if (bucket === this.lastKnownDaypartBucket) return;
      this.lastKnownDaypartBucket = bucket;
      try {
        await invoke("sync_all_auto_playlists");
        await this.refreshPlaylists();
      } catch (err) {
        console.error("Failed to resync Daypart Mix on boundary change:", err);
      }
    }, DAYPART_BOUNDARY_CHECK_INTERVAL_MS);
  }

  async refreshPlaylists() {
    const playlists = await invoke<Playlist[]>("get_playlists");
    this.playlists = Array.isArray(playlists) ? playlists : [];
  }

  scheduleRefreshAutoPlaylistCounts(delayMs = 300) {
    clearTimeout(this.autoPlaylistCountsDebounce);
    this.autoPlaylistCountsDebounce = setTimeout(() => {
      this.refreshAutoPlaylistCounts();
    }, delayMs);
  }

  async refreshAutoPlaylistCounts() {
    clearTimeout(this.autoPlaylistCountsDebounce);
    try {
      const [favourites, recentlyAdded, mostPlayed, history] = await Promise.all([
        invoke<Song[]>("get_favourite_songs"),
        invoke<Song[]>("get_recently_added_songs", { limit: 50 }),
        invoke<Song[]>("get_most_played_songs", { limit: 50 }),
        invoke<Song[]>("get_recently_played_songs", { limit: 100 }),
      ]);
      this.favouritesCount = Array.isArray(favourites) ? favourites.length : 0;
      this.recentlyAddedCount = Array.isArray(recentlyAdded) ? recentlyAdded.length : 0;
      this.mostPlayedCount = Array.isArray(mostPlayed) ? mostPlayed.length : 0;
      this.historyCount = Array.isArray(history) ? history.length : 0;
      await this.refreshPlaylists();
    } catch (err) {
      console.error("Failed to refresh auto-playlist counts:", err);
    }
  }

  async selectPlaylist(id: number) {
    this.activePlaylistId = id;
    this.activePlaylistTracks = await invoke("get_playlist_tracks", { playlistId: id });
    await invoke("set_app_setting", { key: "active_playlist_id", value: id.toString() });
  }

  /** Explicitly pins `id` as the "Active" quick-add target — only called from
   * the "Make Active" button. Never call this as a side effect of merely
   * viewing/opening a playlist. */
  async pinPlaylist(id: number) {
    this.pinnedPlaylistId = id;
    await invoke("set_app_setting", { key: "pinned_playlist_id", value: id.toString() });
  }

  /** Asks the backend whether `name` would be rejected, and toasts the
   * reason if so. Replaces the old approach of matching substrings of the
   * create/rename error message after the fact. */
  private async checkPlaylistName(name: string): Promise<boolean> {
    const check = await invoke<{ valid: boolean; reason?: string }>("validate_playlist_name", {
      name,
    });
    if (!check.valid && check.reason === "reserved") {
      toastStore.show(i18n.t("playlists.reservedPlaylistName", { name: name.trim() }), "error");
    }
    return check.valid;
  }

  async createPlaylist(name: string): Promise<Playlist> {
    if (!(await this.checkPlaylistName(name))) {
      throw new Error(`invalid playlist name: ${name}`);
    }
    const playlist: Playlist = await invoke("create_playlist", { name });
    await this.refreshPlaylists();
    await this.selectPlaylist(playlist.id);
    await this.pinPlaylist(playlist.id);
    toastStore.show(
      i18n.t("celebrations.playlistCreated", { name }, `Playlist "${name}" created`),
      "success",
    );
    return playlist;
  }

  /**
   * Creates a new playlist with `name` and immediately adds `songIds` to it.
   */
  async createPlaylistWithSongs(name: string, songIds: number[]): Promise<Playlist> {
    const playlist = await this.createPlaylist(name);
    if (songIds.length > 0) {
      await this.addSongsToPlaylist(playlist.id, songIds);
    }
    return playlist;
  }

  async updatePlaylistSpec(id: number, spec: string, populationMode: QueuePopulationMode = "all") {
    await invoke("set_playlist_dynamic_config", { playlistId: id, mode: populationMode, spec });
    await this.refreshPlaylists();
    if (this.activePlaylistId === id) {
      await this.selectPlaylist(id);
    }
  }

  /** Each conflicted playlist's toast, closed once the conflict is settled. */
  private fileConflictToasts = new Map<number, number>();

  /** Persistent toast for a file-backed playlist in conflict, opening it so the
   * user can choose which side to keep. */
  private announceFileConflict(playlistId: number, name: string) {
    this.closeFileConflictToast(playlistId);
    const toastId = toastStore.show(
      i18n.t("playlists.fileConflictToast", { name }),
      "warning",
      undefined,
      undefined,
      {
        label: i18n.t("playlists.fileConflictShowBtn"),
        onClick: () => {
          this.selectPlaylist(playlistId);
          navigationStore.viewPlaylist(playlistId);
        },
      },
    );
    this.fileConflictToasts.set(playlistId, toastId);
  }

  private closeFileConflictToast(playlistId: number) {
    const toastId = this.fileConflictToasts.get(playlistId);
    if (toastId === undefined) return;
    toastStore.dismiss(toastId);
    this.fileConflictToasts.delete(playlistId);
  }

  /** Ends a file-backed playlist's conflict by keeping one side; the backend's
   * `playlists-changed` event then reloads it. */
  async resolveFileConflict(playlistId: number, keep: "luminous" | "file") {
    try {
      await invoke("resolve_playlist_file_conflict", { playlistId, keep });
      this.closeFileConflictToast(playlistId);
    } catch (err) {
      showError(i18n.t("actionErrors.resolveConflict"), err);
    }
  }

  async deletePlaylist(id: number) {
    if (Array.isArray(this.playlists)) {
      const target = this.playlists.find((p) => p && p.id === id);
      if (target?.is_queue) {
        console.warn("Cannot delete special Queue playlist");
        return;
      }
    }
    try {
      await invoke("delete_playlist", { id });
    } catch (err) {
      console.error("Failed to delete playlist:", err);
      // A file-backed playlist whose file couldn't go to the trash (#2280),
      // e.g. on a network drive with no Recycle Bin: nothing was deleted.
      const path = this.playlists.find((p) => p.id === id)?.source_path;
      if (!path) {
        showError(i18n.t("actionErrors.deletePlaylist"), err);
        return;
      }
      toastStore.show(
        i18n.t("playlists.fileTrashFailed", { path: displayPath(path) }),
        "error",
        undefined,
        undefined,
        { label: revealLabel(), onClick: () => reveal(path) },
      );
      return;
    }
    this.closeFileConflictToast(id);
    await this.refreshPlaylists();
    if (this.activePlaylistId === id) {
      if (Array.isArray(this.playlists) && this.playlists.length > 0) {
        await this.selectPlaylist(this.playlists[0].id);
      } else {
        this.activePlaylistId = null;
        this.activePlaylistTracks = [];
      }
    }
    if (this.pinnedPlaylistId === id) {
      this.pinnedPlaylistId = null;
      await invoke("set_app_setting", { key: "pinned_playlist_id", value: "" });
    }
  }

  async renamePlaylist(id: number, name: string) {
    if (!(await this.checkPlaylistName(name))) {
      throw new Error(`invalid playlist name: ${name}`);
    }
    await invoke("rename_playlist", { id, name });
    await this.refreshPlaylists();
  }

  /**
   * Reorders a subset (or all) of playlists using the same slot-preserving
   * semantics as the backend: omitted playlists stay in their existing slots,
   * unknown/deleted IDs are ignored, and duplicates keep their first entry.
   */
  async reorderPlaylists(order: number[]): Promise<void> {
    if (order.length <= 1) return;
    const knownIds = new Set(this.playlists.map((p) => p.id));
    const byId = new Map(this.playlists.map((p) => [p.id, p]));
    const seen = new Set<number>();
    const orderedValid = order.filter((id) => {
      if (!knownIds.has(id) || seen.has(id)) return false;
      seen.add(id);
      return true;
    });
    if (orderedValid.length <= 1) return;

    let cursor = 0;
    this.playlists = this.playlists.map((p) =>
      seen.has(p.id) ? byId.get(orderedValid[cursor++])! : p,
    );

    try {
      await invoke("reorder_playlists", { order: orderedValid });
    } catch (err) {
      console.error("Failed to reorder playlists:", err);
    } finally {
      await this.refreshPlaylists();
    }
  }

  /** Add songs to the built-in Queue. The backend appends the DB rows and
   * mirrors them into the live play order in one call, so callers no longer
   * pair add_to_playlist with a live-queue append. */
  async addSongsToQueue(songIds: number[]) {
    await invoke("add_songs_to_queue", { songIds });
    await this.refreshPlaylists();
    const qPl = this.queuePlaylist;
    if (qPl && this.activePlaylistId === qPl.id) {
      await this.selectPlaylist(qPl.id);
    }
  }

  async addSongsToPlaylist(playlistId: number, songIds: number[]) {
    await invoke("add_to_playlist", { playlistId, songIds });
    await this.refreshPlaylists(); // update track counts FIRST
    const qPl = this.queuePlaylist;
    if (this.activePlaylistId === playlistId || (qPl && playlistId === qPl.id)) {
      await this.selectPlaylist(playlistId);
    }
  }

  /** Add songs to whatever the "Add to Playlist" quick-add target currently is —
   * the pinned custom playlist, or the Queue if nothing custom is pinned — and
   * show the matching toast, or an error one if it fails. `name` is the title of the song, album, etc.
   * being added; leave it out for a selection and the Queue toasts give the song count instead.
   * The playlist toast always names the playlist. */
  async addSongsToActiveTarget(songIds: number[], name?: string | null) {
    const queueLabel = name || i18n.plural("playlists.songsCount", songIds.length);
    const targetPlaylist = this.activeCustomPlaylist;
    if (!targetPlaylist || targetPlaylist.is_queue) {
      await withFailureToast("queue", queueLabel, async () => {
        await this.addSongsToQueue(songIds);
        toastStore.show(
          i18n.t(
            "playlists.addedToQueueSuccess",
            { name: queueLabel },
            `Added ${queueLabel} to Queue`,
          ),
        );
      });
    } else {
      await withFailureToast("addToPlaylist", targetPlaylist.name, async () => {
        await this.addSongsToPlaylist(targetPlaylist.id, songIds);
        toastStore.show(
          i18n.t(
            "playlists.addedToPlaylistSuccess",
            { name: targetPlaylist.name },
            `Added to ${targetPlaylist.name}`,
          ),
        );
      });
    }
  }

  async removeItemsFromPlaylist(playlistId: number, uuids: string[]) {
    // The backend keeps the live playback queue in sync in the same call —
    // a no-op if these uuids aren't part of the currently loaded queue (see #262).
    await invoke("remove_from_playlist", { playlistId, uuids });
    await this.refreshPlaylists(); // update track counts FIRST
    const qPl = this.queuePlaylist;
    if (this.activePlaylistId === playlistId || (qPl && playlistId === qPl.id)) {
      await this.selectPlaylist(playlistId);
    }
  }

  /** Moves `uuids` (in their current relative order) to just before
   * `beforeUuid` in the playlist's order, or to the end with `null`. In a
   * sorted playlist the order on screen becomes its manual order — the
   * backend switches it to manual in the same undoable step and keeps the
   * live player in line. Shown immediately, then refetched. */
  async moveItems(playlistId: number, uuids: string[], beforeUuid: string | null) {
    if (uuids.length === 0) return;
    if (this.activePlaylistId === playlistId) {
      const moving = new Set(uuids);
      const rest = this.activePlaylistTracks.filter((t) => !moving.has(t.uuid));
      const at = beforeUuid === null ? -1 : rest.findIndex((t) => t.uuid === beforeUuid);
      rest.splice(
        at === -1 ? rest.length : at,
        0,
        ...this.activePlaylistTracks.filter((t) => moving.has(t.uuid)),
      );
      this.activePlaylistTracks = rest;
    }
    await invoke("move_playlist_items", { playlistId, uuids, beforeUuid });
    await this.refreshPlaylists(); // the sort may have switched to manual
    if (this.activePlaylistId === playlistId) {
      await this.selectPlaylist(playlistId);
    }
  }

  /** Sorts a playlist by a `Song` field, or back to manual order with
   * `field: null`. Persisted, and applied by the backend to every read of
   * the playlist (view, playback, export, device sync). Not for the Queue. */
  async setSort(playlistId: number, field: string | null, asc: boolean) {
    await invoke("set_playlist_sort", { playlistId, field, asc });
    await this.refreshPlaylists();
    if (this.activePlaylistId === playlistId) {
      await this.selectPlaylist(playlistId);
    }
  }

  /** Sets a playlist's size limit in bytes and the device it's measured
   * for (`null`: library files as they are); a `null` limit removes both.
   * Views showing the playlist re-measure (`PlaylistSizeLimit`). */
  async setSizeLimit(playlistId: number, limitBytes: number | null, deviceId: string | null) {
    await invoke("set_playlist_size_limit", { playlistId, limitBytes, deviceId });
    await this.refreshPlaylists();
  }

  async deduplicatePlaylist(playlistId: number) {
    // The backend detects duplicates and mirrors the removal into the live
    // playback queue in the same call (see removeItemsFromPlaylist).
    const removedUuids = await invoke<string[]>("deduplicate_playlist", { playlistId });
    if (removedUuids.length > 0) {
      await this.refreshPlaylists(); // update track counts FIRST
      const qPl = this.queuePlaylist;
      if (this.activePlaylistId === playlistId || (qPl && playlistId === qPl.id)) {
        await this.selectPlaylist(playlistId);
      }
    }
  }

  /** Relinks the playlist's songs that are no longer in the library to
   * matching library songs (by path, then tags). Returns how many were
   * relinked; the playlist is refetched when any were. */
  async relinkMissingItems(playlistId: number): Promise<number> {
    const relinked = await invoke<number>("relink_missing_playlist_items", { playlistId });
    if (relinked > 0 && this.activePlaylistId === playlistId) {
      await this.selectPlaylist(playlistId);
    }
    return relinked;
  }

  async clearPlaylist(playlistId: number) {
    // The backend also clears the live playback queue in the same call
    // when playlistId is the Queue.
    await invoke("clear_playlist", { playlistId });
    if (this.activePlaylistId === playlistId) {
      this.activePlaylistTracks = [];
    }
    await this.refreshPlaylists(); // update track counts
  }

  /** Reverts the most recent change to `playlistId`. History is per
   * playlist (see `PlaylistManager::undo`), so a Queue replaced by starting
   * playback never gets in between. */
  async undo(playlistId: number) {
    await this.stepHistory("undo_playlist", playlistId);
  }

  /** Reapplies the most recently undone change to `playlistId`. */
  async redo(playlistId: number) {
    await this.stepHistory("redo_playlist", playlistId);
  }

  private async stepHistory(command: "undo_playlist" | "redo_playlist", playlistId: number) {
    const changed = await invoke<boolean>(command, { playlistId });
    if (!changed) return;
    await this.refreshPlaylists();
    if (this.activePlaylistId === playlistId) {
      await this.selectPlaylist(playlistId);
    }
  }

  async importPlaylist(filePath: string) {
    const playlist: Playlist = await invoke("import_playlist", { filePath });
    await this.refreshPlaylists();
    await this.selectPlaylist(playlist.id);
  }

  async exportPlaylist(playlistId: number, exportPath: string, relative: boolean = true) {
    await invoke("export_playlist", { playlistId, exportPath, relative });
  }

  /**
   * Change a playlist's queue population bias (All/Favourites/Familiar/
   * Discover/Deep Cuts — #120). The backend persists the mode and
   * immediately regenerates the playlist's tracks, so the change takes
   * effect right away rather than waiting for the next refresh.
   */
  async setPlaylistPopulationMode(playlistId: number, mode: QueuePopulationMode) {
    await invoke("set_playlist_population_mode", { playlistId, mode });
    await this.refreshPlaylists();
    if (this.activePlaylistId === playlistId) {
      await this.selectPlaylist(playlistId);
    }
  }

  /**
   * Force-refresh an auto-playlist with a fresh set of matching songs from the library.
   */
  async refreshAutoPlaylist(playlistId: number) {
    await invoke("refresh_auto_playlist", { playlistId });
    await this.refreshPlaylists();
    if (this.activePlaylistId === playlistId) {
      await this.selectPlaylist(playlistId);
    }
  }

  /** Stops listening to backend events and timers. */
  dispose() {
    if (this.daypartBoundaryTimer) {
      clearInterval(this.daypartBoundaryTimer);
      this.daypartBoundaryTimer = null;
    }
    this.events.dispose();
  }
}

export const playlistsStore = new PlaylistsStore();
