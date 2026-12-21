<script lang="ts">
  import { onMount, tick } from "svelte";
  import { BroadcastIcon as Broadcast } from "phosphor-svelte";
  import { formatUpdatedAgo, radioStore } from "../../stores/radio.svelte";
  import { playlistsStore } from "../../stores/playlists.svelte";
  import { navigationStore } from "../../stores/navigation.svelte";
  import { prefs } from "../../stores/prefs.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { isStationList } from "../../utils/playlist";
  import { provideCardAppearance, rowListGap, useCardAppearance } from "../../utils/cardAppearance";
  import { formatWeekRange } from "../../utils/date";
  import { startPointerDrag, type PointerDragHandle } from "../../utils/pointerDrag";
  import { focusRowControl, rowKeyIntent } from "../../utils/rowKeyboard";
  import type { Playlist, StatsTopItem, TopStation } from "../../types";
  import CardSection from "../CardSection.svelte";
  import Button from "../Button.svelte";
  import DragGhost from "../DragGhost.svelte";
  import PlaylistCard from "../PlaylistCard.svelte";
  import PlaylistRowCard from "../PlaylistRowCard.svelte";
  import TopTenList from "../TopTenList.svelte";
  import PlaylistCardContextMenu from "../PlaylistCardContextMenu.svelte";
  import RadioStationCard from "./RadioStationCard.svelte";
  import RadioStationRowCard from "./RadioStationRowCard.svelte";

  // Borderless cards and hairline rows, as on Home (#2470).
  provideCardAppearance("plain");
  const appearance = useCardAppearance();

  let scrollEl: HTMLElement | null = $state(null);
  let listMenu = $state<{ x: number; y: number; playlist: Playlist } | null>(null);

  const recentStations = $derived(radioStore.recentStations.slice(0, 10));

  const stationLists = $derived.by(() =>
    playlistsStore.playlists.filter((pl) => isStationList(pl)),
  );

  const hasDynamicStationLists = $derived(stationLists.some((pl) => pl.dynamic_enabled));

  const updatedAgoLabel = $derived(formatUpdatedAgo(radioStore.status?.lastSyncedAt ?? null));

  type DragKind = "station" | "station-list";
  const DRAG_ATTR: Record<DragKind, string> = {
    station: "data-saved-station-index",
    "station-list": "data-station-list-index",
  };
  const DRAG_DATASET_KEY: Record<DragKind, "savedStationIndex" | "stationListIndex"> = {
    station: "savedStationIndex",
    "station-list": "stationListIndex",
  };

  let activeDragKind = $state<DragKind | null>(null);
  let draggedIndex = $state<number | null>(null);
  let dragOverIndex = $state<number | null>(null);
  let ghostPos = $state<{ x: number; y: number } | null>(null);
  let activeDrag: PointerDragHandle | null = null;

  function moveStation(fromIndex: number, targetIndex: number) {
    if (targetIndex === fromIndex) return;
    const items = [...radioStore.savedStations];
    const [moved] = items.splice(fromIndex, 1);
    if (!moved) return;
    items.splice(targetIndex, 0, moved);
    void radioStore.reorderSavedStations(items.map((s) => s.stationuuid));
  }

  function moveStationList(fromIndex: number, targetIndex: number) {
    if (targetIndex === fromIndex) return;
    const items = [...stationLists];
    const [moved] = items.splice(fromIndex, 1);
    if (!moved) return;
    items.splice(targetIndex, 0, moved);
    void playlistsStore.reorderPlaylists(items.map((pl) => pl.id));
  }

  function moveItem(kind: DragKind, fromIndex: number, targetIndex: number) {
    if (kind === "station") moveStation(fromIndex, targetIndex);
    else moveStationList(fromIndex, targetIndex);
  }

  function itemCount(kind: DragKind): number {
    return kind === "station" ? radioStore.savedStations.length : stationLists.length;
  }

  function resetDrag() {
    activeDragKind = null;
    draggedIndex = null;
    dragOverIndex = null;
    ghostPos = null;
    activeDrag = null;
  }

  // Keyboard alternative to dragging: Alt+arrow on a focused card moves it one place
  // (utils/rowKeyboard.ts). Key events bubble up from the card's own button to its wrapper.
  async function handleReorderKeyDown(e: KeyboardEvent, kind: DragKind, index: number) {
    const intent = rowKeyIntent(e, {
      axis: "both",
      rtl: getComputedStyle(e.currentTarget as HTMLElement).direction === "rtl",
    });
    if (intent?.type !== "reorder") return;
    const to = index + intent.direction;
    if (to < 0 || to >= itemCount(kind)) return;
    e.preventDefault();
    moveItem(kind, index, to);
    await tick();
    focusRowControl(document.querySelector<HTMLElement>(`[${DRAG_ATTR[kind]}="${to}"]`));
  }

  function handleReorderPointerDown(e: PointerEvent, kind: DragKind, index: number) {
    const attr = DRAG_ATTR[kind];
    const datasetKey = DRAG_DATASET_KEY[kind];
    activeDrag = startPointerDrag(e, {
      captureOn: "arm",
      // CardShell's stretched primary <button data-card-primary> covers the card/row surface, so
      // allow dragging from it while still ignoring nested interactive controls (links, buttons).
      allowSelector: "[data-card-primary]",
      onMove: (pos) => {
        ghostPos = pos;
        const el = document
          .elementFromPoint(pos.x, pos.y)
          ?.closest(`[${attr}]`) as HTMLElement | null;
        const idx = el?.dataset[datasetKey];
        dragOverIndex = idx !== undefined ? Number(idx) : null;
      },
      onDrop: () => {
        if (draggedIndex !== null && dragOverIndex !== null) {
          moveItem(kind, draggedIndex, dragOverIndex);
        }
        resetDrag();
      },
      onTap: resetDrag,
      onCancel: resetDrag,
    });
    if (activeDrag) {
      activeDragKind = kind;
      draggedIndex = index;
    }
  }

  $effect(() => () => activeDrag?.cancel());

  function toTopListItem({
    station,
    previousRank,
    weeksOnChart,
    movement,
  }: TopStation): StatsTopItem {
    return {
      key: station.stationuuid,
      label: station.name,
      secondary: null,
      play_count: 0,
      minutes: 0,
      excluded: false,
      album: null,
      station,
      movement,
      previous_rank: previousRank,
      weeks_on_chart: weeksOnChart,
    };
  }

  const topStationItems = $derived(radioStore.topStations.items.map(toTopListItem));
  const topStationsRange = $derived(
    radioStore.topStations.periodStart === null
      ? undefined
      : formatWeekRange(radioStore.topStations.periodStart, i18n.currentLocale),
  );

  onMount(() => {
    // Listening accrues while other views are open, so refresh on every visit.
    void radioStore.loadTopStations();
    const savedScroll = radioStore.getScrollTop("my_stations");
    if (scrollEl && savedScroll > 0) {
      scrollEl.scrollTop = savedScroll;
    }
  });
