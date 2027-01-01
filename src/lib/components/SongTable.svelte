<script lang="ts" module>
  import { songCoverSeed } from "../utils/covers";
  import { songDisplayTitle } from "../utils/songTitle";
  import { displayPath } from "../stores/displayPath.svelte";
  import type { Song } from "../types";

  let songTableInstanceCount = 0;

  /** One renderable row. `song` is optional because a playlist item can point at an unavailable/missing song. */
  export interface SongTableRow {
    /** Stable identity for selection/keying — `String(song.id)` for song-keyed views, `item.uuid` for playlist views. */
    key: string;
    song: Song | undefined;
    disabled?: boolean;
    disabledTooltip?: string;
    /** "dim" (default) just lowers row opacity; "strikethrough" also strikes the title text. A warning icon shows in the title cell whenever the row is disabled, regardless of variant. */
    disabledVariant?: "dim" | "strikethrough";
    isDuplicate?: boolean;
    /** Position of this row in the caller's underlying (unfiltered) order — required when `onReorder` is provided. */
    underlyingIndex?: number;
    /** Label for a divider drawn above this row (e.g. where Auto Continue's songs start in the Queue). */
    dividerBefore?: string;
    /** "heading" (default) is an accent section heading; "break" is a dashed page break that marks a limit without suggesting the rows below differ. */
    dividerVariant?: "heading" | "break";
  }
</script>

