import { getCoverArtUrl, isLiveSong, resolveArtUrl, type SongSource } from "../types";
import { prefs } from "../stores/prefs.svelte";
import { customCoversStore } from "../stores/customCovers.svelte";
import { albumKey } from "./albumKey";
import { createPrng } from "./prng";

/** A locally-discovered image always wins; a fetched one (cache filename,
 * served by `luminous-art://`) fills in only when there's no local file and
 * its type is still enabled in Settings › Integrations › fanart.tv (#1276) —
 * turning a type off hides what was already fetched. */
function resolveLocalOrFetched(
  localUri: string | null | undefined,
  fetchedFilename: string | null | undefined,
  fetchedEnabled: boolean,
): string | null {
  return (
    getCoverArtUrl(localUri) ??
    (fetchedEnabled && fetchedFilename ? getCoverArtUrl(`luminous-art://${fetchedFilename}`) : null)
  );
}

/**
 * Resolves the display URL for an artist's portrait: art the user chose
 * for `artistName` (#2748) always wins, then a locally-discovered
 * one (artist.jpg/portrait next to the artist's music, from
 * `get_extended_artwork_for_artist`) always wins; a network-fetched one
 * (#1127, "Retrieve Artist Image") only ever fills in when no local
 * portrait exists. Shared by every place an artist portrait is rendered
 * (detail header, cards/rows, search results, share card) so they can't
 * drift on which one to prefer.
 */
export function resolveArtistPortraitUrl(
  localPortraitUri: string | null | undefined,
  fetchedImageFilename: string | null | undefined,
  artistName?: string | null,
): string | null {
  const custom = artistName ? customCoversStore.urlFor({ kind: "artist", key: artistName }) : null;
  return (
    custom ?? resolveLocalOrFetched(localPortraitUri, fetchedImageFilename, prefs.fanartFetchPhoto)
  );
}

/** The artist header's band logo: a local logo file, else a fanart.tv one (#1276). */
export function resolveArtistLogoUrl(
  localLogoUri: string | null | undefined,
  fetchedLogoFilename: string | null | undefined,
): string | null {
  return resolveLocalOrFetched(localLogoUri, fetchedLogoFilename, prefs.fanartFetchLogo);
}

/** The artist header's backdrop: a local fanart file, else a fanart.tv banner (#1276). */
export function resolveArtistBackgroundUrl(
  localFanartUri: string | null | undefined,
  fetchedBackgroundFilename: string | null | undefined,
): string | null {
  return resolveLocalOrFetched(
    localFanartUri,
    fetchedBackgroundFilename,
    prefs.fanartFetchBackground,
  );
}

/** Smaller copies `luminous-art://` serves on request (`?w=<px>`, #1528), so a
 * card decodes a cover near the size it's drawn rather than the 600 px cache
 * copy. Bounded by the backend's `MIN_SIZED_EDGE` and `CACHE_MAX_EDGE`
 * (covermanager.rs); a box bigger than the largest gets the unsized copy. */
const SIZED_COVER_EDGES = [256, 384];

/** The two forms a `luminous-art://` URL takes (WebView2 rewrites the scheme, #715). */
const ART_URL_PREFIXES = ["http://luminous-art.localhost/", "luminous-art://"];

/**
 * The URL to load a `luminous-art://` cover from.
 *
 * - `devicePixels`: the width of the box it's drawn in. A cached cover or
 *   folder-art thumbnail then loads the smallest card-sized copy that covers
 *   it (#1528); an original (`local/`, `embedded/`), a box bigger than the
 *   largest copy, or an unmeasured box (0) keeps the unsized URL.
 * - `version`: `collectionStore.coverArtVersion` (#1755). A rescan rewrites a
 *   cover under the same name, so only a changed URL makes the webview fetch
 *   it again; 0 (nothing rescanned yet) adds nothing. The backend drops it.
 *
 * Remote URLs are returned as-is. Sizes are picked here
 * rather than by `srcset`/`sizes="auto"`, which WebKitGTK lacks and which
 * Chromium re-evaluates as `100vw` when an image is unmounted — fetching the
 * largest candidate for every card a virtualized grid drops.
 */
