<script lang="ts">
  import { CaretDownIcon } from "phosphor-svelte";
  import { navigationStore, type SidebarSection } from "../stores/navigation.svelte";
  import { SIDEBAR_SECTION_BUTTON_CLASS } from "../utils/sidebarNav";

  let {
    section,
    label,
  }: {
    section: SidebarSection;
    label: string;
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
