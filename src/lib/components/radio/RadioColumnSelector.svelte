<script lang="ts">
  import { TableIcon as Columns } from "phosphor-svelte";
  import { PLAYER_DOCK_CONTENT_RESERVE_PX } from "../../constants";
  import { i18n } from "../../stores/i18n.svelte";
  import { playerStore } from "../../stores/player.svelte";
  import { radioStore } from "../../stores/radio.svelte";
  import { portal } from "../../utils/portal";
  import { RADIO_TABLE_COLUMNS, type RadioColumnKey } from "../../utils/radioColumns";

  interface Props {
    align?: "left" | "right";
    size?: "sm" | "md";
    iconOnly?: boolean;
    hideTrigger?: boolean;
    showPlaylistColumns?: boolean;
  }

  let {
    align = "right",
    size = "md",
    iconOnly = false,
    hideTrigger = false,
    showPlaylistColumns = false,
  }: Props = $props();

  let showMenu = $state(false);
  let buttonEl = $state<HTMLButtonElement | undefined>(undefined);

  const MENU_WIDTH_PX = 256;
  const MENU_GAP_PX = 8;
  const MENU_MAX_HEIGHT_PX = 448;
  const MENU_MIN_HEIGHT_PX = 160;
  const PAGE_BOTTOM_MARGIN_PX = 16;

  let menuMaxHeight = $state(MENU_MAX_HEIGHT_PX);
  let menuTop = $state(0);
  let menuLeft = $state(0);

  function updateMenuPosition() {
    if (!buttonEl) return;
    const rect = buttonEl.getBoundingClientRect();
    const reserve = playerStore.currentSong
      ? PLAYER_DOCK_CONTENT_RESERVE_PX
      : PAGE_BOTTOM_MARGIN_PX;
    const available = window.innerHeight - rect.bottom - MENU_GAP_PX - reserve;
    menuMaxHeight = Math.max(MENU_MIN_HEIGHT_PX, Math.min(MENU_MAX_HEIGHT_PX, available));
    menuTop = rect.bottom + MENU_GAP_PX;
    menuLeft = align === "left" ? rect.left : Math.max(8, rect.right - MENU_WIDTH_PX);
  }

  function toggleMenu() {
    showMenu = !showMenu;
    if (showMenu) updateMenuPosition();
  }

  export function openAt(x: number, y: number) {
    const reserve = playerStore.currentSong
      ? PLAYER_DOCK_CONTENT_RESERVE_PX
      : PAGE_BOTTOM_MARGIN_PX;
    const available = window.innerHeight - y - MENU_GAP_PX - reserve;
    menuMaxHeight = Math.max(MENU_MIN_HEIGHT_PX, Math.min(MENU_MAX_HEIGHT_PX, available));
    menuTop = y;
    menuLeft = Math.max(8, Math.min(x, window.innerWidth - MENU_WIDTH_PX - 8));
    showMenu = true;
  }

  function handleWindowClick(e: MouseEvent) {
    if (showMenu) {
      const target = e.target as HTMLElement | null;
      if (!target?.closest?.(".radio-column-selector-container, .radio-column-selector-menu")) {
        showMenu = false;
      }
    }
  }

  let availableColumns = $derived(
    RADIO_TABLE_COLUMNS.filter((col) => showPlaylistColumns || !col.playlistOnly),
  );

  let visibleInOrder = $derived(
    availableColumns.filter((col) => radioStore.visibleColumns[col.key]),
  );

  let stationCols = $derived(availableColumns.filter((col) => col.group === "station"));
  let statsCols = $derived(availableColumns.filter((col) => col.group === "stats"));
  let luminousCols = $derived(availableColumns.filter((col) => col.group === "luminous"));

  function isChecked(key: RadioColumnKey): boolean {
    return radioStore.visibleColumns[key];
  }
</script>

<svelte:window onclick={handleWindowClick} onresize={() => showMenu && updateMenuPosition()} />