export function coverRequestUrl(
  url: string,
  { devicePixels = 0, version = 0 }: { devicePixels?: number; version?: number } = {},
): string {
  const prefix = ART_URL_PREFIXES.find((p) => url.startsWith(p));
  if (!prefix) return url;
  const params: string[] = [];
  const rest = url.slice(prefix.length).replace(/^localhost\//, "");
  const sizable =
    !rest.startsWith("local/") && !rest.startsWith("embedded/") && !rest.includes("?");
  const edge =
    devicePixels > 0 && sizable ? SIZED_COVER_EDGES.find((e) => e >= devicePixels) : undefined;
  if (edge) params.push(`w=${edge}`);
  if (version > 0) params.push(`v=${version}`);
  // A `?` already in `url` is part of a folder-art path, so the query always starts fresh.
  return params.length > 0 ? `${url}?${params.join("&")}` : url;
}

export interface CoverSource {
  id: number;
  path?: string | null;
  source?: SongSource;
  album?: string | null;
  album_key?: string | null;
  album_artist?: string | null;
  artist?: string | null;
  compilation?: boolean;
  art_manual?: string | null;
  art_automatic?: string | null;
  art_embedded?: boolean;
  art_unset?: boolean;
  isLive?: boolean;
}

export interface CoverStackItem {
  /** Identity (album key) that seeds the generated art when there is no cover (#3239). */
  seed?: string;
  songId?: number;
  artEmbedded?: boolean;
  artAutomatic?: string | null;
  artManual?: string | null;
  contain?: boolean;
}

/** Stable identity key for a `CoverStackItem`, used by stack/mosaic components to track failed tiles. */
export function coverStackItemKey(item: CoverStackItem): string {
  return `${item.songId ?? ""}|${item.artManual ?? ""}|${item.artAutomatic ?? ""}|${item.artEmbedded ? 1 : 0}`;
}

/** Minimum longest edge in pixels for any loaded artwork (rejects 0x0 and tiny tracking pixels). */
const MIN_ART_EDGE_PX = 16;

/** Maximum CSS-pixel upscale factor before artwork looks noticeably blurry. */
const MAX_ART_UPSCALE_RATIO = 2;

/**
 * Returns `true` when a loaded `<img>` has degenerate dimensions or would be
 * upscaled beyond `maxUpscaleRatio` in its rendered CSS box.
 */
export function isArtTooLowResolution(
  img: HTMLImageElement,
  maxUpscaleRatio = MAX_ART_UPSCALE_RATIO,
): boolean {
  const naturalMax = Math.max(img.naturalWidth, img.naturalHeight);
  if (naturalMax < MIN_ART_EDGE_PX || img.naturalWidth <= 0 || img.naturalHeight <= 0) {
    return true;
  }
  const renderedMax = Math.max(img.clientWidth, img.clientHeight);
  if (renderedMax <= 0) return false;
  return naturalMax * maxUpscaleRatio < renderedMax;
}

/** Smallest on-screen width, in CSS px, at which a small station logo is still worth showing. */
const MIN_CORNER_LOGO_CSS_PX = 48;

/** The same minimum as a share of the frame, so a large frame never carries a tiny logo. */
const MIN_CORNER_LOGO_SHARE = 0.15;

/** Widest a corner logo may be, as a share of its frame, so it never competes with the art. */
const MAX_CORNER_LOGO_SHARE = 0.3;

export type StationLogoPlacement =
  { kind: "fill" } | { kind: "corner"; sizeCssPx: number } | { kind: "none" };

/**
 * Where a radio station's logo goes in a large frame such as the immersive view (#3241).
 * A logo that needs no more than the usual 2x stretch fills the frame. A smaller one is
 * shown at its own sharp size (one image pixel per device pixel, so never enlarged) in a
 * corner over the station's generated art, provided that is at least 48 CSS px wide and 15% of
 * the frame; a logo smaller than that is dropped, so the art never carries a tiny logo. The corner
 * logo is capped at 30% of the frame.
 */
export function stationLogoPlacement(
  naturalWidth: number,
  naturalHeight: number,
  frameCssPx: number,
  devicePixelRatio = 1,
): StationLogoPlacement {
  const natural = Math.max(naturalWidth, naturalHeight);
  if (natural <= 0 || frameCssPx <= 0) return { kind: "none" };
  if (natural * MAX_ART_UPSCALE_RATIO >= frameCssPx) return { kind: "fill" };
  const sharpCssPx = natural / Math.max(devicePixelRatio, 1);
  if (sharpCssPx < Math.max(MIN_CORNER_LOGO_CSS_PX, frameCssPx * MIN_CORNER_LOGO_SHARE)) {
    return { kind: "none" };
  }
  return { kind: "corner", sizeCssPx: Math.min(sharpCssPx, frameCssPx * MAX_CORNER_LOGO_SHARE) };
}

export interface AlbumCoverSource {
  album_key?: string | null;
  sample_song_id?: number | null;
  art_manual?: string | null;
  art_automatic?: string | null;
  art_embedded?: boolean;
}

/**
 * What seeds the generated art for a song with no cover: its album's identity, so a song
 * and its album show the same picture (#3239), or the song itself when it has no album.
 */
export function songCoverSeed(s: CoverSource): string {
  const key =
    s.album_key || (s.album ? albumKey(s.album, s.album_artist ?? s.artist, s.compilation) : "");
  return key || `song:${s.id}`;
}

/** Maps an album record (including its `sample_song_id` fallback for embedded/remote covers, #1823) to a `CoverStackItem`. */
export function albumToCoverItem(album: AlbumCoverSource): CoverStackItem {
  return {
    seed: album.album_key || undefined,
    songId: album.sample_song_id ?? undefined,
    artEmbedded: album.art_embedded,
    artAutomatic: album.art_automatic,
    artManual: album.art_manual,
  };
}

/** A fresh random seed for `songsToCoverStack` / `getArtistCoverStack`. */
export function randomCoverSeed(): number {
  return Math.floor(Math.random() * 0x1_0000_0000) >>> 0;
}

/**
 * Per-session random seed generated once on module load so cover stacks and
 * mosaics randomize across app launches without reshuffling on every reactive
 * `$derived` update or disagreeing across matching views.
 */
const SESSION_COVER_SEED = randomCoverSeed();

/**
 * Visits up to `limit` distinct indices in `[0, n)` in uniform random order via
 * sparse virtual Fisher-Yates swaps (avoiding $O(N)$ allocations). Stops early if
 * `visit` returns `true`, and returns the visited indices in order.
 */
function visitRandomIndices(
  n: number,
  limit: number,
  rand: () => number,
  visit: (idx: number) => boolean | void,
): number[] {
  const count = Math.min(n, limit);
  const swaps = new Map<number, number>();
  const visited: number[] = [];
  for (let k = 0; k < count; k++) {
    const r = k + Math.floor(rand() * (n - k));
    const idx = swaps.get(r) ?? r;
    const kVal = swaps.get(k) ?? k;
    swaps.set(r, kVal);
    visited.push(idx);
    if (visit(idx)) break;
  }
  return visited;
}

/**
 * Samples up to `count` items from `items` in uniform random order without
 * copying the full input array.
 */
function sampleRandomItems<T>(items: readonly T[], count: number, seed: number): T[] {
  if (items.length === 0 || count <= 0) return [];
  const out: T[] = [];
  visitRandomIndices(items.length, count, createPrng(seed), (idx) => {
    out.push(items[idx]);
  });
  return out;
}

/** Maximum number of quarter/mosaic covers requested by detail view headers (`fit` mode). */
export const HEADER_MOSAIC_COVERS = 16;

/** Picks up to `max` visually-distinct covers (deduped by art source and album identity, falling back to distinct albums/songs by id) from a song list in randomized order, for CoverStack and CoverMosaic. */
export function songsToCoverStack(
  songs: CoverSource[],
  max = 6,
  seed = SESSION_COVER_SEED,
): CoverStackItem[] {
  const n = songs.length;
  if (n === 0 || max <= 0) return [];

  const seen = new Set<string>();
  const seenAlbums = new Set<string>();
  const list: CoverStackItem[] = [];

  const normalizedAlbumKey = (s: CoverSource): string =>
    s.album_key || (s.album ? albumKey(s.album, s.album_artist ?? s.artist, s.compilation) : "");

  const tryAddKnownArt = (s: CoverSource): void => {
    const resolvedManual = resolveArtUrl(s.art_manual);
    const resolvedAutomatic = resolveArtUrl(s.art_automatic);
    const key = resolvedManual || resolvedAutomatic || (s.art_embedded ? `embed-${s.id}` : null);
    if (!key || seen.has(key)) return;
    // Deduplicate by album identity too so multi-disc folder art or per-track
    // embedded art from the same album cannot appear more than once.
    const normAlbum = normalizedAlbumKey(s);
    if (normAlbum && seenAlbums.has(normAlbum)) return;
    seen.add(key);
    if (normAlbum) seenAlbums.add(normAlbum);
    list.push({
      seed: songCoverSeed(s),
      songId: s.id,
      artEmbedded: s.art_embedded,
      artAutomatic: s.art_automatic,
      artManual: s.art_manual,
      ...(isLiveSong(s) ? { contain: true } : {}),
    });
  };

  const tryAddFallback = (s: CoverSource): void => {
    if (s.art_unset) return;
    if (resolveArtUrl(s.art_manual) || resolveArtUrl(s.art_automatic) || s.art_embedded) return;
    // Live radio stations have no local/embedded/remote library cover lookup;
    // adding one here would render the generic musical-note placeholder in a mosaic.
    if (isLiveSong(s)) return;
    const normAlbum = normalizedAlbumKey(s);
    if (normAlbum && seenAlbums.has(normAlbum)) return;
    const fallbackKey = normAlbum ? `album:${normAlbum}` : `song:${s.id}`;
    if (!seen.has(fallbackKey)) {
      seen.add(fallbackKey);
      if (normAlbum) seenAlbums.add(normAlbum);
      list.push({
        seed: songCoverSeed(s),
        songId: s.id,
        artEmbedded: s.art_embedded,
        artAutomatic: s.art_automatic,
        artManual: s.art_manual,
      });
    }
  };

  // Bounded sparse Fisher-Yates probing: finds `max` distinct covers in O(max)
  // in the common case without copying or shuffling large song arrays.
  const rand = createPrng(seed);
  const probeLimit = Math.min(n, max * 8);
  const probedIndices = visitRandomIndices(n, probeLimit, rand, (idx) => {
    tryAddKnownArt(songs[idx]);
    return list.length >= max;
  });
  if (list.length >= max) return list;

  // If probing didn't fill `max` (e.g., many coverless tracks or few distinct
  // albums), scan remaining tracks from a random offset for known art first.
  const scanStart = Math.floor(rand() * n);
  if (probeLimit < n) {
    for (let i = 0; i < n; i++) {
      tryAddKnownArt(songs[(scanStart + i) % n]);
      if (list.length >= max) return list;
    }
  }

  // Fallback pass for coverless albums/songs: reuse the full Fisher-Yates order
  // when all items were probed, or scan from the random offset otherwise.
  if (probeLimit === n) {
    for (const idx of probedIndices) {
      tryAddFallback(songs[idx]);
      if (list.length >= max) break;
    }
  } else {
    for (let i = 0; i < n; i++) {
      tryAddFallback(songs[(scanStart + i) % n]);
      if (list.length >= max) break;
    }
  }
  return list;
}

/**
 * An artist's covers for CoverStack and CoverMosaic, in randomized order: real
 * per-album art first, falling back to covers pulled from their songs when no
 * album has art of its own, and finally to albums/songs carrying a
 * representative `songId` so `<CoverArt>` can resolve or fetch remote art
 * (#1823). Shared by ArtistCard (the full stack) and the compact row view
 * (just the front tile, i.e. index 0) so both always agree on which cover
 * represents the artist.
 */
export function getArtistCoverStack(
  artistAlbums: AlbumCoverSource[],
  artistSongs: CoverSource[],
  max = 6,
  seed = SESSION_COVER_SEED,
): CoverStackItem[] {
  if (max <= 0) return [];
  const mappedAlbums = artistAlbums.map(albumToCoverItem);

  const albumCovers = mappedAlbums.filter((c) => c.artManual || c.artAutomatic || c.artEmbedded);
  if (albumCovers.length > 0) {
    return sampleRandomItems(albumCovers, max, seed);
  }

  const songsWithKnownArt = artistSongs.filter(
    (s) => s.art_manual || s.art_automatic || s.art_embedded,
  );
  if (songsWithKnownArt.length > 0) {
    return songsToCoverStack(songsWithKnownArt, max, seed);
  }

  const fallbackAlbumCovers = mappedAlbums.filter((c) => c.songId !== undefined);
  if (fallbackAlbumCovers.length > 0) {
    return sampleRandomItems(fallbackAlbumCovers, max, seed);
  }

  if (artistSongs.length > 0) {
    return songsToCoverStack(artistSongs, max, seed);
  }

  return [];
}
