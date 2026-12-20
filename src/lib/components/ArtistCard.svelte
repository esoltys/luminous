<!--
  @component
  An artist in a grid: their portrait (or a placeholder), name and song count, filling the grid cell it is given. Opens the artist on click.
-->
<script lang="ts">
  import type { ArtistItem, AlbumItem, Song, ExtendedArtworkResponse } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import CardShell from "./CardShell.svelte";
  import { artistCoverTarget } from "../utils/coverTargets";
  import CoverStack from "./CoverStack.svelte";
  import { getArtistCoverStack, resolveArtistPortraitUrl } from "../utils/covers";
  import {
    HOVER_ZOOM,
    PLAIN_TILE_COVER,
    PLAIN_TILE_RING,
    useCardAppearance,
  } from "../utils/cardAppearance";

  const plain = useCardAppearance() === "plain";

  interface Props {
    artist: ArtistItem;
    artistAlbums: AlbumItem[];
    artistSongs?: Song[];
    fullAlbumCount?: number;
    /** Renders a denser tile showing only the artist name below the portrait. */
    compact?: boolean;
    onclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }

  let {
    artist,
    artistAlbums,
    artistSongs = [],
    fullAlbumCount: _fullAlbumCount,
    compact = false,
    onclick: customClick,
    oncontextmenu: customContextMenu,
  }: Props = $props();

  let covers = $derived(getArtistCoverStack(artistAlbums, artistSongs));

  // Locally-discovered artist portrait (#98/#761) — replaces the album-art
  // CoverStack composite when found, since a real photo of the artist beats
  // a collage of their albums' covers.
  let artistArtwork = $state<ExtendedArtworkResponse | null>(null);
  $effect(() => {
    const name = artist.name;
    if (!name) {
      artistArtwork = null;
      return;
    }
    let cancelled = false;
    collectionStore.getExtendedArtworkForArtist(name).then((result) => {
      if (!cancelled) artistArtwork = result;
    });
    return () => {
      cancelled = true;
    };
  });
  let artistProfile = $derived(collectionStore.getArtistProfile(artist.name));
  let artistPortraitUrl = $derived(
    resolveArtistPortraitUrl(
      artistArtwork?.artist_portrait_uri,
      artistProfile?.fetched_image_filename,
      artist.name,
    ),
  );
</script>

<CardShell
  label={artist.name || i18n.t("collection.unknownArtist")}
  onclick={customClick}
  oncontextmenu={customContextMenu}
  coverTarget={artistCoverTarget(artist.name)}
  class="artist-card h-full flex flex-col items-start text-start select-none {plain
    ? 'focus-visible:outline-none'
    : `bg-brand-sidebar border border-brand-border/60 rounded-xl ${compact ? 'p-2.5' : 'p-4'} outline-2 -outline-offset-2 outline-transparent hover:outline-brand-accent transition-[outline-color,border-color] duration-200`}"
>
  <div
    class="aspect-square w-full {compact
      ? 'mb-2'
      : 'mb-3'} bg-brand-main relative flex items-center justify-center overflow-hidden {plain
      ? PLAIN_TILE_COVER
      : ''}"
  >
    {#if artistPortraitUrl}
      <div
        class="w-full h-full relative overflow-hidden rounded-[inherit] bg-brand-sidebar border border-brand-border shrink-0"
      >
        <img
          src={artistPortraitUrl}
          crossorigin="anonymous"
          alt={artist.name || i18n.t("collection.unknownArtist")}
          class="w-full h-full object-cover {HOVER_ZOOM}"
        />
      </div>
    {:else}
      <CoverStack
        {covers}
        fallbackName={artist.name || i18n.t("collection.unknownArtist")}
        sizeClass="w-36 h-36"
        hoverEffect
      />
    {/if}
    {#if plain}
      <div class={PLAIN_TILE_RING}></div>
    {/if}
  </div>

  <span
    dir="auto"
    class="font-semibold {compact
      ? 'text-xs'
      : 'text-sm'} text-brand-text-primary group-hover:text-brand-accent-text group-hover:underline transition-colors duration-150 text-start truncate w-full"
    title={i18n.t("collection.filterByArtist", {
      artist: artist.name || i18n.t("collection.unknownArtist"),
    })}
  >
    {artist.name || i18n.t("collection.unknownArtist")}
  </span>
  {#if !compact}
    <span class="text-xs text-brand-text-secondary font-medium truncate w-full mt-0.5 text-start">
      {i18n.plural("playlists.songsCount", artist.song_count)}
    </span>
  {/if}
</CardShell>

<style>
  .artist-card {
    container-type: inline-size;
  }
</style>
