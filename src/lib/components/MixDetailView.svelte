<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import {
    ListPlusIcon as ListPlus,
    MusicNotesIcon as Music,
    PlayIcon as Play,
    ShareNetworkIcon as Share,
  } from "phosphor-svelte";
  import type { MixSummary, Playlist, Song } from "../types";
  import { getMixSubtitle, getMixThemeKind, getMixTitle } from "../utils/mixes";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { HEADER_MOSAIC_COVERS, songsToCoverStack } from "../utils/covers";
  import { formatHoursMinutes } from "../utils/formatters";
  import { compareSongs } from "../utils/songSort";
  import { matchesSongSearch } from "../utils/songSearch";
  import { rememberScroll } from "../utils/scrollMemory";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import Button from "./Button.svelte";
  import CoverMosaic from "./CoverMosaic.svelte";
  import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";
  import EmptyState from "./EmptyState.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import SearchEmptyState from "./SearchEmptyState.svelte";
  import ShareModal from "./ShareModal.svelte";
  import SongContextMenu from "./SongContextMenu.svelte";
  import SongSelectionToolbar from "./SongSelectionToolbar.svelte";
  import SongTable, { type SongTableRow } from "./SongTable.svelte";

  interface Props {
    mixKey: string;
  }

  let { mixKey }: Props = $props();

  let showShareModal = $state(false);

  const MIX_COL_DEFAULTS: Partial<Record<keyof typeof collectionStore.visibleColumns, string>> = {
    title: "2fr",
    artist: "1.5fr",
    album: "1.5fr",
    genre: "1.2fr",
    year: "60px",
  };

  let summary = $state<MixSummary | null>(null);
  let songs = $state<Song[]>([]);
  let loading = $state(true);
  let isSaving = $state(false);
  let selectedKeys = $state<Set<string>>(new Set());
  let sortField = $state<"default" | keyof Song>("default");
  let sortAsc = $state(true);
  let contextMenuState = $state<{ x: number; y: number; song: Song } | null>(null);

  let mixTitle = $derived(summary ? getMixTitle(summary.kind) : "");
  let mixSubtitle = $derived(summary ? getMixSubtitle(summary) : "");
  let isDailyMix = $derived(summary?.kind.type === "daily");
  let isSearching = $derived(collectionStore.searchQuery.trim().length > 0);
  let canReorder = $derived(isDailyMix && !isSearching && sortField === "default" && sortAsc);
  let coverStack = $derived(songsToCoverStack(songs, HEADER_MOSAIC_COVERS));

  let totalDurationLabel = $derived.by(() => {
    const totalNs = songs.reduce((acc, s) => acc + (s.length_nanosec || 0), 0);
    return formatHoursMinutes(Math.round(totalNs / 1_000_000_000 / 60));
  });

  // Only the newest request's answer is kept.
  let mixRequest = 0;
  async function loadMix() {
    const request = ++mixRequest;
    try {
      const [mixes, mixSongs] = await Promise.all([
        invoke<MixSummary[]>("get_mixes"),
        invoke<Song[]>("get_mix_songs", { mixKey }),
      ]);
      if (request !== mixRequest) return;
      summary = mixes.find((m) => m.key === mixKey) ?? null;
      songs = mixSongs;
    } catch (err) {
      console.error("Failed to load mix:", err);
    } finally {
      if (request === mixRequest) loading = false;
    }
  }

  // Play and Save act on the backend's mixes, so show the replacement.
  onMount(() => {
    const unlisten = listen("mixes-changed", () => loadMix());
    return () => {
      unlisten.then((fn) => fn());
    };
  });

  $effect(() => {
    void mixKey;
    loading = true;
    selectedKeys = new Set();
    sortField = "default";
    sortAsc = true;
    loadMix();
  });

  function toggleSort(field: string) {
    const f = field as "default" | keyof Song;
    if (sortField === f) {
      sortAsc = !sortAsc;
    } else {
      sortField = f;
      sortAsc = true;
    }
  }

  let sortedSongs = $derived.by(() => {
    let list = songs;
    const q = collectionStore.searchQuery.trim();
    if (q) {
      list = list.filter((s) => matchesSongSearch(s, q));
    }
    if (sortField === "default") {
      return sortAsc ? list : [...list].reverse();
    }
    const field = sortField as keyof Song;
    return [...list].sort((a, b) => compareSongs(a, b, field, sortAsc));
  });

  let indexById = $derived(new Map(songs.map((s, i) => [s.id, i])));

  function songToRow(song: Song): SongTableRow {
    const disconnected = !song.unavailable && collectionStore.isPathOnDisconnectedDrive(song.path);
    return {
      key: String(song.id),
      song,
      disabled: song.unavailable || disconnected,
      disabledTooltip: disconnected ? i18n.t("collection.driveDisconnectedTooltip") : undefined,
      underlyingIndex: indexById.get(song.id),
    };
  }

  let tableRows = $derived<SongTableRow[]>(sortedSongs.map(songToRow));
  let rangeSelectionRows = $derived<SongTableRow[]>(songs.map(songToRow));

  function handlePlayAll() {
    if (sortedSongs.length === 0) return;
    playerStore.playSongs(
      sortedSongs.map((s) => s.id),
      0,
      undefined,
      undefined,
      mixTitle,
    );
  }

  function handlePlaySong(song: Song) {
    const idx = sortedSongs.findIndex((s) => s.id === song.id);
    playerStore.playSongs(
      sortedSongs.map((s) => s.id),
      Math.max(0, idx),
      undefined,
      undefined,
      mixTitle,
    );
  }

  function handlePlaySelected() {
    const selectedList = songs.filter((s) => selectedKeys.has(String(s.id)));
    if (selectedList.length > 0) {
      playerStore.playSongs(
        selectedList.map((s) => s.id),
        0,
        undefined,
        undefined,
        mixTitle,
      );
    }
  }

  async function handleSaveAsPlaylist() {
    if (isSaving || songs.length === 0) return;
    isSaving = true;
    try {
      const created = await invoke<Playlist>("save_mix_as_playlist", {
        mixKey,
        name: mixTitle,
      });
      await playlistsStore.refreshPlaylists();
      toastStore.show(i18n.t("home.dailyMixSaved", { name: created.name }), "info");
    } catch (err) {
      console.error("Failed to save daily mix as playlist:", err);
      toastStore.show(String(err), "error");
    } finally {
      isSaving = false;
    }
  }

  async function rateSong(song: Song, rating: number) {
    song.rating = await invoke<number>("set_song_rating", { songId: song.id, rating });
  }

  async function addSongsToActivePlaylist(songIds: number[]) {
    if (songIds.length === 0) return;
    if (playlistsStore.activePlaylistId) {
      await playlistsStore.addSongsToPlaylist(playlistsStore.activePlaylistId, songIds);
    } else {
      toastStore.show(i18n.t("collection.selectPlaylistFirstAlert"));
    }
  }

  async function commitMixEdit(failureMessage: string, run: () => Promise<unknown>) {
    try {
      await run();
    } catch (err) {
      console.error(failureMessage, err);
      toastStore.show(String(err), "error");
      await loadMix();
    }
  }

  async function handleRemoveSongs(songIds: number[]) {
    if (!isDailyMix || songIds.length === 0) return;
    const removeSet = new Set(songIds);
    const nextSongs = songs.filter((s) => !removeSet.has(s.id));
    if (nextSongs.length === songs.length) return;
    songs = nextSongs;
    selectedKeys = new Set(Array.from(selectedKeys).filter((k) => !removeSet.has(Number(k))));
    await commitMixEdit("Failed to remove songs from daily mix:", () =>
      invoke("remove_mix_songs", { mixKey, songIds }),
    );
  }

  /** Dropping on a row below the dragged song puts it after that row; on a
   * row above, before it. */
  async function handleReorder(fromIndex: number, toIndex: number, selectedRowKeys: string[]) {
    if (!canReorder) return;
    const target = songs[toIndex];
    const moving = new Set(selectedRowKeys.map(Number).filter((id) => !Number.isNaN(id)));
    if (!target || moving.size === 0 || moving.has(target.id)) return;
    const beforeSongId =
      fromIndex < toIndex
        ? (songs.slice(toIndex + 1).find((s) => !moving.has(s.id))?.id ?? null)
        : target.id;

    const moved = songs.filter((s) => moving.has(s.id));
    const rest = songs.filter((s) => !moving.has(s.id));
    const insertAt =
      beforeSongId === null ? rest.length : rest.findIndex((s) => s.id === beforeSongId);
    rest.splice(insertAt === -1 ? rest.length : insertAt, 0, ...moved);
    songs = rest;

    await commitMixEdit("Failed to reorder daily mix:", () =>
      invoke("reorder_mix_songs", {
        mixKey,
        songIds: moved.map((s) => s.id),
        beforeSongId,
      }),
    );
  }

  function handleDeleteKey(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
    if (event.key === "Delete" || event.key === "Backspace") {
      if (isDailyMix && selectedKeys.size > 0) {
        event.preventDefault();
        void handleRemoveSongs(Array.from(selectedKeys, Number));
      }
    }
  }
