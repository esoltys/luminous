<script lang="ts">
  import { displayPath } from "../stores/displayPath.svelte";
  import { isRemoteSource } from "../utils/remoteSource";
  import { fade } from "../utils/motion";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { MusicNotesIcon as Music } from "phosphor-svelte";
  import InlineMessage from "./InlineMessage.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { isLiveSong, resolveArtUrl } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { showError } from "../utils/actionError";
  import type { PlaylistItem, Song } from "../types";
  import {
    addSongsToQueueWithToast,
    autoContinueRunStarts,
    getPlaylistCapabilities,
    isPlaylistItemMissing,
    isPlaylistItemUnavailable,
    openSmartPlaylistEditor,
    unavailablePlaylistItemReason,
    getPlaylistDisplayName,
    playInQueue,
  } from "../utils/playlist";
  import StationListModal from "./radio/StationListModal.svelte";
  import { rememberScroll } from "../utils/scrollMemory";
  import { openInPicard } from "../utils/picard";
  import { open } from "@tauri-apps/plugin-dialog";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import AlbumTagEditor from "./AlbumTagEditor.svelte";
  import BlurredCover from "./BlurredCover.svelte";
  import GenreChips from "./GenreChips.svelte";
  import { parseMultiValue, joinMultiValue } from "../utils/multiValue";
  import PlaylistContextMenu from "./PlaylistContextMenu.svelte";
  import ShareModal from "./ShareModal.svelte";
  import SaveAsCustomPlaylistModal from "./SaveAsCustomPlaylistModal.svelte";
  import DeletePlaylistDialog from "./DeletePlaylistDialog.svelte";
  import Button from "./Button.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import ContextMenu from "./ContextMenu.svelte";
  import ExportPlaylistModal from "./ExportPlaylistModal.svelte";
  import PlaylistMenuItems from "./PlaylistMenuItems.svelte";
  import SearchEmptyState from "./SearchEmptyState.svelte";
  import { matchesSongSearch } from "../utils/songSearch";
  import { CONTEXT_MENU_WIDTH_PX } from "../constants";
  import { compareSongs } from "../utils/songSort";
  import SongTable, { type SongTableRow } from "./SongTable.svelte";
  import SongSelectionToolbar from "./SongSelectionToolbar.svelte";
  import PlaylistSizeLimitPopover from "./PlaylistSizeLimitPopover.svelte";
  import { PlaylistSizeLimit } from "../utils/sizeFit.svelte";
  import PlaylistHeader from "./PlaylistHeader.svelte";
  import StationPlaylistTable from "./StationPlaylistTable.svelte";

  /** A multi-song selection open in the batch tag editor. */
  let batchEditSongs = $state<Song[] | null>(null);

  let selectedUuids = $state<Set<string>>(new Set());

  let contextMenuState = $state<{ x: number; y: number; item: PlaylistItem } | null>(null);

  // Overflow ("more actions") menu state — houses the lower-frequency playlist
  // actions (import/export/duplicate-cleanup/clear/delete) so the toolbar
  // isn't a wall of always-visible buttons.
  let showOverflowMenu = $state(false);
  let overflowMenuPos = $state<{ x: number; y: number } | null>(null);
  let overflowButtonEl = $state<HTMLButtonElement | undefined>(undefined);

  const CustomPlaylistIcon = getPlaylistCardTheme("manual").icon;

  let showSaveQueueModal = $state(false);

  function toggleOverflowMenu() {
    if (showOverflowMenu) {
      showOverflowMenu = false;
      return;
    }
    if (!overflowButtonEl) return;
    const rect = overflowButtonEl.getBoundingClientRect();
    overflowMenuPos = { x: rect.right - CONTEXT_MENU_WIDTH_PX, y: rect.bottom + 8 };
    showOverflowMenu = true;
  }

  async function handleImportPlaylist() {
    try {
      const selected = await open({
        multiple: false,
        title: i18n.t("playlists.importPlaylistTooltip"),
        filters: [
          {
            name: "Playlists (*.m3u, *.m3u8, *.pls, *.xspf)",
            extensions: ["m3u", "m3u8", "pls", "xspf"],
          },
        ],
      });
      if (selected && typeof selected === "string") {
        await playlistsStore.importPlaylist(selected);
      }
    } catch (err) {
      console.error("Failed to import playlist:", err);
    }
  }

  let showExportOptionsModal = $state(false);

  function openTagEditor(song: { id: number; path?: string | null }) {
    tagEditorStore.open(song, { onSaved: handleTagEditorSaved });
  }

  function handleTagEditorSaved() {
    if (playlistsStore.activePlaylistId !== null) {
      playlistsStore.selectPlaylist(playlistsStore.activePlaylistId);
    }
  }

  $effect(() => {
    if (
      navigationStore.selectedPlaylistId !== null &&
      navigationStore.selectedPlaylistId !== playlistsStore.activePlaylistId
    ) {
      playlistsStore.selectPlaylist(navigationStore.selectedPlaylistId);
    }
  });

  let activePlaylist = $derived(
    playlistsStore.playlists.find(
      (p) => p.id === (navigationStore.selectedPlaylistId ?? playlistsStore.activePlaylistId),
    ),
  );

  let isActive = $derived(
    activePlaylist !== undefined && playlistsStore.effectivePinnedPlaylistId === activePlaylist.id,
  );

  let capabilities = $derived(getPlaylistCapabilities(activePlaylist));

  let showShareModal = $state(false);
  let shareSongs = $derived(
    playlistsStore.activePlaylistTracks.filter((t) => !!t.song).map((t) => t.song!),
  );

  let showStationListEditModal = $state(false);
  // Title shown everywhere (header, sidebar, Home): a smart playlist's carries its
  // population mode ("Canadian Deep Cuts"). Display only: rename edits the bare name.
  let displayTitle = $derived(getPlaylistDisplayName(activePlaylist));
  type PlaylistSortField = "position" | keyof Song;
  // A playlist's sort is part of the playlist: it's persisted, and the
  // backend returns the tracks already in that order, so playback, export,
  // the size limit and device sync follow what's on screen (#344). The
  // Queue's order is the player's playback order, so its view sorts here
  // only and forgets the sort on leaving.
  let queueSortField = $state<PlaylistSortField>("position");
  let queueSortAsc = $state(true);
  let sortField = $derived<PlaylistSortField>(
    capabilities.usesLocalSort
      ? queueSortField
      : ((activePlaylist?.sort_field as keyof Song | null | undefined) ?? "position"),
  );
  let sortAsc = $derived(
    capabilities.usesLocalSort ? queueSortAsc : (activePlaylist?.sort_asc ?? true),
  );

  function toggleSort(field: string) {
    const f = field as PlaylistSortField;
    const asc = sortField === f ? !sortAsc : true;
    if (capabilities.usesLocalSort) {
      queueSortField = f;
      queueSortAsc = asc;
    } else if (activePlaylist) {
      playlistsStore.setSort(activePlaylist.id, f === "position" ? null : f, asc);
    }
  }

  let isSearching = $derived(!!collectionStore.searchQuery.trim());

  let sortedTracks = $derived.by(() => {
    let result = playlistsStore.activePlaylistTracks;
    const q = collectionStore.searchQuery.trim();
    if (q) {
      result = result.filter((item) => matchesSongSearch(item.song, q));
    }
    if (!capabilities.usesLocalSort) return result;

    if (sortField === "position") {
      return sortAsc ? result : [...result].reverse();
    }

    const field = sortField as keyof Song;
    return [...result].sort((a, b) => {
      if (!a.song && !b.song) return 0;
      if (!a.song) return sortAsc ? 1 : -1;
      if (!b.song) return sortAsc ? -1 : 1;
      return compareSongs(a.song, b.song, field, sortAsc);
    });
  });

  let rawGenre = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const item of playlistsStore.activePlaylistTracks) {
      if (!item.song?.genre || isLiveSong(item.song)) continue;
      for (const g of parseMultiValue(item.song.genre)) {
        const trimmed = g.trim();
        if (trimmed) {
          counts.set(trimmed, (counts.get(trimmed) ?? 0) + 1);
        }
      }
    }
    if (counts.size === 0) return "";
    const sorted = [...counts.entries()]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .map(([g]) => g);
    return joinMultiValue(sorted);
  });

  let genreLabel = $derived(rawGenre ? undefined : i18n.t("playlists.unknownGenre"));

  let duplicateUuids = $derived.by(() => {
    const seen = new Set<string>();
    const dupes: string[] = [];
    for (const item of playlistsStore.activePlaylistTracks) {
      let key = "";
      if (item.song?.id) {
        key = `song-${item.song.id}`;
      } else if (item.song?.title && item.song?.artist) {
        key = `meta-${item.song.title.toLowerCase().trim()}-${item.song.artist.toLowerCase().trim()}`;
      } else if (item.url) {
        key = `url-${item.url}`;
      } else {
        key = `uuid-${item.uuid}`;
      }

      if (seen.has(key)) {
        dupes.push(item.uuid);
      } else {
        seen.add(key);
      }
    }
    return dupes;
  });

  let duplicateCount = $derived(duplicateUuids.length);
  // Per-row lookups for `itemToRow`, built once per list rather than searched per row (#1898).
  let duplicateUuidSet = $derived(new Set(duplicateUuids));
  let indexByUuid = $derived(
    new Map(playlistsStore.activePlaylistTracks.map((t, i) => [t.uuid, i])),
  );

  // The divider only means something in playlist order: sorted or filtered,
  // Auto Continue's songs are no longer a contiguous run.
  let autoContinueStarts = $derived(
    capabilities.showsAutoContinue &&
      sortField === "position" &&
      sortAsc &&
      !collectionStore.searchQuery.trim()
      ? autoContinueRunStarts(playlistsStore.activePlaylistTracks)
      : new Set<string>(),
  );

  function itemToRow(item: PlaylistItem): SongTableRow {
    const missing = isPlaylistItemUnavailable(item);
    const disconnected = !missing && collectionStore.isPathOnDisconnectedDrive(item.song?.path);
    return {
      key: item.uuid,
      song: item.song,
      disabled: missing || disconnected,
      disabledTooltip: missing
        ? unavailablePlaylistItemReason(item)
        : disconnected
          ? i18n.t("collection.driveDisconnectedTooltip")
          : undefined,
      disabledVariant: missing ? "strikethrough" : "dim",
      isDuplicate: duplicateUuidSet.has(item.uuid),
      underlyingIndex: indexByUuid.get(item.uuid) ?? -1,
      ...(autoContinueStarts.has(item.uuid)
        ? { dividerBefore: i18n.t("playlists.autoContinue") }
        : item.uuid === breakBefore
          ? { dividerBefore: sizeLimit.breakLabel() ?? undefined, dividerVariant: "break" as const }
          : {}),
    };
  }

  let tableRows = $derived(sortedTracks.map(itemToRow));
  // Range (shift-click) selection and drag-target resolution both operate on
  // the underlying (unfiltered) playlist order — preserving the existing
  // behavior from before this table was consolidated.
  let rangeSelectionRows = $derived(playlistsStore.activePlaylistTracks.map(itemToRow));

  function removeDuplicates() {
    if (activePlaylist && duplicateCount > 0) {
      playlistsStore.deduplicatePlaylist(activePlaylist.id);
    }
  }

  let showDeleteConfirm = $state(false);

  async function handleDeletePlaylist() {
    if (!activePlaylist || !capabilities.deletable) return;
    showDeleteConfirm = false;
    await navigationStore.deletePlaylist(activePlaylist);
  }

  /** Plays a clicked/double-clicked row. Inside the Queue, jumps directly by
   * item UUID so duplicate tracks stay distinct; in any other playlist,
   * replaces the Queue with the playlist's playable tracks (in the current
   * displayed order) starting at the clicked row. */
  async function playRow(uuid: string) {
    if (!activePlaylist) return;
    if (activePlaylist.is_queue) {
      await playerStore.playPlaylistItemByUuid(activePlaylist.id, uuid);
      return;
    }

    const orderedPlayable = stationTable
      ? stationTable
          .rows()
          .filter((r) => r.song && !r.disabled)
          .map((r) => ({ uuid: r.key, songId: r.song!.id }))
      : sortedTracks
          .filter((t) => t.song && !isPlaylistItemUnavailable(t))
          .map((t) => ({ uuid: t.uuid, songId: t.song!.id }));

    const startIndex = orderedPlayable.findIndex((entry) => entry.uuid === uuid);
    if (startIndex < 0) return;

    await playerStore.playSongs(
      orderedPlayable.map((entry) => entry.songId),
      startIndex,
      undefined,
      undefined,
      getPlaylistDisplayName(activePlaylist),
    );
  }

  /** Remove all playlist items whose song is unavailable. */
  function removeUnavailableTracks() {
    if (playlistsStore.activePlaylistId === null) return;
    const uuids = playlistsStore.activePlaylistTracks
      .filter((item) => isPlaylistItemUnavailable(item))
      .map((item) => item.uuid);
    if (uuids.length > 0) {
      playlistsStore.removeItemsFromPlaylist(playlistsStore.activePlaylistId, uuids);
    }
  }

  /** Count of unavailable tracks in the active playlist. */
  let unavailableCount = $derived(
    playlistsStore.activePlaylistTracks.filter((item) => isPlaylistItemUnavailable(item)).length,
  );

  let missingFromLibraryCount = $derived(
    playlistsStore.activePlaylistTracks.filter((item) => isPlaylistItemMissing(item)).length,
  );

  async function relinkMissingTracks() {
    if (playlistsStore.activePlaylistId === null) return;
    try {
      const relinked = await playlistsStore.relinkMissingItems(playlistsStore.activePlaylistId);
      if (relinked > 0) {
        toastStore.show(i18n.plural("playlists.relinkMissingToast", relinked), "success");
      } else {
        toastStore.show(i18n.t("playlists.relinkMissingNone"), "info");
      }
    } catch (e) {
      showError(i18n.t("actionErrors.relinkMissing"), e);
    }
  }

  function handleRemoveItem(uuid: string) {
    if (playlistsStore.activePlaylistId !== null) {
      playlistsStore.removeItemsFromPlaylist(playlistsStore.activePlaylistId, [uuid]);
    }
  }

  let trackByUuid = $derived(new Map(playlistsStore.activePlaylistTracks.map((t) => [t.uuid, t])));

  function handleRowContextMenu(event: MouseEvent, row: { key: string }) {
    const item = trackByUuid.get(row.key);
    if (item) contextMenuState = { x: event.clientX, y: event.clientY, item };
  }

  function handleDeleteKey(event: KeyboardEvent) {
    // A dialog over the list owns the keyboard: Backspace in it mustn't remove songs behind it.
    if (document.querySelector('[role="dialog"]')) return;
    const target = event.target as HTMLElement | null;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
    if (event.key === "Delete" || event.key === "Backspace") {
      if (selectedUuids.size > 0 && activePlaylist) {
        event.preventDefault();
        playlistsStore.removeItemsFromPlaylist(activePlaylist.id, Array.from(selectedUuids));
        selectedUuids = new Set();
      }
    }
  }

  /** Dropping on a row below the dragged song puts it after that row; on a
   * row above, before it. In a sorted playlist the backend keeps the sorted
   * order as the new manual order. */
  function handleReorder(fromIndex: number, toIndex: number, selectedRowKeys: string[]) {
    if (!activePlaylist) return;
    const tracks = playlistsStore.activePlaylistTracks;
    const target = tracks[toIndex];
    const moving = new Set(selectedRowKeys.filter(Boolean));
    if (!target || moving.size === 0 || moving.has(target.uuid)) return;
    const beforeUuid =
      fromIndex < toIndex
        ? (tracks.slice(toIndex + 1).find((t) => !moving.has(t.uuid))?.uuid ?? null)
        : target.uuid;
    playlistsStore.moveItems(activePlaylist.id, [...moving], beforeUuid);
  }

  const sizeLimit = new PlaylistSizeLimit(() => ({
    playlist: capabilities.syncsToDevices ? activePlaylist : undefined,
    items: playlistsStore.activePlaylistTracks,
  }));
  let breakBefore = $derived(sizeLimit.breakBefore(sortedTracks.map((t) => t.uuid)));

  async function playSelected() {
    if (selectedUuids.size === 0 || !activePlaylist) return;
    const selectedTracks = playlistsStore.activePlaylistTracks.filter(
      (t) => selectedUuids.has(t.uuid) && t.song && !isPlaylistItemUnavailable(t),
    );
    const songIds = selectedTracks.map((t) => t.song!.id);
    if (songIds.length > 0) {
      await playerStore.playSongs(
        songIds,
        0,
        undefined,
        undefined,
        getPlaylistDisplayName(activePlaylist),
      );
    }
  }

  function removeSelected() {
    if (selectedUuids.size > 0 && activePlaylist) {
      playlistsStore.removeItemsFromPlaylist(activePlaylist.id, Array.from(selectedUuids));
      selectedUuids = new Set();
    }
  }

  function openSelectedInPicard(fallbackSongId?: number) {
    const selectedTracks = playlistsStore.activePlaylistTracks.filter(
      (t) => selectedUuids.has(t.uuid) && t.song,
    );
    const songIds =
      selectedTracks.length > 0
        ? selectedTracks.map((t) => t.song!.id)
        : fallbackSongId !== undefined
          ? [fallbackSongId]
          : [];
    openInPicard(songIds);
  }

  async function handlePlayAll() {
    if (!activePlaylist || playlistsStore.activePlaylistTracks.length === 0) return;
    const availableTracks = playlistsStore.activePlaylistTracks.filter(
      (t) => t.song && !isPlaylistItemUnavailable(t),
    );
    if (availableTracks.length === 0) return;
    const songIds = availableTracks.map((t) => t.song!.id);
    await playInQueue(songIds, 0, { clearShuffle: true });
  }

  async function handleAddAllToQueue() {
    if (!activePlaylist || playlistsStore.activePlaylistTracks.length === 0) return;
    const available = playlistsStore.activePlaylistTracks
      .filter((t) => t.song && !isPlaylistItemUnavailable(t))
      .map((t) => t.song as Song);
    await addSongsToQueueWithToast(available, displayTitle);
  }

  let isRefreshing = $state(false);
  let showSizeLimitPopover = $state(false);

  async function handleRefreshSmartPlaylist() {
    if (!activePlaylist || isRefreshing) return;
    isRefreshing = true;
    try {
      await playlistsStore.refreshAutoPlaylist(activePlaylist.id);
    } catch (err) {
      console.error("Failed to refresh smart playlist:", err);
    } finally {
      isRefreshing = false;
    }
  }

  let saveQueueSongIds = $derived(
    playlistsStore.activePlaylistTracks.filter((t) => t.song).map((t) => t.song!.id),
  );

  function handleSaveQueueAsCustomPlaylist() {
    if (saveQueueSongIds.length === 0) return;
    showSaveQueueModal = true;
  }

  let songTable = $state<ReturnType<typeof SongTable> | undefined>(undefined);
  let stationTable = $state<ReturnType<typeof StationPlaylistTable> | undefined>(undefined);

  // Consumes navigationStore.pendingScrollToCurrentSong (set by the playbar's
  // Queue button) once this view is showing the queue with its tracks loaded,
  // scrolling the now-playing row into view instead of leaving the user at
  // whatever position rememberScroll restored.
  $effect(() => {
    if (!navigationStore.pendingScrollToCurrentSong) return;
    if (!capabilities.isQueue || !songTable) return;
    const uuid = playerStore.playlistItemUuid;
    const tracks = playlistsStore.activePlaylistTracks;
    // Until the queue's own rows arrive, these are the previous playlist's.
    if (tracks[0]?.playlist_id !== activePlaylist?.id) return;
    const current = uuid
      ? tracks.find((t) => t.uuid === uuid)
      : tracks.find(
          (t) => t.song && playerStore.currentSong && t.song.id === playerStore.currentSong.id,
        );
    navigationStore.pendingScrollToCurrentSong = false;
    if (current) songTable.scrollToKey(current.uuid);
  });

  let currentCoverUrl = $derived.by(() => {
    const song = playerStore.currentSong;
    if (!song) return null;
    if (song.art_manual) {
      return resolveArtUrl(song.art_manual);
    }
    if (song.art_automatic) {
      return resolveArtUrl(song.art_automatic);
    }
    return null;
  });
