import { failTaskWithError } from "./actionError";
import { collectionStore } from "../stores/collection.svelte";
import { contextStore, entitySubject } from "../stores/context.svelte";
import { i18n } from "../stores/i18n.svelte";
import { prefs } from "../stores/prefs.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { toastStore } from "../stores/toast.svelte";
import type { ArtistProfile, ExtendedArtworkResponse, Song } from "../types";

/** Canonical `tasksStore` identifier for an artist's combined enrichment task. */
export function artistEnrichmentTaskId(artistName: string): string {
  return `artist-enrichment-${artistName.toLowerCase()}`;
}

/** Canonical `tasksStore` identifier for an artist's details retrieval task. */
export function artistDetailsTaskId(artistName: string): string {
  return `artist-details-${artistName.toLowerCase()}`;
}

/** Canonical `tasksStore` identifier for an artist's image retrieval task. */
export function artistImageTaskId(artistName: string): string {
  return `artist-image-${artistName.toLowerCase()}`;
}

/**
 * True when an artist has a MusicBrainz artist ID either on its stored profile
 * or on any of its tracks.
 */
export function hasArtistMusicBrainzId(
  profile: ArtistProfile | undefined | null,
  songs: Song[],
): boolean {
  return (
    Boolean(profile?.musicbrainz_artist_id?.trim()) ||
    songs.some(
      (s) => (s.musicbrainz_artist_id ?? s.musicbrainz_album_artist_id ?? "").trim().length > 0,
    )
  );
}

/**
 * Force re-read an artist's tracks from disk, refresh local extended artwork (#761),
 * and refresh MusicBrainz/Wikipedia context (#23). Shows a success or error toast.
 */
export async function refreshArtistMetadata(
  artistName: string,
  songs: Song[],
  options: {
    refetchSongs?: () => Promise<Song[]>;
    onArtwork?: (artwork: ExtendedArtworkResponse) => void;
    shouldNotify?: () => boolean;
  } = {},
): Promise<boolean> {
  const shouldNotify = options.shouldNotify ?? (() => true);
  try {
    const songIds = songs.map((s) => s.id);
    if (songIds.length > 0) {
      await collectionStore.rescanSongs(songIds);
    }
    const currentSongs = options.refetchSongs ? await options.refetchSongs() : songs;
    const [artwork] = await Promise.all([
      collectionStore.getExtendedArtworkForArtist(artistName, true),
      contextStore.refresh(entitySubject("artist", artistName, currentSongs)),
    ]);
    options.onArtwork?.(artwork);
    if (shouldNotify()) {
      toastStore.show(
        i18n.t("artistDetail.refreshSuccess", {}, "Artist artwork and bio refreshed"),
      );
    }
    return true;
  } catch (err) {
    console.error("Failed to refresh artist:", err);
    if (shouldNotify()) {
      toastStore.show(i18n.t("artistDetail.refreshError"), "error");
    }
    return false;
  }
}

/**
 * Fetch MusicBrainz relations and external links for an artist (#1123),
 * reporting progress through `tasksStore`.
 */
export async function retrieveArtistDetailsTask(artistName: string): Promise<void> {
  if (!prefs.onlineEnabled) return;
  const taskId = artistDetailsTaskId(artistName);
  tasksStore.startTask({
    id: taskId,
    label: i18n.t("artistDetail.retrievingDetails", {}, "Retrieving artist details..."),
    taskName: i18n.t("artistDetail.retrieveArtistDetails", {}, "Retrieve artist details"),
    total: 1,
  });
  try {
    const result = await collectionStore.retrieveArtistDetails(artistName);
    const label =
      result.added_count > 1
        ? i18n.plural("artistDetail.retrieveDetailsSuccess", result.added_count)
        : i18n.t(
            "artistDetail.retrieveDetailsNoResults",
            {},
            "No additional details found on MusicBrainz",
          );
    tasksStore.completeTask(taskId, label);
  } catch (err) {
    console.error("Failed to retrieve artist details:", err);
    tasksStore.failTask(taskId, String(err));
  }
}

