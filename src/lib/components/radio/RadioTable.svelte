<script lang="ts" module>
  import GeneratedCover from "../GeneratedCover.svelte";
  import type { RadioDirectoryStation, Song } from "../../types";

  /** One renderable row in RadioTable. */
  export interface RadioTableRow {
    /** Stable identity for selection/keying — `stationuuid` in Discover, `item.uuid` in playlists. */
    key: string;
    station: RadioDirectoryStation;
    /** Present when the station is materialized in a playlist (`rating`, `playcount`, `lastplayed`, `added`). */
    song?: Song;
    disabled?: boolean;
    disabledTooltip?: string;
    /** Position in caller's natural (unfiltered) order — required when `onReorder` is set. */
    underlyingIndex?: number;
  }
</script>

<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import {
    BroadcastIcon as Broadcast,
    PlayIcon as Play,
    PauseIcon as Pause,
    PushPinIcon as Pin,
    TrashIcon as Trash2,
    WarningCircleIcon as AlertCircle,
    WarningIcon as AlertTriangle,
    CheckCircleIcon as CheckCircle,
    ArrowSquareOutIcon as ExternalLink,
  } from "phosphor-svelte";
  import { tick, type Snippet } from "svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import {
    focusRowWhenRendered,
    isFromInnerControl,
    menuPointForElement,
    moveTarget,
    rowKeyIntent,
    revealSpan,
    extendedSelection,
    toggledSelection,
  } from "../../utils/rowKeyboard";
  import { i18n } from "../../stores/i18n.svelte";
  import { playerStore } from "../../stores/player.svelte";
  import { prefs } from "../../stores/prefs.svelte";
  import { radioStore } from "../../stores/radio.svelte";
  import { resolveArtUrl } from "../../types";
  import { isArtTooLowResolution } from "../../utils/covers";
  import { columnResize, RATING_COLUMN_WIDTH } from "../../utils/columnResize";
  import { formatDateAdded } from "../../utils/date";
  import { startPointerDrag, type PointerDragHandle } from "../../utils/pointerDrag";
  import {
    computePopularityTiers,
    isStationOffline,
    radioColumnGroups,
    radioColumnsFor,
    type PopularityTier,
    type RadioColumnKey,
    type RadioTableColumnDef,
  } from "../../utils/radioColumns";
  import { radioCountryName, radioLanguageList } from "../../utils/radioNames";
  import { rowTops, visibleRows } from "../../utils/rowWindow";
  import EmptyState from "../EmptyState.svelte";
  import NowPlayingBars from "../NowPlayingBars.svelte";
  import SongRating from "../SongRating.svelte";
  import SortableHeader from "../SortableHeader.svelte";
  import ColumnSelector from "../ColumnSelector.svelte";
  import RadioStationContextMenu from "./RadioStationContextMenu.svelte";

  interface Props {
    rows: RadioTableRow[];
    mode?: "discover" | "playlist";
    leadingColumnWidth?: string;
    sortField?: string;
    sortAsc?: boolean;
    onToggleSort?: (field: string) => void;
    /** When provided, only column sortFields in this set are clickable sort headers. */
    sortableColumns?: Set<string>;
    selectedKeys?: Set<string>;
    rangeSelectionOrder?: RadioTableRow[];
    loading?: boolean;
    emptyState?: Snippet;
    onRowDoubleClick: (row: RadioTableRow) => void;
    onRowContextMenu?: (event: MouseEvent, row: RadioTableRow) => void;
    onToggleSave?: (station: RadioDirectoryStation) => void;
    onTagClick?: (tag: string) => void;
    onRate?: (song: Song, rating: number) => void;
    onSetLoved?: (song: Song, loved: number) => void;
    onRemoveFromPlaylist?: (row: RadioTableRow) => void;
    onReorder?: (fromIndex: number, toIndex: number, selectedKeys: string[]) => void;
    positionSortField?: string;
    isRowPlaying?: (row: RadioTableRow) => boolean;
    interactiveWhenDisabled?: boolean;
  }

  let {
    rows,
    mode = "discover",
    leadingColumnWidth = "48px",
    sortField = "",
    sortAsc = true,
    onToggleSort,
    sortableColumns,
    selectedKeys = $bindable(new Set()),
    rangeSelectionOrder,
    loading = false,
    emptyState,
    onRowDoubleClick,
    onRowContextMenu,
    onToggleSave,
    onTagClick,
    onRate,
    onSetLoved,
    onRemoveFromPlaylist,
    onReorder,
    positionSortField,
    isRowPlaying,
    interactiveWhenDisabled = false,
  }: Props = $props();

  let columnSelector = $state<ReturnType<typeof ColumnSelector<RadioColumnKey>> | undefined>(
    undefined,
  );
  let defaultContextMenu = $state<{
    x: number;
    y: number;
    station: RadioDirectoryStation;
  } | null>(null);
  let lastSelectedKey = $state<string | null>(null);
  let failedFavicons = $state<Set<string>>(new Set());

  function rowIsPlaying(row: RadioTableRow): boolean {
    if (isRowPlaying) return isRowPlaying(row);
    return radioStore.isPlayingStation(row.station.stationuuid);
  }

  function rowDisabled(row: RadioTableRow): boolean {
    return !!row.disabled || (!row.station.playable && mode === "discover");
  }

  function rowOffline(row: RadioTableRow): boolean {
    return !rowDisabled(row) && isStationOffline(row.station);
  }

  function rowStatusTooltip(row: RadioTableRow): string | undefined {
    if (rowDisabled(row)) return row.disabledTooltip;
    if (rowOffline(row)) return i18n.t("radio.stationOfflineRetryTooltip");
    return undefined;
  }

  // --- Windowing (same geometry as SongTable) ---
  const ROW_HEIGHT_PX = 49;
  const OVERSCAN_ROWS = 10;

  let bodyContainer = $state<HTMLElement | undefined>(undefined);
  let tops = $derived(rowTops(rows.map(() => ROW_HEIGHT_PX)));
  let viewTop = $state(0);
  let viewBottom = $state(0);
  let visible = $derived(visibleRows(tops, viewTop, viewBottom, OVERSCAN_ROWS));
  let windowStart = $derived(visible.start);
  let windowEnd = $derived(visible.end);
  let windowRows = $derived(rows.slice(windowStart, windowEnd));

  function scrollParent(el: HTMLElement): HTMLElement {
    for (let p = el.parentElement; p; p = p.parentElement) {
      if (/(auto|scroll|overlay)/.test(getComputedStyle(p).overflowY)) return p;
    }
    return document.documentElement;
  }

  function bodyOffset(scroller: HTMLElement, body: HTMLElement): number {
    return (
      body.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop
    );
  }

  $effect(() => {
    const body = bodyContainer;
    if (!body) return;
    const measure = () => {
      const scroller = scrollParent(body);
      const top = scroller.scrollTop - bodyOffset(scroller, body);
      viewTop = top;
      viewBottom = top + (scroller.clientHeight || window.innerHeight);
    };
    const onScroll = (e: Event) => {
      if (e.target instanceof Node && e.target.contains(body)) measure();
    };
    measure();
    document.addEventListener("scroll", onScroll, { capture: true, passive: true });
    window.addEventListener("resize", measure);
    const observer = new ResizeObserver(measure);
    observer.observe(body);
    return () => {
      document.removeEventListener("scroll", onScroll, { capture: true });
      window.removeEventListener("resize", measure);
      observer.disconnect();
    };
  });

  export function scrollToKey(key: string) {
    const index = rows.findIndex((r) => r.key === key);
    if (index === -1 || !bodyContainer) return;
    const scroller = scrollParent(bodyContainer);
    const rowTop = bodyOffset(scroller, bodyContainer) + tops[index + 1] - ROW_HEIGHT_PX;
    scroller.scrollTop = rowTop - (scroller.clientHeight - ROW_HEIGHT_PX) / 2;
  }

  export function openColumnSelector(x: number, y: number) {
    columnSelector?.openAt(x, y);
  }

  // --- Selection ---
  let orderForRange = $derived(rangeSelectionOrder ?? rows);

  function handleRowClick(e: MouseEvent, row: RadioTableRow) {
    const order = orderForRange;
    if (e.shiftKey && lastSelectedKey !== null) {
      const idx1 = order.findIndex((r) => r.key === lastSelectedKey);
      const idx2 = order.findIndex((r) => r.key === row.key);
      if (idx1 !== -1 && idx2 !== -1) {
        const start = Math.min(idx1, idx2);
        const end = Math.max(idx1, idx2);
        const newSet = new Set(e.ctrlKey || e.metaKey ? selectedKeys : []);
        for (let i = start; i <= end; i++) newSet.add(order[i].key);
        selectedKeys = newSet;
      }
    } else if (e.ctrlKey || e.metaKey) {
      const newSet = new Set(selectedKeys);
      if (newSet.has(row.key)) newSet.delete(row.key);
      else newSet.add(row.key);
      selectedKeys = newSet;
      lastSelectedKey = row.key;
    } else if (selectedKeys.size === 1 && selectedKeys.has(row.key)) {
      selectedKeys = new Set();
      lastSelectedKey = null;
    } else {
      selectedKeys = new Set([row.key]);
      lastSelectedKey = row.key;
    }
  }

  function handleRowContextMenu(e: MouseEvent, row: RadioTableRow) {
    e.preventDefault();
    e.stopPropagation();
    if (!selectedKeys.has(row.key)) {
      selectedKeys = new Set([row.key]);
      lastSelectedKey = row.key;
    }
    if (onRowContextMenu) {
      onRowContextMenu(e, row);
    } else {
      defaultContextMenu = { x: e.clientX, y: e.clientY, station: row.station };
    }
  }

  // --- Keyboard model (utils/rowKeyboard.ts, same as SongTable) ---
  // One ARIA grid with one tab stop: the row at `focusKey` (or the first drawn row when that one
  // is scrolled out of the window) is tabbable and Arrow keys move among rows.
  let focusKey = $state<string | null>(null);
  let headerEl = $state<HTMLDivElement | undefined>(undefined);
  let tabbableKey = $derived(
    windowRows.some((r) => r.key === focusKey) ? focusKey : (windowRows[0]?.key ?? null),
  );

  function rowEl(key: string): HTMLElement | null {
    return (
      bodyContainer?.querySelector<HTMLElement>(
        `[data-radio-row][data-key="${CSS.escape(key)}"]`,
      ) ?? null
    );
  }

  /** Scrolls row `index` into view (drawing it if it is outside the window) and focuses it. */
  async function focusRowAt(index: number) {
    const row = rows[index];
    if (!row || !bodyContainer) return;
    focusKey = row.key;
    const scroller = scrollParent(bodyContainer);
    revealSpan(
      scroller,
      bodyOffset(scroller, bodyContainer),
      tops[index],
      tops[index + 1],
      headerEl,
    );
    await tick();
    await focusRowWhenRendered(() => rowEl(row.key));
  }

  function canSelect(row: RadioTableRow): boolean {
    return !rowDisabled(row) || interactiveWhenDisabled;
  }

  function handleRowKeyDown(e: KeyboardEvent, row: RadioTableRow, index: number) {
    if (isFromInnerControl(e)) return;
    const intent = rowKeyIntent(e);
    if (!intent) return;
    switch (intent.type) {
      case "move": {
        e.preventDefault();
        const page = Math.floor((viewBottom - viewTop) / ROW_HEIGHT_PX);
        void focusRowAt(moveTarget(index, intent.to, rows.length, page));
        break;
      }
      case "extend": {
        e.preventDefault();
        const to = moveTarget(index, intent.to, rows.length, 1);
        const extended = extendedSelection(
          rows.map((r) => r.key),
          lastSelectedKey ?? row.key,
          to,
        );
        if (!extended) break;
        lastSelectedKey ??= row.key;
        selectedKeys = extended;
        void focusRowAt(to);
        break;
      }
      case "activate":
        e.preventDefault();
        if (!rowDisabled(row)) onRowDoubleClick(row);
        break;
      case "toggle": {
        e.preventDefault();
        if (!canSelect(row)) break;
        selectedKeys = toggledSelection(selectedKeys, row.key);
        lastSelectedKey = row.key;
        break;
      }
      case "menu": {
        e.preventDefault();
        if (!canSelect(row)) break;
        const { x, y } = menuPointForElement(e.currentTarget as HTMLElement);
        handleRowContextMenu(new MouseEvent("contextmenu", { clientX: x, clientY: y }), row);
        break;
      }
      case "reorder": {
        const target = rows[index + intent.direction];
        if (!onReorder || rowDisabled(row) || !target) break;
        if (row.underlyingIndex === undefined || target.underlyingIndex === undefined) break;
        e.preventDefault();
        const keys = selectedKeys.has(row.key) ? [...selectedKeys] : [row.key];
        onReorder(row.underlyingIndex, target.underlyingIndex, keys);
        focusKey = row.key;
        void tick().then(() => focusRowWhenRendered(() => rowEl(row.key)));
        break;
      }
    }
  }

  function handleHeaderContextMenu(e: MouseEvent) {
    e.preventDefault();
    columnSelector?.openAt(e.clientX, e.clientY);
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      const target = e.target as HTMLElement;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      e.preventDefault();
      selectedKeys = new Set(rows.map((r) => r.key));
    } else if (e.key === "Escape" && selectedKeys.size > 0) {
      selectedKeys = new Set();
    }
  }

  function handleWindowMouseDown(e: MouseEvent) {
    if (selectedKeys.size === 0) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (
      target.closest(
        "[data-radio-row], [data-floating-toolbar], [data-context-menu], [role='menu'], [role='dialog'], .column-selector-menu",
      )
    ) {
      return;
    }
    selectedKeys = new Set();
    lastSelectedKey = null;
  }

  // --- Pointer drag reorder (playlist mode) ---
  let draggedIndex = $state<number | null>(null);
  let dragOverIndex = $state<number | null>(null);
  let rowDrag: PointerDragHandle | null = null;

  function resetRowDrag() {
    draggedIndex = null;
    dragOverIndex = null;
    rowDrag = null;
  }

  function handleRowPointerDown(e: PointerEvent, row: RadioTableRow) {
    if (!onReorder || row.underlyingIndex === undefined) return;
    const fromIndex = row.underlyingIndex;
    const rowKey = row.key;
    rowDrag = startPointerDrag(e, {
      captureOn: "arm",
      onMove: (pos) => {
        const el = document
          .elementFromPoint(pos.x, pos.y)
          ?.closest("[data-radio-row]") as HTMLElement | null;
        const idx = el?.dataset.index;
        dragOverIndex = idx !== undefined ? Number(idx) : null;
      },
      onDrop: () => {
        if (draggedIndex !== null && dragOverIndex !== null && draggedIndex !== dragOverIndex) {
          const keys = selectedKeys.has(rowKey) ? [...selectedKeys] : [rowKey];
          onReorder(draggedIndex, dragOverIndex, keys);
        }
        resetRowDrag();
      },
      onTap: resetRowDrag,
      onCancel: resetRowDrag,
    });
    if (rowDrag) draggedIndex = fromIndex;
  }

  $effect(() => () => rowDrag?.cancel());

  async function handleSetLoved(song: Song, loved: number) {
    if (onSetLoved) {
      onSetLoved(song, loved);
      return;
    }
    try {
      song.loved = await invoke<number>("set_song_loved", { songId: song.id, loved });
    } catch (e) {
      console.error("Failed to set song loved:", e);
    }
  }

  function toggleSave(station: RadioDirectoryStation) {
    if (onToggleSave) {
      onToggleSave(station);
    } else {
      void radioStore.toggleSaveStation(station);
    }
  }

  // --- Visible columns & grid template ---
  let offeredColumns = $derived(radioColumnsFor(mode));
  let activeColumns = $derived(offeredColumns.filter((col) => radioStore.visibleColumns[col.key]));

  let gridColsStyle = $derived.by(() => {
    const cw = radioStore.columnWidths;
    const cols: string[] = [leadingColumnWidth];
    for (const col of activeColumns) {
      const saved = cw[col.key];
      let defWidth = col.defaultWidth;
      if (col.key === "rating") {
        defWidth = RATING_COLUMN_WIDTH[prefs.ratingStyle];
      }
      cols.push(saved !== undefined ? `${saved}px` : defWidth);
    }
    return `grid-template-columns: ${cols.join(" ")}`;
  });

  function bindResize(key: RadioColumnKey) {
    return {
      column: key,
      onResize: radioStore.setColumnWidth.bind(radioStore),
      onReset: radioStore.resetColumnWidth.bind(radioStore),
    };
  }

  function isColumnSortable(col: RadioTableColumnDef): boolean {
    if (!onToggleSort || !col.sortField) return false;
    if (!sortableColumns) return true;
    return sortableColumns.has(col.sortField);
  }

  function parseTags(tags: string): string[] {
    if (!tags) return [];
    return tags
      .split(/[,;]/)
      .map((t) => t.trim())
      .filter(Boolean)
      .slice(0, 3);
  }

  function formatCount(n: number): string {
    if (!n || n <= 0) return "0";
    return n.toLocaleString();
  }

  const POPULARITY_LABELS: Record<PopularityTier, { key: string; className: string }> = {
    veryHigh: { key: "radio.popularityVeryHigh", className: "text-brand-accent-text font-medium" },
    high: { key: "radio.popularityHigh", className: "text-brand-text-primary" },
    average: { key: "radio.popularityAverage", className: "text-brand-text-primary" },
    low: { key: "radio.popularityLow", className: "text-brand-text-secondary" },
    veryLow: { key: "radio.popularityVeryLow", className: "text-brand-text-secondary" },
  };

  let popularityTierByKey = $derived(computePopularityTiers(rows));

  function formatHomepageLabel(url: string): string {
    try {
      return new URL(url).hostname.replace(/^www\./, "");
    } catch {
      return url;
    }
  }
