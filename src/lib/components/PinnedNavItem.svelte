<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import type { NavigablePin } from "../utils/pinnedNav";
  import CoverArt from "./CoverArt.svelte";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import { collectionStore } from "../stores/collection.svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import {
    resolveArtistPortraitUrl,
    getArtistCoverStack,
    songsToCoverStack,
    type CoverStackItem,
  } from "../utils/covers";
  import { getArtistAlbums, getArtistSongs } from "../utils/artist";
  import { fetchAutoPlaylistCoverSongs, hasBackingRow } from "../utils/playlist";
  import { SIDEBAR_CAPTION_TEXT_CLASS, SIDEBAR_NAV_TEXT_CLASS } from "../utils/sidebarNav";
  import { type ExtendedArtworkResponse, type PlaylistItem } from "../types";

  interface Props {
    pin: NavigablePin;
    collapsed?: boolean;
    index?: number;
    isDragged?: boolean;
    isDragOver?: boolean;
    dropIndicatorPosition?: "top" | "bottom";
    onclick?: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    onpointerdown?: (e: PointerEvent) => void;
    onkeydown?: (e: KeyboardEvent) => void;
  }

  let {
    pin,
    collapsed = false,
    index,
    isDragged = false,
    isDragOver = false,
    dropIndicatorPosition = "top",
    onclick,
    oncontextmenu,
    onpointerdown,
    onkeydown,
  }: Props = $props();

  let artistArtwork = $state<ExtendedArtworkResponse | null>(null);

  $effect(() => {
    if (pin.type !== "artist" || !pin.artist?.name) {
      artistArtwork = null;
      return;
    }
    let cancelled = false;
    collectionStore.getExtendedArtworkForArtist(pin.artist.name).then((res) => {
      if (!cancelled) artistArtwork = res;
    });
    return () => {
      cancelled = true;
    };
  });

  let artistProfile = $derived(
    pin.artist?.name ? collectionStore.getArtistProfile(pin.artist.name) : null,
  );
  let artistPortraitUrl = $derived(
    pin.type === "artist"
      ? resolveArtistPortraitUrl(
          artistArtwork?.artist_portrait_uri,
          artistProfile?.fetched_image_filename,
          pin.artist?.name,
        )
      : null,
  );

  let artistFrontCover = $derived.by(() => {
    if (pin.type !== "artist" || !pin.artist?.name) return null;
    const albums = getArtistAlbums(collectionStore.albums, pin.artist.name);
    const songs = getArtistSongs(collectionStore.songs, pin.artist.name);
    return getArtistCoverStack(albums, songs, 1)[0] ?? null;
  });

  const IconComponent = $derived(pin.icon);
  const autoKind = $derived(pin.type === "auto_playlist" ? pin.autoPlaylist?.kind : undefined);
  const tintClass = $derived(autoKind ? getPlaylistCardTheme(autoKind).tintClass : null);
  const tooltipText = $derived(pin.subtitle ? `${pin.title} • ${pin.subtitle}` : pin.title);

  let playlistCustomCoverUrl = $derived.by(() => {
    if (pin.type === "playlist" && pin.playlist && !pin.playlist.is_queue) {
      return customCoversStore.urlFor(playlistCoverTarget(pin.playlist.id, pin.title).target);
    }
    if (
      pin.type === "auto_playlist" &&
      pin.autoPlaylist?.playlistId !== undefined &&
      hasBackingRow(pin.autoPlaylist.kind)
    ) {
      return customCoversStore.urlFor(
        playlistCoverTarget(pin.autoPlaylist.playlistId, pin.title).target,
      );
    }
    return null;
  });

  let playlistFrontCover = $state<CoverStackItem | null>(null);

  $effect(() => {
    if (playlistCustomCoverUrl) {
      playlistFrontCover = null;
      return;
    }

    if (pin.type === "playlist" && pin.playlist && !pin.playlist.is_queue) {
      const playlistId = pin.playlist.id;
      let cancelled = false;
      invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId })
        .then((items) => {
          if (cancelled) return;
          const songs = (items ?? []).filter((t) => !!t.song).map((t) => t.song!);
          playlistFrontCover = songsToCoverStack(songs, 18)[0] ?? null;
        })
        .catch(() => {
          if (!cancelled) playlistFrontCover = null;
        });
      return () => {
        cancelled = true;
      };
    }

    if (
      pin.type === "auto_playlist" &&
      pin.autoPlaylist &&
      pin.autoPlaylist.kind !== "missing_metadata"
    ) {
      const { kind, selector, playlistId } = pin.autoPlaylist;
      let cancelled = false;
      fetchAutoPlaylistCoverSongs({ kind, selector, playlistId })
        .then((songs) => {
          if (cancelled) return;
          playlistFrontCover = songsToCoverStack(songs)[0] ?? null;
        })
        .catch(() => {
          if (!cancelled) playlistFrontCover = null;
        });
      return () => {
        cancelled = true;
      };
    }

    playlistFrontCover = null;
  });
