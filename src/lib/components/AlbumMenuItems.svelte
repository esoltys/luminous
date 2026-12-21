<!--
  @component
  Shared album menu items rendered inside `<ContextMenu>` by both `AlbumContextMenu.svelte`
  (`mode="context"`) and `AlbumDetailView.svelte`'s overflow menu (`mode="overflow"`).

  Owns the canonical item order, divider grouping, i18n labels, availability guards, and
  default album action dispatchers. When `songs` is omitted (`AlbumContextMenu`), tracks
  are fetched once on open via `get_songs_by_album` so every guard (remote-only Picard,
  local lossless Verify, release-group MBID tooltips) matches `AlbumDetailView` before
  the user clicks.
-->
<script lang="ts">
  import {
    PlayIcon as Play,
    MicrophoneStageIcon as Mic2,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    PencilSimpleIcon as Edit3,
    ArrowsClockwiseIcon as RefreshCw,
    DownloadSimpleIcon as RetrieveDetails,
    ArrowSquareOutIcon as OpenInPicard,
    ArrowSquareOutIcon as ExternalLink,
    ChartBarIcon as BarChart2,
    ShareNetworkIcon as Share,
    ShieldCheckIcon as ShieldCheck,
  } from "phosphor-svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../stores/i18n.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { provenanceStore } from "../stores/provenance.svelte";
  import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { isLocalLosslessSong, type Playlist, type Song } from "../types";
  import {
    findReleaseGroupMbid,
    refreshAlbumMetadata,
    retrieveAlbumDetailsTask,
  } from "../utils/albumDetails";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { openInPicard } from "../utils/picard";
  import { isRemoteSource } from "../utils/remoteSource";
  import AddToDeviceMenuItem from "./AddToDeviceMenuItem.svelte";
  import AddToPlaylistSubmenu from "./AddToPlaylistSubmenu.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import CoverArtMenuItems from "./CoverArtMenuItems.svelte";
  import ViewInFilesItem from "./ViewInFilesItem.svelte";

  interface AlbumMenuItemsProps {
    /** Display/lookup name of the album. Empty/falsy disables album-specific metadata actions. */
    albumName: string;
    /** Canonical album key used for cover art operations and disambiguated queries. */
    albumKey?: string;
    /** Album artist name used for device sync and "Go to artist" navigation. */
    artistName?: string;
    /** Menu surface: "context" includes Play, Pin, Share, Go to artist; "overflow" omits actions already in the detail header. */
    mode: "context" | "overflow";
    /** Optional preloaded tracks (from AlbumDetailView) to avoid IPC fetches and enable synchronous guards. */
    songs?: Song[];
    /** True while the host is still loading `songs`. */
    loading?: boolean;
    /** Optional refresh in-flight flag owned by the host. */
    refreshing?: boolean;
    /** Optional enrichment in-flight flag owned by the host. */
    retrievingDetails?: boolean;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onAddToPlaylist?: () => void;
    onGoToArtist?: () => void;
    onEditAlbum?: () => void;
    onRefreshAlbum?: () => void;
    onRetrieveDetails?: () => void;
    onOpenCritiqueBrainz?: () => void;
    onOpenInPicard?: () => void;
    onShare?: () => void;
    onClose: () => void;
  }

  let {
    albumName,
    albumKey,
    artistName,
    mode,
    songs,
    loading = false,
    refreshing = false,
    retrievingDetails = false,
    onPlay,
    onAddToQueue,
    onAddToPlaylist,
    onGoToArtist,
    onEditAlbum,
    onRefreshAlbum,
    onRetrieveDetails,
    onOpenCritiqueBrainz,
    onOpenInPicard,
    onShare,
    onClose,
  }: AlbumMenuItemsProps = $props();

  let fetchedSongs = $state<Song[] | null>(null);
  let pendingFetch: Promise<Song[]> | null = null;

  function fetchSongsFromBackend(album: string, key?: string): Promise<Song[]> {
    return invoke<Song[]>("get_songs_by_album", { album, albumKey: key }).then((res) =>
      Array.isArray(res) ? res : [],
    );
  }

  // When the host doesn't pass preloaded `songs`, fetch once on open so every
  // guard matches AlbumDetailView before the user clicks.
  $effect(() => {
    if (songs !== undefined) return;
    if (!albumName) {
      fetchedSongs = [];
      return;
    }
    const requestedAlbum = albumName;
    const requestedKey = albumKey;
    let cancelled = false;
    const promise = fetchSongsFromBackend(requestedAlbum, requestedKey);
    pendingFetch = promise;
    promise
      .then((list) => {
        if (!cancelled) fetchedSongs = list;
      })
      .catch((err) => {
        console.error("Failed to fetch album songs for menu:", err);
        if (!cancelled) fetchedSongs = [];
      })
      .finally(() => {
        if (pendingFetch === promise) pendingFetch = null;
      });
    return () => {
      cancelled = true;
    };
  });

  const effectiveSongs = $derived(songs ?? fetchedSongs ?? []);
  const releaseGroupMbid = $derived(findReleaseGroupMbid(effectiveSongs));
  const hasReleaseGroupMbid = $derived(releaseGroupMbid.length > 0);
  const localLosslessSongs = $derived(effectiveSongs.filter(isLocalLosslessSong));
  const allRemote = $derived(effectiveSongs.length > 0 && effectiveSongs.every(isRemoteSource));
  const enrichmentActive = $derived(
    retrievingDetails ||
      (albumName ? tasksStore.isTaskActive(`album-enrichment-${albumName.toLowerCase()}`) : false),
  );
  const songsUnavailable = $derived(loading || (songs !== undefined && songs.length === 0));

  async function resolveSongs(album: string, key?: string): Promise<Song[]> {
    if (songs !== undefined) return songs;
    if (fetchedSongs !== null) return fetchedSongs;
    if (pendingFetch) return await pendingFetch;
    if (!album) return [];
    return await fetchSongsFromBackend(album, key);
  }

  async function handleDefaultAddToQueue() {
    const album = albumName;
    const key = albumKey;
    try {
      const list = await resolveSongs(album, key);
      const playable = list.filter((s) => !s.not_included);
      if (playable.length > 0) {
        await playlistsStore.addSongsToQueue(playable.map((s) => s.id));
        const name = album || i18n.t("collection.unknownAlbum");
        toastStore.show(
          i18n.t("playlists.addedToQueueSuccess", { name }, `Added ${name} to Queue`),
        );
      }
    } catch (err) {
      console.error("Failed to add album to Queue:", err);
    }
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
    const album = albumName;
    const key = albumKey;
    try {
      const list = await resolveSongs(album, key);
      const songIds = list.filter((s) => !s.not_included).map((s) => s.id);
      if (songIds.length > 0) {
        await playlistsStore.addSongsToPlaylist(targetPlaylist.id, songIds);
      }
    } catch (err) {
      console.error("Failed to add album to playlist:", err);
    }
  }

  async function handleCreateAndAddToPlaylist(name: string) {
    const album = albumName;
    const key = albumKey;
    try {
      const list = await resolveSongs(album, key);
      const songIds = list.filter((s) => !s.not_included).map((s) => s.id);
      await playlistsStore.createPlaylistWithSongs(name, songIds);
    } catch (err) {
      console.error("Failed to create playlist and add album:", err);
    }
  }

  async function handleDefaultRefreshAlbum() {
    if (refreshing || collectionStore.isScanning) return;
    const album = albumName;
    const key = albumKey;
    try {
      const list = await resolveSongs(album, key);
      if (list.length > 0) {
        await refreshAlbumMetadata(list.map((s) => s.id));
      }
    } catch (err) {
      console.error("Failed to refresh album:", err);
      toastStore.show(i18n.t("albumDetail.refreshError", {}, "Failed to refresh album metadata"));
    }
  }

  async function handleDefaultRetrieveDetails() {
    if (enrichmentActive || !hasReleaseGroupMbid || !prefs.onlineEnabled) return;
    await retrieveAlbumDetailsTask(albumName, albumKey);
  }

  function handleDefaultOpenCritiqueBrainz() {
    if (releaseGroupMbid) {
      openExternalUrl(`https://critiquebrainz.org/release-group/${releaseGroupMbid}`);
    }
  }

  async function handleDefaultOpenInPicard() {
    const album = albumName;
    const key = albumKey;
    try {
      const list = await resolveSongs(album, key);
      if (list.length > 0) {
        await openInPicard(list.map((s) => s.id));
      }
    } catch (err) {
      console.error("Failed to open album in Picard:", err);
    }
  }

  async function handleVerifyAlbum() {
    if (localLosslessSongs.length === 0) return;
    const album = albumName;
    const ids = localLosslessSongs.map((s) => s.id);
    try {
      await provenanceStore.verifySongs(ids, album);
    } catch (err) {
      console.error("Failed to verify album authenticity:", err);
    }
  }

  async function handleToggleStatsExcluded() {
    await statsExclusionsStore.toggleWithToast("album", albumName);
  }

  const picardTooltip = $derived(
    !picardStore.available
      ? i18n.t("picard.notFoundTooltip")
      : allRemote
        ? i18n.t("picard.remoteNotSupportedTooltip")
        : undefined,
  );
  const mbidTooltip = $derived(
    hasReleaseGroupMbid
      ? i18n.t(
          "albumDetail.retrieveAlbumDetailsTooltip",
          {},
          "Fetch Discogs, AllMusic, Wikidata and lyrics links from MusicBrainz",
        )
      : i18n.t(
          "albumDetail.retrieveAlbumDetailsNoMbidTooltip",
          {},
          "No MusicBrainz release group ID found for this album",
        ),
  );
  const critiqueBrainzTooltip = $derived(
    hasReleaseGroupMbid
      ? i18n.t(
          "albumDetail.reviewOnCritiqueBrainzTooltip",
          {},
          "Open this album on CritiqueBrainz to read or write reviews",
        )
      : i18n.t(
          "albumDetail.retrieveAlbumDetailsNoMbidTooltip",
          {},
          "No MusicBrainz release group ID found for this album",
        ),
  );
