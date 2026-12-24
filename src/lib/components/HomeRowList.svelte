<script lang="ts">
  import { songCoverSeed } from "../utils/covers";
  import { songDisplayTitle } from "../utils/songTitle";
  import { isLiveSong, type HomeItem, type Song, type Playlist, type AlbumItem } from "../types";
  import CardShell from "./CardShell.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { rateAlbum } from "../utils/stats";
  import CoverArt from "./CoverArt.svelte";
  import PlaylistCoverThumb from "./PlaylistCoverThumb.svelte";
  import SongRating from "./SongRating.svelte";
  import FavouriteCornerFlag from "./FavouriteCornerFlag.svelte";
  import SongContextMenu from "./SongContextMenu.svelte";
  import AlbumContextMenu from "./AlbumContextMenu.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import {
    autoPlaylistRefFromPlaylist,
    formatPlaylistItemCount,
    getPlaylistKindAndSubtitle,
    getPlaylistDisplayName,
    queueAlbumAsPlaylist,
  } from "../utils/playlist";
  import { CaretRightIcon as ChevronRight } from "phosphor-svelte";
  import { rowClasses, rowListGap, useCardAppearance } from "../utils/cardAppearance";
  import { formatAlbumYear } from "../utils/albumYear";

  const appearance = useCardAppearance();

  interface Props {
    title?: string;
    items: HomeItem[];
    /** "rank" shows a 01-05 numeral; "added" shows a relative added date. */
    variant: "rank" | "added";
    /** When provided, the title becomes a clickable button that navigates to
     * the category's full expanded view (see #169). */
    onHeaderClick?: () => void;
  }

  let { title, items, variant, onHeaderClick }: Props = $props();

  let contextMenuState = $state<{
    x: number;
    y: number;
    item: Extract<HomeItem, { type: "song" | "album" }>;
  } | null>(null);

  function keyFor(item: HomeItem): string {
    if (item.type === "song") return "s_" + item.song.id;
    if (item.type === "playlist") return "p_" + item.playlist.id;
    return "a_" + (item.album.album || "") + "_" + (item.album.artist || "");
  }

  function titleFor(item: HomeItem): string {
    if (item.type === "song") return songDisplayTitle(item.song);
    if (item.type === "album") return item.album.album || i18n.t("collection.unknownAlbum");
    return getPlaylistDisplayName(item.playlist);
  }

  function playlistCategoryFor(playlist: Playlist): string {
    return getPlaylistKindAndSubtitle(playlist).subtitle ?? "";
  }

  function subtitleFor(item: HomeItem): string {
    if (item.type === "song") return item.song.artist || i18n.t("collection.unknownArtist");
    if (item.type === "album") return item.album.artist || i18n.t("collection.variousArtists");
    return playlistCategoryFor(item.playlist);
  }

  function yearFor(item: HomeItem): string {
    if (item.type === "song") return item.song.year ? String(item.song.year) : "";
    if (item.type === "album") return formatAlbumYear(item.album);
    return "";
  }

  function trailingLabel(item: HomeItem): string {
    if (item.type === "playlist") return i18n.t("playlists.playlistTypeLabel");
    return "";
  }

  function trackCountFor(item: HomeItem): string {
    if (item.type === "playlist") {
      return formatPlaylistItemCount(item.playlist, item.playlist.track_count);
    }
    return "";
  }

  function rankFor(item: HomeItem, index: number): number {
    return index + 1;
  }

  // Mirrors ArtistDetailView's openPlaylist: system auto-playlists open
  // in AutoPlaylistDetailView, custom playlists (including Smart Playlists)
  // in the regular PlaylistView.
  function openPlaylist(playlist: Playlist) {
    const autoRef = autoPlaylistRefFromPlaylist(playlist);
    if (autoRef) {
      navigationStore.viewAutoPlaylist(autoRef);
      return;
    }
    playlistsStore.selectPlaylist(playlist.id);
    navigationStore.viewPlaylist(playlist.id);
  }

  function openItem(item: HomeItem) {
    if (item.type === "song" && item.song.album) {
      navigationStore.viewAlbum(item.song.album, item.song.id);
    } else if (item.type === "song") {
      playerStore.playSong(item.song.id);
    } else if (item.type === "album") {
      navigationStore.viewAlbum(
        item.album.album || "",
        undefined,
        item.album.album_key ?? undefined,
      );
    } else if (item.type === "playlist") {
      openPlaylist(item.playlist);
    }
  }

  function handleContextMenu(e: MouseEvent, item: HomeItem) {
    if (item.type !== "song" && item.type !== "album") return;
    e.preventDefault();
    contextMenuState = { x: e.clientX, y: e.clientY, item };
  }

  async function rateSong(song: Song, rating: number) {
    song.rating = await invoke<number>("set_song_rating", { songId: song.id, rating });
  }

  async function setLoved(song: Song, loved: number) {
    song.loved = await invoke<number>("set_song_loved", { songId: song.id, loved });
  }

  async function handleRateAlbum(album: AlbumItem, rating: number) {
    const normalized = await rateAlbum(album.album, rating);
    if (normalized !== null) album.rating = normalized;
  }
</script>

