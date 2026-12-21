<!--
  @component
  Shared artist menu items rendered inside `<ContextMenu>` by both `ArtistContextMenu.svelte`
  (`mode="context"`) and `ArtistDetailView.svelte`'s overflow menu (`mode="overflow"`).

  Owns the canonical item order, divider grouping, i18n labels, availability guards, and
  default artist action dispatchers. When `songs` is omitted (`ArtistContextMenu`), tracks
  are fetched once on open via `get_songs_by_artist` so every guard (remote-only Picard,
  empty artist, MusicBrainz artist ID tooltips) matches `ArtistDetailView` before the user
  clicks.
-->
<script lang="ts">
  import {
    PlayIcon as Play,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    PencilSimpleIcon as Edit3,
    ArrowsClockwiseIcon as RefreshCw,
    DownloadSimpleIcon as RetrieveDetails,
    ImageIcon as RetrieveImage,
    ArrowSquareOutIcon as OpenInPicard,
    ChartBarIcon as BarChart2,
    ShareNetworkIcon as Share,
    RadioIcon as Radio,
  } from "phosphor-svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import type { Playlist, Song } from "../types";
  import {
    artistDetailsTaskId,
    artistImageTaskId,
    hasArtistMusicBrainzId,
    refreshArtistMetadata,
    retrieveArtistDetailsTask,
    retrieveArtistImageTask,
  } from "../utils/artistDetails";
  import { openInPicard } from "../utils/picard";
  import { addArtistToQueue, queueArtistAsPlaylist, startArtistRadio } from "../utils/playlist";
  import { isRemoteSource } from "../utils/remoteSource";
  import AddToDeviceMenuItem from "./AddToDeviceMenuItem.svelte";
  import AddToPlaylistSubmenu from "./AddToPlaylistSubmenu.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import CoverArtMenuItems from "./CoverArtMenuItems.svelte";

  interface ArtistMenuItemsProps {
    /** Display/lookup name of the artist. Empty/falsy disables artist-specific metadata actions. */
    artistName: string;
    /** Menu surface: "context" includes Play, Pin, Share; "overflow" omits actions already in the detail header. */
    mode: "context" | "overflow";
    /** Optional preloaded tracks (from ArtistDetailView) to avoid IPC fetches and enable synchronous guards. */
    songs?: Song[];
    /** True while the host is still loading `songs`. */
    loading?: boolean;
    /** Optional refresh in-flight flag owned by the host. */
    refreshing?: boolean;
    /** Optional details-enrichment in-flight flag owned by the host. */
    retrievingDetails?: boolean;
    /** Optional image-enrichment in-flight flag owned by the host. */
    retrievingImage?: boolean;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onStartRadio?: () => void;
    onEditArtist?: () => void;
    onRefreshArtist?: () => void;
    onRetrieveDetails?: () => void;
    onRetrieveImage?: () => void;
    onOpenInPicard?: () => void;
    onShare?: () => void;
    onClose: () => void;
  }

  let {
    artistName,
    mode,
    songs,
    loading = false,
    refreshing = false,
    retrievingDetails = false,
    retrievingImage = false,
    onPlay,
    onAddToQueue,
    onStartRadio,
    onEditArtist,
    onRefreshArtist,
    onRetrieveDetails,
    onRetrieveImage,
    onOpenInPicard,
    onShare,
    onClose,
  }: ArtistMenuItemsProps = $props();

  let fetchedSongs = $state<Song[] | null>(null);
  let pendingFetch: Promise<Song[]> | null = null;

  function fetchSongsFromBackend(artist: string): Promise<Song[]> {
    return invoke<Song[]>("get_songs_by_artist", { artist }).then((res) =>
      Array.isArray(res) ? res : [],
    );
  }

  // When the host doesn't pass preloaded `songs`, fetch once on open so every
  // guard matches ArtistDetailView before the user clicks.
  $effect(() => {
    if (songs !== undefined) return;
    if (!artistName) {
      fetchedSongs = [];
      return;
    }
    const requestedArtist = artistName;
    let cancelled = false;
    const promise = fetchSongsFromBackend(requestedArtist);
    pendingFetch = promise;
    promise
      .then((list) => {
        if (!cancelled) fetchedSongs = list;
      })
      .catch((err) => {
        console.error("Failed to fetch artist songs for menu:", err);
        if (!cancelled) fetchedSongs = [];
      })
      .finally(() => {
        if (pendingFetch === promise) pendingFetch = null;
      });
    return () => {
      cancelled = true;
    };
  });

  const artistProfile = $derived(
    artistName ? collectionStore.getArtistProfile(artistName) : undefined,
  );
  const songsLoaded = $derived(songs !== undefined || fetchedSongs !== null);
  const effectiveSongs = $derived(songs ?? fetchedSongs ?? []);
  const hasMusicbrainzArtistId = $derived(hasArtistMusicBrainzId(artistProfile, effectiveSongs));
  const allRemote = $derived(effectiveSongs.length > 0 && effectiveSongs.every(isRemoteSource));
  const detailsActive = $derived(
    retrievingDetails ||
      (artistName ? tasksStore.isTaskActive(artistDetailsTaskId(artistName)) : false),
  );
  const imageActive = $derived(
    retrievingImage ||
      (artistName ? tasksStore.isTaskActive(artistImageTaskId(artistName)) : false),
  );
  const songsUnavailable = $derived(loading || (songsLoaded && effectiveSongs.length === 0));

  async function resolveSongs(artist: string): Promise<Song[]> {
    if (songs !== undefined) return songs;
    if (fetchedSongs !== null) return fetchedSongs;
    if (pendingFetch) return await pendingFetch;
    if (!artist) return [];
    return await fetchSongsFromBackend(artist);
  }

  async function handleAddToCustomPlaylist(targetPlaylist: Playlist) {
    const artist = artistName;
    try {
      const list = await resolveSongs(artist);
      const songIds = list.filter((s) => !s.not_included).map((s) => s.id);
      if (songIds.length > 0) {
        await playlistsStore.addSongsToPlaylist(targetPlaylist.id, songIds);
      }
    } catch (err) {
      console.error("Failed to add artist songs to playlist:", err);
    }
  }

  async function handleCreateAndAddToPlaylist(name: string) {
    const artist = artistName;
    try {
      const list = await resolveSongs(artist);
      const songIds = list.filter((s) => !s.not_included).map((s) => s.id);
      await playlistsStore.createPlaylistWithSongs(name, songIds);
    } catch (err) {
      console.error("Failed to create playlist and add artist songs:", err);
    }
  }

  async function handleDefaultRefreshArtist() {
    if (refreshing || collectionStore.isScanning) return;
    const artist = artistName;
    try {
      const list = await resolveSongs(artist);
      await refreshArtistMetadata(artist, list);
    } catch (err) {
      console.error("Failed to refresh artist:", err);
    }
  }

  async function handleDefaultRetrieveDetails() {
    if (detailsActive || !hasMusicbrainzArtistId || !prefs.onlineEnabled) return;
    await retrieveArtistDetailsTask(artistName);
  }

  async function handleDefaultRetrieveImage() {
    if (imageActive || !hasMusicbrainzArtistId || !prefs.onlineEnabled) return;
    await retrieveArtistImageTask(artistName);
  }

  async function handleDefaultOpenInPicard() {
    const artist = artistName;
    try {
      const list = await resolveSongs(artist);
      if (list.length > 0) {
        await openInPicard(list.map((s) => s.id));
      }
    } catch (err) {
      console.error("Failed to open artist in Picard:", err);
    }
  }

  async function handleToggleStatsExcluded() {
    await statsExclusionsStore.toggleWithToast("artist", artistName);
  }

  const noMbidTooltip = $derived(
    i18n.t(
      "artistDetail.retrieveArtistDetailsNoMbidTooltip",
      {},
      "No MusicBrainz artist ID found for this artist",
    ),
  );
  const detailsTooltip = $derived(
    hasMusicbrainzArtistId
      ? i18n.t(
          "artistDetail.retrieveArtistDetailsTooltip",
          {},
          "Fetch Discogs, AllMusic, Wikidata, IMDb and social links from MusicBrainz",
        )
      : noMbidTooltip,
  );
  const imageTooltip = $derived(
    hasMusicbrainzArtistId
      ? i18n.t(
          "artistDetail.retrieveArtistImageTooltip",
          {},
          "Retrieve an artist portrait from fanart.tv or Wikidata",
        )
      : noMbidTooltip,
  );
  const picardTooltip = $derived(
    !picardStore.available
      ? i18n.t("picard.notFoundTooltip")
      : allRemote
        ? i18n.t("picard.remoteNotSupportedTooltip")
        : undefined,
  );
