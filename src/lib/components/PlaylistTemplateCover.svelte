<!--
  @component
  Merged playlist cover: seeded layered-ellipse gradient backdrop, CoverStack
  centered over the gradient (when covers are available), and a double-sized
  category icon in the top-left corner.
-->
<script lang="ts">
  import { ellipseGradientDataUri } from "../utils/ellipseGradient";
  import {
    getPlaylistCardTheme,
    getPlaylistGradientColors,
    type PlaylistCardThemeKind,
  } from "../utils/playlistCardTheme";
  import type { CoverStackItem } from "../utils/covers";
  import CoverStack from "./CoverStack.svelte";

  interface Props {
    kind: PlaylistCardThemeKind | "no_genre";
    title?: string;
    seed?: string;
    covers?: CoverStackItem[];
    variant?: "card" | "hero";
    hoverEffect?: boolean;
    class?: string;
  }

  let {
    kind,
    title = "",
    seed = "",
    covers = [],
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
    const effectiveSeed = `${resolvedKind}:${seed || title}`;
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

  {#if covers.length > 0}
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
