<!--
  @component
  The compact (row) form of AlbumCard, used when a view's card appearance is set to rows. Ranked charts pass `progressPercent` to draw each row's share of listening behind it, and `prefix` for its rank.
-->
<script lang="ts">
  import type { AlbumItem } from "../types";
  import { rateAlbum } from "../utils/stats";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import CoverArt from "./CoverArt.svelte";
  import SongRating from "./SongRating.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { queueAlbumAsPlaylist } from "../utils/playlist";
  import FavouriteCornerFlag from "./FavouriteCornerFlag.svelte";
  import { rowClasses, useCardAppearance } from "../utils/cardAppearance";
  import { formatAlbumYear } from "../utils/albumYear";

  const appearance = useCardAppearance();

  interface Props {
    album: AlbumItem;
    onclick?: (e: MouseEvent) => void;
    ondblclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
    onRate?: (rating: number) => void;
    prefix?: import("svelte").Snippet;
    suffix?: import("svelte").Snippet;
    /** Shown on the title line right after the year, so it shares the year's baseline. */
    yearNote?: import("svelte").Snippet;
    /** Proportional listening weight percentage [0, 100] for ranked charts (#1475). */
    progressPercent?: number;
  }

  let {
    album,
    onclick: customClick,
    ondblclick: customDblClick,
    oncontextmenu: customContextMenu,
    onRate,
    prefix,
    suffix,
    yearNote,
    progressPercent,
  }: Props = $props();

  let yearText = $derived(formatAlbumYear(album));

  // svelte-ignore state_referenced_locally
  let currentRating = $state(album.rating);

  $effect(() => {
    currentRating = album.rating;
  });

  function handleClick(e: MouseEvent) {
    if (customClick) {
      customClick(e);
    } else {
      if (album.album_key) {
        navigationStore.viewAlbum(album.album || "", undefined, album.album_key);
      } else {
        navigationStore.viewAlbum(album.album || "");
      }
    }
  }

  async function handleDblClick(e: MouseEvent) {
    if (customDblClick) {
      customDblClick(e);
    } else {
      await queueAlbumAsPlaylist(album);
    }
  }

  async function handleRate(rating: number) {
    const normalized = await rateAlbum(album.album, rating);
    if (normalized === null) return;
    album.rating = normalized;
    currentRating = normalized;
    onRate?.(normalized);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events — fix in #2639 -->
<!-- svelte-ignore a11y_no_static_element_interactions — fix in #2639 -->
<div
  role="button"
  tabindex="0"
  onclick={handleClick}
  ondblclick={handleDblClick}
  oncontextmenu={(e) => customContextMenu?.(e)}
  onkeydown={(e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      handleClick(e as unknown as MouseEvent);
    }
  }}
  class="{rowClasses(appearance)} cursor-pointer w-full relative overflow-hidden"
>
  {#if typeof progressPercent === "number" && progressPercent > 0}
    <div
      class="accent-bar absolute inset-y-0 start-0 rounded-lg bg-brand-accent/15 pointer-events-none transition-[width] duration-300 ease-out motion-reduce:transition-none"
      style="width: {Math.min(100, Math.max(0, progressPercent))}%;"
      data-testid="stats-accent-bar"
    ></div>
  {/if}

  {#if prefix}
    <div class="relative z-10">
      {@render prefix()}
    </div>
  {/if}

  <div class="relative z-10 shrink-0 overflow-hidden">
    <CoverArt
      songId={album.sample_song_id ?? undefined}
      artEmbedded={album.art_embedded}
      artAutomatic={album.art_automatic}
      artManual={album.art_manual}
      sizeClass="w-11 h-11"
    />
    {#if currentRating === 5}
      <FavouriteCornerFlag size="sm" />
    {/if}
  </div>

  <div class="relative z-10 min-w-0 flex-1 flex flex-col gap-0.5">
    <div class="flex items-center justify-between gap-2 min-w-0">
      <p class="truncate text-sm font-semibold text-brand-text-primary min-w-0">
        {album.album || i18n.t("collection.unknownAlbum")}
      </p>
      {#if yearText || yearNote}
        <span class="flex items-center gap-2 shrink-0">
          {#if yearText}
            <span class="text-xs text-brand-text-secondary font-medium tabular-nums">
              {yearText}
            </span>
          {/if}
          {@render yearNote?.()}
        </span>
      {/if}
    </div>
    <div class="flex items-center justify-between gap-2 min-w-0">
      <p class="truncate text-xs text-brand-text-secondary font-medium min-w-0">
        {album.artist || i18n.t("collection.variousArtists")}
      </p>
      <span class="shrink-0" onclick={(e) => e.stopPropagation()}>
        <SongRating isAlbum revealOnInteract rating={currentRating} onRate={handleRate} size="sm" />
      </span>
    </div>
  </div>

  {#if suffix}
    <div class="relative z-10 shrink-0 ms-auto flex items-center">
      {@render suffix()}
    </div>
  {/if}
</div>
