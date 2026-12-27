import { smartBuilderStore } from "../stores/smartBuilder.svelte";
import { songDisplayTitle } from "./songTitle";
import { albumSongsToQueue } from "./artist";
import { invoke } from "@tauri-apps/api/core";
import {
  isLiveSong,
  type AlbumItem,
  type AutoPlaylistItem,
  type Playlist,
  type PlaylistItem,
  type PlaylistKind,
  type QueuePopulationMode,
  type Song,
} from "../types";
import { i18n } from "../stores/i18n.svelte";
import { navigationStore, type AutoPlaylistRef } from "../stores/navigation.svelte";
import { withFailureToast, showError } from "./actionError";
import { countryDisplayName } from "./country";
import { getLanguageDisplayName } from "./language";
import { formatBpmRange, toTitleCase } from "./formatters";
import { parseSearchRules } from "./filterParser";
import type { PlaylistCardThemeKind } from "./playlistCardTheme";
import { playerStore } from "../stores/player.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { toastStore } from "../stores/toast.svelte";

export function getPopulationModeSuffix(
  mode: QueuePopulationMode | string | undefined | null,
): string {
  switch (mode) {
    case "favourites":
      return i18n.t("playlists.populationModeFavourites");
    case "familiar":
      return i18n.t("playlists.populationModeFamiliar");
    case "discover":
      return i18n.t("playlists.populationModeDiscover");
    case "deep_cuts":
      return i18n.t("playlists.populationModeDeepCuts");
    default:
      return "";
  }
}

// BPM auto-playlists are our own fixed category labels (like Favourites/Recently
// Added/History), not user library data (unlike genre/decade), so their display
// name must come from i18n rather than the English name the backend stores as
// dynamic_spec's playlists.name — this maps each bucket's dynamic_spec suffix
// (e.g. "60-90") to its i18n key. Mirrors src-tauri/src/playlist/tempo_buckets.rs's TEMPO_BUCKETS.
const BPM_RANGE_TO_I18N_KEY: Record<string, string> = {
  "0-60": "bpmSlow",
  "60-90": "bpmDownTempo",
  "90-115": "bpmMidTempo",
  "115-130": "bpmUptempo",
  "130-150": "bpmHighEnergy",
  "150-": "bpmExtreme",
};

/**
 * Localizes a BPM auto-playlist's bucket name from its `dynamic_spec`
 * (e.g. `"bpmrange:60-90"`), falling back to `fallbackName` (the raw,
 * English playlist row name) for specs that don't map to a known bucket.
 */
export function getBpmBucketLabel(
  dynamicSpec: string | undefined | null,
  fallbackName: string,
): string {
  const bpmRange = dynamicSpec?.startsWith("bpmrange:")
    ? dynamicSpec.slice("bpmrange:".length)
    : undefined;
  const bpmKey = bpmRange !== undefined ? BPM_RANGE_TO_I18N_KEY[bpmRange] : undefined;
  return bpmKey ? i18n.t(`playlists.${bpmKey}`) : fallbackName;
}

// The Moment Mix row's `name` is the English bucket name the backend stores
// (src-tauri/src/playlist/auto_sync.rs's `daypart_bucket_for_hour`), so its label
// comes from i18n, keyed by the bucket id in `dynamic_spec`
// ("daypart:<bucket>:<local-date>:<resolved-name>").
const DAYPART_BUCKET_TO_I18N_KEY: Record<string, string> = {
  morning: "daypartMorning",
  afternoon: "daypartAfternoon",
  evening: "daypartEvening",
  latenight: "daypartLateNight",
};

/** The one place that knows the Moment Mix spec layout. `genre` is "" for the random-fill fallback. */
function parseDaypartSpec(
  dynamicSpec: string | undefined | null,
): { bucket: string; genre: string } | null {
  if (!dynamicSpec?.startsWith("daypart:")) return null;
  const [, bucket, , ...genreParts] = dynamicSpec.split(":");
  return { bucket, genre: genreParts.join(":").trim() };
}

/** Localizes a Moment Mix playlist's name from its `dynamic_spec`, falling back to `fallbackName`. */
export function getDaypartMixLabel(
  dynamicSpec: string | undefined | null,
  fallbackName: string,
): string {
  const parsed = parseDaypartSpec(dynamicSpec);
  const key = parsed ? DAYPART_BUCKET_TO_I18N_KEY[parsed.bucket] : undefined;
  return key ? i18n.t(`playlists.${key}`) : fallbackName;
}

