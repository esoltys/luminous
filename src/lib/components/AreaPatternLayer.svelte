<script lang="ts">
  import { themeStore } from "../stores/theme.svelte";
  import type { AppArea } from "../stores/addons.svelte";

  /**
   * Renders a repeating pattern/texture layer for an app layout area when the
   * active Store add-on defines `areaBackgrounds[area]`. Pointer-events-none so
   * it sits behind foreground controls without affecting interaction.
   */
  let { area, rounded = false }: { area: AppArea; rounded?: boolean } = $props();

  let style = $derived(themeStore.areaBackgroundStyle(area));
</script>

{#if style}
  <div
    class="pointer-events-none absolute inset-0 z-0 overflow-hidden {rounded
      ? 'rounded-[inherit]'
      : ''}"
    aria-hidden="true"
    data-area-pattern={area}
    {style}
  ></div>
{/if}
