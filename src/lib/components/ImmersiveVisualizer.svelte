<script lang="ts">
  import { songCoverSeed } from "../utils/covers";
  import { i18n } from "../stores/i18n.svelte";
  import { immersiveDock } from "../stores/immersiveDock.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { salmonRunScore } from "../stores/salmonRunScore.svelte";
  import { visualizerStore } from "../stores/visualizer.svelte";
  import { windowLayoutStore } from "../stores/windowLayout.svelte";
  import { isLiveSong } from "../types";
  import CoverArt from "./CoverArt.svelte";
  import SalmonRunWinner from "./SalmonRunWinner.svelte";
  import VisualizerCanvas from "./VisualizerCanvas.svelte";
  import VisualizerPresetMenu from "./VisualizerPresetMenu.svelte";
  import VisualizerVariantPicker from "./VisualizerVariantPicker.svelte";

  let { active = true }: { active?: boolean } = $props();

  let detailsHeight = $state(0);
  // Flex rows follow the reading direction but the canvas never mirrors, so a preset's physical
  // `headerSide` reverses the row only when it differs from the reading-start side.
  let startSide = $derived(i18n.isRtl ? "right" : "left");
  let headerSide = $derived(visualizerStore.preset.headerSide ?? startSide);
  let mirrorHeader = $derived(headerSide !== startSide);
  let presetMenu = $state<{ x: number; y: number } | null>(null);

  function openPresetMenu(e: MouseEvent) {
    if (!visualizerStore.canSwitch) return;
    e.preventDefault();
    presetMenu = { x: e.clientX, y: e.clientY };
  }
  // The format chip the cover button shows, which its accessible name has to include.
  let coverFormat = $state<string | null>(null);
</script>

<!-- Full-bleed immersive stage: all presets render edge-to-edge without a card
     background so graphics float over the ambient backdrop, while the song header
     and floating PlayerBar dock layer on top. -->
<div data-testid="immersive-visualizer" class="@container relative z-10 w-full h-full">
  <!-- Visualizer stage: fills the entire window; right-click lists the presets -->
  <div
    data-testid="immersive-visualizer-stage"
    oncontextmenu={openPresetMenu}
    role="presentation"
    class="absolute inset-0 z-0 flex items-center justify-center"
  >
    <VisualizerCanvas
      preset={visualizerStore.preset}
      size="full"
      {active}
      testId="immersive-visualizer-canvas"
      class="w-full h-full block"
    />
  </div>

  {#if playerStore.currentSong}
    <!-- Floating Song Context Header: overlays the top corner on the preset's `headerSide`
         (the reading-start corner by default). The wrapper passes pointer events through to the
         stage except on the cover button and selectable metadata lines, so right-click preset
         selection works anywhere else. -->
    <div
      data-testid="immersive-visualizer-header"
      data-side={headerSide}
      class="relative z-10 pointer-events-none flex {mirrorHeader
        ? 'flex-row-reverse text-end'
        : ''} items-end gap-4 pt-8 px-4 xs:px-8 @3xl:px-10 @6xl:px-14"
    >
      <button
        type="button"
        onclick={() => windowLayoutStore.toggleImmersiveMode("cover")}
        title={i18n.t("playerBar.immersiveTitle", {}, "Immersive mode")}
        aria-label={[i18n.t("playerBar.immersiveTitle", {}, "Immersive mode"), coverFormat]
          .filter(Boolean)
          .join(", ")}
        style={detailsHeight > 0
          ? `width: ${detailsHeight}px; height: ${detailsHeight}px;`
          : undefined}
        class="pointer-events-auto w-16 h-16 @3xl:w-[4.5rem] @3xl:h-[4.5rem] rounded-xl overflow-hidden border border-brand-border/50 bg-brand-sidebar flex-shrink-0 shadow-md hover:scale-105 active:scale-95 transition-transform duration-200 focus:outline-hidden focus-visible:ring-2 focus-visible:ring-brand-accent"
      >
        <CoverArt
          songId={playerStore.currentSong.id}
          artEmbedded={playerStore.currentSong.art_embedded}
          artAutomatic={playerStore.currentSong.art_automatic}
          artManual={playerStore.currentSong.art_manual}
          format={playerStore.currentSong.filetype}
          onFormatShown={(label) => (coverFormat = label)}
          sizeClass="w-full h-full"
          contain={isLiveSong(playerStore.currentSong)}
        />
      </button>

      <div class="flex flex-col min-w-0 flex-1">
        <div
          bind:clientHeight={detailsHeight}
          data-testid="immersive-visualizer-song-details"
          class="flex flex-col min-w-0 {mirrorHeader ? 'items-end' : 'items-start'}"
        >
          <h1
            class="pointer-events-auto max-w-full text-2xl @3xl:text-3xl @5xl:text-4xl font-heading font-bold text-brand-text-primary leading-none -mt-[0.12em] pb-[0.2em] -mb-[0.2em] tracking-tight truncate select-text"
          >
            {playerStore.currentSongDisplayTitle}
          </h1>
          {#if playerStore.currentSong.album?.trim()}
            <p
              class="pointer-events-auto max-w-full mt-1.5 text-sm @3xl:text-base @5xl:text-lg text-brand-text-secondary font-semibold leading-tight truncate select-text"
            >
              {playerStore.currentSong.album}
            </p>
          {/if}
          <p
            class="pointer-events-auto max-w-full {playerStore.currentSong.album?.trim()
              ? 'mt-1'
              : 'mt-1.5'} text-xs @3xl:text-sm @5xl:text-base text-brand-text-secondary font-medium leading-none pb-[0.2em] -mb-[0.2em] truncate select-text"
          >
            {playerStore.currentSongDisplaySubtitle}
          </p>
        </div>
      </div>
    </div>
  {/if}

  <!-- Unmounted while the stage is hidden: its list is portalled out and would stay behind. -->
  {#if active && visualizerStore.preset.variants}
    <!-- In the top corner the song header leaves free. It stays when the player dock hides. -->
    <div class="absolute top-8 z-10 {headerSide === 'right' ? 'left-4' : 'right-4'}">
      <VisualizerVariantPicker variants={visualizerStore.preset.variants} />
    </div>
  {/if}

  {#if visualizerStore.preset.id === "salmon-run"}
    <div
      data-testid="salmon-run-overlay"
      class="pointer-events-none absolute left-1/2 -translate-x-1/2 z-10 flex flex-col items-center transition-[bottom] duration-200 ease-out {immersiveDock.isHidden
        ? 'bottom-6'
        : 'bottom-28'}"
    >
      {#if salmonRunScore.winner}
        <SalmonRunWinner winner={salmonRunScore.winner} />
      {/if}
      <div
        data-testid="salmon-run-scoreboard"
        class="rounded-full border border-brand-border/40 bg-brand-sidebar/85 px-3 py-1 text-xs font-medium text-brand-text-secondary tabular-nums shadow-sm backdrop-blur-sm whitespace-nowrap"
      >
        {i18n.t(
          "visualizers.salmonRunScoreboard",
          { salmon: salmonRunScore.salmon, bears: salmonRunScore.bears },
          "Salmon {salmon} • Bears {bears}",
        )}
      </div>
    </div>
  {/if}
</div>

{#if presetMenu}
  <VisualizerPresetMenu x={presetMenu.x} y={presetMenu.y} onClose={() => (presetMenu = null)} />
{/if}