/**
 * What a Moment Mix was built from, ready to show: the genre grouping the backend picked, or
 * "Explore Your Library" when it fell back to a random fill. Returns `null` for a spec that
 * isn't a Moment Mix.
 */
export function getDaypartMixSourceLabel(dynamicSpec: string | undefined | null): string | null {
  const parsed = parseDaypartSpec(dynamicSpec);
  return parsed ? parsed.genre || i18n.t("home.exploreLibrary") : null;
}

/**
 * Extracts a display-ready decade number from a spec or label like `"1970s"`,
 * `"1970"`, or `"70s"`. Returns `"70"` for 1910–1999 and the 4-digit decade
 * (`"1900"`, `"2000"`, `"2010"`, `"2020"`) for all others, or `null` if unparseable.
 */
export function extractDecadeNumber(specOrLabel: string | undefined | null): string | null {
  if (!specOrLabel) return null;
  const clean = specOrLabel
    .trim()
    .replace(/^decade:/i, "")
    .replace(/s$/i, "");
  if (!/^\d{2,4}$/.test(clean)) return null;
  const parsed = parseInt(clean, 10);
  if (Number.isNaN(parsed)) return null;
  if (clean.length <= 2) {
    return String(Math.floor(parsed / 10) * 10);
  }
  const decadeStart = Math.floor(parsed / 10) * 10;
  if (decadeStart >= 1910 && decadeStart <= 1999) {
    return String(decadeStart - 1900);
  }
  return String(decadeStart);
}

/**
 * Localizes a decade auto-playlist's display name (e.g. `"1970s"` -> `"70s"` in EN,
 * `"Années 70"` in FR), falling back to `specOrLabel` if unparseable.
 */
export function getDecadeDisplayLabel(specOrLabel: string | undefined | null): string {
  const raw = specOrLabel?.trim().replace(/^decade:/i, "") ?? "";
  const decade = extractDecadeNumber(raw);
  if (!decade) return raw;
  return i18n.t("playlists.decadeAutoPlaylistTitle", { decade }, `${decade}s`);
}

/**
 * Resolves the localized display label for an auto-playlist card or row,
 * preferring the backing playlist row's display name when materialized.
 */
export function resolveAutoPlaylistLabel(opts: {
  kind: string;
  label: string;
  selector?: string;
  playlistId?: number;
  playlists?: Playlist[];
}): string {
  if (hasBackingRow(opts.kind) && opts.playlistId !== undefined) {
    const pl = opts.playlists?.find((p) => p.id === opts.playlistId);
    if (pl) return getPlaylistDisplayName(pl);
  }
  if (opts.kind === "language") return getLanguageDisplayName(opts.selector || opts.label);
  if (opts.kind === "country") {
    return countryDisplayName(opts.selector, i18n.currentLocale) || opts.label;
  }
  if (opts.kind === "decade") return getDecadeDisplayLabel(opts.selector || opts.label);
  if (opts.kind === "daypart") return opts.label || i18n.t("playlists.daypartAutoPlaylist");
  return opts.kind === "artist_tag" ? toTitleCase(opts.label) : opts.label;
}

export function getPlaylistDisplayName(
  playlist:
    | Playlist
    | {
        name: string;
        is_queue?: boolean;
        population_mode?: QueuePopulationMode;
        dynamic_enabled?: boolean;
        dynamic_spec?: string;
        kind?: PlaylistKind;
      }
    | undefined
    | null,
): string {
  if (!playlist || !playlist.name) return "";
  // The built-in Queue is stored under the English name "Queue"; its label comes from i18n.
  if (playlist.is_queue) return i18n.t("playerBar.queueTitle", {}, "Queue");
  // Genre auto-playlists (#548) are keyed one row per curated tag, so
  // `name` is already the plain display name — no per-spec label
  // derivation needed here the way the old bare-genre-string convention
  // required (a chip's own card already exists separately, so there's
  // nothing to strip a parent's name out of).
  let baseName = getDaypartMixLabel(
    playlist.dynamic_spec,
    getBpmBucketLabel(playlist.dynamic_spec, playlist.name),
  );
  if (playlist.kind !== "smart") {
    if (playlist.dynamic_spec?.startsWith("language:")) {
      const code = playlist.dynamic_spec.replace(/^language:/, "");
      baseName = getLanguageDisplayName(code) || playlist.name;
    }
    if (playlist.dynamic_spec?.startsWith("artistcountry:")) {
      const code = playlist.dynamic_spec.replace(/^artistcountry:/, "");
      baseName = countryDisplayName(code, i18n.currentLocale) || playlist.name;
    }
    if (playlist.dynamic_spec?.startsWith("decade:")) {
      baseName = getDecadeDisplayLabel(playlist.dynamic_spec) || playlist.name;
    }
    if (playlist.dynamic_spec === "missingmeta") {
      baseName = i18n.t("playlists.missingMetadataAutoPlaylist", {}, playlist.name);
    }
    if (playlist.dynamic_spec === "missingmbid") {
      baseName = i18n.t("playlists.missingMusicBrainzTitle", {}, playlist.name);
    }
  }
  // Missing Metadata (#367) is a diagnostic singleton, not a library-data
  // category — a population-mode suffix ("Missing Metadata (Favourites)")
  // wouldn't mean anything useful, so it's excluded. Smart Playlists carry
  // the suffix like the auto categories: they have mode tabs of their own.
  if (
    !playlist.dynamic_enabled ||
    playlist.dynamic_spec === "missingmeta" ||
    playlist.dynamic_spec === "missingmbid"
  ) {
    return baseName;
  }
  const suffix = getPopulationModeSuffix(playlist.population_mode);
  return suffix
    ? i18n.t("playlists.populationModeTitleFormat", { base: baseName, suffix })
    : baseName;
}