</script>

{#if mode === "context"}
  <ContextMenuItem
    icon={Play}
    accent
    label={i18n.t("playlists.contextMenuPlayArtist", {}, "Play artist")}
    onclick={async () => {
      if (onPlay) {
        onPlay();
      } else {
        await queueArtistAsPlaylist(artistName);
      }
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
      await addArtistToQueue(artistName);
    }
    onClose();
  }}
/>

<ContextMenuItem
  icon={Radio}
  label={i18n.t("playlists.contextMenuStartArtistRadio", {}, "Start artist radio")}
  disabled={songsUnavailable}
  onclick={async () => {
    if (onStartRadio) {
      onStartRadio();
    } else {
      await startArtistRadio(artistName);
    }
    onClose();
  }}
/>

<AddToPlaylistSubmenu
  onSelectPlaylist={handleAddToCustomPlaylist}
  onCreatePlaylist={handleCreateAndAddToPlaylist}
  {onClose}
/>

{#if artistName}
  <AddToDeviceMenuItem
    source={{ kind: "artist", name: artistName }}
    sourceName={artistName}
    {onClose}
  />
{/if}

{#if artistName}
  <ContextMenuDivider />
  <ContextMenuItem
    icon={Edit3}
    label={i18n.t("artistDetail.editArtistDetails", {}, "Edit artist details…")}
    disabled={loading}
    onclick={() => {
      if (onEditArtist) {
        onEditArtist();
      } else {
        navigationStore.viewArtist(artistName);
      }
      onClose();
    }}
  />
  <ContextMenuItem
    icon={RefreshCw}
    label={i18n.t("artistDetail.refresh", {}, "Refresh artist")}
    title={i18n.t("artistDetail.refreshTooltip")}
    disabled={loading || collectionStore.isScanning || refreshing}
    onclick={() => {
      if (onRefreshArtist) {
        onRefreshArtist();
      } else {
        void handleDefaultRefreshArtist();
      }
      onClose();
    }}
  />
  {#if prefs.onlineEnabled}
    <ContextMenuItem
      icon={RetrieveDetails}
      label={i18n.t("artistDetail.retrieveArtistDetails", {}, "Retrieve artist details")}
      title={detailsTooltip}
      disabled={loading || detailsActive || !hasMusicbrainzArtistId}
      onclick={() => {
        if (onRetrieveDetails) {
          onRetrieveDetails();
        } else {
          void handleDefaultRetrieveDetails();
        }
        onClose();
      }}
    />
    <ContextMenuItem
      icon={RetrieveImage}
      label={i18n.t("artistDetail.retrieveArtistImage", {}, "Retrieve artist image")}
      title={imageTooltip}
      disabled={loading || imageActive || !hasMusicbrainzArtistId}
      onclick={() => {
        if (onRetrieveImage) {
          onRetrieveImage();
        } else {
          void handleDefaultRetrieveImage();
        }
        onClose();
      }}
    />
  {/if}
  <ContextMenuDivider />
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
      icon={pinnedStore.isPinned("artist", artistName) ? PinOff : Pin}
      label={pinnedStore.isPinned("artist", artistName)
        ? i18n.t("playlists.contextMenuUnpinHome")
        : i18n.t("playlists.contextMenuPinHome")}
      onclick={() => {
        pinnedStore.toggle("artist", artistName);
        onClose();
      }}
    />
  {/if}
  <ContextMenuItem
    icon={BarChart2}
    label={statsExclusionsStore.isExcluded("artist", artistName)
      ? i18n.t("stats.includeInStats")
      : i18n.t("stats.excludeFromStats")}
    onclick={() => {
      void handleToggleStatsExcluded();
      onClose();
    }}
  />
{/if}

{#if artistName}
  <ContextMenuDivider />
  <CoverArtMenuItems target={{ kind: "artist", key: artistName }} {onClose} />
{/if}
