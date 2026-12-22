<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import {
    MusicNotesIcon as Music,
    DiscIcon as Disc,
    CircleNotchIcon as LoaderCircle,
    BroadcastIcon as Broadcast,
  } from "phosphor-svelte";
  import { getCoverArtUrl, resolveArtUrl } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { coverRequestUrl, isArtTooLowResolution } from "../utils/covers";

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
    onError,
  }: Props = $props();

  let imgSrc = $state<string | null>(null);
  let isLoading = $state(false);
  // The URL that errored or was too small. It stays rejected while it is the one
  // to show, because the loading effect can re-run with unchanged art (a parent
  // handing over a new song object) and must not bring it back (#2975).
  let failedSrc = $state<string | null>(null);
  let loadToken = 0;
  // The box's widest measured width in device pixels, so a card loads a
  // cover copy near its drawn size (#1528). Never shrinks, so a narrowing
  // window doesn't refetch; null until measured, and the <img> waits for it
  // so it never starts loading a copy of the wrong size.
  let box = $state<HTMLDivElement>();
  let boxPixels = $state<number | null>(null);
  let displaySrc = $derived(
    imgSrc &&
      coverRequestUrl(imgSrc, {
        devicePixels: fullResolution ? 0 : (boxPixels ?? 0),
        version: collectionStore.coverArtVersion,
      }),
  );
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

  function handleImageLoad(e: Event) {
    // Radio station logos (`contain`) in large full-resolution frames (ImmersiveCover)
    // are often small favicons; only reject degenerate/empty images there.
    if (
      isArtTooLowResolution(
        e.currentTarget as HTMLImageElement,
        contain && fullResolution ? Infinity : undefined,
      )
    ) {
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
  {#if displaySrc && boxPixels !== null && displaySrc !== failedSrc}
    <img
      src={displaySrc}
      crossorigin={isLocalArtUrl ? "anonymous" : undefined}
      alt={i18n.t("common.albumArtAlt")}
      loading="lazy"
      class="w-full h-full {contain
        ? 'object-contain'
        : 'object-cover'} transition-opacity duration-300 {isLoading
        ? 'opacity-0'
        : 'opacity-100'} {animateSpin ? 'animate-spin' : ''}"
      style={animateSpin ? "animation-duration: 6s;" : ""}
      onload={handleImageLoad}
      onerror={handleImageError}
    />
  {:else if isLoading}
    <LoaderCircle class="w-1/2 h-1/2 animate-spin text-brand-accent-text" />
  {:else}
    <div
      class="flex items-center justify-center w-full h-full bg-linear-to-b from-brand-sidebar to-brand-main"
    >
      {#if animateSpin}
        <Disc
          class="w-1/2 h-1/2 animate-spin text-brand-accent-text"
          style="animation-duration: 4s;"
        />
      {:else if contain}
        <Broadcast
          data-testid="cover-broadcast-fallback"
          class="w-1/2 h-1/2 text-brand-text-secondary"
        />
      {:else}
        <Music data-testid="cover-music-fallback" class="w-1/2 h-1/2 text-brand-text-secondary" />
      {/if}
    </div>
  {/if}
</div>