/**
 * Replace the built-in Queue with `songIds` and start playback at `startIndex`.
 * Uses the localized Queue display name and, by default, selects and navigates
 * to the Queue view.
 */
export async function playInQueue(
  songIds: number[],
  startIndex = 0,
  options: { clearShuffle?: boolean; navigate?: boolean } = {},
): Promise<void> {
  if (songIds.length === 0) return;
  const { clearShuffle = false, navigate = true } = options;
  await withFailureToast("play", i18n.t("playerBar.queueTitle"), async () => {
    const queuePl = await playlistsStore.requireQueue();
    if (clearShuffle) {
      await playerStore.setShuffleMode("off");
    }
    await playerStore.playSongs(
      songIds,
      startIndex,
      queuePl.id,
      undefined,
      getPlaylistDisplayName(queuePl),
    );
    if (navigate) {
      await playlistsStore.selectPlaylist(queuePl.id);
      navigationStore.viewPlaylist(queuePl.id);
    }
  });
}

/**
 * Queues an album into the main Queue playlist and starts playback.
 * Shared double-click action for AlbumCard and AlbumRowCard.
 */
export async function queueAlbumAsPlaylist(album: AlbumItem): Promise<void> {
  const albumName = album.album || i18n.t("collection.unknownAlbum");
  await withFailureToast("play", albumName, async () => {
    const songs = await invoke<Song[]>("get_songs_by_album", {
      album: album.album || "",
      albumKey: album.album_key ?? undefined,
    });
    const songIds = albumSongsToQueue(songs).map((s) => s.id);
    if (songIds.length > 0) {
      const queuePl = await playlistsStore.requireQueue();
      await playerStore.playSongs(songIds, 0, queuePl.id, undefined, albumName);
    }
  });
}

export async function queueArtistAsPlaylist(artistName: string): Promise<void> {
  const name = artistName || i18n.t("collection.unknownArtist");
  await withFailureToast("play", name, async () => {
    const songs = await invoke<Song[]>("get_songs_by_artist", { artist: artistName || "" });
    const playable = songs.filter((s) => !s.not_included && !s.unavailable);
    if (playable.length > 0) {
      const queuePl = await playlistsStore.requireQueue();
      await playerStore.setShuffleMode("off");
      await playerStore.playSongs(
        playable.map((s) => s.id),
        0,
        queuePl?.id,
        undefined,
        name,
      );
    }
  });
}

/** Adds songs to the Queue and toasts the outcome, success or failure, under `name`. */
export async function addSongIdsToQueueWithToast(songIds: number[], name: string): Promise<void> {
  if (songIds.length === 0) return;
  await withFailureToast("queue", name, async () => {
    await playlistsStore.addSongsToQueue(songIds);
    toastStore.show(i18n.t("playlists.addedToQueueSuccess", { name }, `Added ${name} to Queue`));
  });
}

export async function addSongsToQueueWithToast(songs: Song[], name: string): Promise<void> {
  const playable = songs.filter((s) => !s.not_included && !s.unavailable);
  await addSongIdsToQueueWithToast(
    playable.map((s) => s.id),
    name,
  );
}

