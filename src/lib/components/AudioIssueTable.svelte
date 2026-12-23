<script module lang="ts">
  let audioIssueTableInstanceCount = 0;
</script>

<script lang="ts">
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
  import { CaretDownIcon, CaretRightIcon, ClockIcon, PlayIcon } from "phosphor-svelte";
  import { audioHealthStore, type AudioIssueColumnKey } from "../stores/audioHealth.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { withFailureToast } from "../utils/actionError";
  import { inspectorStore } from "../stores/inspector.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { openInPicard } from "../utils/picard";
  import type { AudioIssueItem, AudioIssueKey, AudioIssueSeverity, Song } from "../types";
  import {
    AUDIO_ISSUE_COLUMNS,
    AUDIO_ISSUE_COLUMN_GROUPS,
    buildAudioIssueRows,
    formatAudioIssueCell,
    severityLabel,
    type AudioIssueColumnDef,
    type AudioIssueFilter,
    type AudioIssueGroup,
    type AudioIssueRow,
  } from "../utils/audioIssueColumns";
  import type { Attachment } from "svelte/attachments";
  import { columnResize } from "../utils/columnResize";
  import { rowTops, visibleRows } from "../utils/rowWindow";
  import LinkButton from "./LinkButton.svelte";
  import AlbumTagEditor from "./AlbumTagEditor.svelte";
  import AudioIssueContextMenu from "./AudioIssueContextMenu.svelte";
  import ColumnSelector from "./ColumnSelector.svelte";
  import SortableHeader from "./SortableHeader.svelte";

  interface Props {
    /** Unified audio integrity & provenance issues from `CurationOverview.audio_issues`. */
    items: readonly AudioIssueItem[];
    /** Active search, severity, and category filters. */
    filter: AudioIssueFilter;
    /** Optional group-level actions rendered on each group header (e.g. Re-verify, Fix All). */
    groupActions?: Snippet<[group: AudioIssueGroup]>;
    /** Bound set of selected row keys (`${song_id}:${issue_code}`). */
    selectedKeys?: Set<string>;
    /** Whether the table is currently showing dismissed/ignored warnings. */
    showingIgnored?: boolean;
    /** Re-verify callback for one or more tracks. */
    onReverify?: (songIds: number[]) => void;
    /** Safe repair trigger for one or more fixable tracks. */
    onFixFile?: (songs: Song[]) => void;
    /** Ignore/dismiss callback for one or more audio issues. */
    onIgnore?: (keys: AudioIssueKey[]) => void;
    /** Restore/undismiss callback for one or more ignored issues. */
    onRestore?: (keys: AudioIssueKey[]) => void;
    /** Trash confirmation trigger for one or more flagged songs. */
    onTrash?: (songs: Song[]) => void;
    /** Optional callback fired after tags are edited and saved. */
    onTagsSaved?: () => void;
  }

  let {
    items,
    filter,
    groupActions,
    selectedKeys = $bindable(new Set()),
    showingIgnored = false,
    onReverify,
    onFixFile,
    onIgnore,
    onRestore,
    onTrash,
    onTagsSaved,
  }: Props = $props();

  const ROW_HEIGHT_PX = 49;
  const DEFAULT_GROUP_HEADER_HEIGHT_PX = 82;
  const OVERSCAN_ROWS = 10;

  let groupHeights = $state<Record<string, number>>({});

  function measureGroupHeight(issueCode: string): Attachment<HTMLElement> {
    return (node) => {
      const update = () => {
        const h = node.offsetHeight;
        if (h > 0 && groupHeights[issueCode] !== h) {
          groupHeights = { ...groupHeights, [issueCode]: h };
        }
      };
      update();
      const ro = new ResizeObserver(update);
      ro.observe(node);
      return () => {
        ro.disconnect();
      };
    };
  }

  let projected = $derived(
    buildAudioIssueRows(
      items,
      filter,
      audioHealthStore.sortField,
      audioHealthStore.sortAsc,
      (code, severity) => audioHealthStore.isGroupCollapsed(code, severity),
    ),
  );

  let rows = $derived(projected.rows);
  let itemRows = $derived(
    rows.filter((r): r is Extract<AudioIssueRow, { kind: "item" }> => r.kind === "item"),
  );

  // Sync sole selected track with the RightPanel Info Sidebar; clear on multi-select/empty/unmount.
  const inspectorViewId = `audio-issue-table-${++audioIssueTableInstanceCount}`;
  $effect(() => {
    const onlyKey = selectedKeys.size === 1 ? [...selectedKeys][0] : null;
    const onlySong = onlyKey ? itemRows.find((r) => r.key === onlyKey)?.item.song : undefined;
    inspectorStore.setSelection(inspectorViewId, onlySong ?? null);
  });
  $effect(() => () => inspectorStore.setSelection(inspectorViewId, null));

  let lastSelectedKey = $state<string | null>(null);
  let contextMenu = $state<{ x: number; y: number; item: AudioIssueItem } | null>(null);
  let batchEditSongs = $state<Song[] | null>(null);
  let tableContainer = $state<HTMLDivElement | undefined>(undefined);
  let bodyContainer = $state<HTMLDivElement | undefined>(undefined);
  let columnSelector = $state<ReturnType<typeof ColumnSelector<AudioIssueColumnKey>> | undefined>(
    undefined,
  );

  // --- Virtualized row windowing ---
  let tops = $derived(
    rowTops(
      rows.map((r) =>
        r.kind === "group"
          ? (groupHeights[r.group.issueCode] ?? DEFAULT_GROUP_HEADER_HEIGHT_PX)
          : ROW_HEIGHT_PX,
      ),
    ),
  );
  let viewTop = $state(0);
  let viewBottom = $state(0);
  let viewportWidth = $state(0);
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
      if (tableContainer) {
        viewportWidth = tableContainer.clientWidth;
      }
    };
    const onScroll = (e: Event) => {
      if (e.target instanceof Node && e.target.contains(body)) measure();
    };
    measure();
    document.addEventListener("scroll", onScroll, { capture: true, passive: true });
    window.addEventListener("resize", measure);
    const observer = new ResizeObserver(measure);
    observer.observe(body);
    if (tableContainer) observer.observe(tableContainer);
    return () => {
      document.removeEventListener("scroll", onScroll, { capture: true });
      window.removeEventListener("resize", measure);
      observer.disconnect();
    };
  });

  // --- Column layout ---
  let visibleCols = $derived(
    AUDIO_ISSUE_COLUMNS.filter((col) => audioHealthStore.visibleColumns[col.key]),
  );

  let gridColsStyle = $derived.by(() => {
    const cw = audioHealthStore.columnWidths;
    const cols: string[] = ["40px"];
    for (const col of visibleCols) {
      const saved = cw[col.key];
      cols.push(saved !== undefined ? `${saved}px` : col.defaultWidth);
    }
    return `grid-template-columns: ${cols.join(" ")}`;
  });

  function bindResize(key: AudioIssueColumnKey) {
    return {
      column: key,
      onResize: (col: AudioIssueColumnKey, widthPx: number) =>
        audioHealthStore.setColumnWidth(col, widthPx),
      onReset: (col: AudioIssueColumnKey) => audioHealthStore.resetColumnWidth(col),
    };
  }

  function handleHeaderContextMenu(e: MouseEvent) {
    e.preventDefault();
    columnSelector?.openAt(e.clientX, e.clientY);
  }

  // --- Selection & playback ---
  function handleRowClick(e: MouseEvent, row: Extract<AudioIssueRow, { kind: "item" }>) {
    if (e.shiftKey && lastSelectedKey !== null) {
      const idx1 = itemRows.findIndex((r) => r.key === lastSelectedKey);
      const idx2 = itemRows.findIndex((r) => r.key === row.key);
      if (idx1 !== -1 && idx2 !== -1) {
        const start = Math.min(idx1, idx2);
        const end = Math.max(idx1, idx2);
        const next = new Set(e.ctrlKey || e.metaKey ? selectedKeys : []);
        for (let i = start; i <= end; i++) next.add(itemRows[i].key);
        selectedKeys = next;
        return;
      }
    }
    if (e.ctrlKey || e.metaKey) {
      const next = new Set(selectedKeys);
      if (next.has(row.key)) next.delete(row.key);
      else next.add(row.key);
      selectedKeys = next;
      lastSelectedKey = row.key;
    } else if (selectedKeys.size === 1 && selectedKeys.has(row.key)) {
      selectedKeys = new Set();
      lastSelectedKey = null;
    } else {
      selectedKeys = new Set([row.key]);
      lastSelectedKey = row.key;
    }
  }

  // --- Keyboard model (utils/rowKeyboard.ts, same as SongTable) ---
  // One ARIA grid with one tab stop among the issue rows (group headers keep their own buttons):
  // the row at `focusKey` (or the first drawn issue row when that one is scrolled out of the
  // window) is tabbable and Arrow keys move among issue rows, skipping group headers.
  let focusKey = $state<string | null>(null);
  let headerEl = $state<HTMLDivElement | undefined>(undefined);
  let tabbableKey = $derived.by(() => {
    if (focusKey && windowRows.some((r) => r.kind === "item" && r.key === focusKey)) {
      return focusKey;
    }
    return windowRows.find((r) => r.kind === "item")?.key ?? null;
  });

  function rowEl(key: string): HTMLElement | null {
    return (
      bodyContainer?.querySelector<HTMLElement>(
        `[data-audio-issue-row][data-key="${CSS.escape(key)}"]`,
      ) ?? null
    );
  }

  /** Scrolls the issue row at `itemIndex` (in `itemRows`) into view and focuses it. */
  async function focusItemAt(itemIndex: number) {
    const target = itemRows[itemIndex];
    const index = target ? rows.findIndex((r) => r.key === target.key) : -1;
    if (!target || index === -1 || !tableContainer || !bodyContainer) return;
    focusKey = target.key;
    revealSpan(
      tableContainer,
      bodyOffset(tableContainer, bodyContainer),
      tops[index],
      tops[index + 1],
      headerEl,
    );
    await tick();
    await focusRowWhenRendered(() => rowEl(target.key));
  }

  function handleRowKeyDown(e: KeyboardEvent, row: Extract<AudioIssueRow, { kind: "item" }>) {
    if (isFromInnerControl(e)) return;
    const intent = rowKeyIntent(e);
    if (!intent) return;
    const index = itemRows.findIndex((r) => r.key === row.key);
    switch (intent.type) {
      case "move": {
        e.preventDefault();
        const page = Math.floor((viewBottom - viewTop) / ROW_HEIGHT_PX);
        void focusItemAt(moveTarget(index, intent.to, itemRows.length, page));
        break;
      }
      case "extend": {
        e.preventDefault();
        const to = moveTarget(index, intent.to, itemRows.length, 1);
        const extended = extendedSelection(
          itemRows.map((r) => r.key),
          lastSelectedKey ?? row.key,
          to,
        );
        if (!extended) break;
        lastSelectedKey ??= row.key;
        selectedKeys = extended;
        void focusItemAt(to);
        break;
      }
      case "activate":
        e.preventDefault();
        playerStore.playSong(row.item.song.id);
        break;
      case "toggle": {
        e.preventDefault();
        selectedKeys = toggledSelection(selectedKeys, row.key);
        lastSelectedKey = row.key;
        break;
      }
      case "menu":
        e.preventDefault();
        openRowContextMenuAtElement(e.currentTarget as HTMLElement, row);
        break;
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      if (!tableContainer?.contains(document.activeElement)) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      e.preventDefault();
      selectedKeys = new Set(itemRows.map((r) => r.key));
    } else if (e.key === "Escape" && selectedKeys.size > 0) {
      selectedKeys = new Set();
      lastSelectedKey = null;
    }
  }

  function handleWindowMouseDown(e: MouseEvent) {
    if (selectedKeys.size === 0) return;
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (
      target.closest("[data-audio-issue-row]") ||
      target.closest("[role='menu']") ||
      target.closest("button") ||
      target.closest("input")
    ) {
      return;
    }
    selectedKeys = new Set();
  }

  function severityBadgeClass(severity: AudioIssueSeverity): string {
    switch (severity) {
      case "high":
        return "bg-brand-accent/20 text-brand-accent-text border-brand-accent/40";
      case "medium":
        return "bg-brand-text-primary/10 text-brand-text-primary border-brand-border";
      case "low":
        return "bg-brand-main text-brand-text-secondary border-brand-border/80";
    }
  }

  function handleRowContextMenu(e: MouseEvent, row: Extract<AudioIssueRow, { kind: "item" }>) {
    e.preventDefault();
    e.stopPropagation();
    if (!selectedKeys.has(row.key)) {
      selectedKeys = new Set([row.key]);
      lastSelectedKey = row.key;
    }
    contextMenu = { x: e.clientX, y: e.clientY, item: row.item };
  }

  function openRowContextMenuAtElement(
    el: HTMLElement,
    row: Extract<AudioIssueRow, { kind: "item" }>,
  ) {
    if (!selectedKeys.has(row.key)) {
      selectedKeys = new Set([row.key]);
      lastSelectedKey = row.key;
    }
    contextMenu = { ...menuPointForElement(el), item: row.item };
  }

  let contextMenuSelectedItems = $derived(
    contextMenu ? itemRows.filter((r) => selectedKeys.has(r.key)).map((r) => r.item) : [],
  );

  async function handlePlaySongs(songIds: number[]) {
    if (songIds.length === 1) {
      const title = contextMenu?.item.song.title || i18n.t("collection.unknownSong");
      await withFailureToast("play", title, () => playerStore.playSong(songIds[0]));
    } else if (songIds.length > 1) {
      await playerStore.playSongs(songIds, 0);
    }
  }

  async function handleAddToQueue(songIds: number[]) {
    if (songIds.length === 0) return;
    const singleTitle = contextMenu?.item.song.title;
    const name =
      songIds.length > 1
        ? i18n.plural("playlists.songsCount", songIds.length)
        : singleTitle || i18n.t("collection.unknownSong");
    await withFailureToast("queue", name, async () => {
      await playlistsStore.addSongsToQueue(songIds);
      toastStore.show(i18n.t("playlists.addedToQueueSuccess", { name }, `Added ${name} to Queue`));
    });
  }

  function isPlayingItem(item: AudioIssueItem): boolean {
    return !!playerStore.currentSong && playerStore.currentSong.id === item.song.id;
  }

  const HEADER_BTN_LEFT =
    "text-start hover:text-brand-text-primary transition-colors flex items-center gap-1 min-w-0 w-full";
  const HEADER_BTN_CENTER =
    "text-center hover:text-brand-text-primary transition-colors flex items-center justify-center gap-1 min-w-0 w-full";