</script>

{#snippet headerCell(col: RadioTableColumnDef)}
  {const alignClass = $derived(
    col.align === "right"
      ? "justify-end text-end pe-3"
      : col.align === "center"
        ? "justify-center text-center px-1"
        : "text-start pe-3",
  )}
  <div {@attach columnResize(() => bindResize(col.key))} class="relative overflow-hidden">
    {#if isColumnSortable(col)}
      <SortableHeader
        active={sortField === col.sortField}
        {sortAsc}
        onclick={() => col.sortField && onToggleSort?.(col.sortField)}
        class="hover:text-brand-text-primary transition-colors flex items-center gap-1 min-w-0 w-full {alignClass}"
      >
        {#snippet label(arrow)}
          <span class="truncate max-w-[calc(100%-0.5rem)]">{i18n.t(col.label)} {arrow}</span>
        {/snippet}
      </SortableHeader>
    {:else}
      <div class="flex items-center gap-1 min-w-0 w-full {alignClass}">
        <span class="truncate">{i18n.t(col.label)}</span>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet bodyCell(col: RadioTableColumnDef, row: RadioTableRow)}
  {const station = $derived(row.station)}
  {const song = $derived(row.song)}
  {#if col.key === "name"}
    {const artUrl = $derived(resolveArtUrl(station.favicon))}
    {const artFailed = $derived(failedFavicons.has(station.stationuuid))}
    {const offline = $derived(rowOffline(row))}
    {const disabled = $derived(rowDisabled(row))}
    {const statusTooltip = $derived(rowStatusTooltip(row))}
    <div class="flex items-center gap-3 min-w-0 pe-3">
      <div
        class="w-8 h-8 rounded overflow-hidden flex items-center justify-center shrink-0 bg-brand-accent/15 text-brand-accent-text"
      >
        {#if artUrl && !artFailed}
          <img
            src={artUrl}
            alt=""
            loading="lazy"
            onload={(e) => {
              if (isArtTooLowResolution(e.currentTarget as HTMLImageElement)) {
                failedFavicons = new Set([...failedFavicons, station.stationuuid]);
              }
            }}
            onerror={() => {
              failedFavicons = new Set([...failedFavicons, station.stationuuid]);
            }}
            class="w-full h-full object-contain"
          />
        {:else}
          <GeneratedCover seed={station.stationuuid} radio />
        {/if}
      </div>
      <div class="flex items-center gap-1.5 min-w-0">
        {#if offline || (disabled && station.playable)}
          <span title={statusTooltip} role="img" aria-label={statusTooltip}>
            <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-brand-text-primary" />
          </span>
        {/if}
        <span
          class="font-medium text-brand-text-primary truncate {offline ||
          (disabled && station.playable)
            ? 'line-through'
            : ''}"
        >
          {station.name || i18n.t("radio.unnamedStation")}
        </span>
        {#if !station.playable}
          <span
            title={i18n.t("radio.unsupportedHint")}
            class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded chip-neutral label-small shrink-0"
          >
            <AlertCircle class="w-3.5 h-3.5" />
            {i18n.t("radio.unsupportedBadge")}
          </span>
        {:else if station.reducedQuality}
          <span
            title={i18n.t("radio.reducedQualityHint")}
            class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded chip-neutral label-small shrink-0"
          >
            {i18n.t("radio.reducedQualityBadge")}
          </span>
        {/if}
      </div>
    </div>
  {:else if col.key === "country"}
    <div class="truncate pe-3 text-brand-text-primary">
      {radioCountryName(station.countrycode, station.country, i18n.currentLocale) || "—"}
    </div>
  {:else if col.key === "language"}
    <div class="truncate pe-3 text-brand-text-primary">
      {radioLanguageList(station.language, i18n.currentLocale) || "—"}
    </div>
  {:else if col.key === "tags"}
    {const tagList = $derived(parseTags(station.tags))}
    <div class="flex items-center gap-1 overflow-hidden pe-3">
      {#if tagList.length === 0}
        <span class="text-brand-text-secondary">—</span>
      {:else}
        {#each tagList as tag}
          {#if onTagClick}
            <button
              type="button"
              onclick={(e) => {
                e.stopPropagation();
                onTagClick?.(tag);
              }}
              class="label-small px-1.5 py-0.5 rounded-md bg-brand-accent/10 text-brand-text-primary hover:text-brand-accent-text hover:bg-brand-accent/20 transition-colors truncate max-w-[8rem]"
            >
              {tag}
            </button>
          {:else}
            <span class="label-small px-1.5 py-0.5 rounded-md chip-neutral truncate max-w-[8rem]">
              {tag}
            </span>
          {/if}
        {/each}
      {/if}
    </div>
  {:else if col.key === "codec"}
    <div class="flex items-center gap-1 pe-2 min-w-0">
      {#if station.codec}
        <span class="code-caps px-1.5 py-0.5 rounded chip-neutral truncate">
          {station.codec}
        </span>
        {#if station.hls}
          <span class="label-small chip-caps px-1 rounded chip-neutral">HLS</span>
        {/if}
      {:else}
        <span class="text-brand-text-secondary">—</span>
      {/if}
    </div>
  {:else if col.key === "bitrate"}
    <div class="text-end pe-3 text-brand-text-primary tabular-nums">
      {station.bitrate > 0 ? `${station.bitrate} kbps` : "—"}
    </div>
  {:else if col.key === "clickcount"}
    {const tier = $derived(popularityTierByKey.get(row.key) ?? "veryLow")}
    {const meta = $derived(POPULARITY_LABELS[tier])}
    <div class="truncate pe-3 text-xs {meta.className}" title={formatCount(station.clickcount)}>
      {i18n.t(meta.key)}
    </div>
  {:else if col.key === "votes"}
    <div class="text-end pe-3 text-brand-text-primary tabular-nums">
      {formatCount(station.votes)}
    </div>
  {:else if col.key === "homepage"}
    <div class="truncate pe-3">
      {#if station.homepage}
        <a
          href={station.homepage}
          target="_blank"
          rel="noopener noreferrer"
          onclick={(e) => e.stopPropagation()}
          class="inline-flex items-center gap-1 text-xs text-brand-accent-text hover:underline truncate max-w-full"
        >
          <span class="truncate">{formatHomepageLabel(station.homepage)}</span>
          <ExternalLink class="w-3 h-3 shrink-0 opacity-70" />
        </a>
      {:else}
        <span class="text-brand-text-secondary">—</span>
      {/if}
    </div>
  {:else if col.key === "url"}
    <div
      class="truncate pe-3 font-mono text-xs text-brand-text-secondary"
      title={station.urlResolved}
    >
      {station.urlResolved || "—"}
    </div>
  {:else if col.key === "status"}
    <div class="flex items-center justify-center">
      {#if station.playable && station.lastcheckok}
        <span
          class="inline-flex items-center gap-1 text-xs text-brand-text-primary"
          title={i18n.t("radio.statusPlayable")}
        >
          <CheckCircle class="w-3.5 h-3.5 text-brand-accent-text" />
        </span>
      {:else}
        <span
          class="inline-flex items-center gap-1 text-xs text-brand-text-secondary"
          title={i18n.t("radio.unsupportedBadge")}
        >
          <AlertCircle class="w-3.5 h-3.5" />
        </span>
      {/if}
    </div>
  {:else if col.key === "rating"}
    <div class="flex items-center justify-center">
      {#if song && onRate}
        <SongRating
          revealOnInteract
          rating={song.rating}
          loved={song.loved}
          onRate={(r) => onRate(song, r)}
          onSetLoved={(l) => handleSetLoved(song, l)}
        />
      {:else}
        <span class="text-brand-text-secondary">—</span>
      {/if}
    </div>
  {:else if col.key === "playcount"}
    <div class="text-end pe-3 text-brand-text-primary tabular-nums">
      {song ? song.playcount : "—"}
    </div>
  {:else if col.key === "lastplayed"}
    <div class="text-end pe-3 text-xs text-brand-text-primary tabular-nums truncate">
      {song?.lastplayed ? formatDateAdded(song.lastplayed) : "—"}
    </div>
  {:else if col.key === "added"}
    <div class="text-end pe-3 text-xs text-brand-text-primary tabular-nums truncate">
      {song?.added ? formatDateAdded(song.added) : "—"}
    </div>
  {:else if col.key === "saved"}
    {const isSaved = $derived(radioStore.isSaved(station.stationuuid))}
    <div class="flex items-center justify-center">
      <IconActionButton
        variant="ghost"
        size="sm"
        data-testid="radio-table-pin-btn"
        onclick={(e) => {
          e.stopPropagation();
          toggleSave(station);
        }}
        pressed={isSaved}
        title={isSaved ? i18n.t("radio.unsaveStation") : i18n.t("radio.saveStation")}
      >
        {#snippet icon()}
          <Pin class="w-3.5 h-3.5" weight={isSaved ? "fill" : "regular"} />
        {/snippet}
      </IconActionButton>
    </div>
  {:else if col.key === "actions"}
    <div class="flex items-center justify-center gap-1">
      <IconActionButton
        variant="ghost"
        size="sm"
        disabled={rowDisabled(row)}
        onclick={(e) => {
          e.stopPropagation();
          if (!rowDisabled(row)) onRowDoubleClick(row);
        }}
        title={i18n.t("radio.playStationMenu")}
      >
        {#snippet icon()}<Play class="w-3.5 h-3.5 fill-current" />{/snippet}
      </IconActionButton>
      {#if onRemoveFromPlaylist}
        <IconActionButton
          variant="ghost"
          size="sm"
          onclick={(e) => {
            e.stopPropagation();
            onRemoveFromPlaylist(row);
          }}
          title={i18n.t("playlists.removeFromPlaylist")}
        >
          {#snippet icon()}<Trash2 class="w-3.5 h-3.5" />{/snippet}
        </IconActionButton>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet leadingCell(row: RadioTableRow, displayIndex: number)}
  {const playing = $derived(rowIsPlaying(row))}
  {const disabled = $derived(rowDisabled(row))}
  <div class="text-center flex justify-center relative w-9 h-6 items-center">
    {#if playing && playerStore.state === "playing"}
      <div
        class="flex items-center justify-center gap-0.5 h-3.5 w-3.5 absolute group-hover:opacity-0 transition-opacity"
      >
        <NowPlayingBars />
      </div>
    {:else}
      <span
        class="absolute text-xs font-medium text-brand-text-primary group-hover:opacity-0 transition-opacity tabular-nums"
      >
        {displayIndex + 1}
      </span>
    {/if}
    <IconActionButton
      variant="ghost"
      size="sm"
      onclick={(e) => {
        e.stopPropagation();
        if (!disabled) onRowDoubleClick(row);
      }}
      {disabled}
      title={rowStatusTooltip(row) ??
        (playing
          ? i18n.t("radio.playingLabel", { name: row.station.name })
          : i18n.t("radio.playStation", { name: row.station.name }))}
      class="absolute opacity-0 group-hover:opacity-100 text-brand-text-primary hover:text-brand-accent-text-hover disabled:!opacity-0"
    >
      {#snippet icon()}
        {#if playing && playerStore.state === "playing"}
          <Pause class="w-3.5 h-3.5 fill-current" />
        {:else}
          <Play class="w-3.5 h-3.5 fill-current" />
        {/if}
      {/snippet}
    </IconActionButton>
  </div>
{/snippet}

{#snippet row_(row: RadioTableRow, displayIndex: number)}
  {const disabled = $derived(rowDisabled(row))}
  {const offline = $derived(rowOffline(row))}
  {const playing = $derived(rowIsPlaying(row))}
  <div
    data-radio-row="true"
    data-station-uuid={row.station.stationuuid}
    data-index={row.underlyingIndex}
    data-key={row.key}
    role="row"
    aria-rowindex={displayIndex + 2}
    aria-selected={selectedKeys.has(row.key)}
    tabindex={row.key === tabbableKey ? 0 : -1}
    onfocusin={() => (focusKey = row.key)}
    onclick={(e) => (!disabled || interactiveWhenDisabled) && handleRowClick(e, row)}
    ondblclick={() => !disabled && onRowDoubleClick(row)}
    oncontextmenu={(e) => (!disabled || interactiveWhenDisabled) && handleRowContextMenu(e, row)}
    onkeydown={(e) => handleRowKeyDown(e, row, displayIndex)}
    onpointerdown={(e) => handleRowPointerDown(e, row)}
    style={gridColsStyle}
    style:height="{ROW_HEIGHT_PX}px"
    title={rowStatusTooltip(row)}
    class="grid items-center border-b border-brand-border/40 hover:bg-brand-sidebar/40 group transition-colors py-2.5 px-4 text-sm
      {disabled ? 'opacity-50 cursor-not-allowed' : offline ? 'opacity-50' : ''}
      {!disabled && onReorder ? 'cursor-grab active:cursor-grabbing select-none' : ''}
      {selectedKeys.has(row.key)
      ? 'bg-brand-accent/20 border-s-2 border-brand-accent text-brand-accent-text-hover'
      : playing
        ? 'bg-brand-accent/10'
        : ''}
      {draggedIndex !== null && dragOverIndex === row.underlyingIndex ? 'bg-brand-accent/30!' : ''}"
  >
    <div role="gridcell" class="contents">{@render leadingCell(row, displayIndex)}</div>
    {#each activeColumns as col (col.key)}
      <div role="gridcell" class="contents">{@render bodyCell(col, row)}</div>
    {/each}
  </div>
{/snippet}

<ColumnSelector
  bind:this={columnSelector}
  columns={offeredColumns}
  groups={radioColumnGroups(offeredColumns)}
  visible={radioStore.visibleColumns}
  onToggle={(key) => radioStore.toggleColumn(key)}
/>

<!-- `contents`: the grid is a semantic wrapper only, so the sticky header and the body lay out
     exactly as before. -->
<div role="grid" class="contents" aria-multiselectable="true" aria-rowcount={rows.length + 1}>
  <div
    bind:this={headerEl}
    data-testid="radio-table-header"
    class="label-heading sticky top-0 z-10 flex flex-col rounded-t-lg bg-brand-sidebar border-b border-brand-border text-brand-text-secondary select-none"
  >
    <div
      role="row"
      tabindex="-1"
      oncontextmenu={handleHeaderContextMenu}
      class="grid items-center py-3 px-4"
      style={gridColsStyle}
    >
      {#if mode === "playlist" && positionSortField && onToggleSort}
        <div role="columnheader" class="contents">
          <SortableHeader
            active={sortField === positionSortField}
            {sortAsc}
            onclick={() => onToggleSort(positionSortField)}
            class="text-center hover:text-brand-text-primary transition-colors flex items-center justify-center gap-1 min-w-0"
          >
            {#snippet label(arrow)}
              <span class="truncate max-w-[calc(100%-1rem)]">
                {i18n.t("playlists.tableHeaderTrack")}
                {arrow}
              </span>
            {/snippet}
          </SortableHeader>
        </div>
      {:else}
        <div role="columnheader" class="text-center w-9">#</div>
      {/if}
      {#each activeColumns as col (col.key)}
        <div role="columnheader" class="contents">{@render headerCell(col)}</div>
      {/each}
    </div>
  </div>

  <div bind:this={bodyContainer} class="rounded-b-lg overflow-hidden">
    {#if loading}
      <div class="flex items-center justify-center py-16">
        <div class="text-brand-text-primary text-sm">{i18n.t("radio.loadingStations")}</div>
      </div>
    {:else if rows.length === 0}
      <div class="py-16 text-center select-none">
        {#if emptyState}
          {@render emptyState()}
        {:else}
          <EmptyState icon={Broadcast} title={i18n.t("radio.noStationsMatch")} />
        {/if}
      </div>
    {:else}
      <div class="relative" style:height="{tops[rows.length]}px">
        <div class="absolute inset-x-0" style:top="{tops[windowStart]}px">
          {#each windowRows as row, i (row.key)}
            {@render row_(row, windowStart + i)}
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>

{#if defaultContextMenu}
  <RadioStationContextMenu
    x={defaultContextMenu.x}
    y={defaultContextMenu.y}
    station={defaultContextMenu.station}
    onClose={() => {
      defaultContextMenu = null;
    }}
  />
{/if}

<svelte:window onkeydown={handleKeydown} onmousedown={handleWindowMouseDown} />
