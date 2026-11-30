<script lang="ts">
  import { playerStore } from "../stores/player.svelte";
  import { onMount, onDestroy } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { acquireSpectrum, listenSpectrum, releaseSpectrum } from "../utils/spectrumEnable";
  import { prefersReducedMotion } from "../utils/motion";
  import {
    DISC_R,
    DOT_R,
    DOT_X,
    DOT_Y,
    HALO_R_RANGE,
    MARK_CENTER,
    MARK_COLORS,
    RING_R,
    RING_WIDTH,
    RING_WIDTH_RANGE,
    SWOOSH_PATH,
    SWOOSH_SWELL,
  } from "../utils/logoMark";

  interface Props {
    size?: "sm" | "md" | "lg" | "xl" | "2xl";
    className?: string;
  }

  let { size = "md", className = "" }: Props = $props();

  const sizeMap = {
    sm: "w-8 h-8",
    md: "w-12 h-12",
    lg: "w-16 h-16",
    xl: "w-20 h-20",
    "2xl": "w-28 h-28",
  };

  let isPulsingEnabled = $state(true);
  let bassIntensity = $state(0);
  let midIntensity = $state(0);
  let coronalIntensity = $state(0);
  // A bass onset (kick) flares the coronal burst, then fades over a few frames.
  let kickIntensity = $state(0);
  // Kept per spectrum event (~33 ms apart): about a 100 ms fade.
  const KICK_DECAY = 0.55;
  const KICK_FLOOR = 0.05;
  let unlisten: (() => void) | null = null;
  // Tracks whether this component currently holds a spectrum acquisition, so
  // onDestroy/togglePulsing release exactly the acquisitions this instance
  // made — never more (double-release) or fewer (a leaked hold that keeps
  // the backend computing spectrum data nobody's listening for anymore).
  let hasAcquiredSpectrum = false;

  // Below this delta, a new intensity reading is visually indistinguishable
  // from the current one, so skipping it saves a style update and compositor
  // frame at up to ~30fps (spectrum-data cadence) during quiet/steady
  // passages without touching how peaks render.
  const INTENSITY_EPSILON = 0.015;
  function settle(current: number, next: number): number {
    return Math.abs(next - current) < INTENSITY_EPSILON ? current : next;
  }

  onMount(async () => {
    const stored = localStorage.getItem("logo_pulsing");
    if (stored !== null) {
      isPulsingEnabled = stored === "true";
    }

    if (isPulsingEnabled) {
      acquireSpectrum();
      hasAcquiredSpectrum = true;
    }

    try {
      unlisten = await listenSpectrum(({ bands, onset }) => {
        if (typeof document !== "undefined" && document.hidden) return;
        if (!isPulsingEnabled) {
          bassIntensity = 0;
          midIntensity = 0;
          coronalIntensity = 0;
          kickIntensity = 0;
          return;
        }
        // Not `settle`d: its small decay steps would hold a fading kick above 0.
        const kick = Math.max(onset, kickIntensity * KICK_DECAY);
        kickIntensity = kick < KICK_FLOOR ? 0 : kick;
        if (bands.length > 0) {
          // Segment and average the 32 spectrum bins into Bass, Mids, and Coronal/Treble
          // to prevent single-bin noise/leakage from driving unrelated components
          const bassAvg = bands.slice(0, 8).reduce((sum, v) => sum + v, 0) / 8;
          const midAvg = bands.slice(8, 20).reduce((sum, v) => sum + v, 0) / 12;
          const coronalAvg = bands.slice(20, 32).reduce((sum, v) => sum + v, 0) / 12;

          // Backend bins already arrive normalized to the frame's own peak
          // (see VisualizerAnalyzer::bands), so only a modest boost is
          // needed for visual punch — a large fixed multiplier here would
          // just re-saturate every band back to the ceiling.
          bassIntensity = settle(bassIntensity, Math.min(1.0, bassAvg * 1.4));
          midIntensity = settle(midIntensity, Math.min(1.0, midAvg * 1.4));
          coronalIntensity = settle(coronalIntensity, Math.min(1.0, coronalAvg * 1.6));
        } else {
          bassIntensity = 0;
          midIntensity = 0;
          coronalIntensity = 0;
        }
      });
    } catch (e) {
      console.error("Failed to listen to spectrum-data in logo:", e);
    }
  });

  onDestroy(() => {
    if (unlisten) unlisten();
    if (hasAcquiredSpectrum) {
      releaseSpectrum();
      hasAcquiredSpectrum = false;
    }
  });

  function togglePulsing() {
    isPulsingEnabled = !isPulsingEnabled;
    localStorage.setItem("logo_pulsing", String(isPulsingEnabled));
    if (!isPulsingEnabled) {
      bassIntensity = 0;
      midIntensity = 0;
      coronalIntensity = 0;
      kickIntensity = 0;
      if (hasAcquiredSpectrum) {
        releaseSpectrum();
        hasAcquiredSpectrum = false;
      }
    } else if (!hasAcquiredSpectrum) {
      acquireSpectrum();
      hasAcquiredSpectrum = true;
    }
  }

  let isPlaying = $derived(playerStore.state === "playing");
  let isResting = $derived(!isPlaying || !isPulsingEnabled);

  // At rest (stopped, paused, or pulsing disabled) the logo is the crisp brand mark
  // (docs/luminous-mark.svg): brand colours, no blur, no glow. Its geometry lives in
  // utils/logoMark.ts.
  //
  // While music plays it follows docs/luminous-mark-reactive.svg, re-targeted to the theme:
  // - Mids drive the ambient glow (accent) and swell the swoosh (accent)
  // - Treble drives the ring (accent-hover)
  // - Bass and kicks (bass onsets) drive the burst halo around the dot

  // Rendering: each blurred element is its own layer whose SVG never changes
  // while playing — its blur is rasterized once — and the audio drives only
  // that layer's CSS transform/opacity, which the GPU compositor applies
  // without repainting. Driving SVG geometry (r, stroke-width) directly made
  // WebKit re-run every feGaussianBlur on the CPU on each spectrum update
  // (up to ~60 times a second with the old 50ms transitions): ~45% of the
  // app's CPU while playing. Radius changes become a scale around the element's
  // center (drawn at a mid-range size so the blur stays close to the
  // original at both extremes); stroke-width changes and the swoosh's swell
  // become a cross-fade between a thin and a thick copy.
  const uid = $props.id();

  // Ambient glow (mid-driven): radius 95–130, drawn at GLOW_BASE_R
  const GLOW_BASE_R = 112;
  let glowScale = $derived((95 + midIntensity * 35) / GLOW_BASE_R);
  let glowOpacity = $derived(0.2 + midIntensity * 0.7);

  // Swoosh (mid-driven): swells, as a plain/stroked cross-fade
  let swooshOpacity = $derived(0.7 + midIntensity * 0.3);

  // Ring (treble-driven): stroke width, as a thin/thick cross-fade
  let ringOpacity = $derived(0.5 + coronalIntensity * 0.5);

  // Burst halo (bass-driven, flared by kicks): radius across HALO_R_RANGE, drawn at
  // its middle. Under reduced motion a kick only brightens it, never grows it.
  const [HALO_R_MIN, HALO_R_MAX] = HALO_R_RANGE;
  const BURST_BASE_R = (HALO_R_MIN + HALO_R_MAX) / 2;
  let burstSize = $derived(
    prefersReducedMotion() ? bassIntensity : Math.max(bassIntensity, kickIntensity),
  );
  let burstScale = $derived((HALO_R_MIN + burstSize * (HALO_R_MAX - HALO_R_MIN)) / BURST_BASE_R);
  let burstOpacity = $derived(0.15 + Math.max(bassIntensity, kickIntensity) * 0.7);

  let maxIntensity = $derived(Math.max(bassIntensity, midIntensity, coronalIntensity));
  let saturationVal = $derived(0.15 + maxIntensity * 2.35);

  const VIEW_BOX = "-40 -40 280 280";
  // The viewBox is -40..240, so the mark's centre sits at 50% and the dot at these
  // percentages of the layer box.
  const BURST_ORIGIN = `${((DOT_X + 40) / 280) * 100}% ${((DOT_Y + 40) / 280) * 100}%`;