</script>

{#if mode === "context" && onPlay}
  <ContextMenuItem
    icon={Play}
    accent
    label={i18n.t("playlists.contextMenuPlayAlbum")}
    onclick={() => {
      onPlay?.();
      onClose();
    }}
  />
{/if}

<ContextMenuItem
  icon={Layers}
  label={i18n.t("playlists.contextMenuAddQueue", {}, "Add to queue")}
  disabled={songsUnavailable}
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

{#if mode === "context" && onGoToArtist && artistName}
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
    label={i18n.t("albumDetail.editAlbumDetails", {}, "Edit album details…")}
    disabled={loading}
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
    icon={RefreshCw}
    label={i18n.t("albumDetail.refresh", {}, "Refresh album")}
    title={i18n.t("albumDetail.refreshTooltip")}
    disabled={loading || collectionStore.isScanning || refreshing}
    onclick={() => {
      if (onRefreshAlbum) {
        onRefreshAlbum();
      } else {
        void handleDefaultRefreshAlbum();
      }
      onClose();
    }}
  />
  {#if prefs.onlineEnabled}
    <ContextMenuItem
      icon={RetrieveDetails}
      label={i18n.t("albumDetail.retrieveAlbumDetails", {}, "Retrieve album details")}
      title={mbidTooltip}
      disabled={loading || enrichmentActive || !hasReleaseGroupMbid}
      onclick={() => {
        if (onRetrieveDetails) {
          onRetrieveDetails();
        } else {
          void handleDefaultRetrieveDetails();
        }
        onClose();
      }}
    />
    <ContextMenuDivider />
    <ContextMenuItem
      icon={ExternalLink}
      label={i18n.t("albumDetail.reviewOnCritiqueBrainz", {}, "Review on CritiqueBrainz")}
      title={critiqueBrainzTooltip}
      disabled={loading || !hasReleaseGroupMbid}
      onclick={() => {
        if (onOpenCritiqueBrainz) {
          onOpenCritiqueBrainz();
        } else {
          handleDefaultOpenCritiqueBrainz();
        }
        onClose();
      }}
    />
  {/if}
  <ContextMenuItem
    icon={OpenInPicard}
    label={i18n.t("picard.openInPicard")}
    disabled={songsUnavailable || !picardStore.available || allRemote}
    title={picardTooltip}
    onclick={async () => {
      if (onOpenInPicard) {
        onOpenInPicard();
      } else {
        await handleDefaultOpenInPicard();
      }
      onClose();
    }}
  />
  {#if localLosslessSongs.length > 0}
    <ContextMenuItem
      icon={ShieldCheck}
      label={i18n.t("collection.verifyAuthenticity", {}, "Verify audio authenticity")}
      disabled={loading}
      onclick={() => {
        void handleVerifyAlbum();
        onClose();
      }}
    />
  {/if}
  <ViewInFilesItem album={albumName} {onClose} />
  {#if mode === "context" && onShare}
    <ContextMenuItem
      icon={Share}
      label={i18n.t("shareModal.menuItem")}
      onclick={() => {
        onShare?.();
      }}
    />
  {/if}
  <ContextMenuDivider />
  {#if mode === "context"}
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
  {/if}
  <ContextMenuItem
    icon={BarChart2}
    label={statsExclusionsStore.isExcluded("album", albumName)
      ? i18n.t("stats.includeInStats")
      : i18n.t("stats.excludeFromStats")}
    onclick={() => {
      void handleToggleStatsExcluded();
      onClose();
    }}
  />
{/if}

{#if albumKey}
  <ContextMenuDivider />
  <CoverArtMenuItems target={{ kind: "album", album_key: albumKey }} {onClose} />
{/if}