</script>

<div
  bind:this={scrollEl}
  onscroll={(e) => radioStore.setScrollTop("my_stations", e.currentTarget.scrollTop)}
  data-testid="radio-my-stations-view"
  class="flex-1 min-h-0 overflow-y-auto scroll-layer px-6 pb-dock space-y-12"
>
  <!-- Saved stations -->
  <section class="space-y-4">
    {#if radioStore.savedStations.length === 0}
      <h2 class="text-xl font-semibold text-brand-text-primary">
        {i18n.t("radio.savedStationsTitle")}
      </h2>
      <div
        data-testid="radio-saved-empty"
        class="p-6 rounded-xl border border-brand-border/40 bg-brand-sidebar/40 text-center space-y-2"
      >
        <p class="text-sm text-brand-text-secondary">
          {i18n.t("radio.noSavedStations")}
        </p>
        {#if radioStore.status?.optedIn}
          <Button
            variant="accent-soft"
            size="sm"
            onclick={() => {
              radioStore.subView = "discover";
            }}
            class="mx-auto"
          >
            {i18n.t("radio.browseStationsAction")}
          </Button>
        {/if}
      </div>
    {:else}
      <CardSection
        title={i18n.t("radio.savedStationsTitle")}
        viewMode={prefs.radioSavedViewMode}
        onViewModeChange={(m) => prefs.setRadioSavedViewMode(m)}
      >
        {#snippet children(mode)}
          {const rows = $derived(mode === "rows")}
          {#each radioStore.savedStations as station, index (station.stationuuid)}
            <!-- Not a widget itself: the card inside is the control. This wrapper only adds the
                 pointer drag and the Alt+arrow reorder, enhancements over the card's own keyboard
                 support, so it is presentational. -->
            <div
              role="presentation"
              data-saved-station-index={index}
              onpointerdown={(e) => handleReorderPointerDown(e, "station", index)}
              onkeydown={(e) => handleReorderKeyDown(e, "station", index)}
              ondragstart={(e) => e.preventDefault()}
              class="relative h-full [&>*:first-child]:h-full transition-opacity cursor-grab active:cursor-grabbing [&_[data-card-primary]]:cursor-[inherit] {rows
                ? 'rounded-lg'
                : 'rounded-xl'} {activeDragKind === 'station' && draggedIndex === index
                ? 'opacity-40'
                : ''}"
            >
              {#if rows}
                <RadioStationRowCard
                  {station}
                  playing={radioStore.isPlayingStation(station.stationuuid)}
                  onPlay={(s) => void radioStore.playStation(s)}
                />
              {:else}
                <RadioStationCard
                  {station}
                  playing={radioStore.isPlayingStation(station.stationuuid)}
                  compact={mode === "compact"}
                  onPlay={(s) => void radioStore.playStation(s)}
                />
              {/if}
              {#if activeDragKind === "station" && dragOverIndex === index && draggedIndex !== null && draggedIndex !== index}
                <div
                  class="absolute inset-0 bg-brand-accent/30 pointer-events-none {rows
                    ? 'rounded-lg'
                    : 'rounded-xl'}"
                ></div>
              {/if}
            </div>
          {/each}
        {/snippet}
      </CardSection>
    {/if}
  </section>

  <!-- Station lists (auto-updating genre lists + manual radio playlists). They read
       like playlists elsewhere: open one to play, refresh, edit or delete it, or
       right-click it. -->
  {#if stationLists.length > 0}
    <section data-testid="radio-station-lists-section">
      <CardSection
        title={i18n.t("radio.stationListsTitle")}
        viewMode={prefs.radioStationListsViewMode}
        onViewModeChange={(m) => prefs.setRadioStationListsViewMode(m)}
      >
        {#snippet headerExtra()}
          {#if updatedAgoLabel && hasDynamicStationLists}
            <span
              class="text-xs text-brand-text-secondary font-medium"
              data-testid="station-lists-updated-ago"
            >
              {updatedAgoLabel}
            </span>
          {/if}
        {/snippet}
        {#snippet children(mode)}
          {const rows = $derived(mode === "rows")}
          {#each stationLists as pl, index (pl.id)}
            {const open = $derived(() => navigationStore.viewPlaylist(pl.id))}
            {const openMenu = $derived((e: MouseEvent) => {
              e.preventDefault();
              listMenu = { x: e.clientX, y: e.clientY, playlist: pl };
            })}
            <!-- Not a widget itself: the card inside is the control. This wrapper only adds the
                 pointer drag and the Alt+arrow reorder, enhancements over the card's own keyboard
                 support, so it is presentational. -->
            <div
              role="presentation"
              data-station-list-index={index}
              onpointerdown={(e) => handleReorderPointerDown(e, "station-list", index)}
              onkeydown={(e) => handleReorderKeyDown(e, "station-list", index)}
              ondragstart={(e) => e.preventDefault()}
              class="relative h-full [&>*:first-child]:h-full transition-opacity cursor-grab active:cursor-grabbing [&_[data-card-primary]]:cursor-[inherit] {rows
                ? 'rounded-lg'
                : 'rounded-xl'} {activeDragKind === 'station-list' && draggedIndex === index
                ? 'opacity-40'
                : ''}"
            >
              {#if rows}
                <PlaylistRowCard playlist={pl} onclick={open} oncontextmenu={openMenu} />
              {:else}
                <PlaylistCard
                  playlist={pl}
                  compact={mode === "compact"}
                  onclick={open}
                  oncontextmenu={openMenu}
                />
              {/if}
              {#if activeDragKind === "station-list" && dragOverIndex === index && draggedIndex !== null && draggedIndex !== index}
                <div
                  class="absolute inset-0 bg-brand-accent/30 pointer-events-none {rows
                    ? 'rounded-lg'
                    : 'rounded-xl'}"
                ></div>
              {/if}
            </div>
          {/each}
        {/snippet}
      </CardSection>
    </section>
  {/if}

  <!-- Recently played + Top stations side by side (matching Home's Recently Added /
       Top albums) -->
  <div class="grid grid-cols-1 @5xl:grid-cols-2 gap-8">
    <!-- Recently played stations (10 items) -->
    <section class="h-full flex flex-col gap-4">
      <h2 class="text-xl font-semibold text-brand-text-primary">
        {i18n.t("radio.recentStationsTitle")}
      </h2>

      {#if recentStations.length === 0}
        <p class="text-xs text-brand-text-secondary px-1">
          {i18n.t("radio.noRecentStations")}
        </p>
      {:else}
        <div class="flex-1 flex flex-col {rowListGap(appearance)}">
          {#each recentStations as station (station.stationuuid)}
            <RadioStationRowCard
              {station}
              playing={radioStore.isPlayingStation(station.stationuuid)}
              onPlay={(st) => void radioStore.playStation(st)}
            />
          {/each}
        </div>
      {/if}
    </section>

    <section data-testid="radio-top-stations-section">
      <TopTenList
        title={i18n.t("radio.topStationsTitle")}
        titleSuffix={topStationsRange}
        items={topStationItems}
        kind="station"
        emptyText={i18n.t("radio.noTopStations")}
        showDuration={false}
      />
    </section>
  </div>
</div>

{#if ghostPos && draggedIndex !== null && activeDragKind === "station" && radioStore.savedStations[draggedIndex]}
  {const dragged = $derived(radioStore.savedStations[draggedIndex])}
  <DragGhost
    x={ghostPos.x}
    y={ghostPos.y}
    overTarget={dragOverIndex !== null && dragOverIndex !== draggedIndex}
    testId="saved-station-drag-ghost"
  >
    <Broadcast class="w-3.5 h-3.5 text-brand-accent shrink-0" />
    <span class="max-w-[180px] truncate">{dragged.name || i18n.t("radio.unnamedStation")}</span>
  </DragGhost>
{/if}

{#if ghostPos && draggedIndex !== null && activeDragKind === "station-list" && stationLists[draggedIndex]}
  {const dragged = $derived(stationLists[draggedIndex])}
  <DragGhost
    x={ghostPos.x}
    y={ghostPos.y}
    overTarget={dragOverIndex !== null && dragOverIndex !== draggedIndex}
    testId="station-list-drag-ghost"
  >
    <Broadcast class="w-3.5 h-3.5 text-brand-accent shrink-0" />
    <span class="max-w-[180px] truncate">{dragged.name}</span>
  </DragGhost>
{/if}

{#if listMenu}
  <PlaylistCardContextMenu
    x={listMenu.x}
    y={listMenu.y}
    playlist={listMenu.playlist}
    onClose={() => (listMenu = null)}
  />
{/if}
