<!--
  @component
  An album in a grid: its cover (or a placeholder), title, year and, unless `showArtist` is off, the artist. Box sets show their disc count. Opens the album on click.
-->
<script lang="ts">
  import type { AlbumItem } from "../types";
  import { navigationStore } from "../stores/navigation.svelte";
  import CoverStack, { type CoverItem } from "./CoverStack.svelte";
  import { albumToCoverItem } from "../utils/covers";
  import { albumCoverTarget } from "../utils/coverTargets";
  import LinkButton from "./LinkButton.svelte";
  import CardShell from "./CardShell.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { queueAlbumAsPlaylist } from "../utils/playlist";
  import FavouriteCornerFlag from "./FavouriteCornerFlag.svelte";
  import BoxSetDiscIcons from "./BoxSetDiscIcons.svelte";
  import { PLAIN_TILE_COVER, PLAIN_TILE_RING, useCardAppearance } from "../utils/cardAppearance";
  import { formatAlbumYear } from "../utils/albumYear";

  const plain = useCardAppearance() === "plain";

  interface Props {
    album: AlbumItem;
    covers?: CoverItem[];
    widthClass?: string;
    showArtist?: boolean;
    /** Renders a denser tile with no artwork overlays and only the album title. */
    compact?: boolean;
    onclick?: (e: MouseEvent) => void;
    ondblclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }

  let {
    album,
    covers,
    widthClass = "w-full",
    showArtist = true,
    compact = false,
    onclick: customClick,
    ondblclick: customDblClick,
    oncontextmenu: customContextMenu,
  }: Props = $props();

  // svelte-ignore state_referenced_locally
  let currentRating = $state(album.rating);

  $effect(() => {
    currentRating = album.rating;
  });

  const cardLabel = $derived(
    [
      album.album || i18n.t("collection.unknownAlbum"),
      showArtist ? album.artist || i18n.t("collection.variousArtists") : "",
    ]
      .filter(Boolean)
      .join(", "),
  );

  function openAlbum() {
    if (album.album_key) {
      navigationStore.viewAlbum(album.album || "", undefined, album.album_key);
    } else {
      navigationStore.viewAlbum(album.album || "");
    }
  }

  function handleCardClick(e: MouseEvent) {
    if (customClick) {
      customClick(e);
    } else {
      openAlbum();
    }
  }

  async function handleCardDblClick(e: MouseEvent) {
    if (customDblClick) {
      customDblClick(e);
    } else {
      await queueAlbumAsPlaylist(album);
    }
  }
</script>

<CardShell
  label={cardLabel}
  onclick={handleCardClick}
  ondblclick={handleCardDblClick}
  oncontextmenu={customContextMenu}
  coverTarget={albumCoverTarget(album)}
  class="{widthClass} flex flex-col select-none {plain
    ? ''
    : 'bg-brand-sidebar border border-brand-border/60 rounded-b-xl overflow-hidden'}"
>
  <div
    class="aspect-square bg-brand-main flex items-center justify-center text-brand-accent-text relative overflow-hidden w-full {plain
      ? PLAIN_TILE_COVER
      : ''}"
  >
    <CoverStack
      covers={covers && covers.length > 0 ? covers : [albumToCoverItem(album)]}
      sizeClass={covers && covers.length > 1 ? "w-24 h-24" : "w-full h-full"}
      hoverEffect
    />
    {#if plain}
      <div class={PLAIN_TILE_RING}></div>
    {/if}
    {#if !compact && currentRating === 5}
      <FavouriteCornerFlag size="md" />
    {/if}
    {#if !compact && album.disc_count > 1}
      <BoxSetDiscIcons discCount={album.disc_count} size="lg" position="top" />
    {/if}
  </div>
  <div
    class="flex flex-col flex-1 {plain ? (compact ? 'pt-2' : 'pt-3') : compact ? 'p-2.5' : 'p-3.5'}"
  >
    <LinkButton
      onclick={(e) => {
        e.stopPropagation();
        openAlbum();
      }}
      dir="auto"
      class="relative z-10 -my-1 font-semibold {compact
        ? 'text-xs'
        : 'text-sm'} text-brand-text-primary group-hover:text-brand-accent-text group-hover:underline transition-colors duration-150 truncate w-full"
      title={i18n.t("collection.filterByAlbum", {
        album: album.album || i18n.t("collection.unknownAlbum"),
      })}
    >
      {album.album || i18n.t("collection.unknownAlbum")}
    </LinkButton>
    {#if !compact}
      <div class="flex items-center justify-between mt-0.5 gap-2">
        {#if showArtist}
          {#if album.artist}
            <LinkButton
              onclick={(e) => {
                e.stopPropagation();
                navigationStore.viewArtist(album.artist || "");
              }}
              dir="auto"
              class="relative z-10 -my-1 text-xs text-brand-text-secondary truncate min-w-0 font-medium"
              title={i18n.t("collection.filterByArtist", { artist: album.artist })}
            >
              {album.artist}
            </LinkButton>
          {:else}
            <span class="text-xs text-brand-text-secondary text-start truncate min-w-0 font-medium">
              {i18n.t("collection.variousArtists")}
            </span>
          {/if}
        {:else}
          <span></span>
        {/if}
        <span class="text-xs text-brand-text-secondary font-medium shrink-0">
          {formatAlbumYear(album)}
        </span>
      </div>
    {/if}
  </div>
  {#if !plain}
    <div
      class="absolute inset-0 rounded-b-xl ring-2 ring-inset ring-transparent group-hover:ring-brand-accent transition-[box-shadow] duration-200 pointer-events-none"
    ></div>
  {/if}
</CardShell>