</script>

<svelte:window onkeydown={handleDeleteKey} />

{#snippet mixEmptyState()}
  {#if collectionStore.searchQuery.trim()}
    <div class="py-12">
      <SearchEmptyState
        icon={Music}
        title={i18n.t("collection.noSongsTitle")}
        matchQueryText={i18n.t("collection.noTracksMatchQuery")}
        query={collectionStore.searchQuery}
        onReset={() => (collectionStore.searchQuery = "")}
      />
    </div>
  {:else}
    <EmptyState
      icon={Music}
      title={i18n.t("home.dailyMixUnavailable")}
      subtitle={i18n.t("home.dailyMixUnavailableHint")}
    />
  {/if}
{/snippet}

<div class="flex flex-col h-full w-full bg-brand-main overflow-hidden">
  <div class="px-6 pt-6 pb-4 border-b border-brand-border/60 shrink-0">
    <div class="flex items-start justify-between gap-6">
      <div class="min-w-0 flex-1 space-y-2">
        <h1
          dir="auto"
          class="text-3xl @xl:text-4xl font-heading font-bold text-brand-text-primary leading-snug truncate py-0.5"
          title={mixTitle}
        >
          {mixTitle}
        </h1>
        {#if mixSubtitle}
          <p class="text-sm text-brand-text-secondary truncate" title={mixSubtitle}>
            {mixSubtitle}
          </p>
        {/if}
        <div
          class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-brand-text-primary font-medium"
        >
          <span>{i18n.plural("playlists.songsCount", songs.length)}</span>
          {#if totalDurationLabel}
            <span>•</span>
            <span>{totalDurationLabel}</span>
          {/if}
          {#if summary}
            <span>•</span>
            <span>
              {i18n.t("playlists.updatedOn", {
                date: new Date(summary.updated * 1000).toLocaleDateString(),
              })}
            </span>
          {/if}
        </div>

        <div class="flex flex-wrap items-center gap-3 pt-2 select-none">
          <Button
            onclick={handlePlayAll}
            disabled={loading || sortedSongs.length === 0}
            variant="primary"
          >
            <Play class="w-4 h-4" weight="fill" />
            {i18n.t("artistDetail.playAll")}
          </Button>
          <Button
            onclick={handleSaveAsPlaylist}
            disabled={loading || isSaving || songs.length === 0}
            variant="secondary"
          >
            <ListPlus class="w-4 h-4" />
            {i18n.t("home.dailyMixSaveAsPlaylist")}
          </Button>
          <IconActionButton
            onclick={() => {
              showShareModal = true;
            }}
            title={i18n.t("shareModal.menuItem")}
            class="shrink-0"
            disabled={songs.length === 0}
          >
            {#snippet icon()}<Share class="w-4 h-4" />{/snippet}
          </IconActionButton>
        </div>
      </div>

      {#if prefs.cardCoverStyle === "dynamic" && summary}
        <div class="w-40 h-40 hidden @xl:flex shrink-0 overflow-hidden">
          <PlaylistTemplateCover
            kind={getMixThemeKind(summary.kind)}
            title={mixTitle}
            seed={summary.key}
            variant="hero"
          />
        </div>
      {:else if coverStack.length > 0}
        <div class="hidden @xl:flex items-center justify-end min-w-0 flex-1">
          <CoverMosaic covers={coverStack} sizeClass="h-36" fit align="end" />
        </div>
      {/if}
    </div>
  </div>

  <div class="flex-1 min-h-0 px-6 py-6 flex flex-col pb-dock">
    <div
      data-testid="mix-song-scroll"
      class="flex-1 min-h-0 overflow-x-hidden overflow-y-auto border border-brand-border/60 rounded-xl acrylic-chrome relative"
      use:rememberScroll={`mix:${mixKey}`}
    >
      <SongTable
        rows={tableRows}
        rangeSelectionOrder={rangeSelectionRows}
        mode="position"
        leadingColumnWidth="56px"
        colDefaults={MIX_COL_DEFAULTS}
        {sortField}
        {sortAsc}
        onToggleSort={toggleSort}
        positionSortField="default"
        bind:selectedKeys
        {loading}
        emptyState={mixEmptyState}
        onRowDoubleClick={(row) => row.song && handlePlaySong(row.song)}
        onRowContextMenu={(event, row) => {
          if (row.song) contextMenuState = { x: event.clientX, y: event.clientY, song: row.song };
        }}
        onRate={rateSong}
        onAddToPlaylist={(song) => addSongsToActivePlaylist([song.id])}
        onRemoveFromPlaylist={isDailyMix
          ? (row) => row.song && handleRemoveSongs([row.song.id])
          : undefined}
        removeTitle={i18n.t("home.removeFromMix")}
        onReorder={canReorder ? handleReorder : undefined}
        interactiveWhenDisabled={isDailyMix}
        onEditTags={(song) => tagEditorStore.open(song, { onSaved: loadMix })}
      />
    </div>
  </div>
</div>

{#if contextMenuState}
  {@const song = contextMenuState.song}
  {@const selectedSongs =
    selectedKeys.size > 1 ? songs.filter((s) => selectedKeys.has(String(s.id))) : undefined}
  <SongContextMenu
    x={contextMenuState.x}
    y={contextMenuState.y}
    {song}
    selectedCount={selectedKeys.size}
    selectedSongIds={Array.from(selectedKeys, Number)}
    {selectedSongs}
    onPlay={() => {
      if (selectedKeys.size > 1) handlePlaySelected();
      else handlePlaySong(song);
    }}
    onAddToPlaylist={() => addSongsToActivePlaylist([song.id])}
    onGoToArtist={() => navigationStore.viewArtist(song.album_artist?.trim() || song.artist || "")}
    onGoToAlbum={() => navigationStore.viewAlbum(song.album || "")}
    onRemove={isDailyMix
      ? () => {
          const ids = selectedKeys.size > 1 ? Array.from(selectedKeys, Number) : [song.id];
          void handleRemoveSongs(ids);
        }
      : undefined}
    removeLabel={selectedKeys.size > 1
      ? i18n.t("playlists.removeSelected")
      : i18n.t("home.removeFromMix")}
    onClose={() => {
      contextMenuState = null;
    }}
  />
{/if}

{#if selectedKeys.size > 0}
  <SongSelectionToolbar
    count={selectedKeys.size}
    onPlaySelected={handlePlaySelected}
    onAddToPlaylist={() => addSongsToActivePlaylist(Array.from(selectedKeys, Number))}
    onRemoveSelected={isDailyMix
      ? () => void handleRemoveSongs(Array.from(selectedKeys, Number))
      : undefined}
    onClear={() => {
      selectedKeys = new Set();
    }}
  />
{/if}

{#if showShareModal}
  <ShareModal
    entity={{ kind: "playlist", title: mixTitle, songs }}
    onClose={() => {
      showShareModal = false;
    }}
  />
{/if}
