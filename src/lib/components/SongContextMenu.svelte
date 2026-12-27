<script lang="ts">
  import { songDisplayTitle } from "../utils/songTitle";
  import { isRemoteSource } from "../utils/remoteSource";
  import {
    PlayIcon as Play,
    MicrophoneStageIcon as Mic2,
    DiscIcon as DiscAlbum,
    PencilSimpleIcon as Edit3,
    FolderIcon as Folder,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    ArrowSquareOutIcon as OpenInPicard,
    EyeSlashIcon as EyeSlash,
    EyeIcon as Eye,
    ChartBarIcon as BarChart2,
    ShareNetworkIcon as Share,
    RadioIcon as Radio,
    HeartIcon,
    HeartBreakIcon,
    ShieldCheckIcon as ShieldCheck,
    ProhibitIcon as Prohibit,
    TrashIcon as Trash2,
  } from "phosphor-svelte";
  import { invoke } from "@tauri-apps/api/core";
  import type { Snippet } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { withFailureToast, showError } from "../utils/actionError";
  import { picardStore } from "../stores/picard.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { provenanceStore } from "../stores/provenance.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { radioStore } from "../stores/radio.svelte";
  import { startSongRadio } from "../utils/playlist";
  import { effectiveArtist } from "../utils/multiValue";
  import {
    isLocalLosslessSong,
    isOnlineLyricsSource,
    stationUuidOf,
    type Song,
    type Playlist,
    type LyricsPayload,
  } from "../types";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ShareModal from "./ShareModal.svelte";
  import ViewInFilesItem from "./ViewInFilesItem.svelte";
  import AddToPlaylistSubmenu from "./AddToPlaylistSubmenu.svelte";
  import AddToDeviceMenuItem from "./AddToDeviceMenuItem.svelte";

  let {
    x,
    y,
    song,
    selectedCount = 1,
    selectedSongIds,
    selectedSongs,
    onPlay,
    onAddToQueue,
    onAddToPlaylist,
    onGoToArtist,
    onGoToAlbum,
    onEditTags,
    onEditBatchTags,
    onOpenInPicard,
    onOrganizeFiles,
    onRemove,
    removeLabel,
    onClose,
    notice,
    showViewInFiles = true,
    favouriteShortcut,
    leading,
    trailing,
  }: {
    x: number;
    y: number;
    song: Song;
    selectedCount?: number;
    selectedSongIds?: number[];
    selectedSongs?: Song[];
    onPlay: () => void;
    onAddToQueue?: () => void;
    onAddToPlaylist?: ((playlistId: number) => void) | (() => void);
    onGoToArtist?: () => void;
    onGoToAlbum?: () => void;
    onEditTags?: () => void;
    onEditBatchTags?: () => void;
    onOpenInPicard?: () => void;
    onOrganizeFiles?: () => void;
    /** When provided, renders a destructive remove item at the bottom of the menu. */
    onRemove?: () => void;
    /** Overrides the default "Remove from Playlist" / "Remove Selected" label for `onRemove`. */
    removeLabel?: string;
    onClose: () => void;
    /** A sentence added to the toast after adding to the queue or a playlist,
     * e.g. what the caller left out of the selection. */
    notice?: string;
    /** False where the song is already shown in the Files view. */
    showViewInFiles?: boolean;
    /** Shown beside the favourites item, where a shortcut acts on this same song. */
    favouriteShortcut?: string;
    /** The caller's own items, listed above the song actions so they stay in view when the
     * menu is taller than the window (#3336). */
    leading?: Snippet;
    /** Items the caller adds at the end of the menu, after a divider. */
    trailing?: Snippet;
  } = $props();

  /** Set when the song is a live station, which pins to Internet Radio instead of Home. */
  const stationUuid = $derived(stationUuidOf(song));
  $effect(() => {
    if (stationUuid) void radioStore.ensureSavedLoaded();
  });

  /** A success toast, with the caller's `notice` after it as a second sentence
   * (the success messages carry no full stop of their own). */
  function showAdded(message: string) {
    toastStore.show(notice ? `${message}${/[.!?]$/.test(message) ? "" : "."} ${notice}` : message);
  }

  /** What a toast calls the songs acted on: the song's title, or how many. */
  function songsName(count: number): string {
    return count > 1 ? i18n.plural("playlists.songsCount", count) : songDisplayTitle(song);
  }

  async function handleDefaultAddToQueue() {
    const ids = selectedSongIds && selectedSongIds.length > 0 ? selectedSongIds : [song.id];
    const name = songsName(ids.length);
    await withFailureToast("queue", name, async () => {
      await playlistsStore.addSongsToQueue(ids);
      showAdded(i18n.t("playlists.addedToQueueSuccess", { name }, `Added ${name} to Queue`));
    });
  }

  /** The picked list is the song selection when there is one, else just this song. */
  async function handleAddToCustomPlaylist(targetPlaylist: Playlist) {
    const ids = selectedSongIds && selectedSongIds.length > 0 ? selectedSongIds : [song.id];
    await withFailureToast("addToPlaylist", targetPlaylist.name, async () => {
      await playlistsStore.addSongsToPlaylist(targetPlaylist.id, ids);
      showAdded(
        i18n.t(
          "playlists.addedToPlaylistSuccess",
          { name: targetPlaylist.name },
          `Added to ${targetPlaylist.name}`,
        ),
      );
      if (onAddToPlaylist && onAddToPlaylist.length > 0) {
        (onAddToPlaylist as (id: number) => void)(targetPlaylist.id);
      }
    });
  }

  async function handleCreateAndAddToPlaylist(name: string) {
    await withFailureToast("createPlaylist", name, async () => {
      const created = await playlistsStore.createPlaylist(name);
      if (created) {
        const ids = selectedSongIds && selectedSongIds.length > 0 ? selectedSongIds : [song.id];
        await playlistsStore.addSongsToPlaylist(created.id, ids);
        showAdded(
          i18n.t(
            "playlists.addedToPlaylistSuccess",
            { name: created.name },
            `Added to ${created.name}`,
          ),
        );
      }
    });
  }

  const hasLosslessSelected = $derived(
    selectedSongs && selectedSongs.length > 0
      ? selectedSongs.some(isLocalLosslessSong)
      : isLocalLosslessSong(song),
  );

  async function handleVerifyLossless() {
    const candidates = selectedSongs && selectedSongs.length > 0 ? selectedSongs : [song];
    const idsToVerify = candidates.filter(isLocalLosslessSong).map((s) => s.id);
    if (idsToVerify.length === 0) return;

    try {
      await provenanceStore.verifySongs(idsToVerify, song.album || song.title);
    } catch (err) {
      console.error("Batch provenance verification failed:", err);
    }
  }

  async function handleToggleNotIncluded() {
    const ids = selectedSongIds && selectedSongIds.length > 0 ? selectedSongIds : [song.id];
    const notIncluded = !song.not_included;
    await invoke("set_songs_not_included", { songIds: ids, notIncluded });
    const name = songsName(ids.length);
    const message = notIncluded
      ? i18n.t("playlists.markedNotIncluded", { name })
      : i18n.t("playlists.unmarkedNotIncluded", { name });
    toastStore.show(message);
  }

  const picardSelection = $derived(
    selectedSongs && selectedSongs.length > 0 ? selectedSongs : [song],
  );
  const allSelectedRemote = $derived(picardSelection.every(isRemoteSource));

  // Single source of truth for conditional item visibility so section dividers never drift
  // out of sync with their items (e.g. multi-select, remote tracks, or minimal callers).
  const canGoToArtist = $derived(selectedCount === 1 && Boolean(onGoToArtist && song.artist));
  const canGoToAlbum = $derived(selectedCount === 1 && Boolean(onGoToAlbum && song.album));
  const canViewInFiles = $derived(selectedCount === 1 && showViewInFiles);
  const canShare = $derived(selectedCount === 1 && Boolean(song.artist));
  const hasNavigationGroup = $derived(canGoToArtist || canGoToAlbum || canViewInFiles || canShare);

  const canEditTags = $derived(
    (selectedCount === 1 && Boolean(onEditTags)) || (selectedCount > 1 && Boolean(onEditBatchTags)),
  );
  const canRejectLyrics = $derived(selectedCount === 1 && isOnlineLyricsSource(song.lyrics_source));
  const hasTagFileGroup = $derived(
    canEditTags ||
      Boolean(onOrganizeFiles) ||
      Boolean(onOpenInPicard) ||
      hasLosslessSelected ||
      canRejectLyrics,
  );

  let showShareModal = $state(false);
  // See AlbumContextMenu.svelte for why the menu must be hidden (not left
  // mounted) the instant Share is clicked: ContextMenu's outside-click
  // listener would otherwise treat any click inside the portalled
  // ShareModal as "outside this menu" and tear the whole thing down.
  let menuVisible = $state(true);

  async function handleToggleStatsExcluded() {
    const reason = statsExclusionsStore.getSongExclusionReason(song);
    if (reason === "album" && song.album) {
      await statsExclusionsStore.toggleWithToast("album", song.album);
    } else if (reason === "artist") {
      const artist = effectiveArtist(song.album_artist, song.artist);
      if (artist) {
        await statsExclusionsStore.toggleWithToast("artist", artist);
      }
    } else {
      await statsExclusionsStore.toggleWithToast("song", String(song.id), songDisplayTitle(song));
    }
  }

  async function handleToggleFavourite() {
    const isFav = song.loved === 1;
    const newLoved = isFav ? 0 : 1;
    try {
      song.loved = await invoke<number>("set_song_loved", { songId: song.id, loved: newLoved });
    } catch (e) {
      console.error("Failed to update favourite:", e);
    }
  }

  async function handleToggleDislike() {
    const newLoved = song.loved === -1 ? 0 : -1;
    try {
      song.loved = await invoke<number>("set_song_loved", { songId: song.id, loved: newLoved });
      // Disliking also changes what gets picked for the listener, so say so.
      if (song.loved === -1) {
        toastStore.show(i18n.t("rating.dislikedToast", { name: songDisplayTitle(song) }));
      }
    } catch (e) {
      console.error("Failed to update dislike:", e);
    }
  }
