import { collectionStore } from "../stores/collection.svelte";
import { i18n } from "../stores/i18n.svelte";
import { prefs } from "../stores/prefs.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { toastStore } from "../stores/toast.svelte";
import { showError } from "./actionError";
import type { Song } from "../types";

/** Canonical `tasksStore` identifier for an album's enrichment task. */
export function albumEnrichmentTaskId(albumName: string): string {
  return `album-enrichment-${albumName.toLowerCase()}`;
}

/** First non-empty MusicBrainz release group ID found across an album's tracks. */
export function findReleaseGroupMbid(songs: Song[]): string {
  return (
    songs.map((s) => (s.musicbrainz_release_group_id ?? "").trim()).find((id) => id.length > 0) ??
    ""
  );
}

/**
 * Fetch fanart.tv cover and disc art (#1277). Returns true when new disc art arrived
 * so callers displaying a cover stack can bypass its cache. Failures only warn because
 * art is a bonus on top of album metadata details.
 */
export async function retrieveAlbumArt(
  albumName: string,
  options: { onlyMissing: boolean; albumKey?: string | null },
): Promise<boolean> {
  if (!prefs.onlineEnabled) return false;
  try {
    const result = await collectionStore.retrieveAlbumArt(albumName, options);
    return Boolean(result.disc_uri);
  } catch (e) {
    console.warn("Failed to retrieve album art:", e);
    return false;
  }
}

/**
 * Fetch MusicBrainz/external links and fanart.tv artwork for an album, reporting progress
 * through `tasksStore`. When `auto` is true, only missing enabled art types are attempted
 * and failures are logged quietly instead of surfacing a failed task.
 */
export async function retrieveAlbumDetailsTask(
  albumName: string,
  albumKey: string | null | undefined,
  options: { auto?: boolean } = {},
): Promise<{ discArtUpdated: boolean }> {
  const auto = options.auto ?? false;
  const taskId = albumEnrichmentTaskId(albumName);
  tasksStore.startTask({
    id: taskId,
    label: i18n.t("albumDetail.retrievingDetails", {}, "Retrieving album details..."),
    taskName: i18n.t("albumDetail.retrievingAlbumTask", {}, "Retrieving album information"),
    total: 1,
  });
  try {
    const result = await collectionStore.retrieveAlbumDetails(albumName, albumKey);
    const label =
      result.added_count > 1
        ? i18n.plural("albumDetail.retrieveDetailsSuccess", result.added_count)
        : i18n.t(
            "albumDetail.retrieveDetailsNoResults",
            {},
            "No additional details found on MusicBrainz",
          );
    const discArtUpdated = await retrieveAlbumArt(albumName, { onlyMissing: auto, albumKey });
    tasksStore.completeTask(taskId, label);
    return { discArtUpdated };
  } catch (err) {
    if (auto) {
      console.warn("Automatic album details retrieval failed:", err);
      tasksStore.clearTask(taskId);
    } else {
      console.error("Failed to retrieve album details:", err);
      tasksStore.failTask(taskId, String(err));
    }
    return { discArtUpdated: false };
  }
}

/**
 * Force re-read an album's tracks from disk, bypassing the mtime-skip a normal scan uses
 * (#956). Shows a success or error toast; returns true when the rescan succeeded.
 */
export async function refreshAlbumMetadata(
  songIds: number[],
  options: { shouldNotify?: () => boolean } = {},
): Promise<boolean> {
  const shouldNotify = options.shouldNotify ?? (() => true);
  try {
    await collectionStore.rescanSongs(songIds);
    if (shouldNotify()) {
      toastStore.show(
        i18n.t("albumDetail.refreshSuccess", {}, "Album metadata and artwork refreshed"),
      );
    }
    return true;
  } catch (err) {
    if (shouldNotify()) {
      showError(i18n.t("actionErrors.refreshAlbum"), err);
    } else {
      console.error("Failed to refresh album:", err);
    }
    return false;
  }
}