export async function addArtistToQueue(artistName: string): Promise<void> {
  const name = artistName || i18n.t("collection.unknownArtist");
  await withFailureToast("queue", name, async () => {
    const songs = await invoke<Song[]>("get_songs_by_artist", { artist: artistName || "" });
    await addSongsToQueueWithToast(songs, name);
  });
}

export async function startSongRadio(song: Song): Promise<void> {
  try {
    await playerStore.startRadio({ type: "song", songId: song.id });
  } catch (err) {
    showError(i18n.t("actionErrors.startRadio", { name: songDisplayTitle(song) }), err);
  }
}

export async function startArtistRadio(artistName: string): Promise<void> {
  try {
    await playerStore.startRadio({ type: "artist", artist: artistName });
  } catch (err) {
    showError(i18n.t("actionErrors.startRadio", { name: artistName }), err);
  }
}

export async function queuePlaylistAsPlaylist(playlist: Playlist): Promise<void> {
  const name = getPlaylistDisplayName(playlist);
  await withFailureToast("play", name, async () => {
    const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId: playlist.id });
    const playable = items
      .filter((t) => t.song && !t.song.not_included && !t.song.unavailable)
      .map((t) => t.song as Song);
    if (playable.length > 0) {
      const queuePl = await playlistsStore.requireQueue();
      await playerStore.setShuffleMode("off");
      await playerStore.playSongs(
        playable.map((s) => s.id),
        0,
        queuePl?.id,
        undefined,
        name,
      );
    }
  });
}

export async function addPlaylistToQueue(playlist: Playlist): Promise<void> {
  const name = getPlaylistDisplayName(playlist);
  await withFailureToast("queue", name, async () => {
    const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId: playlist.id });
    const songs = items.filter((t) => !!t.song).map((t) => t.song as Song);
    await addSongsToQueueWithToast(songs, name);
  });
}

export async function fetchAutoPlaylistSongs(ap: AutoPlaylistItem): Promise<Song[]> {
  const { kind, selector, playlistId } = ap;
  if (
    (kind === "genre" ||
      kind === "decade" ||
      kind === "bpm" ||
      kind === "artist_tag" ||
      kind === "language" ||
      kind === "country" ||
      kind === "missing_metadata" ||
      kind === "missing_musicbrainz" ||
      kind === "daypart") &&
    playlistId !== undefined
  ) {
    const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId });
    return items
      .filter((item) => !!item.song && !item.song.not_included && !item.song.unavailable)
      .map((item) => item.song as Song);
  }
  let songs: Song[] = [];
  if (kind === "favourites") songs = await invoke<Song[]>("get_favourite_songs");
  else if (kind === "recently_added")
    songs = await invoke<Song[]>("get_recently_added_songs", { limit: 50 });
  else if (kind === "most_played")
    songs = await invoke<Song[]>("get_most_played_songs", { limit: 50 });
  else if (kind === "history")
    songs = await invoke<Song[]>("get_recently_played_songs", { limit: 100 });
  else if (kind === "decade")
    songs = await invoke<Song[]>("get_songs_by_decade", { decade: selector ?? "", limit: 50 });
  else if (kind === "bpm")
    songs = await invoke<Song[]>("get_songs_by_bpm", { spec: selector ?? "", limit: 50 });
  else if (kind === "artist_tag")
    songs = await invoke<Song[]>("get_songs_by_artist_tag", { tag: selector ?? "", limit: 500 });
  else if (kind === "language")
    songs = await invoke<Song[]>("get_songs_by_language", { language: selector ?? "", limit: 500 });
  else if (kind === "country")
    songs = await invoke<Song[]>("get_songs_by_artist_country", {
      country: selector ?? "",
      limit: 500,
    });
  else
    songs = await invoke<Song[]>("get_songs_by_curated_tag", {
      tagName: selector ?? "",
      limit: 500,
    });
  return songs.filter((s) => !s.not_included && !s.unavailable);
}

export async function queueAutoPlaylistAsPlaylist(
  ap: AutoPlaylistItem,
  label: string,
): Promise<void> {
  await withFailureToast("play", label, async () => {
    const playable = await fetchAutoPlaylistSongs(ap);
    if (playable.length > 0) {
      const queuePl = await playlistsStore.requireQueue();
      await playerStore.setShuffleMode("off");
      await playerStore.playSongs(
        playable.map((s) => s.id),
        0,
        queuePl?.id,
        undefined,
        label,
      );
    }
  });
}

export async function addAutoPlaylistToQueue(ap: AutoPlaylistItem, label: string): Promise<void> {
  await withFailureToast("queue", label, async () => {
    const playable = await fetchAutoPlaylistSongs(ap);
    await addSongIdsToQueueWithToast(
      playable.map((s) => s.id),
      label,
    );
  });
}

