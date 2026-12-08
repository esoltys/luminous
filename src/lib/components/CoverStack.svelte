<script lang="ts">
  import CoverArt from "./CoverArt.svelte";
  import { getArtistGradient } from "../utils/artist";
  import { collectionStore } from "../stores/collection.svelte";
  import { extractLocalArtworkPath } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { ImagesIcon } from "phosphor-svelte";
  import {
    COVER_STACK_OFFSET_X_PX,
    COVER_STACK_OFFSET_Y_PX,
    COVER_STACK_ROTATION_DEG,
    COVER_STACK_SCALE_STEP,
    COVER_STACK_OPACITY_STEP,
  } from "../constants";
  import { HOVER_ZOOM, HOVER_ZOOM_STACKED } from "../utils/cardAppearance";
  import type { CoverStackItem } from "../utils/covers";

  export type CoverItem = CoverStackItem;

  interface Props {
    covers?: CoverItem[];
    maxCovers?: number;
    sizeClass?: string;
    direction?: "right" | "left";
    fallbackName?: string | null;
    hoverEffect?: boolean;
    /**
     * When set, and exactly one cover is being shown (i.e. not the
     * multi-song box-set collage), CoverStack checks for additional
     * hierarchical local artwork (#98/#757) via
     * `collectionStore.getExtendedArtworkForSong` — if more than one file
     * was discovered it shows a count badge, and whenever at least one
     * local file was found it reveals an "Open Images" hover control that
     * opens it in the OS's default image viewer (#760). No in-app
     * lightbox/gallery is built here, per owner feedback on #98.
     */
    extendedArtworkSongId?: number;
    /**
     * Bump (e.g. increment) to force the `extendedArtworkSongId` lookup to
     * bypass the cache and re-scan, even though the song id itself hasn't
     * changed — used by AlbumDetailView's Rescan action (#867) so a cover/
     * back/booklet image added, replaced, or deleted on disk shows up
     * without restarting the app.
     */
    refreshToken?: number;
    /** Rendered when no covers remain (or all candidates failed/were rejected) and no `fallbackName` is set. */
    fallback?: import("svelte").Snippet;
  }

  let {
    covers = [],
    maxCovers = 6,
    sizeClass = "w-24 h-24",
    direction = "right",
    fallbackName = null,
    hoverEffect = false,
    extendedArtworkSongId = undefined,
    refreshToken = 0,
    fallback,
  }: Props = $props();

  let extendedArtwork = $state<import("../types").ExtendedArtworkResponse | null>(null);
  let lastFetchedRefreshToken: number | undefined;

  $effect(() => {
    const songId = extendedArtworkSongId;
    const token = refreshToken;
    if (songId === undefined) {
      extendedArtwork = null;
      return;
    }
    const force = lastFetchedRefreshToken !== undefined && token !== lastFetchedRefreshToken;
    lastFetchedRefreshToken = token;
    let cancelled = false;
    collectionStore.getExtendedArtworkForSong(songId, force).then((result) => {
      if (!cancelled) extendedArtwork = result;
    });
    return () => {
      cancelled = true;
    };
  });

  let openImagesPath = $derived(extractLocalArtworkPath(extendedArtwork?.primary_uri));
  let showExtendedArtworkUi = $derived(
    extendedArtworkSongId !== undefined && covers.length <= 1 && !!openImagesPath,
  );
  let extraArtworkCount = $derived(
    extendedArtwork && extendedArtwork.count > 1 ? extendedArtwork.count : 0,
  );

  async function handleOpenImages(e: MouseEvent) {
    e.stopPropagation();
    if (openImagesPath) {
      await collectionStore.openArtworkPath(openImagesPath);
    }
  }

  function coverKey(c: CoverItem): string {
    return `${c.songId ?? ""}|${c.artManual ?? ""}|${c.artAutomatic ?? ""}|${c.artEmbedded ? 1 : 0}`;
  }

  let failedKeys = $state(new Set<string>());

  $effect(() => {
    void covers;
    failedKeys = new Set();
  });

  function markFailed(c: CoverItem) {
    const key = coverKey(c);
    if (failedKeys.has(key)) return;
    const next = new Set(failedKeys);
    next.add(key);
    failedKeys = next;
  }

  let activeCovers = $derived.by(() => {
    if (!covers || covers.length === 0) return [];
    return covers.filter((c) => !failedKeys.has(coverKey(c))).slice(0, maxCovers);
  });

  function getTransform(i: number, count: number): string {
    if (count <= 1) return "none";
    if (direction === "right") {
      // Front cover (i = 0) stays centered at X=0 in the card container
      const x = i * 7;
      const y = i * -5;
      const rot = i * 5;
      const scale = 1 - i * 0.05;
      return `translate(${x}px, ${y}px) rotate(${rot}deg) scale(${scale})`;
    } else {
      // Left stack (used in ArtistDetailView hero header)
      const x = i * COVER_STACK_OFFSET_X_PX;
      const y = i * COVER_STACK_OFFSET_Y_PX;
      const rot = i * COVER_STACK_ROTATION_DEG;
      const scale = 1 - i * COVER_STACK_SCALE_STEP;
      return `translate(${x}px, ${y}px) rotate(${rot}deg) scale(${scale})`;
    }
  }

  function getOpacity(i: number, count: number): number {
    if (count <= 1) return 1;
    return 1 - i * (direction === "left" ? COVER_STACK_OPACITY_STEP : 0.09);
  }