<div class="h-full flex flex-col gap-4">
  {#if title && onHeaderClick}
    <button
      type="button"
      onclick={onHeaderClick}
      class="group flex items-center gap-1 text-xl font-semibold text-brand-text-primary hover:text-brand-accent-text transition-colors"
    >
      {title}
      <ChevronRight
        class="w-5 h-5 opacity-0 group-hover:opacity-100 transition-opacity rtl:rotate-180"
      />
    </button>
  {:else if title}
    <h2 class="flex items-center gap-2 text-xl font-semibold text-brand-text-primary">
      {title}
    </h2>
  {/if}

  <div class="flex-1 flex flex-col {rowListGap(appearance)}">
    {#each items as item, i (keyFor(item))}
      <CardShell
        label={[titleFor(item), subtitleFor(item)].filter(Boolean).join(", ")}
        onclick={() => openItem(item)}
        oncontextmenu={(e) => handleContextMenu(e, item)}
        class={rowClasses(appearance)}
      >
        {#if variant === "rank"}
          <div class="w-14 shrink-0 flex flex-col items-center gap-0.5">
            <span class="text-center text-sm font-bold text-brand-text-secondary tabular-nums">
              {String(rankFor(item, i)).padStart(2, "0")}
            </span>
          </div>
        {/if}

        <div class="relative shrink-0 overflow-hidden">
          {#if item.type === "song"}
            <CoverArt
              songId={item.song.id}
              seed={songCoverSeed(item.song)}
              artEmbedded={item.song.art_embedded}
              artAutomatic={item.song.art_automatic}
              artManual={item.song.art_manual}
              sizeClass="w-11 h-11"
              contain={isLiveSong(item.song)}
            />
          {:else if item.type === "album"}
            <CoverArt
              songId={item.album.sample_song_id ?? undefined}
              seed={item.album.album_key ?? undefined}
              artEmbedded={item.album.art_embedded}
              artAutomatic={item.album.art_automatic}
              artManual={item.album.art_manual}
              sizeClass="w-11 h-11"
            />
            {#if item.album.rating === 5}
              <FavouriteCornerFlag size="sm" />
            {/if}
          {:else}
            <PlaylistCoverThumb playlist={item.playlist} sizeClass="w-11 h-11" />
          {/if}
        </div>

        {#if item.type === "album" || item.type === "song"}
          <div class="min-w-0 flex-1 flex flex-col gap-0.5">
            <div class="flex items-center justify-between gap-2">
              <p class="truncate text-sm font-semibold text-brand-text-primary min-w-0">
                {titleFor(item)}
              </p>
              <span class="text-xs text-brand-text-secondary font-medium tabular-nums shrink-0">
                {yearFor(item)}
              </span>
            </div>
            <div class="@container flex items-center justify-between gap-2">
              <p class="truncate text-xs text-brand-text-secondary font-medium min-w-0">
                {subtitleFor(item)}
              </p>
              <span class="relative z-10 shrink-0">
                {#if item.type === "song"}
                  <SongRating
                    revealOnInteract
                    rating={item.song.rating}
                    loved={item.song.loved}
                    onRate={(r) => rateSong(item.song, r)}
                    onSetLoved={(l) => setLoved(item.song, l)}
                    size="sm"
                  />
                {:else}
                  <SongRating
                    isAlbum
                    heartWhenNarrow
                    revealOnInteract
                    rating={item.album.rating}
                    onRate={(r) => handleRateAlbum(item.album, r)}
                    size="sm"
                  />
                {/if}
              </span>
            </div>
          </div>
        {:else}
          <div class="min-w-0 flex-1 flex flex-col gap-0.5">
            <div class="flex items-center justify-between gap-2">
              <p class="truncate text-sm font-semibold text-brand-text-primary min-w-0">
                {titleFor(item)}
              </p>
              <span class="text-xs text-brand-text-secondary font-medium tabular-nums shrink-0">
                {trailingLabel(item)}
              </span>
            </div>
            <div class="flex items-center justify-between gap-2">
              <p class="truncate text-xs text-brand-text-secondary font-medium min-w-0">
                {subtitleFor(item)}
              </p>
              <span class="text-xs text-brand-text-secondary truncate shrink-0">
                {trackCountFor(item)}
              </span>
            </div>
          </div>
        {/if}
      </CardShell>
    {/each}

    {#if items.length === 0}
      <p class="text-sm text-brand-text-secondary px-3 py-6 text-center">
        {i18n.t("home.emptyState")}
      </p>
    {/if}
  </div>
</div>

{#if contextMenuState}
  {#if contextMenuState.item.type === "song"}
    {const song = $derived(contextMenuState.item.song)}
    <SongContextMenu
      x={contextMenuState.x}
      y={contextMenuState.y}
      {song}
      onPlay={() => playerStore.playSong(song.id)}
      onGoToArtist={() =>
        navigationStore.viewArtist(song.album_artist?.trim() || song.artist || "")}
      onGoToAlbum={() => navigationStore.viewAlbum(song.album || "")}
      onClose={() => {
        contextMenuState = null;
      }}
    />
  {:else}
    {const album = $derived(contextMenuState.item.album)}
    <AlbumContextMenu
      x={contextMenuState.x}
      y={contextMenuState.y}
      albumName={album.album || i18n.t("collection.unknownAlbum")}
      albumKey={album.album_key ?? undefined}
      artistName={album.artist || undefined}
      rating={album.album ? album.rating : undefined}
      onPlay={() => queueAlbumAsPlaylist(album)}
      onGoToArtist={album.artist ? () => navigationStore.viewArtist(album.artist!) : undefined}
      onClose={() => {
        contextMenuState = null;
      }}
    />
  {/if}
{/if}
