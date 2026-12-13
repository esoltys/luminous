<!--
  @component
  Merged playlist cover: seeded layered-ellipse gradient backdrop, either a
  custom cover image or CoverStack centered over the gradient, and a
  double-sized category icon in the top-left corner.
-->
<script lang="ts">
  import { ellipseGradientDataUri } from "../utils/ellipseGradient";
  import {
    getPlaylistCardTheme,
    getPlaylistGradientColors,
    type PlaylistCardThemeKind,
  } from "../utils/playlistCardTheme";
  import type { CoverStackItem } from "../utils/covers";
  import { HOVER_ZOOM } from "../utils/cardAppearance";
  import CoverStack from "./CoverStack.svelte";

  interface Props {
    kind: PlaylistCardThemeKind | "no_genre";
    seed?: string;
    covers?: CoverStackItem[];
    customCoverUrl?: string | null;
    variant?: "card" | "hero";
    hoverEffect?: boolean;
    class?: string;
  }

  let {
    kind,
    seed = "",
    covers = [],
    customCoverUrl = null,
    variant = "card",
    hoverEffect = false,
    class: className = "",
  }: Props = $props();

  let resolvedKind = $derived<PlaylistCardThemeKind>(
    kind === "no_genre" ? "missing_metadata" : kind,
  );
  let theme = $derived(getPlaylistCardTheme(resolvedKind));
  let KindIcon = $derived(theme.icon);

  let backgroundUri = $derived.by(() => {
    const effectiveSeed = `${resolvedKind}:${seed}`;
    const colors = getPlaylistGradientColors(resolvedKind, effectiveSeed);
    return ellipseGradientDataUri({
      seed: effectiveSeed,
      colors,
      size: 360,
      saturation: 120,
    });
  });
</script>

<div
  class="w-full h-full relative isolate pointer-events-none overflow-hidden rounded-[inherit] select-none flex items-center justify-center {className}"
  aria-hidden="true"
  data-testid="playlist-template-cover"
  data-playlist-kind={resolvedKind}
>
  <div
    class="absolute inset-0 bg-cover bg-center"
    style:background-image={`url("${backgroundUri}")`}
    aria-hidden="true"
  ></div>

  {#if customCoverUrl}
    <div class="relative z-10 w-full h-full flex items-center justify-center">
      <div
        class="w-[78%] h-[78%] rounded-[inherit] overflow-hidden border border-brand-border/60 shadow-xl {hoverEffect
          ? HOVER_ZOOM
          : ''}"
      >
        <img
          src={customCoverUrl}
          alt=""
          loading="lazy"
          class="w-full h-full object-cover"
          data-testid="playlist-template-custom-cover"
        />
      </div>
    </div>
  {:else if covers.length > 0}
    <div class="relative z-10 w-full h-full flex items-center justify-center">
      <CoverStack {covers} {hoverEffect} sizeClass="w-[78%] h-[78%]" />
    </div>
  {/if}

  <!-- Double-sized kind glyph in top-left corner -->
  <div class="absolute top-1.5 left-1.5 z-20 pointer-events-none">
    <KindIcon
      class="{variant === 'hero' ? 'w-9 h-9' : 'w-8 h-8'} text-white drop-shadow-md"
      aria-hidden="true"
    />
  </div>
</div>