</script>

{#if menuVisible}
  <ContextMenu {x} {y} {onClose}>
    <div
      class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
    >
      {#if selectedCount > 1}
        {i18n.t("playlists.selectedCount", { count: selectedCount })}
      {:else}
        {songDisplayTitle(song)}
      {/if}
    </div>

    {#if leading}
      {@render leading()}
      <ContextMenuDivider />
    {/if}

    <ContextMenuItem
      icon={Play}
      accent
      label={selectedCount > 1
        ? i18n.t("playlists.contextMenuPlay")
        : i18n.t("playlists.contextMenuPlaySong")}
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

    {#if selectedCount === 1}
      <ContextMenuItem
        icon={Radio}
        label={i18n.t("playlists.contextMenuStartSongRadio", {}, "Start song radio")}
        onclick={async () => {
          await startSongRadio(song);
          onClose();
        }}
      />
    {/if}

    <AddToPlaylistSubmenu
      onSelectPlaylist={handleAddToCustomPlaylist}
      onCreatePlaylist={handleCreateAndAddToPlaylist}
      {onClose}
    />

    {#if !allSelectedRemote}
      <AddToDeviceMenuItem
        songIds={selectedSongIds && selectedSongIds.length > 0 ? selectedSongIds : [song.id]}
        {onClose}
      />
    {/if}

    <ContextMenuDivider />

    {#if selectedCount === 1}
      <ContextMenuItem
        icon={HeartIcon}
        label={song.loved === 1
          ? i18n.t("rating.unfavoriteTooltip")
          : i18n.t("rating.favoriteTooltip")}
        shortcut={favouriteShortcut}
        onclick={() => {
          handleToggleFavourite();
          onClose();
        }}
      />

      <ContextMenuItem
        icon={HeartBreakIcon}
        label={song.loved === -1 ? i18n.t("rating.clearHateTooltip") : i18n.t("rating.hateAction")}
        onclick={() => {
          handleToggleDislike();
          onClose();
        }}
      />

      {#if stationUuid}
        <!-- A station is pinned to Internet Radio, never to Home (#2470). -->
        <ContextMenuItem
          icon={radioStore.isSaved(stationUuid) ? PinOff : Pin}
          label={radioStore.isSaved(stationUuid)
            ? i18n.t("radio.unsaveStation")
            : i18n.t("radio.saveStation")}
          onclick={() => {
            void radioStore.toggleSaveByUuid(stationUuid);
            onClose();
          }}
        />
      {:else}
        <ContextMenuItem
          icon={pinnedStore.isPinned("song", String(song.id)) ? PinOff : Pin}
          label={pinnedStore.isPinned("song", String(song.id))
            ? i18n.t("playlists.contextMenuUnpinHome")
            : i18n.t("playlists.contextMenuPinHome")}
          onclick={() => {
            pinnedStore.toggle("song", String(song.id));
            onClose();
          }}
        />
      {/if}
    {/if}

    <ContextMenuItem
      icon={song.not_included ? Eye : EyeSlash}
      label={song.not_included
        ? i18n.t("playlists.contextMenuIncludeInPlaylists")
        : i18n.t("playlists.contextMenuMarkNotIncluded")}
      onclick={() => {
        handleToggleNotIncluded();
        onClose();
      }}
    />

    {#if selectedCount === 1}
      <ContextMenuItem
        icon={BarChart2}
        label={statsExclusionsStore.isSongExcluded(song)
          ? i18n.t("stats.includeInStats")
          : i18n.t("stats.excludeFromStats")}
        onclick={() => {
          handleToggleStatsExcluded();
          onClose();
        }}
      />
    {/if}

    {#if hasNavigationGroup}
      <ContextMenuDivider />

      {#if canGoToArtist}
        <ContextMenuItem
          icon={Mic2}
          label={i18n.t("playlists.contextMenuGoArtist")}
          onclick={() => {
            onGoToArtist?.();
            onClose();
          }}
        />
      {/if}

      {#if canGoToAlbum}
        <ContextMenuItem
          icon={DiscAlbum}
          label={i18n.t("playlists.contextMenuGoAlbum")}
          onclick={() => {
            onGoToAlbum?.();
            onClose();
          }}
        />
      {/if}

      {#if canViewInFiles}
        <ViewInFilesItem songId={song.id} {onClose} />
      {/if}

      {#if canShare}
        <ContextMenuItem
          icon={Share}
          label={i18n.t("shareModal.menuItem")}
          onclick={() => {
            menuVisible = false;
            showShareModal = true;
          }}
        />
      {/if}
    {/if}

    {#if hasTagFileGroup}
      <ContextMenuDivider />

      {#if canEditTags}
        <ContextMenuItem
          icon={Edit3}
          label={i18n.t("collection.editTagsMenuItem")}
          onclick={() => {
            if (selectedCount === 1) onEditTags?.();
            else onEditBatchTags?.();
            onClose();
          }}
        />
      {/if}

      {#if onOrganizeFiles}
        <ContextMenuItem
          icon={Folder}
          label={i18n.t("organizer.title")}
          onclick={() => {
            onOrganizeFiles?.();
            onClose();
          }}
        />
      {/if}

      {#if onOpenInPicard}
        <ContextMenuItem
          icon={OpenInPicard}
          label={i18n.t("picard.openInPicard")}
          onclick={() => {
            onOpenInPicard?.();
            onClose();
          }}
          disabled={!picardStore.available || allSelectedRemote}
          title={!picardStore.available
            ? i18n.t("picard.notFoundTooltip")
            : allSelectedRemote
              ? i18n.t("picard.remoteNotSupportedTooltip")
              : undefined}
        />
      {/if}

      {#if hasLosslessSelected}
        <ContextMenuItem
          icon={ShieldCheck}
          label={selectedCount > 1
            ? i18n.t(
                "collection.verifyAuthenticityCount",
                { count: selectedCount },
                `Check audio quality (${selectedCount})`,
              )
            : i18n.t("collection.verifyAuthenticity", {}, "Check audio quality")}
          onclick={() => {
            handleVerifyLossless();
            onClose();
          }}
        />
      {/if}

      {#if canRejectLyrics}
        <ContextMenuItem
          icon={Prohibit}
          label={i18n.t("lyrics.rejectMatch", {}, "Reject online lyrics")}
          onclick={async () => {
            const songId = song.id;
            onClose();
            try {
              const nextLyrics = await invoke<LyricsPayload | null>("reject_song_lyrics", {
                songId,
              });
              if (playerStore.currentSong && playerStore.currentSong.id === songId) {
                playerStore.currentSong.lyrics = nextLyrics?.text;
                playerStore.currentSong.lyrics_source = nextLyrics?.source;
              }
              toastStore.show(
                i18n.t("lyrics.rejectMatchSuccess", {}, "Lyrics match rejected and blocklisted"),
                "success",
              );
            } catch (e: any) {
              showError(i18n.t("actionErrors.rejectLyrics"), e);
            }
          }}
        />
      {/if}
    {/if}

    {#if onRemove}
      <ContextMenuDivider />
      <ContextMenuItem
        icon={Trash2}
        destructive
        label={removeLabel ??
          (selectedCount > 1
            ? i18n.t("playlists.removeSelected")
            : i18n.t("playlists.contextMenuRemove"))}
        onclick={() => {
          onRemove();
          onClose();
        }}
      />
    {/if}

    {#if trailing}
      <ContextMenuDivider />
      {@render trailing()}
    {/if}
  </ContextMenu>
{/if}

{#if showShareModal && song.artist}
  <ShareModal
    entity={{ kind: "artist", artistName: song.artist }}
    onClose={() => {
      showShareModal = false;
      onClose();
    }}
  />
{/if}
