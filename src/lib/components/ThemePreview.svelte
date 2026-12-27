<script lang="ts">
  import CoverArt from "./CoverArt.svelte";
  import type { ThemeColors } from "../stores/theme.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { isLiveSong, type Song } from "../types";
  import { songCoverSeed } from "../utils/covers";

  interface Props {
    colors: ThemeColors;
    /** The song whose cover the colors came from, shown beside them. */
    song?: Song | null;
    caption?: string;
  }

  let { colors, song, caption }: Props = $props();

  // Same order as the Theme Builder's color fields.
  const SWATCHES = [
    ["bg-main", "settings.mainViewLabel"],
    ["bg-sidebar", "settings.sidebarLabel"],
    ["bg-playerbar", "settings.playerBarLabel"],
    ["color-accent", "settings.accentLabel"],
    ["color-accent-hover", "settings.accentHoverLabel"],
    ["color-border", "settings.bordersLabel"],
  ] as const;
</script>

<div class="flex items-center gap-3 w-full">
  {#if song}
    <div class="w-20 h-20 shrink-0 rounded-lg overflow-hidden">
      <CoverArt
        songId={song.id}
        seed={songCoverSeed(song)}
        artEmbedded={song.art_embedded}
        artAutomatic={song.art_automatic}
        artManual={song.art_manual}
        contain={isLiveSong(song)}
        sizeClass="w-full h-full"
      />
    </div>
  {/if}
  <div class="flex-1 min-w-0 flex flex-col gap-3">
    <div
      class="flex gap-0.5 w-full h-8 rounded-lg overflow-hidden border border-brand-border/40 bg-black/10"
    >
      {#each SWATCHES as [key, label] (key)}
        <div class="flex-1" style="background-color: {colors[key]}" title={i18n.t(label)}></div>
      {/each}
    </div>
    {#if caption}
      <span class="text-xs text-brand-text-secondary leading-relaxed">{caption}</span>
    {/if}
  </div>
</div>