/** True for a Queue row Auto Continue appended (#1235) — the backend tags it `{"autoContinue":true}`. */
export function isAutoContinueItem(item: PlaylistItem): boolean {
  if (!item.additional_metadata) return false;
  try {
    return JSON.parse(item.additional_metadata)?.autoContinue === true;
  } catch {
    return false;
  }
}

/**
 * UUIDs of the rows where a run of Auto Continue songs starts, in playlist
 * order — the Queue draws its "Auto Continue" divider above each one.
 */
export function autoContinueRunStarts(items: PlaylistItem[]): Set<string> {
  const starts = new Set<string>();
  let previousWasAuto = false;
  for (const item of items) {
    const auto = isAutoContinueItem(item);
    if (auto && !previousWasAuto) starts.add(item.uuid);
    previousWasAuto = auto;
  }
  return starts;
}

/**
 * UI capabilities for a playlist kind, so views branch on capabilities rather
 * than overlapping kind booleans.
 */
export interface PlaylistCapabilities {
  isQueue: boolean;
  usesLocalSort: boolean;
  renamable: boolean;
  pinnableToHome: boolean;
  shareable: boolean;
  deletable: boolean;
  /** Can go on a device: offered in device sync and Add to device, and has
   * a size limit (which only exists to fit a device). The backend enforces
   * the same rule (`PlaylistKind::syncs_to_devices`). */
  syncsToDevices: boolean;
  canMakeActive: boolean;
  showsAutoContinue: boolean;
  canSaveAsCustom: boolean;
  showsGenreHeader: boolean;
  showsPopulationMode: boolean;
  showsStationUpdated: boolean;
  artworkStyle: "queue" | "smart" | "mosaic";
  refreshable: boolean;
  editableDefinition: "smart" | "station_list" | null;
  /** Rows are radio stations, shown in `StationPlaylistTable`. */
  usesStationTable: boolean;
  /** Its songs are the user's to order and remove; a dynamic playlist's follow its definition. */
  reorderable: boolean;
}

const PLAYLIST_CAPABILITIES: Record<PlaylistKind, Omit<PlaylistCapabilities, "reorderable">> = {
  queue: {
    isQueue: true,
    usesLocalSort: true,
    renamable: false,
    pinnableToHome: false,
    shareable: false,
    deletable: false,
    syncsToDevices: false,
    canMakeActive: false,
    showsAutoContinue: true,
    canSaveAsCustom: true,
    showsGenreHeader: false,
    showsPopulationMode: false,
    showsStationUpdated: false,
    artworkStyle: "queue",
    refreshable: false,
    editableDefinition: null,
    usesStationTable: false,
  },
  custom: {
    isQueue: false,
    usesLocalSort: false,
    renamable: true,
    pinnableToHome: true,
    shareable: true,
    deletable: true,
    syncsToDevices: true,
    canMakeActive: true,
    showsAutoContinue: false,
    canSaveAsCustom: false,
    showsGenreHeader: true,
    showsPopulationMode: false,
    showsStationUpdated: false,
    artworkStyle: "mosaic",
    refreshable: false,
    editableDefinition: null,
    usesStationTable: false,
  },
  smart: {
    isQueue: false,
    usesLocalSort: false,
    renamable: true,
    pinnableToHome: true,
    shareable: true,
    deletable: true,
    syncsToDevices: true,
    canMakeActive: false,
    showsAutoContinue: false,
    canSaveAsCustom: false,
    showsGenreHeader: true,
    showsPopulationMode: true,
    showsStationUpdated: false,
    artworkStyle: "smart",
    refreshable: true,
    editableDefinition: "smart",
    usesStationTable: false,
  },
  system_auto: {
    isQueue: false,
    usesLocalSort: false,
    renamable: true,
    pinnableToHome: true,
    shareable: true,
    deletable: true,
    syncsToDevices: true,
    canMakeActive: false,
    showsAutoContinue: false,
    canSaveAsCustom: false,
    showsGenreHeader: true,
    showsPopulationMode: false,
    showsStationUpdated: false,
    artworkStyle: "mosaic",
    refreshable: false,
    editableDefinition: null,
    usesStationTable: false,
  },
  station_list: {
    isQueue: false,
    usesLocalSort: false,
    renamable: true,
    // Stations live on Internet Radio; Home is for the local library (#2470).
    pinnableToHome: false,
    shareable: true,
    deletable: true,
    // Streams can't be copied to a device.
    syncsToDevices: false,
    canMakeActive: false,
    showsAutoContinue: false,
    canSaveAsCustom: false,
    showsGenreHeader: false,
    showsPopulationMode: false,
    showsStationUpdated: true,
    artworkStyle: "mosaic",
    refreshable: true,
    editableDefinition: "station_list",
    usesStationTable: true,
  },
};