</script>

<!-- `isolate` keeps internal cover z-index layering (10 - i) scoped so it cannot rise above a parent CardShell's stretched button (#2669). -->
<div
  class="isolate flex items-center {direction === 'left'
    ? 'justify-end'
    : 'justify-center'} w-full h-full my-auto select-none"
>
  {#if activeCovers.length > 0}
    {#if activeCovers.length === 1}
      <div
        class="{sizeClass} overflow-hidden relative group/artwork {hoverEffect ? HOVER_ZOOM : ''}"
      >
        <CoverArt
          songId={activeCovers[0].songId}
          artEmbedded={activeCovers[0].artEmbedded}
          artAutomatic={activeCovers[0].artAutomatic}
          artManual={activeCovers[0].artManual}
          sizeClass="w-full h-full"
          contain={activeCovers[0].contain}
          onError={() => markFailed(activeCovers[0])}
        />
        {#if showExtendedArtworkUi}
          {#if extraArtworkCount > 0}
            <div
              class="absolute top-1 start-1 z-10 px-2 py-1 rounded-full bg-black/70 text-white text-base leading-none font-semibold flex items-center gap-1 pointer-events-none"
            >
              <ImagesIcon class="w-6 h-6" weight="fill" />
              {extraArtworkCount}
            </div>
          {/if}
          <button
            type="button"
            class="absolute inset-0 z-10 flex items-center justify-center bg-black/50 opacity-0 group-hover/artwork:opacity-100 focus-visible:opacity-100 transition-opacity duration-200 cursor-pointer"
            onclick={handleOpenImages}
            title={extraArtworkCount > 0
              ? i18n.plural("common.openImagesCount", extraArtworkCount)
              : i18n.t("common.openImages")}
          >
            <span
              class="flex items-center gap-1.5 px-3 py-1.5 rounded-md bg-black/60 text-white text-sm font-medium"
            >
              <ImagesIcon class="w-5 h-5" />
              {i18n.t("common.openImages")}
            </span>
          </button>
        {/if}
      </div>
    {:else if fallback}
      {@render fallback()}
    {:else}
      <div class="relative {sizeClass} rounded-[inherit] flex items-center justify-center shrink-0">
        {#each activeCovers as cover, i (i)}
          <div
            class="cover-item absolute {direction === 'left'
              ? 'bottom-0 right-0 w-28 h-28'
              : 'inset-0'} {direction !== 'left' && activeCovers.length === 1
              ? 'rounded-[inherit]'
              : ''} overflow-hidden border border-brand-border/60 shadow-xl {hoverEffect
              ? HOVER_ZOOM_STACKED
              : 'transition-[transform,opacity] duration-300'}"
            style="z-index: {10 - i}; transform: {getTransform(
              i,
              activeCovers.length,
            )}; opacity: {getOpacity(i, activeCovers.length)};"
          >
            <CoverArt
              songId={cover.songId}
              artEmbedded={cover.artEmbedded}
              artAutomatic={cover.artAutomatic}
              artManual={cover.artManual}
              sizeClass="w-full h-full"
              contain={cover.contain}
              onError={() => markFailed(cover)}
            />
          </div>
        {/each}
      </div>
    {/if}
  {:else if fallbackName}
    <div
      class="w-24 h-24 bg-gradient-to-br {getArtistGradient(
        fallbackName,
      )} rounded-full flex items-center justify-center text-white border border-brand-border/40 font-bold text-2xl shadow-md shrink-0 {direction ===
      'left'
        ? 'ml-auto'
        : 'mx-auto'}"
    >
      {fallbackName ? fallbackName.charAt(0).toUpperCase() : "?"}
    </div>
  {:else if fallback}
    {@render fallback()}
  {:else}
    <div
      class="{sizeClass} bg-brand-main rounded-[inherit] flex items-center justify-center text-brand-accent-text border border-brand-border overflow-hidden relative {direction ===
      'left'
        ? 'ml-auto'
        : 'mx-auto'}"
    >
      <CoverArt
        songId={undefined}
        artEmbedded={false}
        artAutomatic={null}
        artManual={null}
        sizeClass="w-full h-full"
      />
    </div>
  {/if}
</div>

<style>
  .cover-item:nth-child(n + 4) {
    display: none;
  }
  /* COVER_STACK_FOURTH_COVER_PX (constants.ts) */
  @container (min-width: 150px) {
    .cover-item:nth-child(4) {
      display: block;
    }
  }
  /* COVER_STACK_FIFTH_COVER_PX */
  @container (min-width: 180px) {
    .cover-item:nth-child(5) {
      display: block;
    }
  }
  /* COVER_STACK_SIXTH_COVER_PX */
  @container (min-width: 210px) {
    .cover-item:nth-child(6) {
      display: block;
    }
  }
</style>
