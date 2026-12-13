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

  // Deterministic variation so cards of the same kind don't share identical line art.
  let artVariant = $derived.by(() => {
    const s = `${resolvedKind}:${seed || title}`;
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) {
      h ^= s.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return (h >>> 0) % 3;
  });

  // Category-specific graphic motif family.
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
        return "prism";
      case "daypart":
        return "horizon";
      case "genre":
      case "artist_tag":
        return "vinyl";
      default:
        return "bauhaus";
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

  <!-- Category-specific layered geometric art -->
  <svg
    viewBox="0 0 200 200"
    class="absolute inset-0 w-full h-full pointer-events-none"
    aria-hidden="true"
  >
    {#if motif === "editorial"}
      <g transform="rotate({artVariant * 90} 100 100)">
        <path d="M 100 16 A 84 84 0 0 1 184 100 L 100 100 Z" fill="white" fill-opacity="0.12" />
        <circle cx="142" cy="58" r="24" fill="white" fill-opacity="0.09" />
        <line
          x1="0"
          y1="100"
          x2="200"
          y2="100"
          stroke="white"
          stroke-opacity="0.26"
          stroke-width="1.5"
        />
        <line
          x1="100"
          y1="0"
          x2="100"
          y2="200"
          stroke="white"
          stroke-opacity="0.2"
          stroke-width="1.25"
        />
        <circle cx="100" cy="100" r="6" fill="white" fill-opacity="0.35" />
      </g>
    {:else if motif === "waveform"}
      {@const heights =
        artVariant === 0
          ? [24, 52, 38, 76, 48, 86, 40, 66, 32, 54, 28]
          : artVariant === 1
            ? [40, 28, 64, 44, 82, 56, 70, 34, 58, 42, 24]
            : [20, 44, 68, 36, 60, 88, 52, 42, 74, 30, 46]}
      <line
        x1="20"
        y1="104"
        x2="180"
        y2="104"
        stroke="white"
        stroke-opacity="0.22"
        stroke-width="1.25"
      />
      {#each heights as h, i}
        <rect
          x={24 + i * 14}
          y={104 - h / 2}
          width="7"
          height={h}
          rx="3.5"
          fill="white"
          fill-opacity={i % 2 === 0 ? "0.26" : "0.15"}
        />
      {/each}
    {:else if motif === "orbital"}
      {@const tilt = artVariant === 0 ? -26 : artVariant === 1 ? 22 : -12}
      <circle cx="136" cy="70" r="40" fill="white" fill-opacity="0.08" />
      <circle
        cx="136"
        cy="70"
        r="40"
        fill="none"
        stroke="white"
        stroke-opacity="0.26"
        stroke-width="1.5"
      />
      <ellipse
        cx="136"
        cy="70"
        rx="74"
        ry="24"
        transform="rotate({tilt} 136 70)"
        fill="none"
        stroke="white"
        stroke-opacity="0.32"
        stroke-width="1.5"
      />
      <ellipse
        cx="136"
        cy="70"
        rx="22"
        ry="40"
        transform="rotate({tilt * 0.5} 136 70)"
        fill="none"
        stroke="white"
        stroke-opacity="0.18"
        stroke-width="1.25"
      />
      <circle cx="80" cy="100" r="4" fill="white" fill-opacity="0.45" />
    {:else if motif === "prism"}
      {@const rot = artVariant * 30}
      <g transform="rotate({rot} 138 66)">
        <polygon points="138,16 184,92 92,92" fill="white" fill-opacity="0.1" />
        <polygon
          points="138,16 184,92 92,92"
          fill="none"
          stroke="white"
          stroke-opacity="0.28"
          stroke-width="1.5"
        />
        <polygon
          points="138,108 172,50 104,50"
          fill="none"
          stroke="white"
          stroke-opacity="0.2"
          stroke-width="1.25"
        />
      </g>
      <circle cx="138" cy="66" r="10" fill="white" fill-opacity="0.22" />
    {:else if motif === "horizon"}
      {@const sunX = artVariant === 0 ? 136 : artVariant === 1 ? 100 : 150}
      <circle cx={sunX} cy="72" r="34" fill="white" fill-opacity="0.13" />
      <circle
        cx={sunX}
        cy="72"
        r="52"
        fill="none"
        stroke="white"
        stroke-opacity="0.22"
        stroke-width="1.25"
      />
      <path d="M 0 98 Q 100 76 200 98 L 200 200 L 0 200 Z" fill="white" fill-opacity="0.06" />
      <path
        d="M 0 98 Q 100 76 200 98"
        fill="none"
        stroke="white"
        stroke-opacity="0.3"
        stroke-width="1.5"
      />
    {:else if motif === "vinyl"}
      {@const cx = artVariant === 0 ? 156 : artVariant === 1 ? 142 : 164}
      {@const cy = artVariant === 0 ? 52 : artVariant === 1 ? 68 : 40}
      <circle {cx} {cy} r="68" fill="white" fill-opacity="0.07" />
      <circle
        {cx}
        {cy}
        r="68"
        fill="none"
        stroke="white"
        stroke-opacity="0.24"
        stroke-width="1.5"
      />
      <circle
        {cx}
        {cy}
        r="50"
        fill="none"
        stroke="white"
        stroke-opacity="0.2"
        stroke-width="1.25"
      />
      <circle
        {cx}
        {cy}
        r="32"
        fill="none"
        stroke="white"
        stroke-opacity="0.28"
        stroke-width="1.5"
      />
      <circle {cx} {cy} r="14" fill="white" fill-opacity="0.22" />
    {:else}
      {@const shift = artVariant * 18}
      <circle cx={148 - shift} cy={52 + shift * 0.5} r="46" fill="white" fill-opacity="0.11" />
      <circle
        cx={148 - shift}
        cy={52 + shift * 0.5}
        r="62"
        fill="none"
        stroke="white"
        stroke-opacity="0.24"
        stroke-width="1.5"
      />
      <rect
        x={96 - shift}
        y={24 + shift}
        width="64"
        height="64"
        rx="14"
        transform="rotate({18 + artVariant * 20} {128 - shift} {56 + shift})"
        fill="none"
        stroke="white"
        stroke-opacity="0.22"
        stroke-width="1.5"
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
      <KindIcon
        class="{variant === 'hero' ? 'w-9 h-9' : 'w-8 h-8'} text-white drop-shadow-sm"
        aria-hidden="true"
      />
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