const EMPTY_CAPABILITIES: PlaylistCapabilities = {
  isQueue: false,
  usesLocalSort: false,
  renamable: false,
  pinnableToHome: false,
  shareable: false,
  deletable: false,
  syncsToDevices: false,
  canMakeActive: false,
  showsAutoContinue: false,
  canSaveAsCustom: false,
  showsGenreHeader: false,
  showsPopulationMode: false,
  showsStationUpdated: false,
  artworkStyle: "mosaic",
  refreshable: false,
  editableDefinition: null,
  usesStationTable: false,
  reorderable: false,
};

export function getPlaylistCapabilities(
  playlistOrKind: PlaylistKind | Pick<Playlist, "kind" | "dynamic_enabled"> | undefined,
): PlaylistCapabilities {
  if (!playlistOrKind) return EMPTY_CAPABILITIES;
  const kind = typeof playlistOrKind === "string" ? playlistOrKind : playlistOrKind.kind;
  const base = {
    ...PLAYLIST_CAPABILITIES[kind],
    reorderable: typeof playlistOrKind === "string" || !playlistOrKind.dynamic_enabled,
  };
  if (
    typeof playlistOrKind !== "string" &&
    kind === "station_list" &&
    !playlistOrKind.dynamic_enabled
  ) {
    return {
      ...base,
      showsStationUpdated: false,
      refreshable: false,
      editableDefinition: null,
    };
  }
  return base;
}

/**
 * True if a playlist is a radio station list (either a dynamic `radio:...`
 * list or a static/file-backed playlist containing live radio stations).
 */
export function isStationList(playlist: Pick<Playlist, "kind">): boolean {
  return playlist.kind === "station_list";
}

/** True for a song item whose library song is gone (deleted, or never matched on import): the
 * backend renders it from a metadata snapshot with no song id, and only these can be relinked. */
export function isPlaylistItemMissing(item: PlaylistItem): boolean {
  return item.item_type === "song" && !item.song?.id;
}

/** True when the item can't be played: its file is gone or it has no song at all. Live radio
 * streams aren't files, so a past stream hiccup doesn't count against one. */
export function isPlaylistItemUnavailable(item: PlaylistItem): boolean {
  // Id 0 is a title remembered for an item with no library row to play.
  if (!item.song?.id) return true;
  if (isLiveSong(item.song)) return false;
  return item.song.unavailable === true;
}

/** Why an unavailable item is greyed out, for its tooltip. */
export function unavailablePlaylistItemReason(item: PlaylistItem): string {
  return i18n.t(
    isPlaylistItemMissing(item) ? "playlists.notInLibraryTooltip" : "playlists.fileNotFoundTooltip",
  );
}

/** Opens the Smart Playlist Builder on an existing smart playlist. */
export function openSmartPlaylistEditor(playlist: Playlist): void {
  const rules = parseSearchRules((playlist.dynamic_spec ?? "").replace(/;/g, " "));
  smartBuilderStore.open(rules, {
    id: playlist.id,
    name: playlist.name,
    populationMode: playlist.population_mode ?? "all",
  });
}

/**
 * Formats a playlist's item count using "stations" for radio station lists and
 * "songs" for regular/smart playlists.
 */
export function formatPlaylistItemCount(
  playlist: Pick<Playlist, "kind"> | undefined,
  count: number,
): string {
  if (playlist && isStationList(playlist)) {
    return i18n.t("radio.stationCount", { count });
  }
  return i18n.plural("playlists.songsCount", count);
}

/**
 * True if a playlist is a user-authored Smart Playlist rather than a system
 * auto-playlist or a radio station list.
 */
export function isSmartPlaylist(playlist: Pick<Playlist, "kind">): boolean {
  return playlist.kind === "smart";
}

/**
 * True if a playlist is a system-managed auto-playlist row.
 */
export function isSystemAutoPlaylist(playlist: Pick<Playlist, "kind">): boolean {
  return playlist.kind === "system_auto";
}

/**
 * Derives an {@link AutoPlaylistRef} from a materialized system auto-playlist
 * row's `dynamic_spec`, or `null` for regular custom playlists and user-authored
 * Smart Playlists.
 */
