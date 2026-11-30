<script module lang="ts">
  export interface ColumnOption<K extends string> {
    key: K;
    /** i18n key. */
    label: string;
  }

  export interface ColumnGroup<K extends string> {
    /** i18n key, or text shown as it is (the "Luminous" brand name). */
    label: string;
    columns: readonly ColumnOption<K>[];
  }
</script>

<script lang="ts" generics="K extends string">
  import { PLAYER_DOCK_CONTENT_RESERVE_PX } from "../constants";
  import { i18n } from "../stores/i18n.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { portal } from "../utils/portal";

  interface Props {
    /** Every column on offer, in table order; "Visible" lists the shown ones in this order. */
    columns: readonly ColumnOption<K>[];
    /** The sections after "Visible", each listing its columns shown or not. */
    groups: readonly ColumnGroup<K>[];
    visible: Readonly<Record<K, boolean>>;
    onToggle: (key: K) => void;
  }

  let { columns, groups, visible, onToggle }: Props = $props();

  let showMenu = $state(false);

  const MENU_WIDTH_PX = 256; // w-64
  const MENU_GAP_PX = 8;
  const MENU_MAX_HEIGHT_PX = 448; // 28rem ceiling
  const MENU_MIN_HEIGHT_PX = 160;
  const PAGE_BOTTOM_MARGIN_PX = 16;

  let menuMaxHeight = $state(MENU_MAX_HEIGHT_PX);
  let menuTop = $state(0);
  let menuLeft = $state(0);

  /**
   * Opens the menu at a viewport position (a header right-click). The menu is
   * portaled to <body> with fixed coordinates so no `overflow-hidden` ancestor
   * clips it, and kept clear of the player dock.
   */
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
    if (showMenu && !(e.target as HTMLElement | null)?.closest?.(".column-selector-menu")) {
      showMenu = false;
    }
  }

  let visibleInOrder = $derived(columns.filter((col) => visible[col.key]));
</script>

{#snippet columnCheckbox(col: ColumnOption<K>, dimUnchecked: boolean)}
  <label
    class="flex items-center gap-2 px-2 py-1 hover:bg-brand-main/60 rounded-lg text-xs cursor-pointer {!dimUnchecked ||
    visible[col.key]
      ? 'text-brand-text-primary'
      : 'text-brand-text-secondary'}"
  >
    <input
      type="checkbox"
      checked={visible[col.key]}
      onchange={() => onToggle(col.key)}
      class="rounded accent-brand-accent"
    />
    {i18n.t(col.label)}
  </label>
{/snippet}

<svelte:window onclick={handleWindowClick} />

{#if showMenu}
  <div
    use:portal
    data-testid="column-selector-menu"
    class="column-selector-menu fixed bg-brand-sidebar border border-brand-border rounded-xl shadow-2xl p-3 z-50 w-64 overflow-y-auto flex flex-col gap-0.5 select-none custom-scrollbar"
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
        {@render columnCheckbox(col, false)}
      {/each}
    {/if}

    {#each groups as group (group.label)}
      <div
        class="label-small text-brand-accent-text px-2 pt-2 pb-0.5 mt-1 border-t border-brand-border/30"
      >
        {i18n.t(group.label)}
      </div>
      {#each group.columns as col (col.key)}
        {@render columnCheckbox(col, true)}
      {/each}
    {/each}
  </div>
{/if}