<div class="relative radio-column-selector-container shrink-0 z-40">
  {#if !hideTrigger}
    <button
      bind:this={buttonEl}
      type="button"
      onclick={toggleMenu}
      class="flex items-center justify-center gap-2 border border-brand-border text-brand-text-secondary focus:outline-none transition-colors font-semibold rounded-full
        {iconOnly
        ? 'w-10 h-10 hover:text-brand-accent-text hover:bg-brand-sidebar shadow-xs'
        : 'bg-brand-sidebar hover:bg-brand-main hover:text-brand-text-primary transition-all ' +
          (size === 'sm' ? 'px-2.5 h-7 text-[11px] gap-1.5' : 'px-5 py-2 text-sm')}"
      title={i18n.t("collection.columnsBtn")}
    >
      <Columns class={iconOnly || size === "sm" ? "w-3.5 h-3.5" : "w-4 h-4"} />
      {#if !iconOnly}<span>{i18n.t("collection.columnsBtn")}</span>{/if}
    </button>
  {/if}

  {#if showMenu}
    <div
      use:portal
      data-testid="radio-column-selector-menu"
      class="radio-column-selector-menu fixed bg-brand-sidebar border border-brand-border rounded-xl shadow-2xl p-3 z-50 w-64 overflow-y-auto flex flex-col gap-0.5 select-none custom-scrollbar"
      style="top: {menuTop}px; left: {menuLeft}px; max-height: {menuMaxHeight}px"
    >
      <div class="label-small text-brand-accent-text px-2 pt-1 pb-0.5">
        {i18n.t("collection.columnSelectorVisible")}
      </div>
      {#if visibleInOrder.length === 0}
        <div class="px-2 py-2 text-[11px] text-brand-text-secondary italic">
          {i18n.t("collection.columnSelectorNoneVisible")}
        </div>
      {:else}
        {#each visibleInOrder as col (col.key)}
          <label
            class="flex items-center gap-2 px-2 py-1 hover:bg-brand-main/60 rounded-lg text-xs text-brand-text-primary cursor-pointer"
          >
            <input
              type="checkbox"
              checked={isChecked(col.key)}
              onchange={() => radioStore.toggleColumn(col.key)}
              class="rounded accent-brand-accent"
            />
            {i18n.t(col.label)}
          </label>
        {/each}
      {/if}

      <div
        class="label-small text-brand-accent-text px-2 pt-2 pb-0.5 mt-1 border-t border-brand-border/30"
      >
        {i18n.t("radio.columnGroupStation")}
      </div>
      {#each stationCols as col (col.key)}
        <label
          class="flex items-center gap-2 px-2 py-1 hover:bg-brand-main/60 rounded-lg text-xs cursor-pointer {isChecked(
            col.key,
          )
            ? 'text-brand-text-primary'
            : 'text-brand-text-secondary'}"
        >
          <input
            type="checkbox"
            checked={isChecked(col.key)}
            onchange={() => radioStore.toggleColumn(col.key)}
            class="rounded accent-brand-accent"
          />
          {i18n.t(col.label)}
        </label>
      {/each}

      <div
        class="label-small text-brand-accent-text px-2 pt-2 pb-0.5 mt-1 border-t border-brand-border/30"
      >
        {i18n.t("radio.columnGroupDirectory")}
      </div>
      {#each statsCols as col (col.key)}
        <label
          class="flex items-center gap-2 px-2 py-1 hover:bg-brand-main/60 rounded-lg text-xs cursor-pointer {isChecked(
            col.key,
          )
            ? 'text-brand-text-primary'
            : 'text-brand-text-secondary'}"
        >
          <input
            type="checkbox"
            checked={isChecked(col.key)}
            onchange={() => radioStore.toggleColumn(col.key)}
            class="rounded accent-brand-accent"
          />
          {i18n.t(col.label)}
        </label>
      {/each}

      <div
        class="label-small text-brand-accent-text px-2 pt-2 pb-0.5 mt-1 border-t border-brand-border/30"
      >
        Luminous
      </div>
      {#each luminousCols as col (col.key)}
        <label
          class="flex items-center gap-2 px-2 py-1 hover:bg-brand-main/60 rounded-lg text-xs cursor-pointer {isChecked(
            col.key,
          )
            ? 'text-brand-text-primary'
            : 'text-brand-text-secondary'}"
        >
          <input
            type="checkbox"
            checked={isChecked(col.key)}
            onchange={() => radioStore.toggleColumn(col.key)}
            class="rounded accent-brand-accent"
          />
          {i18n.t(col.label)}
        </label>
      {/each}
    </div>
  {/if}
</div>
