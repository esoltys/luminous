import { songDisplayTitle } from "../utils/songTitle";
import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";
import { toastStore } from "./toast.svelte";
import { i18n } from "./i18n.svelte";
import { albumKey } from "$lib/utils/albumKey";
import { effectiveArtist } from "$lib/utils/multiValue";

export type StatsEntityType = "song" | "album" | "artist" | "genre";

/** How the backend matches an exclusion: songs by id, albums by `albumKey`,
 * artists by their effective artist (so an older "A; B" key names "A"), and
 * genres case-insensitively. */
function normalizeKey(entityType: string, entityKey: string): string {
  if (entityType === "song") return entityKey;
  if (entityType === "album") return albumKey(entityKey);
  if (entityType === "artist") return (effectiveArtist(null, entityKey) ?? "").toLowerCase();
  return entityKey.toLowerCase();
}

/** Personal Stats exclusion set (#130) — preloaded once and kept in sync via
 * `stats-exclusions-changed`, mirroring how `PinnedStore` preloads
 * `get_pinned_items` rather than checking each item's state individually. */
class StatsExclusionsStore {
  private keys = $state<Set<string>>(new Set());
  private events = createEventScope(import.meta.hot);

  constructor() {
    this.init();
  }

  private async init() {
    try {
      await this.events.listen("stats-exclusions-changed", () => this.refresh());
      await this.refresh();
    } catch (err) {
      console.error("Failed to initialize StatsExclusionsStore:", err);
    }
  }

  async refresh() {
    try {
      const pairs = await invoke<[string, string][]>("get_stats_exclusions");
      this.keys = new Set((pairs ?? []).map(([type, key]) => `${type}:${normalizeKey(type, key)}`));
    } catch (err) {
      console.error("Failed to load stats exclusions:", err);
    }
  }

  isExcluded(entityType: StatsEntityType, entityKey: string): boolean {
    return this.keys.has(`${entityType}:${normalizeKey(entityType, entityKey)}`);
  }

  getSongExclusionReason(song: {
    id: number | string;
    album?: string | null;
    artist?: string | null;
    album_artist?: string | null;
  }): "song" | "album" | "artist" | null {
    if (this.isExcluded("song", String(song.id))) {
      return "song";
    }
    if (song.album && this.isExcluded("album", song.album)) {
      return "album";
    }
    const artist = effectiveArtist(song.album_artist, song.artist);
    if (artist && this.isExcluded("artist", artist)) {
      return "artist";
    }
    return null;
  }

  isSongExcluded(song: {
    id: number | string;
    album?: string | null;
    artist?: string | null;
    album_artist?: string | null;
  }): boolean {
    return this.getSongExclusionReason(song) !== null;
  }

  async setExcluded(entityType: StatsEntityType, entityKey: string, excluded: boolean) {
    await invoke("set_stats_excluded", { entityType, entityKey, excluded });
    await this.refresh();
  }

  async toggle(entityType: StatsEntityType, entityKey: string) {
    await this.setExcluded(entityType, entityKey, !this.isExcluded(entityType, entityKey));
  }

  async toggleWithToast(entityType: StatsEntityType, entityKey: string, displayName?: string) {
    const excluded = !this.isExcluded(entityType, entityKey);
    await this.setExcluded(entityType, entityKey, excluded);
    const fallback =
      entityType === "album"
        ? i18n.t("collection.unknownAlbum")
        : entityType === "artist"
          ? i18n.t("collection.unknownArtist")
          : entityType === "song"
            ? songDisplayTitle({})
            : entityKey;
    const name = displayName || (entityKey ? entityKey : fallback);
    const message = excluded
      ? i18n.t("stats.excludedToast", { name })
      : i18n.t("stats.includedToast", { name });
    toastStore.show(message);
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
  }
}

export const statsExclusionsStore = new StatsExclusionsStore();

export async function toggleStatsExcluded(
  entityType: StatsEntityType,
  entityKey: string,
  displayName?: string,
) {
  return statsExclusionsStore.toggleWithToast(entityType, entityKey, displayName);
}
