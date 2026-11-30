<script lang="ts">
  import type { Snippet } from "svelte";
  import { CaretDownIcon } from "phosphor-svelte";
  import { navigationStore, type SidebarSection } from "../stores/navigation.svelte";
  import { slide } from "../utils/motion";
  import { SIDEBAR_SECTION_BUTTON_CLASS, SIDEBAR_SUB_TREE_CLASS } from "../utils/sidebarNav";

  let {
    section,
    label,
    showSubItems,
    children,
  }: {
    section: SidebarSection;
    label: string;
    showSubItems: boolean;
    children: Snippet;
  } = $props();

  const expanded = $derived(navigationStore.isSectionExpanded(section));
</script>

<button
  type="button"
  aria-expanded={expanded}
  data-testid="sidebar-section-{section}"
  onclick={() => navigationStore.toggleSection(section)}
  class={SIDEBAR_SECTION_BUTTON_CLASS}
>
  <span class="truncate">{label}</span>
  <CaretDownIcon
    class="w-3 h-3 shrink-0 transition-transform duration-150 {expanded ? '' : '-rotate-90'}"
  />
</button>

<!-- Keep showSubItems and expanded in separate {#if} blocks: local transition:slide
     plays only when the inner block toggles (clicking the heading), while toggling
     showSubItems (collapsing/expanding the whole sidebar rail) stays an instant pop. -->
{#if showSubItems}
  {#if expanded}
    <div class={SIDEBAR_SUB_TREE_CLASS} transition:slide={{ duration: 150 }}>
      {@render children()}
    </div>
  {/if}
{/if}