</script>

{#snippet playlistEmptyState()}
  {#if collectionStore.searchQuery.trim()}
    <div class="py-12">
      <SearchEmptyState
        icon={Music}
        title={i18n.t("collection.noSongsTitle")}
        matchQueryText={i18n.t("collection.noTracksMatchQuery")}
        query={collectionStore.searchQuery}
        onReset={() => {
          collectionStore.searchQuery = "";
          collectionStore.search("");
        }}
      />
    </div>
  {:else}
    <div class="py-12 text-center text-brand-text-secondary select-none">
      <CustomPlaylistIcon class="w-12 h-12 mx-auto mb-2 text-brand-text-secondary" />
      {#if capabilities.isQueue}
        {i18n.t("playlists.emptyQueueText")}
      {:else}
        {i18n.t("playlists.emptyPlaylistTitle")}
      {/if}
    </div>
  {/if}
{/snippet}

<svelte:window onkeydown={handleDeleteKey} />

<div
  class="flex-1 flex flex-col overflow-hidden bg-brand-main text-brand-text-secondary h-full relative select-none"
>
  {#if currentCoverUrl && capabilities.isQueue}
    <div class="absolute inset-0 pointer-events-none select-none z-0 overflow-hidden">
      {#key currentCoverUrl}
        <div class="absolute inset-0" in:fade={{ duration: 300 }}>
          <BlurredCover
            src={currentCoverUrl}
            class="w-full h-full"
            style="transform: scale(1.5);"
          />
        </div>
      {/key}
      <div
        class="absolute inset-0 bg-gradient-to-b from-transparent via-transparent to-brand-main"
      ></div>
    </div>
  {/if}

  {#if activePlaylist}
    <!-- The page itself doesn't scroll: the header, genre chips and conflict banner stay put
         and only the song table's frame scrolls, so its column headings stay pinned (#2273). -->
    <div class="flex-1 flex flex-col min-h-0 relative z-10 overflow-hidden">
      <PlaylistHeader
        playlist={activePlaylist}
        {capabilities}
        {displayTitle}
        sizeStatus={sizeLimit.status}
        bind:overflowButtonEl
        onPlayAll={handlePlayAll}
        onSaveQueue={handleSaveQueueAsCustomPlaylist}
        onShare={() => {
          showShareModal = true;
        }}
        onToggleOverflow={toggleOverflowMenu}
      />

      <div class="flex-1 min-h-0 p-6 flex flex-col gap-6 pb-dock">
        {#if capabilities.showsGenreHeader && !windowLayoutStore.isPinnedHeaderCollapsed}
          <div class="flex flex-wrap items-center gap-3 shrink-0">
            {#if rawGenre}
              <GenreChips genre={rawGenre} variant="full" limit={4} />
            {:else}
              <div
                class="inline-flex items-center px-3 py-1 rounded-full border border-brand-border bg-brand-sidebar text-xs text-brand-text-secondary italic"
              >
                <span>{genreLabel}</span>
              </div>
            {/if}
          </div>
        {/if}
        {#if activePlaylist?.source_conflict}
          <!-- Both the playlist and its file changed (#2280): nothing is written
               until the user keeps one side. -->
          <div
            class="shrink-0 mb-3 px-4 py-3 rounded-xl border border-brand-border/60 acrylic-chrome flex flex-wrap items-center gap-3"
            data-testid="playlist-file-conflict"
          >
            <InlineMessage class="flex-1 min-w-60">
              <span title={displayPath(activePlaylist.source_path)}>
                {i18n.t("playlists.fileConflictBanner", {
                  path: (activePlaylist.source_path ?? "").split(/[\\/]/).pop() ?? "",
                })}
              </span>
            </InlineMessage>
            <div class="flex gap-2">
              <Button
                size="sm"
                onclick={() =>
                  activePlaylist &&
                  playlistsStore.resolveFileConflict(activePlaylist.id, "luminous")}
              >
                {i18n.t("playlists.fileConflictKeepLuminous")}
              </Button>
              <Button
                size="sm"
                onclick={() =>
                  activePlaylist && playlistsStore.resolveFileConflict(activePlaylist.id, "file")}
              >
                {i18n.t("playlists.fileConflictKeepFile")}
              </Button>
            </div>
          </div>
        {/if}
        <div
          data-testid="playlist-song-scroll"
          class="flex-1 min-h-0 overflow-x-hidden overflow-y-auto scroll-layer border border-brand-border/60 rounded-xl acrylic-chrome relative"
          {@attach rememberScroll(`playlist:${playlistsStore.activePlaylistId}`)}
        >
          {#if capabilities.usesStationTable}
            <StationPlaylistTable
              bind:this={stationTable}
              playlist={activePlaylist}
              items={sortedTracks}
              reorderable={capabilities.reorderable && !isSearching}
              bind:selectedKeys={selectedUuids}
              emptyState={playlistEmptyState}
              onPlayRow={playRow}
              onRemove={handleRemoveItem}
              onReorder={handleReorder}
            />
          {:else}
            <SongTable
              bind:this={songTable}
              rows={tableRows}
              rangeSelectionOrder={rangeSelectionRows}
              mode="position"
              leadingColumnWidth="48px"
              {sortField}
              {sortAsc}
              onToggleSort={toggleSort}
              positionSortField="position"
              bind:selectedKeys={selectedUuids}
              emptyState={playlistEmptyState}
              onRowDoubleClick={(row) => playRow(row.key)}
              onRowContextMenu={handleRowContextMenu}
              onEditTags={(song) => openTagEditor(song)}
              onRemoveFromPlaylist={(row) => handleRemoveItem(row.key)}
              onReorder={!isSearching && capabilities.reorderable ? handleReorder : undefined}
              dragSourcePlaylistId={activePlaylist?.id ?? null}
              isRowPlaying={(row) =>
                (!!playerStore.playlistItemUuid && playerStore.playlistItemUuid === row.key) ||
                (!!playerStore.currentSong &&
                  !!row.song &&
                  playerStore.currentSong.id === row.song.id)}
              interactiveWhenDisabled
              disabledPlaceholder
            />
          {/if}
        </div>
      </div>
    </div>

    {#if selectedUuids.size > 0}
      <SongSelectionToolbar
        count={selectedUuids.size}
        onPlaySelected={playSelected}
        onRemoveSelected={removeSelected}
        onClear={() => {
          selectedUuids = new Set();
        }}
      />
    {/if}
  {:else}
    <div class="flex-1 flex flex-col items-center justify-center text-brand-text-primary">
      <CustomPlaylistIcon class="w-16 h-16 mb-4 text-brand-text-secondary" />
      <h2 class="text-lg font-bold text-brand-text-primary mb-1">
        {i18n.t("playlists.noPlaylistsTitle")}
      </h2>
      <p class="text-sm">{i18n.t("playlists.noPlaylistsText")}</p>
    </div>
  {/if}
</div>

{#if contextMenuState}
  {const singleItem = $derived(contextMenuState.item)}
  {const selectedTracks = $derived(
    playlistsStore.activePlaylistTracks.filter((t) => selectedUuids.has(t.uuid) && t.song),
  )}
  {const batchEditable = $derived([
    ...new Map(
      selectedTracks.filter((t) => !isPlaylistItemUnavailable(t)).map((t) => [t.song!.id, t.song!]),
    ).values(),
  ])}
  {const picardTargets = $derived(
    selectedTracks.length > 0
      ? selectedTracks.map((t) => t.song!)
      : singleItem.song
        ? [singleItem.song]
        : [],
  )}
  <PlaylistContextMenu
    x={contextMenuState.x}
    y={contextMenuState.y}
    selectedCount={selectedUuids.size}
    songId={singleItem.song?.id}
    onPlay={playSelected}
    onRemove={removeSelected}
    onGoToArtist={singleItem.song?.artist
      ? () =>
          navigationStore.viewArtist(
            singleItem.song?.album_artist?.trim() || singleItem.song?.artist || "",
          )
      : undefined}
    onGoToAlbum={singleItem.song?.album
      ? () => navigationStore.viewAlbum(singleItem.song?.album || "")
      : undefined}
    onEditTags={singleItem.song?.id && !isPlaylistItemUnavailable(singleItem)
      ? () => openTagEditor(singleItem.song!)
      : undefined}
    onEditBatchTags={batchEditable.length > 1
      ? () => {
          batchEditSongs = batchEditable;
        }
      : undefined}
    onOpenInPicard={singleItem.song?.id
      ? () => openSelectedInPicard(singleItem.song!.id)
      : undefined}
    allSelectedRemote={picardTargets.length > 0 && picardTargets.every(isRemoteSource)}
    onClose={() => {
      contextMenuState = null;
    }}
  />
{/if}

{#if showOverflowMenu && overflowMenuPos && activePlaylist}
  <ContextMenu
    x={overflowMenuPos.x}
    y={overflowMenuPos.y}
    onClose={() => {
      showOverflowMenu = false;
    }}
  >
    <PlaylistMenuItems
      playlist={activePlaylist}
      mode="overflow"
      {isActive}
      {isRefreshing}
      {duplicateCount}
      {missingFromLibraryCount}
      {unavailableCount}
      onAddToQueue={handleAddAllToQueue}
      onRefresh={handleRefreshSmartPlaylist}
      onEditDefinition={capabilities.editableDefinition === "smart"
        ? () => openSmartPlaylistEditor(activePlaylist)
        : capabilities.editableDefinition === "station_list"
          ? () => {
              showStationListEditModal = true;
              showOverflowMenu = false;
            }
          : undefined}
      onOpenSizeLimit={() => {
        showSizeLimitPopover = true;
        showOverflowMenu = false;
      }}
      onImport={handleImportPlaylist}
      onExport={() => {
        showExportOptionsModal = true;
        showOverflowMenu = false;
      }}
      onRemoveDuplicates={removeDuplicates}
      onRelinkMissing={relinkMissingTracks}
      onRemoveUnavailable={removeUnavailableTracks}
      onDelete={() => {
        showDeleteConfirm = true;
        showOverflowMenu = false;
      }}
      onClose={() => {
        showOverflowMenu = false;
      }}
    />
  </ContextMenu>
{/if}

{#if activePlaylist && capabilities.syncsToDevices}
  <PlaylistSizeLimitPopover
    isOpen={showSizeLimitPopover}
    anchorEl={overflowButtonEl ?? null}
    limitBytes={activePlaylist.size_limit_bytes ?? null}
    deviceId={activePlaylist.size_limit_device ?? null}
    deviceLabel={sizeLimit.deviceName}
    refreshReorders={activePlaylist.dynamic_enabled && !activePlaylist.sort_field}
    onApply={(bytes, deviceId) => playlistsStore.setSizeLimit(activePlaylist.id, bytes, deviceId)}
    onClose={() => (showSizeLimitPopover = false)}
  />
{/if}

{#if showShareModal && activePlaylist}
  <ShareModal
    entity={{
      kind: "playlist",
      title: displayTitle,
      songs: shareSongs,
      playlistKind: activePlaylist.kind,
    }}
    onClose={() => {
      showShareModal = false;
    }}
  />
{/if}

{#if batchEditSongs !== null}
  <AlbumTagEditor
    title={i18n.t("collection.editTagsTooltip")}
    songIds={batchEditSongs.map((s) => s.id)}
    initialTracks={batchEditSongs}
    hasEmbeddedArt={batchEditSongs.some((s) => s.art_embedded)}
    onClose={() => {
      batchEditSongs = null;
    }}
    onSave={handleTagEditorSaved}
  />
{/if}

{#if showDeleteConfirm && activePlaylist}
  <DeletePlaylistDialog
    playlist={activePlaylist}
    onConfirm={handleDeletePlaylist}
    onCancel={() => {
      showDeleteConfirm = false;
    }}
  />
{/if}

{#if showExportOptionsModal && activePlaylist}
  <ExportPlaylistModal
    playlist={activePlaylist}
    onClose={() => {
      showExportOptionsModal = false;
    }}
  />
{/if}

{#if showSaveQueueModal}
  <SaveAsCustomPlaylistModal
    songIds={saveQueueSongIds}
    defaultName={i18n.t("playlists.queuePlaylistDefaultName")}
    inputId="save-queue-name-input"
    onClose={() => (showSaveQueueModal = false)}
  />
{/if}

{#if showStationListEditModal && activePlaylist?.station_list_spec}
  <StationListModal
    editing={{
      id: activePlaylist.id,
      name: activePlaylist.name,
      spec: activePlaylist.station_list_spec,
    }}
    onClose={() => {
      showStationListEditModal = false;
    }}
  />
{/if}
