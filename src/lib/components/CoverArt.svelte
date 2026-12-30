<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import { CircleNotchIcon as LoaderCircle } from "phosphor-svelte";
  import CoverFormatChip, { formatChipLabel } from "./CoverFormatChip.svelte";
  import GeneratedCover from "./GeneratedCover.svelte";
  import { getCoverArtUrl, resolveArtUrl, type FileType } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { coverRequestUrl, isArtTooLowResolution, stationLogoPlacement } from "../utils/covers";

  interface Props {
    songId: number | undefined;
    artEmbedded?: boolean;
    artAutomatic?: string | null;
    artManual?: string | null;
    sizeClass?: string; // e.g. "w-12 h-12" or "w-full h-full"
    animateSpin?: boolean;
    /** Show the original picture (embedded, folder or manual) rather than a downscaled copy
     * (#1272). A source that only exists downscaled, such as a fetched cover, is shown as is. */
    fullResolution?: boolean;
    /** Fit the image inside the frame without cropping (e.g. radio station logos). */
    contain?: boolean;
    /** Identity of the item (album key, station id) that seeds the generated art shown when
     * there is no cover. Without one the song id is used (#3239). */
    seed?: string;
    /** The song's file format, named on the generated art when there is no cover (#3298). Pass
     * it only where the cover stands for one song, not an album, artist or playlist. */
    format?: FileType;
    /** Told the chip's text while it is on screen, else `null`. A button wrapping the cover has
     * to put it in its accessible name (axe label-content-name-mismatch). */
    onFormatShown?: (label: string | null) => void;
    /** Called if the resolved image fails to load. */
    onError?: () => void;
  }

  let {
    songId,
    artEmbedded = false,
    artAutomatic = null,
    artManual = null,
    sizeClass = "w-12 h-12",
    animateSpin = false,
    fullResolution = false,
    contain = false,
    seed,
    format,
    onFormatShown,
    onError,
  }: Props = $props();

  let imgSrc = $state<string | null>(null);
  let isLoading = $state(false);
  // Set once a low-resolution retry succeeds so `coverRequestUrl` skips downscaling.
  let forceFullRes = $state(false);
  // Non-reactive per-load guard so repeated `onload` events never fire a second retry.
  let triedFullRes = false;
  // The URL that errored or was too small. It stays rejected while it is the one
  // to show, because the loading effect can re-run with unchanged art (a parent
  // handing over a new song object) and must not bring it back (#2975).
  let failedSrc = $state<string | null>(null);
  let loadToken = 0;
  $effect(() => {
    void displaySrc;
    logoNatural = null;
  });
  let placeholderSeed = $derived(seed ?? (songId ? `song:${songId}` : "none"));
  // The box's widest measured width in device pixels, so a card loads a
  // cover copy near its drawn size (#1528). Never shrinks, so a narrowing
  // window doesn't refetch; null until measured, and the <img> waits for it
  // so it never starts loading a copy of the wrong size.
  let box = $state<HTMLDivElement>();
  let boxPixels = $state<number | null>(null);
  // The box's width now, in CSS px (unlike `boxPixels` it follows the box back down).
  let boxCssPx = $state(0);
  let displaySrc = $derived(
    imgSrc &&
      coverRequestUrl(imgSrc, {
        devicePixels: fullResolution || forceFullRes ? 0 : (boxPixels ?? 0),
        version: collectionStore.coverArtVersion,
      }),
  );
  let showsImage = $derived(Boolean(displaySrc && boxPixels !== null && displaySrc !== failedSrc));
  $effect(() => {
    onFormatShown?.(showsImage || isLoading ? null : formatChipLabel(format));
  });
  // Only set crossorigin="anonymous" for local luminous-art URLs; external HTTP(S)
  // radio station favicons often omit CORS headers and would otherwise be blocked.
  let isLocalArtUrl = $derived(
    Boolean(
      displaySrc &&
      (displaySrc.startsWith("luminous-art://") ||
        displaySrc.startsWith("http://luminous-art.localhost/")),
    ),
  );

  $effect(() => {
    const node = box;
    if (!node) return;
    const measure = () => {
      boxCssPx = node.clientWidth;
      const pixels = node.clientWidth * window.devicePixelRatio;
      if (boxPixels === null || pixels > boxPixels) boxPixels = pixels;
    };
    untrack(measure);
    const ro = new ResizeObserver(measure);
    ro.observe(node);
    return () => ro.disconnect();
  });

  async function loadCoverArt() {
    const token = ++loadToken;
    const id = songId;
    forceFullRes = false;
    triedFullRes = false;
    if (artManual) {
      imgSrc = resolveArtUrl(artManual, fullResolution);
      return;
    }
    if (artAutomatic) {
      imgSrc = resolveArtUrl(artAutomatic, fullResolution);
      // The cache holds a downscaled copy; show it at once, then swap in the
      // original embedded picture for large views.
      if (fullResolution && artEmbedded && id !== undefined && artAutomatic.startsWith("album-")) {
        try {
          const uri = await invoke<string | null>("get_cover_art_uri", {
            songId: id,
            fullResolution: true,
          });
          if (uri && token === loadToken) imgSrc = getCoverArtUrl(uri);
        } catch (e) {
          console.error("Failed to load full-resolution cover art URI:", e);
        }
      }
      return;
    }

    // No library song to ask about: either none given, or id 0, which a
    // playlist item carries when its song left the library (song ids start at 1).
    if (!id) {
      imgSrc = null;
      return;
    }

    isLoading = true;
    try {
      const uri = await invoke<string | null>("get_cover_art_uri", { songId: id, fullResolution });
      if (token !== loadToken) return;
      if (uri) {
        imgSrc = getCoverArtUrl(uri);
      } else {
        imgSrc = null;
        triggerRemoteFetch(id, token);
      }
    } catch (e) {
      console.error("Failed to load cover art URI:", e);
      imgSrc = null;
    } finally {
      isLoading = false;
    }
  }

  async function triggerRemoteFetch(
    targetSongId: number | undefined = songId,
    token = loadToken,
  ): Promise<boolean> {
    if (!targetSongId || contain || !prefs.onlineEnabled) return false;
    try {
      const uri = await invoke<string | null>("fetch_remote_cover", { songId: targetSongId });
      if (token !== loadToken) return true;
      if (uri) {
        imgSrc = getCoverArtUrl(`luminous-art://${uri}`);
        collectionStore.applyAutomaticCover(targetSongId, uri);
        return true;
      }
      // iTunes has now missed too, which makes the fanart.tv cover the
      // fallback (#1277): ask once more rather than re-running
      // loadCoverArt, which would loop back here.
      const fallback = await invoke<string | null>("get_cover_art_uri", { songId: targetSongId });
      if (token !== loadToken) return true;
      if (fallback) {
        imgSrc = getCoverArtUrl(fallback);
        return true;
      }
    } catch (e) {
      console.error("Failed to fetch remote cover:", e);
    }
    return false;
  }

  async function handleImageError() {
    failedSrc = displaySrc;
    const recovered = await triggerRemoteFetch();
    // A lookup can hand back the URL just rejected, which recovers nothing.
    if (!recovered || displaySrc === failedSrc) onError?.();
  }

  // Radio station logos (`contain`) in large full-resolution frames (ImmersiveCover) are
  // often small favicons, so instead of stretching or rejecting them, a small logo sits at
  // its own size in the corner of the station's generated art (#3241).
  // The corner logo sits on a light panel because station logos are drawn for white pages.
  let isLogoFrame = $derived(contain && fullResolution);
  let logoNatural = $state<{ width: number; height: number; frame: number } | null>(null);
  // Null until the logo has loaded; the logo stays hidden till then. The frame is the box as
  // wide as it is now, so a window that leaves fullscreen gets its smaller limits again.
  let logoPlacement = $derived(
    isLogoFrame && logoNatural
      ? stationLogoPlacement(
          logoNatural.width,
          logoNatural.height,
          boxCssPx || logoNatural.frame,
          window.devicePixelRatio,
        )
      : null,
  );
  let cornerLogoPx = $derived(logoPlacement?.kind === "corner" ? logoPlacement.sizeCssPx : null);

  $effect(() => {
    if (logoPlacement?.kind === "none") void handleImageError();
  });

  async function handleImageLoad(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    if (isLogoFrame) {
      logoNatural = {
        width: img.naturalWidth,
        height: img.naturalHeight,
        frame: img.clientWidth,
      };
      return;
    }
    if (isArtTooLowResolution(img)) {
      // Before falling back to a remote fetch or placeholder, retry once with
      // the full-resolution original so large views that omit `fullResolution`
      // (including callers that pass only `songId`) still recover originals.
      if (!fullResolution && !triedFullRes && songId && !contain && !artManual) {
        const token = loadToken;
        const previousSrc = displaySrc;
        triedFullRes = true;
        try {
          const uri = await invoke<string | null>("get_cover_art_uri", {
            songId,
            fullResolution: true,
          });
          if (token !== loadToken) return;
          const nextSrc = uri ? getCoverArtUrl(uri) : null;
          if (nextSrc && nextSrc !== previousSrc) {
            forceFullRes = true;
            imgSrc = nextSrc;
            return;
          }
        } catch (err) {
          console.error("Failed to retry full-resolution cover art URI:", err);
        }
        if (token !== loadToken) return;
      }
      void handleImageError();
    }
  }

  $effect(() => {
    const _id = songId;
    const _auto = artAutomatic;
    const _manual = artManual;
    const _embed = artEmbedded;
    const _full = fullResolution;
    // A fanart.tv cover arriving or its toggle changing re-resolves (#1277).
    const _fanart = prefs.fanartFetchAlbumCover;
    // Going Offline hides fanart.tv covers; going Online retries missing art (#1398).
    const _online = prefs.onlineEnabled;
    const _version = collectionStore.coverArtVersion;
    loadCoverArt();
    return () => {
      loadToken++;
    };
  });
