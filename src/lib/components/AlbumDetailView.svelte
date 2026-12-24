<script lang="ts">
  import { sameAlbum } from "$lib/utils/albumKey";
  import {
    albumEnrichmentTaskId,
    findReleaseGroupMbid,
    refreshAlbumMetadata,
    retrieveAlbumArt as fetchAlbumArt,
    retrieveAlbumDetailsTask,
  } from "../utils/albumDetails";
  import { tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import {
    applySongStats,
    type SongStatsPayload,
    applyAlbumStats,
    type AlbumStatsPayload,
    rateAlbum,
  } from "../utils/stats";
  import { collectionStore } from "../stores/collection.svelte";
  import { onDevScreenHooks } from "../scripting/devHooks";
  import { navigationStore } from "../stores/navigation.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { discStarts } from "../utils/artist";
  import { coverRequestUrl } from "../utils/covers";
  import CoverArt from "./CoverArt.svelte";
  import CoverStack from "./CoverStack.svelte";
  import { coverDropTarget } from "../utils/coverDropTarget";
  import { albumCoverTarget } from "../utils/coverTargets";
  import SongRating from "./SongRating.svelte";
  import FavouriteCornerFlag from "./FavouriteCornerFlag.svelte";
  import BoxSetDiscIcons from "./BoxSetDiscIcons.svelte";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import AlbumTagEditor from "./AlbumTagEditor.svelte";
  import SongContextMenu from "./SongContextMenu.svelte";
  import GenreChips from "./GenreChips.svelte";
  import { tagsStore } from "../stores/tags.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import SongSelectionToolbar from "./SongSelectionToolbar.svelte";
  import Button from "./Button.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import LinkButton from "./LinkButton.svelte";
  import SongTable, { type SongTableRow } from "./SongTable.svelte";
  import BlurredCover from "./BlurredCover.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import AlbumMenuItems from "./AlbumMenuItems.svelte";
  import CommunityRating from "./CommunityRating.svelte";
  import {
    MusicNotesIcon as Music,
    PlayIcon as Play,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    ShareNetworkIcon as Share,
  } from "phosphor-svelte";
  import MoreIcon from "./MoreIcon.svelte";
  import ShareModal from "./ShareModal.svelte";
  import AlbumProfileEditor from "./AlbumProfileEditor.svelte";
  import { contextStore, entitySubject } from "../stores/context.svelte";
  import type { Song, AlbumItem, PlayContext } from "../types";
  import { getCoverArtUrl, resolveArtUrl } from "../types";
  import { i18n, formatNumber } from "../stores/i18n.svelte";
  import { addSongIdsToQueueWithToast } from "../utils/playlist";
  import { formatHoursMinutes } from "../utils/formatters";
  import { prefs } from "../stores/prefs.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { compareSongs } from "../utils/songSort";
  import { keepShownSelected, matchesSongSearch } from "../utils/songSearch";
  import SearchEmptyState from "./SearchEmptyState.svelte";
  import { formatAlbumYear } from "../utils/albumYear";
  import { rememberScroll } from "../utils/scrollMemory";
  import { openInPicard } from "../utils/picard";
  import { openExternalUrl } from "../utils/openExternalUrl";

  let { albumName, albumKey }: { albumName: string; albumKey?: string | null } = $props();

  let songs = $state<Song[]>([]);
  let loading = $state(true);
  let refreshing = $state(false);
  let retrievingDetails = $state(false);
  /** A multi-song selection open in the batch tag editor. */
  let batchEditSongs = $state<Song[] | null>(null);
  let contextMenuState = $state<{ x: number; y: number; song: Song } | null>(null);
  let showShareModal = $state(false);

  /** The album's tracks in disc, then track order. */
  async function fetchAlbumSongs(album: string, key?: string | null): Promise<Song[]> {
    const fetchedSongs = await invoke<Song[]>("get_songs_by_album", {
      album,
      albumKey: key ?? undefined,
    });
    return [...fetchedSongs].sort((a, b) => {
      if (a.disc !== b.disc) {
        return (a.disc ?? 1) - (b.disc ?? 1);
      }
      return (a.track ?? 0) - (b.track ?? 0);
    });
  }

  async function handleRefreshAlbum() {
    if (refreshing || collectionStore.isScanning) return;
    refreshing = true;
    // The rescan can rename the album on disk; the reloaded library then lacks
    // it, navigationStore.reconcile() drops the selection and this view
    // unmounts with `albumName` reading null. Stop once the view has moved on.
    const requested = albumName;
    const requestedKey = albumKey;
    try {
      // Force re-read this album's own tracks from disk rather than kicking
      // off a whole-library scan: `startScan` doesn't await the scan's
      // actual completion (it just fires `scan_directories` and returns),
      // so the old code here reloaded the DB snapshot before the rescan had
      // reached this album's files, making Refresh a no-op for exactly the
      // "another install/tool edited this file" case it exists for (#956).
      // `rescanSongs` is awaited end-to-end and bypasses the mtime-skip a
      // normal scan uses, so it always reflects what's actually on disk.
      const ok = await refreshAlbumMetadata(
        songs.map((s) => s.id),
        { shouldNotify: () => albumName === requested && albumKey === requestedKey },
      );
      if (!ok) return;
      const fetchedSongs = await fetchAlbumSongs(requested, requestedKey);
      if (albumName !== requested || albumKey !== requestedKey) return;
      songs = fetchedSongs;
      artworkRefreshToken++;
    } finally {
      refreshing = false;
    }
  }

  let releaseGroupMbid = $derived(findReleaseGroupMbid(songs));
  let hasReleaseGroupMbid = $derived(releaseGroupMbid.length > 0);

  // Everything fetched about the album (description, links, ratings) lives in contextStore and shows in
  // the info sidebar; this view only needs its rating and offers the toggle.
  let infoSubject = $derived(entitySubject("album", albumName, songs));
  const info = contextStore.for(() => infoSubject);
  /** CritiqueBrainz or MusicBrainz community rating for the album's release group. */
  let communityRating = $derived(hasReleaseGroupMbid ? info.communityRating : null);

  async function retrieveAlbumArt(onlyMissing: boolean) {
    if (await fetchAlbumArt(albumName, { onlyMissing, albumKey })) {
      artworkRefreshToken++;
    }
  }

  async function handleRetrieveAlbumDetails(auto = false) {
    if (retrievingDetails || !hasReleaseGroupMbid || !prefs.onlineEnabled) return;
    retrievingDetails = true;
    try {
      const { discArtUpdated } = await retrieveAlbumDetailsTask(albumName, albumKey, { auto });
      if (discArtUpdated) artworkRefreshToken++;
    } finally {
      retrievingDetails = false;
    }
  }

  let selectedKeys = $state<Set<string>>(new Set());

  function handleRowContextMenu(event: MouseEvent, row: SongTableRow) {
    if (row.song) contextMenuState = { x: event.clientX, y: event.clientY, song: row.song };
  }

  async function handleBulkAddToPlaylist() {
    if (selectedKeys.size === 0) return;
    const songIds = Array.from(selectedKeys, Number);
    const label = songIds.length === 1 ? "1 song" : `${songIds.length} songs`;
    await playlistsStore.addSongsToActiveTarget(songIds, label);
  }

  function albumPlayContext(): PlayContext {
    return { type: "album", album: albumName, albumArtist: artistName || undefined };
  }

  function handlePlaySelected() {
    if (selectedKeys.size === 0) return;
    const selectedList = songs.filter((s) => selectedKeys.has(String(s.id)));
    if (selectedList.length > 0) {
      playerStore.playSongs(
        selectedList.map((s) => s.id),
        0,
        undefined,
        albumPlayContext(),
      );
    }
  }

  let albumItem = $derived(
    (albumKey ? collectionStore.albums.find((a) => a.album_key === albumKey) : null) ||
      collectionStore.albums.find((a) => sameAlbum(a.album, albumName)) ||
      null,
  );

  /** Any one track's id, used to look up extended local artwork (#98/#760)
   * for this album's directory — there's no dedicated album id in the
   * schema (see #758), so a representative song stands in for one. */
  let representativeSongId = $derived(songs[0]?.id);
  /** Bumped by handleRefreshAlbum (#867) to force CoverStack's extended-
   * artwork lookup for {@link representativeSongId} to bypass its cache. */
  let artworkRefreshToken = $state(0);

  let artistName = $derived.by(() => {
    if (albumItem?.artist) return albumItem.artist;
    if (songs.length > 0) return songs[0].album_artist || songs[0].artist || "";
    return "";
  });

  // Resolves the same art_manual/art_automatic/art_embedded precedence as
  // CoverArt.svelte and themeStore.updateArtworkColors, but at album level —
  // embedded art has no album-wide URI, so it falls back to a representative song.
  let backdropUrl = $state<string | null>(null);

  $effect(() => {
    const item = albumItem;
    const fallbackSongId = item?.sample_song_id ?? songs[0]?.id;
    // A fanart.tv cover arriving or its toggle changing re-resolves (#1277).
    void prefs.fanartFetchAlbumCover;
    const version = collectionStore.coverArtVersion;
    let cancelled = false;

    async function resolve() {
      let url: string | null = null;
      const manual = item?.art_manual ?? songs[0]?.art_manual;
      const automatic = item?.art_automatic ?? songs[0]?.art_automatic;
      if (manual) {
        url = resolveArtUrl(manual);
      } else if (automatic) {
        url = resolveArtUrl(automatic);
      } else if (fallbackSongId !== undefined) {
        // Embedded art, or with none at all the fanart.tv fallback (#1277).
        try {
          const uri = await invoke<string | null>("get_cover_art_uri", { songId: fallbackSongId });
          if (uri) url = getCoverArtUrl(uri);
        } catch (e) {
          console.error("Failed to load album backdrop art:", e);
        }
      }
      if (!cancelled) backdropUrl = url && coverRequestUrl(url, { version });
    }

    resolve();
    return () => {
      cancelled = true;
    };
  });

  // Whether *any* track carries a disc > 1 decides whether every row
  // (including disc-1 tracks) gets the "{disc}-{track}" prefix — a plain
  // song.disc_count read wouldn't reflect songs still loading/missing tags.
  let discCount = $derived(songs.reduce((max, s) => Math.max(max, s.disc ?? 1), 1));

  let rawGenre = $derived.by(() => (songs.length > 0 ? songs[0].genre : undefined));

  let genreLabel = $derived(rawGenre || i18n.t("albumDetail.unknownGenre"));

  let yearLabel = $derived.by(() => {
    if (albumItem) {
      const formatted = formatAlbumYear(albumItem);
      if (formatted) return formatted;
    }
    if (songs.length > 0) return formatAlbumYear(songs[0]);
    return "";
  });

  let totalDurationLabel = $derived.by(() => {
    const totalNs = songs.reduce((sum, s) => sum + (s.length_nanosec ?? 0), 0);
    return formatHoursMinutes(Math.round(totalNs / 1_000_000_000 / 60));
  });

  let isEditorOpen = $state(false);

  // Dev and capture-build entry points for scripted captures (src/lib/scripting/screens.ts).
  $effect(() => {
    if (!import.meta.env.DEV && import.meta.env.MODE !== "capture") return;
    return onDevScreenHooks((hook) => [
      hook("openAlbumEditor", () => {
        isEditorOpen = true;
      }),
    ]);
  });
  let albumProfile = $derived(collectionStore.getAlbumProfile(albumName, albumKey));
  let hasChips = $derived(Boolean(rawGenre?.trim()));

  let lastAutoFetchedAlbum = $state<string | null>(null);
  $effect(() => {
    const currentAlbum = albumName;
    if (!currentAlbum || songs.length === 0 || !prefs.onlineEnabled) return;
    if (lastAutoFetchedAlbum === currentAlbum) return;

    const profile = albumProfile;
    // Art types enabled in Settings that haven't been attempted yet (#1277)
    // — also backfills albums whose details were fetched before this existed,
    // or after a type is switched back on.
    const artMissing =
      (prefs.fanartFetchAlbumCover && !profile?.cover_fetched) ||
      (prefs.fanartFetchDiscArt && !profile?.disc_fetched);
    if (profile?.details_fetched && !artMissing) {
      lastAutoFetchedAlbum = currentAlbum;
      return;
    }
    if (!hasReleaseGroupMbid) return;

    lastAutoFetchedAlbum = currentAlbum;
    const detailsFetched = !!profile?.details_fetched;
    collectionStore.isContextEnrichmentEnabled().then((enabled) => {
      if (
        !enabled ||
        retrievingDetails ||
        tasksStore.isTaskActive(albumEnrichmentTaskId(currentAlbum))
      )
        return;
      if (detailsFetched) {
        // Details are done — quietly fill in just the missing art.
        retrieveAlbumArt(true);
      } else {
        handleRetrieveAlbumDetails(true);
      }
    });
  });

  function handleOpenUrl(url: string) {
    if (url) openExternalUrl(url);
  }

  function openCritiqueBrainz() {
    if (releaseGroupMbid)
      handleOpenUrl(`https://critiquebrainz.org/release-group/${releaseGroupMbid}`);
  }

  /** Which album `songs` currently holds — lags `albumName` until its fetch lands. */
  let loadedAlbumName = $state<string | null>(null);

  $effect(() => {
    const requested = albumName;
    const requestedKey = albumKey;
    loading = true;
    fetchAlbumSongs(requested, requestedKey)
      .then((fetchedSongs) => {
        if (requested !== albumName || requestedKey !== albumKey) return;
        songs = fetchedSongs;
        loadedAlbumName = requested;
      })
      .catch((err) => {
        console.error("Failed to load album detail:", err);
        if (requested === albumName && requestedKey === albumKey)
          navigationStore.pendingFocusSongId = null;
      })
      .finally(() => {
        if (requested === albumName && requestedKey === albumKey) loading = false;
      });
  });

  let songTable = $state<ReturnType<typeof SongTable> | undefined>(undefined);

  // A song picked from search (#1280): once this album's tracks are in, select
  // it and centre it — scrolling also stops rememberScroll's restores.
  $effect(() => {
    const focusId = navigationStore.pendingFocusSongId;
    if (focusId === null || loading || loadedAlbumName !== albumName || !songTable) return;
    navigationStore.pendingFocusSongId = null;
    if (!songs.some((s) => s.id === focusId)) return;
    const key = String(focusId);
    selectedKeys = new Set([key]);
    tick().then(() => songTable?.scrollToKey(key));
  });

  type AlbumSortField = keyof Song | "track";
  let sortField = $state<AlbumSortField>("track");
  let sortAsc = $state(true);

  function toggleSort(field: string) {
    const f = field as AlbumSortField;
    if (sortField === f) {
      sortAsc = !sortAsc;
    } else {
      sortField = f;
      sortAsc = true;
    }
  }

  let sortedSongs = $derived.by(() => {
    if (sortField === "track") {
      if (sortAsc) return songs;
      return [...songs].reverse();
    }
    const field = sortField as keyof Song;
    return [...songs].sort((a, b) => compareSongs(a, b, field, sortAsc));
  });

  // The top bar's query narrows what the table lists, not what the album holds.
  let searchQuery = $derived(collectionStore.searchQuery.trim());
  let matchingIds = $derived(
    new Set(songs.filter((s) => matchesSongSearch(s, searchQuery)).map((s) => s.id)),
  );
  let shownSongs = $derived(sortedSongs.filter((s) => matchingIds.has(s.id)));
  $effect(() => {
    if (searchQuery) selectedKeys = keepShownSelected(selectedKeys, matchingIds);
  });

  // "Not included" tracks stay visible and individually playable (clicking
  // a row plays the `shownSongs` list, that track included), but bulk
  // "play the whole album" actions — Play button and Add to Queue —
  // build their queue from the whole album minus those, whatever the search
  // query hides (#104, #3196).
  let playableSongs = $derived(sortedSongs.filter((s) => !s.not_included));

  // Default column widths (px or fr) — used when no saved width exists for a column.
  const ALBUM_COL_DEFAULTS: Partial<Record<keyof typeof collectionStore.visibleColumns, string>> = {
    track: "48px",
    title: "2fr",
    artist: "1.5fr",
    album: "1.5fr",
    composer: "1.5fr",
    album_artist: "1.5fr",
    format: "64px",
    year: "60px",
    originalyear: "60px",
    genre: "1.2fr",
    grouping: "1.2fr",
    bpm: "60px",
    initial_key: "60px",
    bitrate: "70px",
    samplerate: "75px",
    bitdepth: "65px",
    channels: "70px",
    filesize: "75px",
    playcount: "70px",
    skipcount: "70px",
    lastplayed: "90px",
    added: "90px",
    duration: "80px",
    path: "2fr",
    library: "130px",
    actions: "80px",
  };

  function songToRow(song: Song): SongTableRow {
    const disconnected = !song.unavailable && collectionStore.isPathOnDisconnectedDrive(song.path);
    return {
      key: String(song.id),
      song,
      disabled: song.unavailable || disconnected,
      disabledTooltip: disconnected ? i18n.t("collection.driveDisconnectedTooltip") : undefined,
    };
  }

  // A heading above each disc ("Disc 2 — BBC Sessions") while the tracks are
  // in their natural disc/track order; any other sort scatters a disc's tracks.
  let discHeadings = $derived(
    sortField === "track" && sortAsc ? discStarts(shownSongs) : new Map(),
  );
  let tableRows = $derived(
    shownSongs.map((song, index) => {
      const start = discHeadings.get(index);
      const row = songToRow(song);
      if (!start) return row;
      row.dividerBefore = start.subtitle
        ? i18n.t("albumDetail.discHeadingWithSubtitle", {
            disc: start.disc,
            subtitle: start.subtitle,
          })
        : i18n.t("albumDetail.discHeading", { disc: start.disc });
      return row;
    }),
  );
  // Range (shift-click) selection matches natural track order, not the
  // currently displayed sort — preserving the existing behavior.
  let rangeSelectionRows = $derived(songs.filter((s) => matchingIds.has(s.id)).map(songToRow));

  function goBack() {
    navigationStore.selectedAlbumName = null;
    navigationStore.activeSubTab = "albums";
  }

  async function handlePlaySong(song: Song) {
    const list = shownSongs;
    const index = list.findIndex((s) => s.id === song.id);
    const songIds = list.map((s) => s.id);
    await playerStore.playSongs(songIds, index >= 0 ? index : 0, undefined, albumPlayContext());
  }

  async function handlePlayAll() {
    if (playableSongs.length === 0) return;
    await playerStore.setShuffleMode("off");
    await playerStore.playSongs(
      playableSongs.map((s) => s.id),
      0,
      undefined,
      albumPlayContext(),
    );
  }

  async function handleAddSongToPlaylist(songId: number) {
    const songObj = songs.find((s) => s.id === songId);
    await playlistsStore.addSongsToActiveTarget([songId], songObj?.title || "Song");
  }

  async function handleAddAlbumToQueue() {
    if (playableSongs.length === 0) return;
    const name = albumName || i18n.t("collection.unknownAlbum");
    await addSongIdsToQueueWithToast(
      playableSongs.map((s) => s.id),
      name,
    );
  }

  function openTagEditor(song: { id: number; path?: string | null }) {
    tagEditorStore.open(song, { onSaved: () => handleTagEditorSaved() });
  }

  let overflowMenuPos = $state<{ x: number; y: number } | null>(null);
  // The header cover's drop target, which the overflow menu's cover art actions share.
  let coverTarget = $derived(
    albumCoverTarget({ album: albumName, album_key: albumItem?.album_key ?? albumKey }),
  );

  function toggleOverflowMenu(e: MouseEvent) {
    if (overflowMenuPos) {
      overflowMenuPos = null;
    } else {
      const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
      overflowMenuPos = { x: rect.left, y: rect.bottom + 4 };
    }
  }

  function handleOpenAlbumInPicard() {
    if (songs.length === 0) return;
    openInPicard(songs.map((s) => s.id));
  }

  async function handleTagEditorSaved(isAlbumEdit: boolean = false) {
    loading = true;

    // The album-level editor renames every song currently loaded here at once,
    // so if it changed the album name, this view's `albumName` prop is now
    // stale and re-querying by it would come up empty. Resolve the current
    // name from one of the album's own songs and hand off to navigationStore
    // so the album-name effect refetches under the new name. A single-song
    // edit only ever touches one track, so it's left to the normal refetch
    // below, which naturally drops that song if it moved to a different album.
    if (isAlbumEdit && songs[0]?.id !== undefined) {
      try {
        const details = await invoke<{ album: string }>("get_song_details", {
          songId: songs[0].id,
        });
        if (details.album && details.album !== albumName) {
          navigationStore.selectedAlbumName = details.album;
          return;
        }
      } catch (err) {
        console.error("Failed to resolve current album name after tag edit:", err);
      }
    }

    try {
      const fetchedSongs = await invoke<Song[]>("get_songs_by_album", { album: albumName });
      let filtered = [...fetchedSongs];
      filtered.sort((a, b) => {
        if (a.disc !== b.disc) {
          return (a.disc ?? 1) - (b.disc ?? 1);
        }
        return (a.track ?? 0) - (b.track ?? 0);
      });
      songs = filtered;
    } catch (err) {
      console.error(err);
    } finally {
      loading = false;
    }
  }

  async function rateSong(song: Song, rating: number) {
    song.rating = await invoke<number>("set_song_rating", { songId: song.id, rating });
  }

  async function handleRateAlbum(rating: number) {
    const normalized = await rateAlbum(albumItem?.album, rating);
    if (normalized !== null && albumItem) albumItem.rating = normalized;
  }

  // Sync rating/playcount changes from other views and scrobble bumps into
  // this view's locally fetched song list.
  $effect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    listen<SongStatsPayload>("song-stats-changed", (event) => {
      const song = songs.find((s) => s.id === event.payload.song_id);
      if (song) applySongStats(song, event.payload);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  // Sync album rating changes made from other views (e.g. the Collection grid).
  $effect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    listen<AlbumStatsPayload>("album-stats-changed", (event) => {
      if (albumItem && sameAlbum(albumItem.album, event.payload.album))
        applyAlbumStats(albumItem, event.payload);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });
</script>

<div
  class="relative flex-1 flex flex-col overflow-y-auto scroll-layer text-brand-text-secondary h-full {backdropUrl
    ? ''
    : 'bg-brand-main'}"
  {@attach rememberScroll(`album-detail:${albumName}`)}
>
  {#if backdropUrl}
    <div class="absolute inset-0 z-0 overflow-hidden pointer-events-none" aria-hidden="true">
      <BlurredCover src={backdropUrl} class="w-full h-full" style="transform: scale(1.5);" />
      <div
        class="absolute inset-0 bg-gradient-to-b from-transparent via-transparent to-brand-main"
      ></div>
    </div>
  {/if}

  <div
    class="relative z-30 w-full border-b border-brand-border/60 acrylic-chrome-tint [--surface-tint:var(--color-brand-main)] px-6 {windowLayoutStore.isDetailHeaderCollapsed
      ? 'py-3'
      : 'pt-6 pb-6'}"
  >
    <div class="flex items-start justify-between gap-6 relative z-10">
      <div class="flex flex-col justify-end min-w-0 flex-1">
        {#if !windowLayoutStore.isDetailHeaderCollapsed}
          <h1
            dir="auto"
            class="text-3xl @xl:text-4xl font-heading font-bold text-brand-text-primary leading-snug truncate py-0.5"
            title={albumName}
          >
            {albumName}
          </h1>

          <div
            class="flex items-center gap-2 text-base font-semibold text-brand-text-primary mt-0.5"
          >
            {#if artistName}
              <LinkButton onclick={() => navigationStore.viewArtist(artistName)} class="font-bold">
                {artistName}
              </LinkButton>
            {:else}
              <span class="text-brand-text-primary">{i18n.t("collection.unknownArtist")}</span>
            {/if}
          </div>

          <div
            class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-brand-text-primary font-medium mt-1.5"
          >
            {#if yearLabel}
              <span>{yearLabel}</span>
              <span>•</span>
            {/if}
            <span>{i18n.plural("playlists.songsCount", songs.length)}</span>
            <span>•</span>
            <span>{totalDurationLabel}</span>
            {#if albumItem}
              <span>•</span>
              <SongRating isAlbum rating={albumItem.rating} onRate={handleRateAlbum} size="sm" />
            {/if}
          </div>
        {/if}

        <div
          class="flex flex-wrap items-center gap-3 {windowLayoutStore.isDetailHeaderCollapsed
            ? ''
            : 'mt-3'} select-none"
        >
          <Button
            onclick={handlePlayAll}
            disabled={loading || songs.length === 0}
            variant="primary"
          >
            <Play class="w-4 h-4" weight="fill" />
            {i18n.t("artistDetail.playAll")}
          </Button>
          <IconActionButton
            onclick={() => pinnedStore.toggle("album", albumName)}
            title={pinnedStore.isPinned("album", albumName)
              ? i18n.t("playlists.contextMenuUnpinHome")
              : i18n.t("playlists.contextMenuPinHome")}
          >
            {#snippet icon()}
              {#if pinnedStore.isPinned("album", albumName)}
                <PinOff class="w-4 h-4" />
              {:else}
                <Pin class="w-4 h-4" />
              {/if}
            {/snippet}
          </IconActionButton>
          <IconActionButton
            onclick={() => {
              showShareModal = true;
            }}
            title={i18n.t("shareModal.menuItem")}
          >
            {#snippet icon()}<Share class="w-4 h-4" />{/snippet}
          </IconActionButton>
          <IconActionButton
            onclick={toggleOverflowMenu}
            title={i18n.t("playlists.moreActionsTooltip", {}, "More actions")}
          >
            {#snippet icon()}<MoreIcon class="w-4 h-4" />{/snippet}
          </IconActionButton>
        </div>
      </div>

      {#if !windowLayoutStore.isDetailHeaderCollapsed}
        <div
          class="relative w-40 h-40 hidden @xl:block shrink-0"
          {@attach coverDropTarget(coverTarget)}
        >
          <div class="absolute inset-0 overflow-hidden border border-brand-border/60 shadow-2xl">
            <CoverStack
              covers={[
                {
                  songId: albumItem?.sample_song_id ?? representativeSongId,
                  artEmbedded: albumItem?.art_embedded ?? songs.some((s) => s.art_embedded),
                  artAutomatic: albumItem?.art_automatic ?? songs[0]?.art_automatic,
                  artManual: albumItem?.art_manual ?? songs[0]?.art_manual,
                },
              ]}
              extendedArtworkSongId={representativeSongId}
              refreshToken={artworkRefreshToken}
              sizeClass="w-full h-full object-cover"
            />
            {#if albumItem && albumItem.rating === 5}
              <FavouriteCornerFlag size="lg" />
            {/if}
            {#if albumItem && albumItem.disc_count > 1}
              <BoxSetDiscIcons discCount={albumItem.disc_count} size="md" />
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>

  <div class="relative z-10 px-6 py-6 flex flex-col gap-6 pb-dock">
    {#if !windowLayoutStore.isDetailHeaderCollapsed}
      <div class="flex flex-wrap items-center justify-between gap-3">
        {#if hasChips}
          <GenreChips genre={rawGenre} variant="full" limit={4} />
        {:else}
          <div
            class="inline-flex items-center px-3 py-1 rounded-full border border-brand-border bg-brand-sidebar text-xs text-brand-text-secondary italic"
          >
            <span>{genreLabel}</span>
          </div>
        {/if}
        {#if communityRating}
          <div
            class="inline-flex items-center px-3 py-1 rounded-full border border-brand-border bg-brand-sidebar text-xs font-medium text-brand-text-secondary shrink-0 ms-auto"
          >
            <CommunityRating rating={communityRating.rating} count={communityRating.count} />
          </div>
        {/if}
      </div>
    {/if}

    <div class="border border-brand-border rounded-lg acrylic-chrome shadow-2xl overflow-hidden">
      {#if searchQuery && !loading && shownSongs.length === 0}
        <SearchEmptyState
          icon={Music}
          title={i18n.t("collection.noSongsTitle")}
          matchQueryText={i18n.t("collection.noTracksMatchQuery")}
          query={searchQuery}
          onReset={() => collectionStore.search("")}
        />
      {:else}
        <SongTable
          bind:this={songTable}
          rows={tableRows}
          rangeSelectionOrder={rangeSelectionRows}
          mode="track"
          {discCount}
          leadingColumnWidth="36px"
          colDefaults={ALBUM_COL_DEFAULTS}
          {sortField}
          {sortAsc}
          onToggleSort={toggleSort}
          bind:selectedKeys
          {loading}
          onRowDoubleClick={(row) => row.song && handlePlaySong(row.song)}
          onRowContextMenu={handleRowContextMenu}
          onRate={rateSong}
          onAddToPlaylist={(song) => handleAddSongToPlaylist(song.id)}
          onEditTags={(song) => openTagEditor(song)}
        />
      {/if}
    </div>
  </div>
</div>

{#if batchEditSongs !== null}
  <AlbumTagEditor
    title={i18n.t("collection.editTagsTooltip")}
    songIds={batchEditSongs.map((s) => s.id)}
    initialTracks={batchEditSongs}
    hasEmbeddedArt={batchEditSongs.some((s) => s.art_embedded)}
    onClose={() => {
      batchEditSongs = null;
    }}
    onSave={() => handleTagEditorSaved()}
  />
{/if}

{#if contextMenuState && contextMenuState.song}
  {const song = $derived(contextMenuState.song)}
  {const selectedSongs = $derived(
    selectedKeys.size > 1 ? songs.filter((s) => selectedKeys.has(String(s.id))) : undefined,
  )}
  <SongContextMenu
    x={contextMenuState.x}
    y={contextMenuState.y}
    {song}
    selectedCount={selectedKeys.size}
    selectedSongIds={Array.from(selectedKeys, Number)}
    {selectedSongs}
    onPlay={() => {
      if (selectedKeys.size > 1) {
        handlePlaySelected();
      } else {
        handlePlaySong(song);
      }
    }}
    onAddToPlaylist={() => {
      if (selectedKeys.size > 1) {
        handleBulkAddToPlaylist();
      } else {
        handleAddSongToPlaylist(song.id);
      }
    }}
    onGoToArtist={() => navigationStore.viewArtist(song.album_artist?.trim() || song.artist || "")}
    onGoToAlbum={() => navigationStore.viewAlbum(song.album || "")}
    onEditTags={() => openTagEditor(song)}
    onEditBatchTags={() => {
      batchEditSongs = selectedSongs ?? null;
    }}
    onOpenInPicard={() =>
      openInPicard(selectedKeys.size > 1 ? Array.from(selectedKeys, Number) : [song.id])}
    onClose={() => {
      contextMenuState = null;
    }}
  />
{/if}

{#if overflowMenuPos}
  <ContextMenu
    x={overflowMenuPos.x}
    y={overflowMenuPos.y}
    onClose={() => {
      overflowMenuPos = null;
    }}
  >
    <AlbumMenuItems
      {albumName}
      albumKey={albumItem?.album_key ?? albumKey ?? undefined}
      {artistName}
      mode="overflow"
      {songs}
      {loading}
      {refreshing}
      {retrievingDetails}
      onAddToQueue={handleAddAlbumToQueue}
      onEditAlbum={() => {
        isEditorOpen = true;
      }}
      onRefreshAlbum={handleRefreshAlbum}
      onRetrieveDetails={() => handleRetrieveAlbumDetails()}
      onOpenCritiqueBrainz={openCritiqueBrainz}
      onOpenInPicard={handleOpenAlbumInPicard}
      onClose={() => {
        overflowMenuPos = null;
      }}
    />
  </ContextMenu>
{/if}

{#if selectedKeys.size > 0}
  <SongSelectionToolbar
    count={selectedKeys.size}
    onPlaySelected={handlePlaySelected}
    onAddToPlaylist={handleBulkAddToPlaylist}
    onClear={() => {
      selectedKeys = new Set();
    }}
  />
{/if}

{#if showShareModal}
  <ShareModal
    entity={{ kind: "album", albumName }}
    onClose={() => {
      showShareModal = false;
    }}
  />
{/if}

{#if isEditorOpen && songs.length > 0}
  <AlbumProfileEditor
    {albumName}
    {artistName}
    songIds={songs.map((s) => s.id)}
    initialTracks={songs}
    hasEmbeddedArt={songs.some((s) => s.art_embedded)}
    initialArtAutomatic={albumItem?.art_automatic ?? songs[0]?.art_automatic}
    initialArtManual={albumItem?.art_manual ?? songs[0]?.art_manual}
    onClose={() => {
      isEditorOpen = false;
    }}
    onSaved={() => handleTagEditorSaved(true)}
  />
{/if}
