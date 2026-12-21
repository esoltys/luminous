<!--
  @component
  Merged playlist cover: seeded layered-ellipse gradient backdrop, either a
  custom cover image or CoverStack centered over the gradient, and a
  double-sized category icon in the top-left corner (the kind's, or a `glyph` override).
-->
<script lang="ts">
  import type { Component } from "svelte";
  import { ellipseGradientDataUri } from "../utils/ellipseGradient";
  import {
    getPlaylistGradientColors,
    type PlaylistCardThemeKind,
  } from "../utils/playlistCardTheme";
  import type { CoverStackItem } from "../utils/covers";
  import { HOVER_ZOOM } from "../utils/cardAppearance";
  import CoverStack from "./CoverStack.svelte";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";

  interface Props {
    kind: PlaylistCardThemeKind | "no_genre";
    seed?: string;
    covers?: CoverStackItem[];
    customCoverUrl?: string | null;
    countryCode?: string | null;
    variant?: "card" | "hero";
    hoverEffect?: boolean;
    class?: string;
    /** Replaces the kind glyph in the corner (radio, file-backed and conflicted playlists). */
    glyph?: Component<{ class?: string }>;
    glyphTitle?: string;
    /** Controls whether the top-left corner glyph or flag overlay renders. */
    showGlyph?: boolean;
  }

  let {
    kind,
    seed = "",
    covers = [],
    customCoverUrl = null,
    countryCode = null,
    variant = "card",
    hoverEffect = false,
    class: className = "",
    glyph,
    glyphTitle,
    showGlyph = true,
  }: Props = $props();

  let resolvedKind = $derived<PlaylistCardThemeKind>(
    kind === "no_genre" ? "missing_metadata" : kind,
  );

  let glyphSizeClass = $derived(variant === "hero" ? "w-9 h-9" : "w-8 h-8");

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

  {#if customCoverUrl || covers.length > 0}
    <div class="relative z-10 w-full h-full flex items-center justify-center">
      {#if customCoverUrl}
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
      {:else}
        <CoverStack {covers} {hoverEffect} sizeClass="w-[78%] h-[78%]" />
      {/if}
    </div>
  {/if}

  {#if showGlyph}
    <!-- Double-sized glyph in the top-left corner: the card's override (radio, file, conflict),
         else the kind glyph (or circular country flag). -->
    <!-- The cover ignores pointer events, so only a glyph with a tooltip takes them back. -->
    <div
      class="absolute top-1 left-1 z-20 {glyphTitle ? '' : 'pointer-events-none'}"
      title={glyphTitle}
      data-testid={glyph ? "playlist-corner-glyph" : undefined}
    >
      {#if glyph}
        {const Glyph = $derived(glyph)}
        <Glyph class="{glyphSizeClass} text-white drop-shadow-md" />
      {:else}
        <PlaylistKindIcon
          kind={resolvedKind}
          {countryCode}
          sizeClass={glyphSizeClass}
          variant="overlay"
          flagTestId="playlist-template-country-flag"
        />
      {/if}
    </div>
  {/if}
</div>
