<script lang="ts">
  import {
    PlayIcon as Play,
    ListPlusIcon as ListPlus,
    MicrophoneStageIcon as Mic2,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    PencilSimpleIcon as Edit3,
    ArrowSquareOutIcon as OpenInPicard,
    ChartBarIcon as BarChart2,
    ShareNetworkIcon as Share,
    ShieldCheckIcon as ShieldCheck,
  } from "phosphor-svelte";
  import Plus from "./PlusIcon.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { provenanceStore } from "../stores/provenance.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { openInPicard } from "../utils/picard";
  import { rateAlbum } from "../utils/stats";
  import { invoke } from "@tauri-apps/api/core";
  import { isLocalLosslessSong, type Song, type Playlist } from "../types";
  import { TOAST_DURATION_MS } from "../constants";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import CoverArtMenuItems from "./CoverArtMenuItems.svelte";
  import ShareModal from "./ShareModal.svelte";
  import StarRating from "./StarRating.svelte";
  import ViewInFilesItem from "./ViewInFilesItem.svelte";
  import AddToDeviceMenuItem from "./AddToDeviceMenuItem.svelte";
  import AddToPlaylistSubmenu from "./AddToPlaylistSubmenu.svelte";

  let {
    x,
    y,
    albumName,
    albumKey,
    artistName,
    rating,
    onPlay,
    onAddToQueue,
    onAddToPlaylist,
    onGoToArtist,
    onEditAlbum,
    onOpenInPicard,
    onClose,
  }: {
    x: number;
    y: number;
    albumName: string;
    albumKey?: string;
    artistName?: string;
    /**
     * The album's current rating (-1 = unrated). Omit to leave the rating row out, e.g. when
     * `albumName` is a placeholder rather than the real album name. The rating is written with
     * `rateAlbum` (utils/stats); every view showing the album follows the backend's `album-stats-changed`
     * event, so hosts need no callback.
     */
    rating?: number;
    onPlay: () => void;
    onAddToQueue?: () => void;
    onAddToPlaylist?: () => void;
    onGoToArtist?: () => void;
    onEditAlbum?: () => void;
    onOpenInPicard?: () => void;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let currentRating = $state(rating ?? -1);

  async function handleRate(next: number) {
    const normalized = await rateAlbum(albumName, next);
    if (normalized !== null) currentRating = normalized;
  }

  let showShareModal = $state(false);
  // The Share item deliberately keeps this component mounted (no onClose())
  // so ShareModal, rendered as its sibling below, survives past the click
  // that opens it. But ContextMenu's own outside-click listener would still
  // treat every click *inside* the portalled ShareModal as "outside this
  // menu" and tear the whole component down — so hide the menu (unmounting
  // it and its listener) the instant Share is clicked, rather than leaving
  // it mounted underneath the modal.
  let menuVisible = $state(true);

  async function handleDefaultAddToQueue() {
    try {
      const songs = await invoke<Song[]>("get_songs_by_album", { album: albumName || "" });
      const playable = songs.filter((s) => !s.not_included);
      if (playable.length > 0) {
        const songIds = playable.map((s) => s.id);
        await playlistsStore.addSongsToQueue(songIds);
        const name = albumName || i18n.t("collection.unknownAlbum");
        toastStore.show(
          i18n.t("playlists.addedToQueueSuccess", { name }, `Added ${name} to Queue`),
        );
      }
    } catch (err) {
      console.error("Failed to add album to Queue:", err);
    }
  }

  async function handleDefaultOpenInPicard() {
    try {
      const songs = await invoke<Song[]>("get_songs_by_album", { album: albumName || "" });
      if (songs.length > 0) {
        await openInPicard(songs.map((s) => s.id));
      }
    } catch (err) {
      console.error("Failed to open album in Picard:", err);
    }
  }

  async function handleToggleStatsExcluded() {
    await statsExclusionsStore.toggleWithToast("album", albumName);
  }

  async function handleVerifyAlbum() {
    try {
      const songs = await invoke<Song[]>("get_songs_by_album", { album: albumName || "" });
      const lossless = songs.filter(isLocalLosslessSong);
      if (lossless.length > 0) {
        await provenanceStore.verifySongs(
          lossless.map((s) => s.id),
          albumName,
        );
      } else {
        toastStore.show(
          i18n.t("collection.noLosslessTracks", {}, "No local lossless tracks in this album"),
          "info",
          TOAST_DURATION_MS,
        );
      }
    } catch (err) {
      console.error("Failed to verify album authenticity:", err);
    }
  }

  async function fetchPlayableSongIds(): Promise<number[]> {
    const songs = await invoke<Song[]>("get_songs_by_album", { album: albumName || "" });
    return songs.filter((s) => !s.not_included).map((s) => s.id);
  }

  async function handleAddToCustomPlaylist(targetPlaylist: Playlist) {
    if (
      onAddToPlaylist &&
      playlistsStore.activeCustomPlaylist &&
      targetPlaylist.id === playlistsStore.activeCustomPlaylist.id
    ) {
      onAddToPlaylist();
      return;
    }
    try {
      const songIds = await fetchPlayableSongIds();
      if (songIds.length > 0) {
        await playlistsStore.addSongsToPlaylist(targetPlaylist.id, songIds);
      }
    } catch (err) {
      console.error("Failed to add album to playlist:", err);
    }
  }

  async function handleCreateAndAddToPlaylist(name: string) {
    try {
      const songIds = await fetchPlayableSongIds();
      await playlistsStore.createPlaylistWithSongs(name, songIds);
    } catch (err) {
      console.error("Failed to create playlist and add album:", err);
    }
  }
</script>

{#if menuVisible}
  <ContextMenu {x} {y} {onClose}>
    <div
      class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
    >
      {albumName || i18n.t("collection.unknownAlbum")}
    </div>

    {#if albumName && rating !== undefined}
      <div
        class="px-3 py-1.5 flex items-center gap-2.5"
        role="group"
        aria-label={i18n.t("rating.label")}
      >
        <span class="text-brand-text-secondary">{i18n.t("rating.label")}</span>
        <StarRating rating={currentRating} onRate={handleRate} size="md" />
      </div>
      <ContextMenuDivider />
    {/if}

    <ContextMenuItem
      icon={Play}
      accent
      label={i18n.t("playlists.contextMenuPlayAlbum")}
      onclick={() => {
        onPlay();
        onClose();
      }}
    />

    <ContextMenuItem
      icon={Layers}
      label={i18n.t("playlists.contextMenuAddQueue", {}, "Add to queue")}
      onclick={async () => {
        if (onAddToQueue) {
          onAddToQueue();
        } else {
          await handleDefaultAddToQueue();
        }
        onClose();
      }}
    />

    <AddToPlaylistSubmenu
      onSelectPlaylist={handleAddToCustomPlaylist}
      onCreatePlaylist={handleCreateAndAddToPlaylist}
      {onClose}
    />

    {#if albumName}
      <AddToDeviceMenuItem
        source={{ kind: "album", album: albumName, artist: artistName || "" }}
        sourceName={artistName ? `${albumName} — ${artistName}` : albumName}
        {onClose}
      />
    {/if}

    {#if onGoToArtist && artistName}
      <ContextMenuDivider />
      <ContextMenuItem
        icon={Mic2}
        label={i18n.t("playlists.contextMenuGoArtist")}
        onclick={() => {
          onGoToArtist?.();
          onClose();
        }}
      />
    {/if}

    {#if albumName}
      <ContextMenuDivider />
      <ContextMenuItem
        icon={Edit3}
        label={i18n.t("albumDetail.editInfoTooltip")}
        onclick={() => {
          if (onEditAlbum) {
            onEditAlbum();
          } else {
            navigationStore.viewAlbum(albumName, undefined, albumKey);
          }
          onClose();
        }}
      />
      <ContextMenuItem
        icon={OpenInPicard}
        label={i18n.t("picard.openInPicard")}
        onclick={async () => {
          if (onOpenInPicard) {
            onOpenInPicard();
          } else {
            await handleDefaultOpenInPicard();
          }
          onClose();
        }}
        disabled={!picardStore.available}
        title={picardStore.available ? undefined : i18n.t("picard.notFoundTooltip")}
      />
      <ContextMenuItem
        icon={ShieldCheck}
        label={i18n.t("collection.verifyAuthenticity", {}, "Verify audio authenticity")}
        onclick={() => {
          handleVerifyAlbum();
          onClose();
        }}
      />
      <ViewInFilesItem album={albumName} {onClose} />
      <ContextMenuItem
        icon={Share}
        label={i18n.t("shareModal.menuItem")}
        onclick={() => {
          menuVisible = false;
          showShareModal = true;
        }}
      />
      <ContextMenuDivider />
      <ContextMenuItem
        icon={pinnedStore.isPinned("album", albumName) ? PinOff : Pin}
        label={pinnedStore.isPinned("album", albumName)
          ? i18n.t("playlists.contextMenuUnpinHome")
          : i18n.t("playlists.contextMenuPinHome")}
        onclick={() => {
          pinnedStore.toggle("album", albumName);
          onClose();
        }}
      />
      <ContextMenuItem
        icon={BarChart2}
        label={statsExclusionsStore.isExcluded("album", albumName)
          ? i18n.t("stats.includeInStats")
          : i18n.t("stats.excludeFromStats")}
        onclick={() => {
          handleToggleStatsExcluded();
          onClose();
        }}
      />
    {/if}
    {#if albumKey}
      <ContextMenuDivider />
      <CoverArtMenuItems target={{ kind: "album", album_key: albumKey }} {onClose} />
    {/if}
  </ContextMenu>
{/if}

{#if showShareModal}
  <ShareModal
    entity={{ kind: "album", albumName }}
    onClose={() => {
      showShareModal = false;
      onClose();
    }}
  />
{/if}