</script>

<div
  role="button"
  tabindex="0"
  data-pinned-nav-index={index}
  {onclick}
  {oncontextmenu}
  {onpointerdown}
  {onkeydown}
  ondragstart={(e) => e.preventDefault()}
  title={tooltipText}
  class="relative group transition-colors select-none text-start cursor-grab active:cursor-grabbing {isDragged
    ? 'opacity-40'
    : ''} {collapsed
    ? 'w-10 h-10 flex items-center justify-center rounded-xl mx-auto'
    : 'w-full flex items-center gap-3 px-3 py-1 rounded-lg'} {pin.isActive
    ? 'bg-brand-accent/20 text-brand-accent-text'
    : 'text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-accent/10'}"
>
  {#if isDragOver}
    {#if collapsed}
      <div
        class="absolute inset-0 rounded-xl ring-2 ring-brand-accent pointer-events-none z-10"
      ></div>
    {:else}
      <div
        class="absolute left-1 right-1 h-0.5 bg-brand-accent rounded-full pointer-events-none z-10 {dropIndicatorPosition ===
        'bottom'
          ? '-bottom-0.5'
          : '-top-0.5'}"
      ></div>
    {/if}
  {/if}

  <!-- Artwork / Thumbnail Container (square with no rounded corners) -->
  <div
    class="shrink-0 relative overflow-hidden flex items-center justify-center {tintClass
      ? `border ${tintClass}`
      : 'bg-brand-main/60'} {collapsed ? 'w-8 h-8' : 'w-7 h-7'}"
  >
    {#if pin.type === "song" || pin.type === "album"}
      <CoverArt
        songId={pin.coverArt?.songId}
        artEmbedded={pin.coverArt?.artEmbedded}
        artAutomatic={pin.coverArt?.artAutomatic}
        artManual={pin.coverArt?.artManual}
        sizeClass={collapsed ? "w-8 h-8" : "w-7 h-7"}
      />
    {:else if pin.type === "artist"}
      {#if artistPortraitUrl}
        <img
          src={artistPortraitUrl}
          crossorigin="anonymous"
          alt={pin.title}
          class="w-full h-full object-cover"
        />
      {:else if artistFrontCover}
        <CoverArt
          songId={artistFrontCover.songId}
          artEmbedded={artistFrontCover.artEmbedded}
          artAutomatic={artistFrontCover.artAutomatic}
          artManual={artistFrontCover.artManual}
          sizeClass={collapsed ? "w-8 h-8" : "w-7 h-7"}
        />
      {:else}
        <IconComponent
          class={collapsed
            ? "w-4 h-4 text-brand-text-secondary"
            : "w-3.5 h-3.5 text-brand-text-secondary"}
        />
      {/if}
    {:else if pin.type === "playlist" || pin.type === "auto_playlist"}
      {#if playlistCustomCoverUrl}
        <img
          src={playlistCustomCoverUrl}
          alt={pin.title}
          loading="lazy"
          class="w-full h-full object-cover"
        />
      {:else if playlistFrontCover}
        <CoverArt
          songId={playlistFrontCover.songId}
          artEmbedded={playlistFrontCover.artEmbedded}
          artAutomatic={playlistFrontCover.artAutomatic}
          artManual={playlistFrontCover.artManual}
          sizeClass={collapsed ? "w-8 h-8" : "w-7 h-7"}
        />
      {:else if autoKind}
        <PlaylistKindIcon kind={autoKind} sizeClass={collapsed ? "w-4 h-4" : "w-3.5 h-3.5"} />
      {:else}
        <IconComponent
          class={collapsed
            ? "w-4 h-4 text-brand-accent-text"
            : "w-3.5 h-3.5 text-brand-accent-text"}
        />
      {/if}
    {:else if autoKind}
      <PlaylistKindIcon kind={autoKind} sizeClass={collapsed ? "w-4 h-4" : "w-3.5 h-3.5"} />
    {:else}
      <IconComponent
        class={collapsed ? "w-4 h-4 text-brand-accent-text" : "w-3.5 h-3.5 text-brand-accent-text"}
      />
    {/if}
  </div>

  <!-- Text metadata (expanded only) -->
  {#if !collapsed}
    <div class="flex-1 min-w-0 flex flex-col justify-center leading-tight">
      <span class="truncate {SIDEBAR_NAV_TEXT_CLASS}">
        {pin.title}
      </span>
      {#if pin.subtitle}
        <span class="truncate {SIDEBAR_CAPTION_TEXT_CLASS} text-brand-text-secondary">
          {pin.subtitle}
        </span>
      {/if}
    </div>
  {/if}
</div>