</script>

<button
  type="button"
  onclick={togglePulsing}
  class="bg-transparent border-none p-0 focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent rounded-full overflow-hidden isolate"
  title={isPulsingEnabled ? i18n.t("common.disableLogoPulse") : i18n.t("common.enableLogoPulse")}
  aria-label={i18n.t("common.toggleLogoPulsing")}
>
  {#if isResting}
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox={VIEW_BOX}
      class="{sizeMap[size]} {className} select-none"
      aria-hidden="true"
    >
      <circle
        data-part="disc"
        cx={MARK_CENTER}
        cy={MARK_CENTER}
        r={DISC_R}
        fill={MARK_COLORS.disc}
      />
      <circle
        data-part="ring"
        cx={MARK_CENTER}
        cy={MARK_CENTER}
        r={RING_R}
        stroke={MARK_COLORS.ring}
        stroke-width={RING_WIDTH}
        fill="none"
      />
      <path data-part="swoosh" d={SWOOSH_PATH} fill={MARK_COLORS.swoosh} />
      <circle data-part="dot" cx={DOT_X} cy={DOT_Y} r={DOT_R} fill={MARK_COLORS.dot} />
    </svg>
  {:else}
    <!-- Playing: audio-reactive layers (see the rendering note above).
         Filters mirror docs/luminous-mark-reactive.svg's three blur passes. -->
    <div
      class="reactive-logo relative {sizeMap[size]} {className} select-none"
      style="filter: saturate({saturationVal});"
      aria-hidden="true"
    >
      <svg
        class="layer"
        viewBox={VIEW_BOX}
        style="transform: scale({glowScale}); opacity: {glowOpacity};"
      >
        <defs>
          <filter id="glowBlurOuter-{uid}" x="-30%" y="-30%" width="160%" height="160%">
            <feGaussianBlur stdDeviation="22" />
          </filter>
        </defs>
        <circle
          data-layer="glow"
          cx={MARK_CENTER}
          cy={MARK_CENTER}
          r={GLOW_BASE_R}
          fill="var(--color-accent)"
          filter="url(#glowBlurOuter-{uid})"
        />
      </svg>

      <svg class="layer" viewBox={VIEW_BOX}>
        <circle cx={MARK_CENTER} cy={MARK_CENTER} r={DISC_R} fill={MARK_COLORS.disc} />
      </svg>

      {#each [{ width: RING_WIDTH_RANGE[0], weight: 1 - coronalIntensity }, { width: RING_WIDTH_RANGE[1], weight: coronalIntensity }] as ring (ring.width)}
        <svg class="layer" viewBox={VIEW_BOX} style="opacity: {ringOpacity * ring.weight};">
          <defs>
            <filter id="ringBlur-{uid}-{ring.width}" x="-15%" y="-15%" width="130%" height="130%">
              <feGaussianBlur stdDeviation="3" />
            </filter>
          </defs>
          <circle
            data-layer="ring"
            cx={MARK_CENTER}
            cy={MARK_CENTER}
            r={RING_R}
            stroke="var(--color-accent-hover)"
            stroke-width={ring.width}
            fill="none"
            filter="url(#ringBlur-{uid}-{ring.width})"
          />
        </svg>
      {/each}

      <!-- A stroke straddles the outline, so twice the swell; round joins keep the
           swoosh's sharp corners from spiking. -->
      {#each [{ width: 0, weight: 1 - midIntensity }, { width: SWOOSH_SWELL * 2, weight: midIntensity }] as swoosh (swoosh.width)}
        <svg class="layer" viewBox={VIEW_BOX} style="opacity: {swooshOpacity * swoosh.weight};">
          <defs>
            <filter
              id="swooshBlur-{uid}-{swoosh.width}"
              x="-15%"
              y="-15%"
              width="130%"
              height="130%"
            >
              <feGaussianBlur stdDeviation="3" />
            </filter>
          </defs>
          <path
            data-layer="swoosh"
            d={SWOOSH_PATH}
            fill="var(--color-accent)"
            stroke="var(--color-accent)"
            stroke-width={swoosh.width}
            stroke-linejoin="round"
            filter="url(#swooshBlur-{uid}-{swoosh.width})"
          />
        </svg>
      {/each}

      <svg
        class="layer"
        viewBox={VIEW_BOX}
        style="transform-origin: {BURST_ORIGIN}; transform: scale({burstScale}); opacity: {burstOpacity};"
      >
        <defs>
          <filter id="burstBlur-{uid}" x="-40%" y="-40%" width="180%" height="180%">
            <feGaussianBlur stdDeviation="10" />
          </filter>
        </defs>
        <circle
          data-layer="burst"
          cx={DOT_X}
          cy={DOT_Y}
          r={BURST_BASE_R}
          fill={MARK_COLORS.dot}
          filter="url(#burstBlur-{uid})"
        />
      </svg>

      <svg class="layer" viewBox={VIEW_BOX}>
        <circle cx={DOT_X} cy={DOT_Y} r={DOT_R} fill={MARK_COLORS.dot} />
      </svg>
    </div>
  {/if}
</button>

<style>
  svg {
    overflow: hidden;
    isolation: isolate;
  }

  .reactive-logo {
    will-change: filter;
  }

  /* Each layer is its own composited surface: audio updates change only
     transform/opacity, never the (blurred) SVG content. No CSS transitions:
     updates already arrive every ~33ms, and restarting a transition on six
     layers per update cost as much CPU as all the blur work saved. */
  .layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    will-change: transform, opacity;
  }
</style>