<script lang="ts">
  import { rateSong } from "../utils/stats";
  import { invoke } from "@tauri-apps/api/core";
  import { collectionStore } from "../stores/collection.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { inspectorStore } from "../stores/inspector.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { provenanceStore } from "../stores/provenance.svelte";
  import { isSuspectVerdict, provenanceVerdictLabel } from "../utils/provenanceCopy";
  import { i18n } from "../stores/i18n.svelte";
  import { songDrag, songsPayload } from "../stores/songDrag.svelte";
  import { isLiveSong, isLosslessFileType } from "../types";
  import {
    formatBpm,
    formatFileSize,
    formatSampleRate,
    formatBitDepth,
    formatChannels,
    formatDuration,
  } from "../utils/formatters";
  import { formatDateAdded } from "../utils/date";
  import { formatLabel, formatTrackNumber } from "../utils/artist";
  import { parseMultiValue } from "../utils/multiValue";
  import { SONG_COLUMN_GROUPS, SONG_TABLE_COLUMNS } from "../utils/songColumns";
  import { columnResize, RATING_COLUMN_WIDTH } from "../utils/columnResize";
  import { rowTops, visibleRows } from "../utils/rowWindow";
  import type { VisibleColumns } from "../stores/collection.svelte";
  import SortableHeader from "./SortableHeader.svelte";
  import SongRating from "./SongRating.svelte";
  import GenreChips from "./GenreChips.svelte";
  import ArtistTagChips from "./ArtistTagChips.svelte";
  import LinkButton from "./LinkButton.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import CoverArt from "./CoverArt.svelte";
  import NowPlayingBars from "./NowPlayingBars.svelte";
  import EmptyState from "./EmptyState.svelte";
  import LibraryBadge from "./LibraryBadge.svelte";
  import ColumnSelector from "./ColumnSelector.svelte";
  import {
    PlayIcon as Play,
    PencilSimpleIcon as Edit3,
    TrashIcon as Trash2,
    WarningIcon as AlertTriangle,
    EyeSlashIcon as EyeSlash,
    MusicNotesIcon as Music,
    ClockIcon as Clock,
    DiscIcon as DiscAlbum,
    ShieldCheckIcon as ShieldCheck,
  } from "phosphor-svelte";
  import Plus from "./PlusIcon.svelte";
  import { tick, type Snippet } from "svelte";
  import {
    focusRowWhenRendered,
    isFromInnerControl,
    menuPointForElement,
    moveTarget,
    rowKeyIntent,
    revealSpan,
    extendedSelection,
    toggledSelection,
  } from "../utils/rowKeyboard";

  import { startPointerDrag, type PointerDragHandle } from "../utils/pointerDrag";

  const DEFAULT_COL_WIDTHS: Partial<Record<keyof VisibleColumns, string>> = {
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

  /** The title column holds the cover, so it never gets narrower than the cover and a few
   * letters, whether its width is the usual share or one the user dragged. */
  const TITLE_MIN_WIDTH_PX = 120;

  interface Props {
    rows: SongTableRow[];
    /** "track" shows a disc-aware track number (album/artist/collection/auto-playlist views); "position" shows 1-based position + a play button, optionally with a drag handle when `onReorder` is set (playlist views). */
    mode: "track" | "position";
    discCount?: number;
    leadingColumnWidth: string;
    /** Column widths that differ from the usual ones. */
    colDefaults?: Partial<Record<keyof VisibleColumns, string>>;
    /** `keyof Song`, or "track"/"position" for the leading column's natural order. */
    sortField: string;
    sortAsc: boolean;
    onToggleSort: (field: string) => void;
    selectedKeys?: Set<string>;
    /**
     * Row order to use for shift-click range selection. Defaults to `rows`.
     * Pass the caller's natural (pre-sort) order to match the existing quirk
     * where range-select operates on natural order even when the table is
     * currently displayed sorted by a column.
     */
    rangeSelectionOrder?: SongTableRow[];
    loading?: boolean;
    emptyState?: Snippet;
    onRowDoubleClick: (row: SongTableRow) => void;
    onRowContextMenu: (event: MouseEvent, row: SongTableRow) => void;
    /** Defaults to saving the rating and showing it on the row. */
    onRate?: (song: Song, rating: number) => void;
    onSetLoved?: (song: Song, loved: number) => void;
    onAddToPlaylist?: (song: Song) => void;
    onRemoveFromPlaylist?: (row: SongTableRow) => void;
    /** Tooltip for the row remove action button; defaults to "Remove from playlist". */
    removeTitle?: string;
    onEditTags: (song: Song) => void;
    /** Adds a per-row "edit this song's album" quick action (AutoPlaylistDetailView only). */
    onEditAlbum?: (song: Song) => void;
    /** When set, pointer-based row reordering is enabled in the table's natural order. */
    onReorder?: (fromIndex: number, toIndex: number, selectedKeys: string[]) => void;
    /** When set in "position" mode, the leading column header becomes a sortable control for this field instead of a plain label. */
    positionSortField?: string;
    /** When true, disabled rows stay selectable/right-clickable (PlaylistView, so an unavailable track can still be selected and removed) — only play/double-click and drag stay blocked. */
    interactiveWhenDisabled?: boolean;
    /** When true, disabled rows show their artist/album as plain muted text instead of links, since there is nothing in the library to navigate to (PlaylistView). The artist cell falls back to `disabledTooltip` when the artist is unknown; the reason is always on the row's warning icon. */
    disabledPlaceholder?: boolean;
    /**
     * Overrides how a row is identified as "currently playing" — defaults to
     * matching `song.id` against `playerStore.currentSong`. PlaylistView
     * needs the more precise `playerStore.playlistItemUuid` match too, since
     * the same song can appear more than once in a playlist and only one
     * instance is actually playing.
     */
    isRowPlaying?: (row: SongTableRow) => boolean;
    /** The playlist (or Queue) these rows belong to. Rows can always be dragged onto the Queue or a
     * playlist; this one is left out as a target, since dropping its own songs back would only
     * duplicate them. */
    dragSourcePlaylistId?: number | null;
  }

  let {
    rows,
    mode,
    discCount = 1,
    leadingColumnWidth,
    colDefaults = {},
    sortField,
    sortAsc,
    onToggleSort,
    selectedKeys = $bindable(new Set()),
    rangeSelectionOrder,
    loading = false,
    emptyState,
    onRowDoubleClick,
    onRowContextMenu,
    onRate = rateSong,
    onSetLoved,
    onAddToPlaylist,
    onRemoveFromPlaylist,
    removeTitle,
    onEditTags,
    onEditAlbum,
    onReorder,
    positionSortField,
    interactiveWhenDisabled = false,
    disabledPlaceholder = false,
    isRowPlaying,
    dragSourcePlaylistId = null,
  }: Props = $props();

  function rowIsPlaying(row: SongTableRow): boolean {
    if (isRowPlaying) return isRowPlaying(row);
    return !!row.song && !!playerStore.currentSong && playerStore.currentSong.id === row.song.id;
  }

  // Report the sole selected song to the info sidebar. A multi-selection (or
  // an empty one) has no single subject, so it clears; the view's teardown
  // clears too, so a closed view never leaves a stale subject behind.
  const inspectorViewId = `song-table-${++songTableInstanceCount}`;
  $effect(() => {
    const only =
      selectedKeys.size === 1 ? rows.find((r) => r.key === [...selectedKeys][0])?.song : undefined;
    inspectorStore.setSelection(inspectorViewId, only ?? null);
  });
  $effect(() => () => inspectorStore.setSelection(inspectorViewId, null));

  let lastSelectedKey = $state<string | null>(null);
  let keyIndex = $derived.by(() => {
    // When rows provide an explicit underlyingIndex (e.g. CollectionView),
    // skip allocating an expensive Map on every update (#1811).
    if (rows.length > 0 && rows[0].underlyingIndex !== undefined) {
      return null;
    }
    const m = new Map<string, number>();
    rows.forEach((r, i) => m.set(r.key, i));
    return m;
  });

  let bodyContainer = $state<HTMLDivElement | undefined>(undefined);

  let columnSelector = $state<ReturnType<typeof ColumnSelector> | undefined>(undefined);

  function handleHeaderContextMenu(e: MouseEvent) {
    e.preventDefault();
    columnSelector?.openAt(e.clientX, e.clientY);
  }

  // --- Windowing (#1898) ---
  // Only the rows near the visible part of the nearest scrolling ancestor are
  // drawn, inside a sizer that keeps the full list's height, so opening a
  // view costs the same at 50 rows or 50,000. Every height is fixed by the
  // template (`style:height` below), which is what lets the layout be computed
  // without measuring the DOM.
  const ROW_HEIGHT_PX = 49;
  const DIVIDER_HEIGHT_PX = 32;
  const OVERSCAN_ROWS = 10;

  let tops = $derived(
    rowTops(rows.map((r) => ROW_HEIGHT_PX + (r.dividerBefore ? DIVIDER_HEIGHT_PX : 0))),
  );
  let viewTop = $state(0);
  let viewBottom = $state(0);
  let visible = $derived(visibleRows(tops, viewTop, viewBottom, OVERSCAN_ROWS));
  // Primitives, so scrolling within the drawn rows re-renders nothing.
  let windowStart = $derived(visible.start);
  let windowEnd = $derived(visible.end);
  let windowRows = $derived(rows.slice(windowStart, windowEnd));

  /**
   * The table never scrolls itself: its scroller is the nearest ancestor with a scrolling
   * `overflow-y`, which drives row virtualization and `scrollToKey`/`scrollToIndex`. The
   * column header is `sticky` to that same box, so a host must not put an `overflow-hidden`
   * element between the table and its scroller, or the header scrolls away (#2273). A host
   * that wants the headings always visible makes the table's own frame the scroller.
   */
  function scrollParent(el: HTMLElement): HTMLElement {
    for (let p = el.parentElement; p; p = p.parentElement) {
      if (/(auto|scroll|overlay)/.test(getComputedStyle(p).overflowY)) return p;
    }
    return document.documentElement;
  }

  /** The body's top edge in its scroller's content coordinates. */
  function bodyOffset(scroller: HTMLElement, body: HTMLElement): number {
    return (
      body.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop
    );
  }

  $effect(() => {
    const body = bodyContainer;
    if (!body) return;
    // The scroller is looked up on every measure, not once: when this effect
    // first runs the table may not be attached yet, and a scroller picked then
    // would be the wrong one for good.
    const measure = () => {
      const scroller = scrollParent(body);
      const top = scroller.scrollTop - bodyOffset(scroller, body);
      viewTop = top;
      // An unlaid-out scroller (jsdom, a hidden view) reports 0; size the
      // window to the screen rather than drawing nothing.
      viewBottom = top + (scroller.clientHeight || window.innerHeight);
    };
    // Element scroll events don't bubble, so catch them on the way down.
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

  /** Centres the row with `key` in its scroller, whether or not it is drawn yet. Does nothing if no row has that key. */
  export function scrollToKey(key: string) {
    const index = rows.findIndex((r) => r.key === key);
    if (index === -1 || !bodyContainer) return;
    const scroller = scrollParent(bodyContainer);
    const rowTop = bodyOffset(scroller, bodyContainer) + tops[index + 1] - ROW_HEIGHT_PX;
    scroller.scrollTop = rowTop - (scroller.clientHeight - ROW_HEIGHT_PX) / 2;
  }

  /**
   * Scrolls the table's scroller to bring row `index` to the top (#1973).
   */
  export function scrollToIndex(index: number, behavior: ScrollBehavior = "instant") {
    if (index < 0 || index >= rows.length || !bodyContainer) return;
    const scroller = scrollParent(bodyContainer);
    const targetTop = tops[index];
    scroller.scrollTo({ top: targetTop, behavior });
  }

  let orderForRange = $derived(rangeSelectionOrder ?? rows);

  function handleRowClick(e: MouseEvent, row: SongTableRow) {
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

  function handleRowContextMenu(e: MouseEvent, row: SongTableRow) {
    e.preventDefault();
    if (!selectedKeys.has(row.key)) {
      selectedKeys = new Set([row.key]);
      lastSelectedKey = row.key;
    }
    onRowContextMenu(e, row);
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      const target = e.target as HTMLElement;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      e.preventDefault();
      selectedKeys = new Set(rows.map((r) => r.key));
    } else if (e.key === "Escape") {
      selectedKeys = new Set();
    }
  }

  // --- Keyboard model (utils/rowKeyboard.ts) ---
  // The table is one ARIA grid with one tab stop: the row at `focusKey` (or the first drawn row
  // when that one is scrolled out of the window) is tabbable and Arrow keys move among rows.
  let focusKey = $state<string | null>(null);
  let headerEl = $state<HTMLDivElement | undefined>(undefined);
  let tabbableKey = $derived(
    windowRows.some((r) => r.key === focusKey) ? focusKey : (windowRows[0]?.key ?? null),
  );

  function rowEl(key: string): HTMLElement | null {
    return (
      bodyContainer?.querySelector<HTMLElement>(`[data-song-row][data-key="${CSS.escape(key)}"]`) ??
      null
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

  function canSelect(row: SongTableRow): boolean {
    return !!row.song && (!rowDisabled(row) || interactiveWhenDisabled);
  }

  function handleRowKeyDown(e: KeyboardEvent, row: SongTableRow, index: number) {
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
        if (row.song && !rowDisabled(row)) onRowDoubleClick(row);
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
        if (!onReorder || !row.song || rowDisabled(row) || !target) break;
        if (row.underlyingIndex === undefined || target.underlyingIndex === undefined) break;
        e.preventDefault();
        const keys =
          selectedKeys.size > 1 && selectedKeys.has(row.key) ? Array.from(selectedKeys) : [row.key];
        onReorder(row.underlyingIndex, target.underlyingIndex, keys);
        focusKey = row.key;
        void tick().then(() => focusRowWhenRendered(() => rowEl(row.key)));
        break;
      }
    }
  }

  function handleWindowMouseDown(e: MouseEvent) {
    if (selectedKeys.size === 0) return;
    const target = e.target as HTMLElement;
    if (!target) return;
    if (
      target.closest("[data-song-row]") ||
      target.closest("[role='menu']") ||
      target.closest("[data-floating-toolbar]") ||
      target.closest("button") ||
      target.closest("input")
    ) {
      return;
    }
    selectedKeys = new Set();
  }

  // --- Pointer-based row drag ---
  // Native HTML5 drag events are swallowed by Tauri's dragDropEnabled window
  // option (needed for OS file-drop import), so dragging uses pointer events.
  // One gesture serves both jobs: released over the Queue or a playlist in the
  // sidebar/player bar it adds the dragged songs there (songDrag); released
  // over a row of a reorderable table it reorders.
  let pressedRow: SongTableRow | null = null;
  let draggedIndex = $state<number | null>(null);
  let dragOverIndex = $state<number | null>(null);

  /** The rows a drag from `row` carries: the whole selection when `row` is part of it, in table
   * order, so songs dropped on the Queue or a playlist arrive in the order shown. (A reorder,
   * below, passes the same selection in selection order instead: that is what it always passed.) */
  function draggedRowsFor(row: SongTableRow): SongTableRow[] {
    return selectedKeys.size > 1 && selectedKeys.has(row.key)
      ? rows.filter((r) => selectedKeys.has(r.key))
      : [row];
  }

  function commitReorder(targetIndex: number) {
    if (!pressedRow || draggedIndex === null || targetIndex === draggedIndex) return;
    const keys =
      selectedKeys.size > 1 && selectedKeys.has(pressedRow.key)
        ? Array.from(selectedKeys)
        : [pressedRow.key];
    onReorder?.(draggedIndex, targetIndex, keys);
  }

  let rowDrag: PointerDragHandle | null = null;

  function resetDrag() {
    pressedRow = null;
    draggedIndex = null;
    dragOverIndex = null;
    rowDrag = null;
  }

  // The row's own click/dblclick handlers live on the element that takes pointer capture, so the
  // helper's default capture-on-press doesn't retarget them.
  function handleRowPointerDown(e: PointerEvent, row: SongTableRow) {
    if (!row.song || row.disabled) return;
    rowDrag = startPointerDrag(e, {
      onTap: resetDrag,
      onArm: (pos) => {
        const songs = draggedRowsFor(row).flatMap((r) => (r.song && !r.disabled ? [r.song] : []));
        songDrag.start(songsPayload(songs, dragSourcePlaylistId), pos);
        if (onReorder && row.underlyingIndex !== undefined) draggedIndex = row.underlyingIndex;
      },
      onMove: (pos) => {
        songDrag.move(pos);
        if (draggedIndex === null || songDrag.dropTarget) {
          dragOverIndex = null;
          return;
        }
        const el = document
          .elementFromPoint(pos.x, pos.y)
          ?.closest("[data-song-row]") as HTMLElement | null;
        const idx = el?.dataset.index;
        dragOverIndex = idx !== undefined ? Number(idx) : null;
      },
      onDrop: async (pos) => {
        const reorderTo = dragOverIndex;
        const droppedOnTarget = await songDrag.drop(pos);
        if (!droppedOnTarget && reorderTo !== null) commitReorder(reorderTo);
        resetDrag();
      },
      onCancel: (wasArmed) => {
        if (wasArmed) songDrag.end();
        resetDrag();
      },
    });
    // An ignored press (button, link, non-primary click) is not ours to track.
    if (rowDrag) pressedRow = row;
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

  // --- Grid column template ---
  let gridColsStyle = $derived.by(() => {
    const vc = collectionStore.visibleColumns;
    const cw = collectionStore.columnWidths;
    const cols: string[] = [leadingColumnWidth];
    for (const { key } of SONG_TABLE_COLUMNS) {
      if (mode === "position" && key === "track") continue;
      if (!vc[key]) continue;
      const saved = cw[key];
      let defWidth = colDefaults[key] ?? DEFAULT_COL_WIDTHS[key] ?? "80px";
      if (key === "rating") {
        defWidth = RATING_COLUMN_WIDTH[prefs.ratingStyle];
      }
      if (key === "title") {
        cols.push(
          saved !== undefined
            ? `${Math.max(saved, TITLE_MIN_WIDTH_PX)}px`
            : `minmax(${TITLE_MIN_WIDTH_PX}px, ${defWidth})`,
        );
        continue;
      }
      cols.push(saved !== undefined ? `${saved}px` : defWidth);
    }
    return `grid-template-columns: ${cols.join(" ")}`;
  });

  // Column-header button layouts; HEADER_META picks one per column. Weight and size come from the
  // header row's `label-heading`, so the buttons only carry layout and hover.
  const HEADER_BTN_LEFT =
    "text-start hover:text-brand-text-primary transition-colors flex items-center gap-1 min-w-0 w-full";
  const HEADER_BTN_CENTER_TEXT =
    "text-center hover:text-brand-text-primary transition-colors flex items-center justify-center gap-1 min-w-0 w-full";
  const HEADER_BTN_CENTER_ICON =
    "flex items-center justify-center hover:text-brand-text-primary transition-colors min-w-0 w-full";

  interface HeaderMeta {
    i18nKey: string;
    className: string;
    truncateClass?: string;
  }
  const HEADER_META: Partial<Record<string, HeaderMeta>> = {
    track: {
      i18nKey: "collection.tableHeaderTrack",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-1rem)]",
    },
    title: {
      i18nKey: "collection.tableHeaderTitle",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-1rem)]",
    },
    artist: {
      i18nKey: "collection.tableHeaderArtist",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-1rem)]",
    },
    album: {
      i18nKey: "collection.tableHeaderAlbum",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-1rem)]",
    },
    composer: {
      i18nKey: "collection.tableHeaderComposer",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    album_artist: {
      i18nKey: "collection.tableHeaderAlbumArtist",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    artist_tag: {
      i18nKey: "collection.tableHeaderArtistTag",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    format: {
      i18nKey: "collection.tableHeaderFormat",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    year: {
      i18nKey: "collection.tableHeaderYear",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    originalyear: {
      i18nKey: "collection.tableHeaderOriginalYear",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    genre: {
      i18nKey: "collection.tableHeaderGenre",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    grouping: {
      i18nKey: "collection.tableHeaderGrouping",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    bpm: {
      i18nKey: "collection.tableHeaderBpm",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    initial_key: {
      i18nKey: "collection.tableHeaderInitialKey",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    musicbrainz_id: {
      i18nKey: "collection.tableHeaderMusicBrainzId",
      className: HEADER_BTN_CENTER_ICON,
    },
    bitrate: {
      i18nKey: "collection.tableHeaderBitrate",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    samplerate: {
      i18nKey: "collection.tableHeaderSampleRate",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    bitdepth: {
      i18nKey: "collection.tableHeaderBitDepth",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    channels: {
      i18nKey: "collection.tableHeaderChannels",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    filesize: {
      i18nKey: "collection.tableHeaderFileSize",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    rating: {
      i18nKey: "collection.tableHeaderRating",
      className: HEADER_BTN_CENTER_ICON,
    },
    playcount: {
      i18nKey: "collection.tableHeaderPlays",
      className: HEADER_BTN_CENTER_TEXT,
    },
    skipcount: {
      i18nKey: "collection.tableHeaderSkips",
      className: HEADER_BTN_CENTER_TEXT,
    },
    lastplayed: {
      i18nKey: "collection.tableHeaderLastPlayed",
      className: HEADER_BTN_CENTER_TEXT,
    },
    added: {
      i18nKey: "collection.tableHeaderAdded",
      className: HEADER_BTN_CENTER_TEXT,
    },
    duration: {
      i18nKey: "",
      className: HEADER_BTN_CENTER_ICON,
    },
    path: {
      i18nKey: "collection.tableHeaderPath",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
    library: {
      i18nKey: "collection.tableHeaderLibrary",
      className: HEADER_BTN_LEFT,
      truncateClass: "max-w-[calc(100%-0.5rem)]",
    },
  };

  function headerActiveField(col: (typeof SONG_TABLE_COLUMNS)[number]): string {
    return col.field ?? col.key;
  }

  function bindResize(key: keyof VisibleColumns) {
    return {
      column: key,
      minWidthPx: key === "title" ? TITLE_MIN_WIDTH_PX : undefined,
      onResize: collectionStore.setColumnWidth.bind(collectionStore),
      onReset: collectionStore.resetColumnWidth.bind(collectionStore),
    };
  }

  function rowDisabled(row: SongTableRow): boolean {
    return !!row.disabled;
  }

  // Body cells use primary text throughout — secondary was too low-contrast
  // to read comfortably.
  function musicalCell(
    value: string | null | undefined,
    detected: boolean | undefined,
  ): { text: string; title: string | undefined } {
    if (!value) return { text: "—", title: undefined };
    return {
      text: detected ? `~${value}` : value,
      title: i18n.t(detected ? "collection.detectedValueTooltip" : "collection.taggedValueTooltip"),
    };
  }

  function secondaryColor(_song: Song): string {
    return "text-brand-text-primary";
  }
</script>

{#snippet headerCell(col: (typeof SONG_TABLE_COLUMNS)[number])}
  {const meta = $derived(HEADER_META[col.key])}
  {#if col.key === "actions"}
    <div
      {@attach columnResize(() => bindResize(col.key))}
      class="relative overflow-hidden text-center"
    >
      {i18n.t("collection.tableHeaderActions")}
    </div>
  {:else if meta}
    <div {@attach columnResize(() => bindResize(col.key))} class="relative overflow-hidden">
      <SortableHeader
        active={sortField === headerActiveField(col)}
        {sortAsc}
        onclick={() => onToggleSort(headerActiveField(col))}
        class={meta.className}
      >
        {#snippet label(arrow)}
          {#if col.key === "duration"}
            <Clock class="w-3.5 h-3.5 shrink-0" /> {arrow}
          {:else}
            <span class="truncate {meta.truncateClass ?? ''}">{i18n.t(meta.i18nKey)} {arrow}</span>
          {/if}
        {/snippet}
      </SortableHeader>
    </div>
  {/if}
{/snippet}

{#snippet bodyCell(col: (typeof SONG_TABLE_COLUMNS)[number], song: Song, row: SongTableRow)}
  {#if col.key === "track"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {formatTrackNumber(
        song.track,
        song.disc,
        discCount,
        row.underlyingIndex ?? keyIndex?.get(row.key) ?? 0,
      )}
    </div>
  {:else if col.key === "title"}
    <div class="font-medium truncate pe-4 flex items-center gap-2 min-w-0">
      <!-- Live stations have no embedded/folder/album art to query by songId. -->
      <CoverArt
        songId={isLiveSong(song) ? undefined : song.id}
        seed={songCoverSeed(song)}
        artEmbedded={song.art_embedded}
        artAutomatic={song.art_automatic}
        artManual={song.art_manual}
        sizeClass="w-7 h-7 rounded shrink-0"
        contain={isLiveSong(song)}
      />
      {#if rowDisabled(row)}
        <span title={row.disabledTooltip} role="img" aria-label={row.disabledTooltip}>
          <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-brand-text-primary" />
        </span>
      {/if}
      {#if row.isDuplicate}
        <span
          class="px-1.5 py-0.5 text-[10px] font-bold rounded bg-brand-accent/20 text-brand-accent-text border border-brand-accent/30 shrink-0"
          title={i18n.t("playlists.duplicateTrackFlag")}
        >
          {i18n.t("playlists.duplicateTrackFlag")}
        </span>
      {/if}
      <span
        dir="auto"
        class="truncate text-brand-text-primary {row.disabledVariant === 'strikethrough' &&
        rowDisabled(row)
          ? 'line-through'
          : ''}"
        title={songDisplayTitle(song)}
      >
        {songDisplayTitle(song)}
      </span>
    </div>
  {:else if col.key === "artist"}
    <div class="{secondaryColor(song)} truncate pe-4 flex items-center min-w-0">
      {#if isLiveSong(song)}
        <span class="{secondaryColor(song)} truncate min-w-0">—</span>
      {:else if disabledPlaceholder && rowDisabled(row)}
        <span dir="auto" class="text-brand-text-secondary italic text-xs truncate min-w-0">
          {song.artist || row.disabledTooltip}
        </span>
      {:else if song.artist}
        {const albumArtist = $derived(song.album_artist?.trim())}
        {const artistTokens = $derived(parseMultiValue(song.artist))}
        <!-- When album_artist is set, display the track artist while linking to
             album_artist so collab/featured credits still resolve to a library artist page (#2756). -->
        {const artistLinks = $derived(
          albumArtist
            ? [{ display: artistTokens.join(", "), target: albumArtist }]
            : artistTokens.map((name) => ({ display: name, target: name })),
        )}
        {#each artistLinks as { display, target }, i (display)}
          {#if i > 0}<span class="{secondaryColor(song)}/50 shrink-0">,&nbsp;</span>{/if}
          <LinkButton
            onclick={(e) => {
              e.stopPropagation();
              navigationStore.viewArtist(target);
            }}
            dir="auto"
            class="{secondaryColor(song)} truncate min-w-0"
            title={i18n.t("collection.filterByArtist", { artist: target })}
          >
            {display}
          </LinkButton>
        {/each}
      {:else}
        <span class="{secondaryColor(song)} truncate min-w-0">
          {i18n.t("collection.unknownArtist")}
        </span>
      {/if}
    </div>
  {:else if col.key === "album"}
    <div class="{secondaryColor(song)} truncate pe-4 flex items-center min-w-0">
      {#if disabledPlaceholder && rowDisabled(row)}
        <span dir="auto" class="text-brand-text-secondary italic text-xs truncate min-w-0">
          {song.album ?? ""}
        </span>
      {:else if song.album}
        <LinkButton
          onclick={(e) => {
            e.stopPropagation();
            navigationStore.viewAlbum(song.album || "", song.id);
          }}
          dir="auto"
          class="{secondaryColor(song)} truncate min-w-0"
          title={i18n.t("collection.filterByAlbum", { album: song.album })}
        >
          {song.album}
        </LinkButton>
      {:else}
        <span class="{secondaryColor(song)} truncate min-w-0">—</span>
      {/if}
    </div>
  {:else if col.key === "composer"}
    <div
      dir="auto"
      class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium"
      title={song.composer}
    >
      {song.composer || "—"}
    </div>
  {:else if col.key === "album_artist"}
    <div
      dir="auto"
      class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium"
      title={song.album_artist}
    >
      {song.album_artist || "—"}
    </div>
  {:else if col.key === "artist_tag"}
    {const artistKey = $derived(song.album_artist || song.artist || "")}
    {const profile = $derived(collectionStore.getArtistProfile(artistKey))}
    {const tags = $derived(profile?.tags ?? [])}
    <div class="truncate pe-2 min-w-0" title={tags.join("; ")}>
      {#if tags.length > 0}
        <ArtistTagChips {tags} />
      {:else}
        <span class="{secondaryColor(song)} text-xs font-medium">—</span>
      {/if}
    </div>
  {:else if col.key === "format"}
    {const verdict = $derived(song.id ? provenanceStore.getVerdict(song.id) : undefined)}
    <div
      class="{secondaryColor(
        song,
      )} truncate pe-2 min-w-0 text-xs font-semibold code-caps flex items-center gap-1"
    >
      <span>{formatLabel(song.filetype)}</span>
      <!-- Verdict at a glance; the info sidebar's Format row carries the details (#2535). -->
      {#if isLosslessFileType(song.filetype) && verdict}
        {const label = $derived(provenanceVerdictLabel(verdict))}
        {const suspect = $derived(isSuspectVerdict(verdict))}
        <span
          role="img"
          aria-label={label}
          title={label}
          class="inline-flex shrink-0 {suspect
            ? 'text-brand-text-secondary'
            : 'text-brand-accent-text'}"
          data-testid="format-verdict"
        >
          {#if suspect}
            <AlertTriangle class="w-3.5 h-3.5" />
          {:else}
            <ShieldCheck class="w-3.5 h-3.5" />
          {/if}
        </span>
      {/if}
    </div>
  {:else if col.key === "year"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {song.year || "—"}
    </div>
  {:else if col.key === "originalyear"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {song.originalyear || "—"}
    </div>
  {:else if col.key === "genre"}
    <div class="truncate pe-2 min-w-0" title={song.genre}>
      {#if song.genre}
        <GenreChips genre={song.genre} />
      {:else}
        <span class="{secondaryColor(song)} text-xs font-medium">—</span>
      {/if}
    </div>
  {:else if col.key === "grouping"}
    <div
      dir="auto"
      class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium"
      title={song.grouping}
    >
      {song.grouping || "—"}
    </div>
  {:else if col.key === "bpm" || col.key === "initial_key"}
    {const cell = $derived(
      col.key === "bpm"
        ? musicalCell(formatBpm(song.bpm), song.bpm_detected)
        : musicalCell(song.initial_key, song.key_detected),
    )}
    <div
      class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium"
      title={cell.title}
    >
      <!-- Isolated LTR so the neutral "~" estimate mark stays in front in RTL locales. -->
      <bdi dir="ltr">{cell.text}</bdi>
    </div>
  {:else if col.key === "musicbrainz_id"}
    <div class="text-center {secondaryColor(song)} text-xs font-medium">
      {#if isLiveSong(song)}
        —
      {:else}
        {song.musicbrainz_track_id
          ? i18n.t("collection.booleanYes")
          : i18n.t("collection.booleanNo")}
      {/if}
    </div>
  {:else if col.key === "bitrate"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {song.bitrate ? `${song.bitrate}k` : "—"}
    </div>
  {:else if col.key === "samplerate"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {formatSampleRate(song.samplerate)}
    </div>
  {:else if col.key === "bitdepth"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {formatBitDepth(song.bitdepth)}
    </div>
  {:else if col.key === "channels"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {formatChannels(song.channels)}
    </div>
  {:else if col.key === "filesize"}
    <div class="{secondaryColor(song)} truncate pe-2 min-w-0 text-xs font-medium">
      {formatFileSize(song.filesize)}
    </div>
  {:else if col.key === "rating"}
    <div class="flex justify-center">
      <SongRating
        revealOnInteract
        rating={song.rating}
        loved={song.loved}
        onRate={(r) => onRate(song, r)}
        onSetLoved={(l) => handleSetLoved(song, l)}
      />
    </div>
  {:else if col.key === "playcount"}
    <div class="text-center {secondaryColor(song)} font-medium text-xs">
      {song.playcount ?? 0}
    </div>
  {:else if col.key === "skipcount"}
    <div class="text-center {secondaryColor(song)} font-medium text-xs">
      {song.skipcount ?? 0}
    </div>
  {:else if col.key === "lastplayed"}
    <div class="text-center {secondaryColor(song)} text-xs whitespace-nowrap">
      {formatDateAdded(song.lastplayed)}
    </div>
  {:else if col.key === "added"}
    <div class="text-center {secondaryColor(song)} text-xs whitespace-nowrap">
      {formatDateAdded(song.added)}
    </div>
  {:else if col.key === "duration"}
    <div class="text-center {secondaryColor(song)} text-xs font-medium">
      {isLiveSong(song)
        ? i18n.t("playerBar.liveBadge", undefined, "Live")
        : formatDuration(song.length_nanosec)}
    </div>
  {:else if col.key === "path"}
    <div
      class="{secondaryColor(song)} truncate pe-4 min-w-0 text-xs font-medium"
      title={displayPath(song.path)}
    >
      {displayPath(song.path) || "—"}
    </div>
  {:else if col.key === "library"}
    {const dir = $derived(collectionStore.getDirectoryForPath(song.path))}
    <div class="truncate pe-2 min-w-0 flex items-center">
      {#if dir}
        <LibraryBadge directory={dir} size="xs" />
      {:else if song.source === "opened_file"}
        <span class="{secondaryColor(song)} truncate text-xs font-medium italic">
          {i18n.t("collection.notInLibrary")}
        </span>
      {:else}
        <span class="{secondaryColor(song)} text-xs font-medium">—</span>
      {/if}
    </div>
  {:else if col.key === "actions"}
    <div class="flex items-center justify-center gap-1">
      {#if onAddToPlaylist}
        <IconActionButton
          variant="ghost"
          size="sm"
          onclick={() => onAddToPlaylist?.(song)}
          title={i18n.t("collection.addPlaylistTooltipDefault")}
        >
          {#snippet icon()}<Plus class="w-4 h-4" />{/snippet}
        </IconActionButton>
      {/if}
      <IconActionButton
        variant="ghost"
        size="sm"
        onclick={() => onEditTags(song)}
        title={i18n.t("collection.editTagsTooltip")}
      >
        {#snippet icon()}<Edit3 class="w-4 h-4" />{/snippet}
      </IconActionButton>
      {#if onEditAlbum}
        <IconActionButton
          variant="ghost"
          size="sm"
          onclick={() => onEditAlbum?.(song)}
          disabled={!song.album}
          title={i18n.t("songTags.editAlbumTooltip", {}, "Edit album")}
        >
          {#snippet icon()}<DiscAlbum class="w-4 h-4" />{/snippet}
        </IconActionButton>
      {/if}
      {#if onRemoveFromPlaylist}
        <IconActionButton
          variant="ghost"
          size="sm"
          onclick={() => onRemoveFromPlaylist?.(row)}
          title={removeTitle ?? i18n.t("playlists.removeFromPlaylist")}
        >
          {#snippet icon()}<Trash2 class="w-4 h-4" />{/snippet}
        </IconActionButton>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet leadingCell(row: SongTableRow, displayIndex: number)}
  {const song = $derived(row.song)}
  <div class="text-center flex justify-center relative w-9 h-6 items-center">
    {#if song && rowIsPlaying(row) && playerStore.state === "playing"}
      <div
        class="flex items-center justify-center gap-0.5 h-3.5 w-3.5 absolute group-hover:opacity-0 transition-opacity"
      >
        <NowPlayingBars />
      </div>
    {:else if song?.not_included}
      <span
        class="absolute group-hover:opacity-0 transition-opacity"
        title={i18n.t("playlists.notIncludedBadgeTooltip")}
      >
        <EyeSlash class="w-3.5 h-3.5 text-brand-text-secondary" />
      </span>
    {:else if mode === "position"}
      <span
        class="absolute text-xs font-medium text-brand-text-primary group-hover:opacity-0 transition-opacity"
      >
        {displayIndex + 1}
      </span>
    {/if}
    {#if song}
      <IconActionButton
        variant="ghost"
        size="sm"
        onclick={(e) => {
          e.stopPropagation();
          if (!rowDisabled(row)) onRowDoubleClick(row);
        }}
        class="absolute opacity-0 group-hover:opacity-100 text-brand-text-primary hover:text-brand-accent-text-hover disabled:!opacity-0"
        disabled={rowDisabled(row)}
        title={row.disabledTooltip ?? i18n.t("collection.playSong")}
      >
        {#snippet icon()}<Play class="w-3.5 h-3.5 fill-current" />{/snippet}
      </IconActionButton>
    {/if}
  </div>
{/snippet}

{#snippet row_(row: SongTableRow, displayIndex: number)}
  {const song = $derived(row.song)}
  {const disabled = $derived(rowDisabled(row))}
  {#if row.dividerBefore && row.dividerVariant === "break"}
    <div
      data-row-divider="true"
      data-divider-variant="break"
      role="separator"
      aria-label={row.dividerBefore}
      style:height="{DIVIDER_HEIGHT_PX}px"
      class="flex items-center gap-3 px-4 text-[11px] font-medium text-brand-text-secondary select-none"
    >
      <div class="h-0 flex-1 border-t border-dashed border-brand-text-secondary/50"></div>
      <span class="shrink-0">{row.dividerBefore}</span>
      <div class="h-0 flex-1 border-t border-dashed border-brand-text-secondary/50"></div>
    </div>
  {:else if row.dividerBefore}
    <div
      data-row-divider="true"
      role="separator"
      aria-label={row.dividerBefore}
      style:height="{DIVIDER_HEIGHT_PX}px"
      class="label-small flex items-end gap-3 px-4 pb-1 text-brand-accent-text select-none"
    >
      <span>{row.dividerBefore}</span>
      <div class="h-px flex-1 bg-brand-accent/30"></div>
    </div>
  {/if}
  <div
    data-song-row="true"
    data-index={row.underlyingIndex}
    data-key={row.key}
    role="row"
    aria-rowindex={displayIndex + 2}
    aria-selected={selectedKeys.has(row.key)}
    tabindex={row.key === tabbableKey ? 0 : -1}
    onfocusin={() => (focusKey = row.key)}
    onclick={(e) => song && (!disabled || interactiveWhenDisabled) && handleRowClick(e, row)}
    ondblclick={() => song && !disabled && onRowDoubleClick(row)}
    oncontextmenu={(e) =>
      song && (!disabled || interactiveWhenDisabled) && handleRowContextMenu(e, row)}
    onkeydown={(e) => handleRowKeyDown(e, row, displayIndex)}
    onpointerdown={(e) => handleRowPointerDown(e, row)}
    style={gridColsStyle}
    style:height="{ROW_HEIGHT_PX}px"
    title={row.disabledTooltip}
    class="grid items-center border-b border-brand-border/40 hover:bg-brand-sidebar/40 group transition-colors py-2.5 px-4 text-sm
      {disabled ? 'opacity-50 cursor-not-allowed' : ''}
      {song && !disabled ? 'cursor-grab active:cursor-grabbing' : ''}
      {selectedKeys.has(row.key)
      ? 'bg-brand-accent/20 border-s-2 border-brand-accent text-brand-accent-text-hover'
      : song && rowIsPlaying(row)
        ? 'bg-brand-accent/10'
        : ''}
      {draggedIndex !== null && dragOverIndex === row.underlyingIndex ? 'bg-brand-accent/30!' : ''}"
  >
    <div role="gridcell" class="contents">{@render leadingCell(row, displayIndex)}</div>
    {#if song}
      {#each SONG_TABLE_COLUMNS as col (col.key)}
        {#if !(mode === "position" && col.key === "track") && collectionStore.visibleColumns[col.key]}
          <div role="gridcell" class="contents">{@render bodyCell(col, song, row)}</div>
        {/if}
      {/each}
    {/if}
  </div>
{/snippet}

<ColumnSelector
  bind:this={columnSelector}
  columns={SONG_TABLE_COLUMNS}
  groups={SONG_COLUMN_GROUPS}
  visible={collectionStore.visibleColumns}
  onToggle={(key) => collectionStore.toggleColumn(key)}
/>
<!-- `contents`: the grid is a semantic wrapper only, so the sticky header and the body lay out
     exactly as before. -->
<div role="grid" class="contents" aria-multiselectable="true" aria-rowcount={rows.length + 1}>
  <div
    bind:this={headerEl}
    class="label-heading sticky top-0 z-10 flex flex-col rounded-t-lg bg-brand-sidebar border-b border-brand-border text-brand-text-secondary select-none"
  >
    <div
      role="row"
      tabindex="-1"
      oncontextmenu={handleHeaderContextMenu}
      class="grid items-center py-3 px-4"
      style={gridColsStyle}
    >
      {#if mode === "position" && positionSortField}
        <div role="columnheader" class="contents">
          <SortableHeader
            active={sortField === positionSortField}
            {sortAsc}
            onclick={() => onToggleSort(positionSortField)}
            class="text-center hover:text-brand-text-primary transition-colors flex items-center justify-center gap-1 min-w-0"
          >
            {#snippet label(arrow)}<span class="truncate max-w-[calc(100%-1rem)]">
                {i18n.t("playlists.tableHeaderTrack")}
                {arrow}
              </span>{/snippet}
          </SortableHeader>
        </div>
      {:else}
        <div role="columnheader" class="text-center w-9"></div>
      {/if}
      {#each SONG_TABLE_COLUMNS as col (col.key)}
        {#if !(mode === "position" && col.key === "track") && collectionStore.visibleColumns[col.key]}
          <div role="columnheader" class="contents">{@render headerCell(col)}</div>
        {/if}
      {/each}
    </div>
  </div>

  <div bind:this={bodyContainer} class="rounded-b-lg overflow-hidden">
    {#if loading}
      <div class="flex items-center justify-center py-16">
        <div class="text-brand-text-primary text-sm">{i18n.t("home.loading")}</div>
      </div>
    {:else if rows.length === 0}
      <div class="py-16 text-center select-none">
        {#if emptyState}
          {@render emptyState()}
        {:else}
          <EmptyState icon={Music} title={i18n.t("collection.noSongsTitle")} />
        {/if}
      </div>
    {:else}
      <!-- The sizer is the full list's height and never changes with the drawn window: moving the
         window swaps rows inside it. (With spacers in flow, a long jump briefly leaves the page
         shorter than its real height; a layout then clamps scrollTop and a jump near the end of
         the list lands short, #1992.) -->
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

<svelte:window onkeydown={handleKeydown} onmousedown={handleWindowMouseDown} />