</script>

<div
  bind:this={box}
  class="{sizeClass} relative overflow-hidden rounded-[inherit] bg-brand-sidebar border border-brand-border flex items-center justify-center text-brand-text-secondary group shrink-0"
>
  {#if showsImage && displaySrc}
    {#if cornerLogoPx}
      <GeneratedCover seed={placeholderSeed} radio={contain} class="absolute inset-0" />
    {/if}
    <img
      src={displaySrc}
      crossorigin={isLocalArtUrl ? "anonymous" : undefined}
      alt={i18n.t("common.albumArtAlt")}
      loading="lazy"
      class="{cornerLogoPx
        ? 'absolute bottom-3 left-3 rounded-md bg-white/90 p-1 shadow-md'
        : 'w-full h-full'} {contain
        ? 'object-contain'
        : 'object-cover'} transition-opacity duration-300 {isLoading ||
      (isLogoFrame && logoPlacement === null)
        ? 'opacity-0'
        : 'opacity-100'} {animateSpin ? 'animate-spin' : ''}"
      style={cornerLogoPx
        ? `width: ${cornerLogoPx}px; height: ${cornerLogoPx}px; box-sizing: content-box;`
        : animateSpin
          ? "animation-duration: 6s;"
          : ""}
      onload={handleImageLoad}
      onerror={handleImageError}
    />
  {:else if isLoading}
    <LoaderCircle class="w-1/2 h-1/2 animate-spin text-brand-accent-text" />
  {:else}
    <GeneratedCover seed={placeholderSeed} radio={contain} spin={animateSpin} />
    {#if format}
      <CoverFormatChip {format} />
    {/if}
  {/if}
</div>