</script>

<svelte:window onkeydown={handleKeydown} onmousedown={handleWindowMouseDown} />

{#snippet headerCell(col: AudioIssueColumnDef)}
  {#if col.field}
    <div {@attach columnResize(() => bindResize(col.key))} class="relative overflow-hidden">
      <SortableHeader
        active={audioHealthStore.sortField === col.field}
        sortAsc={audioHealthStore.sortAsc}
        onclick={() => audioHealthStore.toggleSort(col.field!)}
        class={col.align === "center" ? HEADER_BTN_CENTER : HEADER_BTN_LEFT}
      >
        {#snippet label(arrow)}
          {#if col.key === "duration"}
            <ClockIcon class="w-3.5 h-3.5 shrink-0" /> {arrow}
          {:else}
            <span class="truncate">{i18n.t(col.headerLabel)} {arrow}</span>
          {/if}
        {/snippet}
      </SortableHeader>
    </div>
  {/if}
{/snippet}

{#snippet bodyCell(col: AudioIssueColumnDef, item: AudioIssueItem)}
  {#if col.key === "severity"}
    <div class="flex items-center justify-center min-w-0">
      <span
        class="text-[11px] px-2 py-0.5 rounded-full border font-medium whitespace-nowrap {severityBadgeClass(
          item.severity,
        )}"
      >
        {severityLabel(item.severity)}
      </span>
    </div>
  {:else if col.key === "title"}
    <div
      dir="auto"
      class="font-medium truncate pe-3 min-w-0 {isPlayingItem(item)
        ? 'text-brand-accent-text'
        : 'text-brand-text-primary'}"
      title={formatAudioIssueCell(item, col.key)}
    >
      {formatAudioIssueCell(item, col.key)}
    </div>
  {:else if col.key === "artist" && item.song.artist?.trim()}
    {const artist = $derived(item.song.artist.trim())}
    {const targetArtist = $derived(item.song.album_artist?.trim() || artist)}
    <div class="min-w-0 pe-3 flex">
      <LinkButton
        onclick={(e) => {
          e.stopPropagation();
          navigationStore.viewArtist(targetArtist);
        }}
        dir="auto"
        class="text-xs text-brand-text-primary truncate min-w-0 max-w-full"
        title={i18n.t("collection.filterByArtist", { artist: targetArtist })}
      >
        {artist}
      </LinkButton>
    </div>
  {:else if col.key === "album" && item.song.album?.trim()}
    {const album = $derived(item.song.album.trim())}
    <div class="min-w-0 pe-3 flex">
      <LinkButton
        onclick={(e) => {
          e.stopPropagation();
          navigationStore.viewAlbum(album, item.song.id);
        }}
        dir="auto"
        class="text-xs text-brand-text-primary truncate min-w-0 max-w-full"
        title={i18n.t("collection.filterByAlbum", { album })}
      >
        {album}
      </LinkButton>
    </div>
  {:else}
    <div
      class="truncate min-w-0 text-xs {col.align === 'center' ? 'text-center' : 'pe-3'} {col.key ===
        'detail' || col.key === 'path'
        ? 'text-brand-text-secondary'
        : 'text-brand-text-primary'}"
      title={formatAudioIssueCell(item, col.key)}
    >
      {formatAudioIssueCell(item, col.key)}
    </div>
  {/if}
{/snippet}

<div
  bind:this={tableContainer}
  class="border border-brand-border/60 rounded-lg max-h-[62vh] overflow-auto scroll-layer bg-brand-main/40"
>
  <div
    role="grid"
    aria-multiselectable="true"
    aria-rowcount={itemRows.length + 1}
    class="min-w-full w-max"
  >
    <!-- Sticky table header -->
    <div
      bind:this={headerEl}
      role="row"
      tabindex="-1"
      oncontextmenu={handleHeaderContextMenu}
      style={gridColsStyle}
      class="grid items-center px-4 py-2 border-b border-brand-border/70 bg-brand-sidebar label-heading text-brand-text-secondary select-none sticky top-0 z-10"
    >
      <div role="columnheader" class="text-center">#</div>
      {#each visibleCols as col (col.key)}
        <div role="columnheader" class="contents">{@render headerCell(col)}</div>
      {/each}
    </div>

    <!-- Virtualized body -->
    {#if rows.length === 0}
      <p
        class="text-xs text-brand-text-secondary px-4 py-6 text-center"
        data-testid="audio-issue-table-empty"
      >
        {i18n.t("curation.noMatchingAudioIssues", {}, "No audio issues match the current filter.")}
      </p>
    {:else}
      <div
        bind:this={bodyContainer}
        class="relative w-full"
        style:height="{tops[rows.length]}px"
        data-testid="audio-issue-table-body"
      >
        <div class="absolute inset-x-0 top-0" style:transform="translateY({tops[windowStart]}px)">
          {#each windowRows as row (row.key)}
            {#if row.kind === "group"}
              {const group = $derived(row.group)}
              {const groupCopy = $derived(
                [group.description, group.hint].filter(Boolean).join(" "),
              )}
              <div
                {@attach measureGroupHeight(group.issueCode)}
                data-audio-issue-group={group.issueCode}
                role="row"
                class="border-b border-brand-border/60 bg-brand-sidebar/55 select-none"
              >
                <div
                  role="gridcell"
                  class="sticky inset-s-0 flex items-start justify-between gap-3 px-4 py-2.5"
                  style:width={viewportWidth > 0 ? `${viewportWidth}px` : undefined}
                >
                  <button
                    type="button"
                    onclick={() => audioHealthStore.toggleGroup(group.issueCode, group.severity)}
                    aria-expanded={!group.collapsed}
                    class="flex items-start gap-2.5 min-w-0 flex-1 text-start cursor-pointer group/hdr"
                  >
                    <span
                      class="mt-0.5 text-brand-text-secondary group-hover/hdr:text-brand-text-primary shrink-0"
                    >
                      {#if group.collapsed}
                        <CaretRightIcon class="w-4 h-4" />
                      {:else}
                        <CaretDownIcon class="w-4 h-4" />
                      {/if}
                    </span>
                    <div class="min-w-0 flex-1 space-y-1">
                      <div class="flex items-center gap-2 flex-wrap">
                        <span
                          class="text-[11px] px-2 py-0.5 rounded-full border font-semibold shrink-0 {severityBadgeClass(
                            group.severity,
                          )}"
                        >
                          {severityLabel(group.severity)}
                        </span>
                        <span class="text-sm font-semibold text-brand-text-primary">
                          {group.label}
                        </span>
                        <span
                          class="text-xs px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text font-semibold shrink-0"
                        >
                          {group.items.length}
                        </span>
                      </div>
                      {#if groupCopy}
                        <p
                          class="text-xs text-brand-text-secondary leading-relaxed whitespace-normal"
                        >
                          {groupCopy}
                        </p>
                      {/if}
                    </div>
                  </button>
                  {#if groupActions}
                    <div class="shrink-0 flex items-center gap-2">
                      {@render groupActions(group)}
                    </div>
                  {/if}
                </div>
              </div>
            {:else}
              {const item = $derived(row.item)}
              {const playing = $derived(isPlayingItem(item))}
              <div
                data-audio-issue-row="true"
                data-key={row.key}
                data-issue-code={item.issue_code}
                role="row"
                aria-selected={selectedKeys.has(row.key)}
                tabindex={row.key === tabbableKey ? 0 : -1}
                onfocusin={() => (focusKey = row.key)}
                onclick={(e) => handleRowClick(e, row)}
                oncontextmenu={(e) => handleRowContextMenu(e, row)}
                ondblclick={() => playerStore.playSong(item.song.id)}
                onkeydown={(e) => handleRowKeyDown(e, row)}
                style={gridColsStyle}
                style:height="{ROW_HEIGHT_PX}px"
                class="grid items-center border-b border-brand-border/40 hover:bg-brand-sidebar/40 group transition-colors px-4 text-sm cursor-pointer
                  {selectedKeys.has(row.key)
                  ? 'bg-brand-accent/20 border-s-2 border-brand-accent text-brand-accent-text-hover'
                  : playing
                    ? 'bg-brand-accent/10'
                    : ''}"
              >
                <div
                  role="gridcell"
                  class="relative flex items-center justify-center w-6 h-6 mx-auto"
                >
                  {#if playing}
                    <span
                      class="w-2 h-2 rounded-full bg-brand-accent group-hover:opacity-0 transition-opacity"
                      aria-hidden="true"
                    ></span>
                  {:else}
                    <span
                      class="text-xs font-medium text-brand-text-secondary group-hover:opacity-0 transition-opacity"
                    >
                      {row.groupIndex + 1}
                    </span>
                  {/if}
                  <button
                    type="button"
                    onclick={(e) => {
                      e.stopPropagation();
                      playerStore.playSong(item.song.id);
                    }}
                    class="absolute flex items-center justify-center opacity-0 group-hover:opacity-100 text-brand-text-primary hover:text-brand-accent-text-hover transition-opacity"
                    title={i18n.t("collection.playSong")}
                  >
                    <PlayIcon class="w-3.5 h-3.5 fill-current" />
                  </button>
                </div>
                {#each visibleCols as col (col.key)}
                  <div role="gridcell" class="contents">{@render bodyCell(col, item)}</div>
                {/each}
              </div>
            {/if}
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>

<ColumnSelector
  bind:this={columnSelector}
  columns={AUDIO_ISSUE_COLUMNS}
  groups={AUDIO_ISSUE_COLUMN_GROUPS}
  visible={audioHealthStore.visibleColumns}
  onToggle={(key) => audioHealthStore.toggleColumn(key)}
/>

{#if contextMenu}
  <AudioIssueContextMenu
    x={contextMenu.x}
    y={contextMenu.y}
    item={contextMenu.item}
    selectedItems={contextMenuSelectedItems}
    {showingIgnored}
    onPlay={(songIds) => void handlePlaySongs(songIds)}
    onAddToQueue={(songIds) => void handleAddToQueue(songIds)}
    onReverify={(songIds) => onReverify?.(songIds)}
    onFixFile={onFixFile ? (songs) => onFixFile(songs) : undefined}
    onIgnore={onIgnore ? (keys) => onIgnore(keys) : undefined}
    onRestore={onRestore ? (keys) => onRestore(keys) : undefined}
    onEditTags={(song) => tagEditorStore.open(song, { onSaved: onTagsSaved })}
    onEditBatchTags={(songs) => {
      batchEditSongs = songs;
    }}
    onOpenInPicard={(songIds) => void openInPicard(songIds)}
    onGoToArtist={(artist) => navigationStore.viewArtist(artist)}
    onGoToAlbum={(album, songId) => navigationStore.viewAlbum(album, songId)}
    onTrash={(songs) => onTrash?.(songs)}
    onClose={() => {
      contextMenu = null;
    }}
  />
{/if}

{#if batchEditSongs !== null}
  <AlbumTagEditor
    title={i18n.t("collection.editTagsTooltip")}
    songIds={batchEditSongs.map((s) => s.id)}
    initialTracks={batchEditSongs}
    hasEmbeddedArt={batchEditSongs.some((s) => s.art_embedded)}
    onSave={() => {
      onTagsSaved?.();
    }}
    onClose={() => {
      batchEditSongs = null;
    }}
  />
{/if}