/**
 * Fetch photo, logo, and background artwork for an artist from fanart.tv
 * (or Wikidata fallback for the portrait) (#1127), reporting progress through `tasksStore`.
 */
export async function retrieveArtistImageTask(
  artistName: string,
  options: { overwriteSidecars?: boolean } = {},
): Promise<void> {
  if (!prefs.onlineEnabled) return;
  const taskId = artistImageTaskId(artistName);
  tasksStore.startTask({
    id: taskId,
    label: i18n.t("artistDetail.retrievingImage", {}, "Retrieving artist image..."),
    taskName: i18n.t("artistDetail.retrieveArtistImage", {}, "Retrieve artist image"),
    total: 1,
  });
  try {
    const result = options.overwriteSidecars
      ? await collectionStore.retrieveArtistImage(artistName, { overwriteSidecars: true })
      : await collectionStore.retrieveArtistImage(artistName);
    if (result.conflicting_sidecars && result.conflicting_sidecars.length > 0) {
      tasksStore.cancelTask(taskId);
      collectionStore.pendingSidecarOverwrite = {
        artistName,
        files: result.conflicting_sidecars,
      };
      return;
    }
    const label = result.uri
      ? result.source === "fanart"
        ? i18n.t(
            "artistDetail.retrieveImageSuccessFanart",
            {},
            "Artist image retrieved from fanart.tv",
          )
        : i18n.t(
            "artistDetail.retrieveImageSuccessWikidata",
            {},
            "Artist image retrieved from Wikidata",
          )
      : result.logo_uri || result.background_uri
        ? i18n.t(
            "artistDetail.retrieveArtworkSuccessFanart",
            {},
            "Artist artwork retrieved from fanart.tv",
          )
        : i18n.t("artistDetail.retrieveImageNoResults", {}, "No artist image found");
    tasksStore.completeTask(taskId, label);
  } catch (err) {
    console.error("Failed to retrieve artist image:", err);
    tasksStore.failTask(taskId, String(err));
  }
}

/** True when an image type enabled in Settings hasn't been attempted for the artist yet (#1276),
 * including a logo or background for artists fetched before those existed. */
export function hasMissingArtistImages(profile: ArtistProfile | undefined | null): boolean {
  return (
    (prefs.fanartFetchPhoto && !profile?.image_fetched) ||
    (prefs.fanartFetchLogo && !profile?.logo_fetched) ||
    (prefs.fanartFetchBackground && !profile?.background_fetched)
  );
}

/** Fetches an artist's links, summary and images as one task in the task list. */
export async function retrieveAllArtistInfo(
  artistName: string,
  infoSubject: Parameters<typeof contextStore.refresh>[0],
): Promise<void> {
  const taskId = artistEnrichmentTaskId(artistName);
  const taskName = i18n.t("artistDetail.retrievingArtistTask", {}, "Retrieving artist information");
  tasksStore.startTask({
    id: taskId,
    label: i18n.t("artistDetail.retrievingDetails", {}, "Retrieving artist details..."),
    taskName,
    total: 3,
  });

  try {
    // Step 1: MusicBrainz relations & links
    await collectionStore.retrieveArtistDetails(artistName).catch((e) => {
      console.warn("Failed to retrieve artist details:", e);
    });

    // Step 2: Wikipedia summary & context
    tasksStore.updateTask(taskId, {
      current: 1,
      label: i18n.t("artistDetail.retrievingBio", {}, "Retrieving artist summary..."),
    });
    await contextStore.refresh(infoSubject).catch((e) => {
      console.warn("Failed to retrieve artist context:", e);
    });

    // Step 3: Artist portrait image
    tasksStore.updateTask(taskId, {
      current: 2,
      label: i18n.t("artistDetail.retrievingImage", {}, "Retrieving artist image..."),
    });
    await collectionStore.retrieveArtistImage(artistName, { onlyMissing: true }).catch((e) => {
      console.warn("Failed to retrieve artist image:", e);
    });

    tasksStore.completeTask(
      taskId,
      i18n.t("artistDetail.enrichmentComplete", {}, "Artist information retrieved"),
    );
  } catch (err) {
    failTaskWithError(taskId, i18n.t("actionErrors.retrieveArtist"), err);
  }
}