export function autoPlaylistRefFromPlaylist(playlist: Playlist): AutoPlaylistRef | null {
  if (!isSystemAutoPlaylist(playlist)) return null;
  const spec = playlist.dynamic_spec;
  const base = { playlistId: playlist.id, updated: playlist.updated };
  if (spec?.startsWith("decade:")) {
    return { kind: "decade", selector: spec.slice("decade:".length), ...base };
  }
  if (spec?.startsWith("bpmrange:")) {
    return { kind: "bpm", selector: spec.slice("bpmrange:".length), ...base };
  }
  if (spec?.startsWith("artisttag:")) {
    return { kind: "artist_tag", selector: spec.slice("artisttag:".length), ...base };
  }
  if (spec?.startsWith("language:")) {
    return { kind: "language", selector: spec.slice("language:".length), ...base };
  }
  if (spec?.startsWith("artistcountry:")) {
    return { kind: "country", selector: spec.slice("artistcountry:".length), ...base };
  }
  if (spec === "missingmeta") {
    return { kind: "missing_metadata", ...base };
  }
  if (spec === "missingmbid") {
    return { kind: "missing_musicbrainz", ...base };
  }
  if (spec?.startsWith("daypart:")) {
    return { kind: "daypart", ...base };
  }
  const genre = spec ? (spec.startsWith("tag:") ? spec.slice("tag:".length) : spec) : playlist.name;
  return { kind: "genre", selector: genre, ...base };
}

/**
 * Auto-playlist kinds that are backed by a materialized `playlists` row, so they carry an
 * `updated` stamp, a Refresh action and a display name taken from the row. Favourites, Recently
 * Added, Most Played and History are computed live and have no row.
 */
const ROW_BACKED_KINDS: ReadonlySet<string> = new Set([
  "genre",
  "decade",
  "bpm",
  "artist_tag",
  "missing_metadata",
  "missing_musicbrainz",
  "daypart",
  "language",
  "country",
]);

/** Row-backed kinds whose songs come straight from the row, so they also offer a fill mode. The
 * two Missing-* kinds are excluded: a fill mode means nothing for a diagnostic list. */
const FILL_MODE_KINDS: ReadonlySet<string> = new Set([
  "genre",
  "decade",
  "bpm",
  "artist_tag",
  "daypart",
  "language",
  "country",
]);

export function hasBackingRow(kind: string): boolean {
  return ROW_BACKED_KINDS.has(kind);
}

export function hasFillMode(kind: string): boolean {
  return FILL_MODE_KINDS.has(kind);
}

/**
 * Fetches the songs used to build cover art for an auto-playlist card or row.
 * Row-backed fill-mode kinds read their materialized tracks; dynamic kinds
 * query their respective backend song list.
 */
export async function fetchAutoPlaylistCoverSongs({
  kind,
  selector,
  playlistId,
}: {
  kind:
    | "favourites"
    | "recently_added"
    | "most_played"
    | "history"
    | "genre"
    | "decade"
    | "bpm"
    | "artist_tag"
    | "missing_metadata"
    | "missing_musicbrainz"
    | "daypart"
    | "language"
    | "country";
  selector?: string;
  playlistId?: number;
}): Promise<Song[]> {
  if (hasFillMode(kind) && playlistId !== undefined) {
    const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId });
    return (items ?? []).filter((item) => !!item.song).map((item) => item.song as Song);
  }
  switch (kind) {
    case "daypart":
      return [];
    case "missing_musicbrainz":
      if (playlistId !== undefined) {
        const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId });
        return (items ?? []).filter((item) => !!item.song).map((item) => item.song as Song);
      }
      return invoke<Song[]>("get_songs_missing_musicbrainz_id", { limit: 50 });
    case "missing_metadata":
      if (playlistId !== undefined) {
        const items = await invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId });
        return (items ?? []).filter((item) => !!item.song).map((item) => item.song as Song);
      }
      return invoke<Song[]>("get_songs_missing_metadata", { limit: 50 });
    case "favourites":
      return invoke<Song[]>("get_favourite_songs");
    case "recently_added":
      return invoke<Song[]>("get_recently_added_songs", { limit: 50 });
    case "most_played":
      return invoke<Song[]>("get_most_played_songs", { limit: 50 });
    case "history":
      return invoke<Song[]>("get_recently_played_songs", { limit: 50 });
    case "decade":
      return invoke<Song[]>("get_songs_by_decade", { decade: selector ?? "", limit: 50 });
    case "bpm":
      return invoke<Song[]>("get_songs_by_bpm", { spec: selector ?? "", limit: 50 });
    case "artist_tag":
      return invoke<Song[]>("get_songs_by_artist_tag", { tag: selector ?? "", limit: 50 });
    case "country":
      return invoke<Song[]>("get_songs_by_artist_country", {
        country: selector ?? "",
        limit: 50,
      });
    case "language":
      return invoke<Song[]>("get_songs_by_language", { language: selector ?? "", limit: 50 });
    default:
      return invoke<Song[]>("get_songs_by_curated_tag", { tagName: selector ?? "", limit: 50 });
  }
}

