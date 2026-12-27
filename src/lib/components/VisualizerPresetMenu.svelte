<script lang="ts">
  /**
   * Right-click menu for choosing a visualizer: each preset with a still thumbnail drawn by
   * the preset itself (its mini instance in preview mode, so it matches the playbar slot),
   * and the current one checked.
   */
  import { onMount } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { visualizerStore } from "../stores/visualizer.svelte";
  import { prepareCanvas2d } from "../visualizers/canvas";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";

  interface Props {
    x: number;
    y: number;
    onClose: () => void;
  }

  let { x, y, onClose }: Props = $props();

  // Wider than other menus: each row carries a thumbnail as well as the name.
  const MENU_WIDTH_PX = 288;

  const thumbnails: (HTMLCanvasElement | null)[] = $state([]);

  // Drawn when the menu opens, and again for a thumbnail that had to load first. Thumbnails are
  // still images, so nothing animates here.
  onMount(() => {
    const colors = themeStore.resolvedColors;
    visualizerStore.presets.forEach((preset, i) => {
      const target = prepareCanvas2d(thumbnails[i] ?? null);
      if (!target) return;
      const instance = preset.create("mini");
      instance.setTheme(colors);
      const draw = () =>
        instance.render(target.ctx, target.width, target.height, {
          reducedMotion: true,
          preview: true,
        });
      draw();
      void instance.loaded?.then(draw);
    });
  });

  function choose(id: string) {
    visualizerStore.select(id);
    onClose();
  }
</script>

<ContextMenu {x} {y} {onClose} widthPx={MENU_WIDTH_PX}>
  <div class="label-heading px-3 pt-0.5 pb-1.5 text-brand-text-secondary" role="presentation">
    {i18n.t("visualizers.menuTitle", {}, "Visualizer")}
  </div>
  {#each visualizerStore.presets as preset, i (preset.id)}
    {const selected = $derived(preset.id === visualizerStore.preset.id)}
    <ContextMenuItem
      radio
      truncate
      checked={selected}
      label={i18n.t(preset.labelKey)}
      data-testid="visualizer-preset-option"
      data-preset={preset.id}
      onclick={() => choose(preset.id)}
    >
      {#snippet leading()}
        <canvas
          bind:this={thumbnails[i]}
          aria-hidden="true"
          class="w-16 h-5 shrink-0 rounded-sm bg-brand-sidebar/60"
        ></canvas>
      {/snippet}
    </ContextMenuItem>
  {/each}
</ContextMenu>
