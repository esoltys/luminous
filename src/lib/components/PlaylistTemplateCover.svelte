<!--
  @component
  Reactive dynamic cover for playlists and auto-playlists. Renders a seeded
  layered-ellipse gradient backdrop with abstract geometric linework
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

  // Deterministic abstract composition index + orientation so every card looks distinct.
  let artHash = $derived.by(() => {
    const s = `${resolvedKind}:${seed || title}`;
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) {
      h ^= s.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return h >>> 0;
  });

  let composition = $derived(artHash % 6);
  let flipX = $derived((artHash >>> 3) % 2 === 1);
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

  <!-- Abstract graphic linework varying stroke weight, dash style, curves, and repetition -->
  <svg
    viewBox="0 0 200 200"
    class="absolute inset-0 w-full h-full pointer-events-none"
    aria-hidden="true"
  >
    <g transform={flipX ? "translate(200 0) scale(-1 1)" : undefined}>
      {#if composition === 0}
        <!-- Cascading sweeping ribbons with progressive weights and dashed echo -->
        <path
          d="M 40 -10 C 90 50, 140 20, 215 75"
          fill="none"
          stroke="white"
          stroke-opacity="0.34"
          stroke-width="3.2"
          stroke-linecap="round"
        />
        <path
          d="M 56 -10 C 102 60, 146 36, 215 95"
          fill="none"
          stroke="white"
          stroke-opacity="0.24"
          stroke-width="1.6"
        />
        <path
          d="M 72 -10 C 114 70, 152 52, 215 115"
          fill="none"
          stroke="white"
          stroke-opacity="0.28"
          stroke-width="1.2"
          stroke-dasharray="4 5"
        />
        <path
          d="M 88 -10 C 126 80, 158 68, 215 135"
          fill="none"
          stroke="white"
          stroke-opacity="0.18"
          stroke-width="0.8"
        />
        <path
          d="M 104 -10 C 138 90, 164 84, 215 155"
          fill="none"
          stroke="white"
          stroke-opacity="0.22"
          stroke-width="2.2"
          stroke-linecap="round"
        />
      {:else if composition === 1}
        <!-- Eccentric concentric ripples with mixed weights and dash rhythm -->
        <circle cx="152" cy="52" r="22" fill="white" fill-opacity="0.12" />
        <circle
          cx="152"
          cy="52"
          r="22"
          fill="none"
          stroke="white"
          stroke-opacity="0.38"
          stroke-width="2.5"
        />
        <circle
          cx="146"
          cy="56"
          r="40"
          fill="none"
          stroke="white"
          stroke-opacity="0.26"
          stroke-width="1.2"
          stroke-dasharray="6 4"
        />
        <circle
          cx="138"
          cy="62"
          r="60"
          fill="none"
          stroke="white"
          stroke-opacity="0.22"
          stroke-width="3.5"
        />
        <circle
          cx="130"
          cy="68"
          r="84"
          fill="none"
          stroke="white"
          stroke-opacity="0.16"
          stroke-width="0.9"
        />
        <circle
          cx="122"
          cy="74"
          r="108"
          fill="none"
          stroke="white"
          stroke-opacity="0.2"
          stroke-width="1.5"
          stroke-dasharray="2 6"
        />
      {:else if composition === 2}
        <!-- Diagonal rhythmic bars of varied thickness + intersecting fine arc -->
        <g stroke="white" stroke-linecap="round">
          <line x1="128" y1="-8" x2="212" y2="76" stroke-opacity="0.28" stroke-width="6" />
          <line x1="106" y1="-8" x2="212" y2="98" stroke-opacity="0.2" stroke-width="2" />
          <line x1="84" y1="-8" x2="212" y2="120" stroke-opacity="0.3" stroke-width="4" />
          <line
            x1="62"
            y1="-8"
            x2="212"
            y2="142"
            stroke-opacity="0.22"
            stroke-width="1.2"
            stroke-dasharray="5 5"
          />
          <line x1="40" y1="-8" x2="212" y2="164" stroke-opacity="0.15" stroke-width="1" />
        </g>
        <path
          d="M 80 140 A 90 90 0 0 1 190 20"
          fill="none"
          stroke="white"
          stroke-opacity="0.32"
          stroke-width="1.8"
        />
      {:else if composition === 3}
        <!-- Bold S-curve + dotted parallel echo + hairline chord -->
        <path
          d="M 10 115 C 65 40, 125 145, 205 30"
          fill="none"
          stroke="white"
          stroke-opacity="0.34"
          stroke-width="4.5"
          stroke-linecap="round"
        />
        <path
          d="M 10 128 C 65 53, 125 158, 205 43"
          fill="none"
          stroke="white"
          stroke-opacity="0.28"
          stroke-width="1.8"
          stroke-dasharray="2 7"
          stroke-linecap="round"
        />
        <path
          d="M 10 102 C 65 27, 125 132, 205 17"
          fill="none"
          stroke="white"
          stroke-opacity="0.18"
          stroke-width="1"
        />
        <line
          x1="0"
          y1="72"
          x2="200"
          y2="72"
          stroke="white"
          stroke-opacity="0.14"
          stroke-width="0.9"
        />
      {:else if composition === 4}
        <!-- Repeated nested geometric arches with alternating solid/dashed strokes -->
        <path
          d="M 88 190 L 88 78 A 56 56 0 0 1 200 78"
          fill="white"
          fill-opacity="0.06"
          stroke="white"
          stroke-opacity="0.3"
          stroke-width="3"
        />
        <path
          d="M 104 190 L 104 82 A 40 40 0 0 1 184 82 L 184 190"
          fill="none"
          stroke="white"
          stroke-opacity="0.24"
          stroke-width="1.4"
          stroke-dasharray="5 4"
        />
        <path
          d="M 120 190 L 120 86 A 24 24 0 0 1 168 86 L 168 190"
          fill="none"
          stroke="white"
          stroke-opacity="0.34"
          stroke-width="2"
        />
        <path
          d="M 72 190 L 72 74 A 72 72 0 0 1 216 74"
          fill="none"
          stroke="white"
          stroke-opacity="0.16"
          stroke-width="1"
        />
      {:else}
        <!-- Intersecting swept arcs + subtle dot matrix -->
        <g fill="white" fill-opacity="0.28">
          {#each [0, 1, 2, 3] as row}
            {#each [0, 1, 2, 3] as col}
              <circle cx={128 + col * 16} cy={22 + row * 16} r="1.4" />
            {/each}
          {/each}
        </g>
        <path
          d="M 20 -10 Q 110 115 215 65"
          fill="none"
          stroke="white"
          stroke-opacity="0.34"
          stroke-width="3.6"
          stroke-linecap="round"
        />
        <path
          d="M 65 205 Q 115 80 210 10"
          fill="none"
          stroke="white"
          stroke-opacity="0.24"
          stroke-width="1.4"
        />
        <path
          d="M 45 205 Q 98 76 196 0"
          fill="none"
          stroke="white"
          stroke-opacity="0.2"
          stroke-width="1"
          stroke-dasharray="3 5"
        />
      {/if}
    </g>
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