/** Localized type subtitle for an auto-playlist card or search result. */
export function getAutoPlaylistSubtitle(ref: Pick<AutoPlaylistRef, "kind" | "selector">): string {
  switch (ref.kind) {
    case "decade":
      return i18n.t("playlists.decadeAutoPlaylist");
    case "bpm":
      return formatBpmRange(ref.selector) ?? i18n.t("playlists.bpmAutoPlaylist");
    case "artist_tag":
      return i18n.t("playlists.artistTagAutoPlaylist");
    case "language":
      return i18n.t("playlists.languageAutoPlaylist");
    case "country":
      return i18n.t("playlists.countryAutoPlaylist");
    case "missing_metadata":
      return i18n.t("playlists.missingMetadataAutoPlaylist");
    case "missing_musicbrainz":
      return i18n.t("playlists.missingMusicBrainzAutoPlaylist", {}, "Auto-playlist");
    case "daypart":
      return i18n.t("playlists.daypartAutoPlaylist");
    case "favourites":
      return i18n.t("playlists.favouritesAutoPlaylist");
    case "recently_added":
      return i18n.t("playlists.recentlyAddedAutoPlaylist");
    case "most_played":
      return i18n.t("playlists.mostPlayedAutoPlaylist");
    case "history":
      return i18n.t("playlists.historyAutoPlaylist");
    default:
      return i18n.t("playlists.genreAutoPlaylist");
  }
}

/**
 * How any `Playlist` row presents itself: its card theme kind (frame colour and icon) and the
 * localized one-line description shown under its name.
 * - The Queue: kind `queue`, no subtitle.
 * - Smart Playlists and smart radio station lists: kind `smart`, "Smart Playlist".
 * - System auto-playlists: their own kind and subtitle (e.g. "115–130 BPM").
 * - Everything else (user-made music playlists and radio station lists, including file-backed
 *   ones): kind `manual`, "Custom Playlist".
 */
export function getPlaylistKindAndSubtitle(playlist: Playlist): {
  kind: PlaylistCardThemeKind;
  subtitle: string | null;
} {
  if (playlist.is_queue) return { kind: "queue", subtitle: null };
  if (playlist.dynamic_enabled) {
    if (isSmartPlaylist(playlist) || isStationList(playlist)) {
      return { kind: "smart", subtitle: i18n.t("playlists.smartPlaylistLabel") };
    }
    const ref = autoPlaylistRefFromPlaylist(playlist);
    if (ref) {
      // `no_genre` has no materialized playlist row and no dedicated card theme.
      const kind: PlaylistCardThemeKind = ref.kind === "no_genre" ? "genre" : ref.kind;
      return { kind, subtitle: getAutoPlaylistSubtitle(ref) };
    }
  }
  return { kind: "manual", subtitle: i18n.t("playlists.customPlaylistLabel") };
}

/**
 * Extracts a deduplicated list of artist names from a playlist's songs,
 * ordered by track count descending (ties broken by first appearance).
 * Prefers `album_artist` (falling back to `artist`) so guest collaborations
 * group under the primary artist. Skips live/radio streams and songs without
 * artist metadata.
 */
export function playlistArtistNames(songs: Song[]): string[] {
  const counts = new Map<string, { name: string; count: number; firstIndex: number }>();
  for (let i = 0; i < songs.length; i++) {
    const song = songs[i];
    if (isLiveSong(song)) continue;
    const raw = (song.album_artist || song.artist || "").trim();
    if (!raw) continue;
    const key = raw.toLowerCase();
    const existing = counts.get(key);
    if (existing) {
      existing.count += 1;
    } else {
      counts.set(key, { name: raw, count: 1, firstIndex: i });
    }
  }
  return Array.from(counts.values())
    .sort((a, b) => b.count - a.count || a.firstIndex - b.firstIndex)
    .map((entry) => entry.name);
}
