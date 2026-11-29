<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import {
    ArrowLeftIcon as ArrowLeft,
    ListPlusIcon as ListPlus,
    MusicNotesIcon as Music,
    PlayIcon as Play,
    ShuffleIcon as Shuffle,
  } from "phosphor-svelte";
  import type { DailyMixSummary, Playlist, Song } from "../types";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { songsToCoverStack } from "../utils/covers";
  import { formatHoursMinutes } from "../utils/formatters";
  import { compareSongs } from "../utils/songSort";
  import { matchesSongSearch } from "../utils/songSearch";
  import { rememberScroll } from "../utils/scrollMemory";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import Button from "./Button.svelte";
  import CoverMosaic from "./CoverMosaic.svelte";
  import EmptyState from "./EmptyState.svelte";
  import SearchEmptyState from "./SearchEmptyState.svelte";
  import SongContextMenu from "./SongContextMenu.svelte";
  import SongSelectionToolbar from "./SongSelectionToolbar.svelte";
  import SongTable, { type SongTableRow } from "./SongTable.svelte";

  interface Props {
    mixId: number;
  }

  let { mixId }: Props = $props();

  const DAILY_MIX_COL_DEFAULTS: Partial<
    Record<keyof typeof collectionStore.visibleColumns, string>
  > = {
    title: "2fr",
    artist: "1.5fr",
    album: "1.5fr",
    genre: "1.2fr",
    year: "60px",
  };

  let summary = $state<DailyMixSummary | null>(null);
  let songs = $state<Song[]>([]);
  let loading = $state(true);
  let isSaving = $state(false);
  let selectedKeys = $state<Set<string>>(new Set());
  let sortField = $state<"default" | keyof Song>("default");
  let sortAsc = $state(true);
  let contextMenuState = $state<{ x: number; y: number; song: Song } | null>(null);

  let mixTitle = $derived(i18n.t("home.dailyMixName", { number: mixId }));
  let seedSubtitle = $derived(summary?.seedArtists.join(", ") ?? "");
  let coverStack = $derived(songsToCoverStack(songs));

  let totalDurationLabel = $derived.by(() => {
    const totalNs = songs.reduce((acc, s) => acc + (s.length_nanosec || 0), 0);
    return formatHoursMinutes(totalNs);
  });

  async function loadMix() {
    loading = true;
    try {
      const [mixes, mixSongs] = await Promise.all([
        invoke<DailyMixSummary[]>("get_daily_mixes"),
        invoke<Song[]>("get_daily_mix_songs", { mixId }),
      ]);
      summary = mixes.find((m) => m.id === mixId) ?? null;
      songs = mixSongs;
    } catch (err) {
      console.error("Failed to load daily mix:", err);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void mixId;
    selectedKeys = new Set();
    sortField = "default";
    sortAsc = true;
    loadMix();
  });

  onMount(() => {
    // Re-check if the user navigates back after library changes
    return () => {};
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

  let tableRows = $derived<SongTableRow[]>(
    sortedSongs.map((song) => {
      const disconnected =
        !song.unavailable && collectionStore.isPathOnDisconnectedDrive(song.path);
      return {
        key: String(song.id),
        song,
        disabled: song.unavailable || disconnected,
        disabledTooltip: disconnected ? i18n.t("collection.driveDisconnectedTooltip") : undefined,
      };
    }),
  );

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

  function handleShufflePlay() {
    if (sortedSongs.length === 0) return;
    const ids = sortedSongs.map((s) => s.id);
    for (let i = ids.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [ids[i], ids[j]] = [ids[j], ids[i]];
    }
    playerStore.playSongs(ids, 0, undefined, undefined, mixTitle);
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
      const created = await invoke<Playlist>("save_daily_mix_as_playlist", {
        mixId,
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

  async function handleAddSongToPlaylist(songId: number) {
    if (playlistsStore.activePlaylistId) {
      await playlistsStore.addSongsToPlaylist(playlistsStore.activePlaylistId, [songId]);
    } else {
      toastStore.show(i18n.t("collection.selectPlaylistFirstAlert"));
    }
  }
</script>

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
    <EmptyState icon={Music} title={i18n.t("home.dailyMixUnavailable")} />
  {/if}
{/snippet}

<div class="flex flex-col h-full w-full bg-brand-main overflow-hidden">
  <div class="px-6 pt-5 pb-4 border-b border-brand-border/60 shrink-0">
    <button
      type="button"
      onclick={() => (navigationStore.selectedDailyMixId = null)}
      class="inline-flex items-center gap-1.5 text-xs font-medium text-brand-text-secondary hover:text-brand-accent-text transition-colors mb-3 cursor-pointer"
    >
      <ArrowLeft class="w-3.5 h-3.5" />
      {i18n.t("sidebar.home")}
    </button>

    <div class="flex items-start justify-between gap-6">
      <div class="min-w-0 flex-1 space-y-2">
        <div class="label-small text-brand-text-secondary">
          {i18n.t("home.dailyMixes")}
        </div>
        <h1
          class="text-3xl @xl:text-4xl font-heading font-bold text-brand-text-primary leading-snug truncate py-0.5"
          title={mixTitle}
        >
          {mixTitle}
        </h1>
        {#if seedSubtitle}
          <p class="text-sm text-brand-text-secondary truncate" title={seedSubtitle}>
            {seedSubtitle}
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
            onclick={handleShufflePlay}
            disabled={loading || sortedSongs.length === 0}
            variant="secondary"
          >
            <Shuffle class="w-4 h-4" />
            {i18n.t("home.dailyMixShuffle")}
          </Button>
          <Button
            onclick={handleSaveAsPlaylist}
            disabled={loading || isSaving || songs.length === 0}
            variant="secondary"
          >
            <ListPlus class="w-4 h-4" />
            {i18n.t("home.dailyMixSaveAsPlaylist")}
          </Button>
        </div>
      </div>

      {#if coverStack.length > 0}
        <div
          class="hidden @xl:flex w-40 h-40 shrink-0 rounded-xl overflow-hidden border border-brand-border/60"
        >
          <CoverMosaic covers={coverStack} />
        </div>
      {/if}
    </div>
  </div>

  <div class="flex-1 min-h-0 px-6 py-6 flex flex-col pb-dock">
    <div
      data-testid="dailymix-song-scroll"
      class="flex-1 min-h-0 overflow-x-hidden overflow-y-auto border border-brand-border/60 rounded-xl acrylic-chrome relative"
      use:rememberScroll={`dailymix:${mixId}`}
    >
      <SongTable
        rows={tableRows}
        mode="position"
        leadingColumnWidth="56px"
        colDefaults={DAILY_MIX_COL_DEFAULTS}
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
        onAddToPlaylist={(song) => handleAddSongToPlaylist(song.id)}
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
    onAddToPlaylist={() => handleAddSongToPlaylist(song.id)}
    onGoToArtist={() => navigationStore.viewArtist(song.album_artist?.trim() || song.artist || "")}
    onGoToAlbum={() => navigationStore.viewAlbum(song.album || "")}
    onClose={() => {
      contextMenuState = null;
    }}
  />
{/if}

{#if selectedKeys.size > 0}
  <SongSelectionToolbar
    count={selectedKeys.size}
    onPlaySelected={handlePlaySelected}
    onAddToPlaylist={() => {
      if (playlistsStore.activePlaylistId) {
        playlistsStore.addSongsToPlaylist(
          playlistsStore.activePlaylistId,
          Array.from(selectedKeys, Number),
        );
      } else {
        toastStore.show(i18n.t("collection.selectPlaylistFirstAlert"));
      }
    }}
    onClear={() => {
      selectedKeys = new Set();
    }}
  />
{/if}
