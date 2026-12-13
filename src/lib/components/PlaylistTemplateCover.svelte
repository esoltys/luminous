<!--
  @component
  Reactive dynamic cover for playlists and auto-playlists. Renders a seeded
  layered-ellipse gradient backdrop with a category-specific editorial motif
  and the playlist title in app typography (no footnotes, no corner chips).
-->
<script lang="ts">
  import { ellipseGradientDataUri } from "../utils/ellipseGradient";
  import {
    getPlaylistCardTheme,
    getPlaylistGradientColors,
    type PlaylistCardThemeKind,
  } from "../utils/playlistCardTheme";
  import { HOVER_ZOOM } from "../utils/cardAppearance";

  interface Props {
    kind: PlaylistCardThemeKind | "no_genre";
    title: string;
    seed?: string;
    variant?: "card" | "hero";
    hoverEffect?: boolean;
    class?: string;
  }

  let {
    kind,
    title,
    seed = "",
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

  // Subtle decorative motif family per playlist kind.
  let motif = $derived.by(() => {
    switch (resolvedKind) {
      case "decade":
        return "editorial";
      case "bpm":
        return "waveform";
      case "country":
      case "language":
        return "orbital";
      case "smart":
      case "daypart":
        return "rays";
      default:
        return "rings";
    }
  });
</script>

<div
  class="w-full h-full relative isolate pointer-events-none overflow-hidden rounded-[inherit] select-none {className}"
  aria-hidden="true"
  data-testid="playlist-template-cover"
  data-playlist-kind={resolvedKind}
>
  <div
    class="absolute inset-0 bg-cover bg-center {hoverEffect ? HOVER_ZOOM : ''}"
    style:background-image={`url("${backgroundUri}")`}
    aria-hidden="true"
  ></div>

  <!-- Category-specific editorial graphic accent -->
  <svg
    viewBox="0 0 200 200"
    class="absolute inset-0 w-full h-full pointer-events-none"
    aria-hidden="true"
  >
    {#if motif === "editorial"}
      <line x1="0" y1="54" x2="200" y2="54" stroke="white" stroke-opacity="0.16" stroke-width="1" />
      <line
        x1="142"
        y1="0"
        x2="142"
        y2="200"
        stroke="white"
        stroke-opacity="0.12"
        stroke-width="1"
      />
      <circle
        cx="142"
        cy="54"
        r="38"
        fill="none"
        stroke="white"
        stroke-opacity="0.14"
        stroke-width="1"
      />
    {:else if motif === "waveform"}
      <g fill="white" fill-opacity="0.16">
        <rect x="28" y="82" width="6" height="28" rx="3" />
        <rect x="42" y="64" width="6" height="64" rx="3" />
        <rect x="56" y="74" width="6" height="44" rx="3" />
        <rect x="70" y="48" width="6" height="96" rx="3" />
        <rect x="84" y="68" width="6" height="56" rx="3" />
        <rect x="98" y="54" width="6" height="84" rx="3" />
        <rect x="112" y="76" width="6" height="40" rx="3" />
        <rect x="126" y="60" width="6" height="72" rx="3" />
        <rect x="140" y="78" width="6" height="36" rx="3" />
        <rect x="154" y="70" width="6" height="52" rx="3" />
      </g>
    {:else if motif === "orbital"}
      <ellipse
        cx="136"
        cy="68"
        rx="68"
        ry="28"
        transform="rotate(-24 136 68)"
        fill="none"
        stroke="white"
        stroke-opacity="0.18"
        stroke-width="1.25"
      />
      <ellipse
        cx="136"
        cy="68"
        rx="46"
        ry="46"
        fill="none"
        stroke="white"
        stroke-opacity="0.12"
        stroke-width="1"
      />
    {:else if motif === "rays"}
      <g stroke="white" stroke-opacity="0.15" stroke-width="1">
        <line x1="150" y1="46" x2="200" y2="12" />
        <line x1="150" y1="46" x2="200" y2="46" />
        <line x1="150" y1="46" x2="196" y2="88" />
        <line x1="150" y1="46" x2="112" y2="0" />
        <line x1="150" y1="46" x2="78" y2="28" />
      </g>
      <circle cx="150" cy="46" r="18" fill="white" fill-opacity="0.08" />
    {:else}
      <circle
        cx="154"
        cy="48"
        r="56"
        fill="none"
        stroke="white"
        stroke-opacity="0.13"
        stroke-width="1.25"
      />
      <circle
        cx="154"
        cy="48"
        r="34"
        fill="none"
        stroke="white"
        stroke-opacity="0.16"
        stroke-width="1"
      />
    {/if}
  </svg>

  <!-- Legibility scrim -->
  <div
    class="absolute inset-0 bg-gradient-to-t from-black/80 via-black/25 to-transparent pointer-events-none"
    aria-hidden="true"
  ></div>

  <!-- Kind glyph (top-left, borderless) + Title (bottom-left, app font styling) -->
  <div class="relative z-[1] w-full h-full flex flex-col justify-between p-3.5">
    <div class="flex items-start">
      <KindIcon class="w-4 h-4 text-white drop-shadow-sm" aria-hidden="true" />
    </div>
    <span
      dir="auto"
      class="font-bold text-white text-start leading-tight drop-shadow-sm line-clamp-3 {variant ===
      'hero'
        ? 'text-lg'
        : 'text-sm @sm:text-base'}"
    >
      {title}
    </span>
  </div>
</div>
