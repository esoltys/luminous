<script lang="ts">
  import { CaretRightIcon as ChevronRight } from "phosphor-svelte";
  import type { Snippet } from "svelte";
  import type { CollectionViewMode } from "../stores/prefs.svelte";
  import { COLLECTION_GRID_CLASS } from "../utils/viewMode";
  import ViewModeToggle from "./ViewModeToggle.svelte";

  interface Props {
    title?: string;
    headerExtra?: Snippet;
    /** When provided, the title becomes a clickable button that navigates to
     * the category's full expanded view (see #169). */
    onHeaderClick?: () => void;
    /** Cards or rows layout; the grid tracks follow it. */
    viewMode?: CollectionViewMode;
    /** When provided, a Cards/Compact/Rows toggle appears in the header. Omit it on
     * sections that share a mode with a sibling that owns the toggle. */
    onViewModeChange?: (mode: CollectionViewMode) => void;
    /** Overrides the default grid track/gap classes for sections with wider text-only items. */
    gridClass?: string;
    /** Items for the current layout; each must fill its grid cell (`w-full`, and `h-full` to match the equalized `auto-rows-fr` row height). */
    children: Snippet<[CollectionViewMode]>;
  }

  let {
    title,
    headerExtra,
    onHeaderClick,
    viewMode = "cards",
    onViewModeChange,
    gridClass,
    children,
  }: Props = $props();
</script>

<!-- A titled grid of cards or rows. The column count follows the container's
     width (sidebar and right panel included), matching the Albums and Artists
     grids in CollectionView, so callers never size items or handle overflow. -->
<div class="space-y-4">
  {#if title || headerExtra || onViewModeChange}
    <div class="flex items-center gap-4 min-h-[32px]">
      {#if title && onHeaderClick}
        <button
          type="button"
          onclick={onHeaderClick}
          class="group flex items-center gap-1 text-xl font-semibold text-brand-text-primary hover:text-brand-accent-text transition-colors"
        >
          {title}
          <ChevronRight
            class="w-5 h-5 opacity-0 group-hover:opacity-100 transition-opacity rtl:rotate-180"
          />
        </button>
      {:else if title}
        <h2 class="text-xl font-semibold text-brand-text-primary">{title}</h2>
      {/if}
      {#if headerExtra}
        {@render headerExtra()}
      {/if}
      {#if onViewModeChange}
        <div class="ms-auto">
          <ViewModeToggle mode={viewMode} onchange={onViewModeChange} />
        </div>
      {/if}
    </div>
  {/if}

  <div
    class="grid auto-rows-fr {gridClass ?? COLLECTION_GRID_CLASS[viewMode]}"
    data-testid="card-section-grid"
  >
    {@render children(viewMode)}
  </div>
</div>
