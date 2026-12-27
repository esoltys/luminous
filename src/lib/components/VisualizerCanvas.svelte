<script lang="ts">
  /**
   * Draws one visualizer preset on a canvas. Owns everything that's the same for every
   * preset and every place one is shown: turning on the data feeds the preset needs,
   * listening for their data, drawing on animation frames only while there's something
   * new to show and no more often than the view needs, pausing while the window is hidden,
   * redrawing on resize, re-theming and handing over the current track. A preset marked
   * `releaseWhenInactive` also gets a fresh instance after a while out of sight.
   */
  import { onDestroy, onMount, untrack } from "svelte";
  import { playerStore } from "../stores/player.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { acquireDetail, listenDetail, releaseDetail } from "../utils/detailFeed";
  import { createDrawSchedule } from "../utils/drawSchedule";
  import { acquirePcm, listenPcm, releasePcm } from "../utils/pcmFeed";
  import { prefersReducedMotion } from "../utils/motion";
  import { acquireScope, listenScope, releaseScope } from "../utils/scopeFeed";
  import { acquireSpectrum, listenSpectrum, releaseSpectrum } from "../utils/spectrumEnable";
  import { prepareCanvas2d } from "../visualizers/canvas";
  import type {
    VisualizerFeed,
    VisualizerFrame,
    VisualizerInstance,
    VisualizerPreset,
    VisualizerSize,
    VisualizerTrack,
  } from "../visualizers/types";

  interface Props {
    preset: VisualizerPreset;
    size: VisualizerSize;
    /** Show the preset's still preview instead of live data. */
    preview?: boolean;
    /** While false, feeds are released and nothing is drawn. */
    active?: boolean;
    class?: string;
    testId?: string;
  }

  let {
    preset,
    size,
    preview = false,
    active = true,
    class: className = "",
    testId,
  }: Props = $props();

  const FEEDS: Record<VisualizerFeed, { acquire(): void; release(): void }> = {
    spectrum: { acquire: acquireSpectrum, release: releaseSpectrum },
    scope: { acquire: acquireScope, release: releaseScope },
    detail: { acquire: acquireDetail, release: releaseDetail },
    pcm: { acquire: acquirePcm, release: releasePcm },
  };
  const NO_BANDS: readonly number[] = [];
  // Most draws a second per view, whatever the display's refresh rate. The playbar slot is
  // small enough that the data rate (about 30 a second) is all it needs (#2861).
  const MAX_FPS: Record<VisualizerSize, number> = { mini: 30, full: 60 };
  // How long an expensive instance survives out of sight, so a quick toggle keeps it running.
  const RELEASE_AFTER_MS = 5000;

  let canvas = $state<HTMLCanvasElement | null>(null);
  let pointerInteractive = $state(false);
  // Plain (non-reactive) on purpose: the draw loop reads these, and as $state the effects
  // below would re-run on every spectrum event. `instance` and `claimDraw` are created by the
  // first run of the $effect.pre below, before anything else reads them.
  let instance!: VisualizerInstance;
  let claimDraw!: (now: number) => boolean;
  let bands: readonly number[] = NO_BANDS;
  let rafId = 0;
  let lastFrameTime = 0;
  let unlisteners: (() => void)[] = [];
  let destroyed = false;
  let resizeObserver: ResizeObserver | null = null;

  // A caller's prop expression may read unrelated state (a settings value, say), which would
  // re-run the effects below. Deriving makes them follow the values themselves.
  const activePreset = $derived(preset);
  const isActive = $derived(active);
  const activeSize = $derived(size);

  const isPlaying = $derived(playerStore.state === "playing");

  // The track handed to presets that vary with it. Keyed by song id, so it only changes (and
  // presets only hear about it) when a different song loads, or when album-art accent arrives.
  const trackKey = $derived(playerStore.currentSong ? String(playerStore.currentSong.id) : null);
  const trackAccent = $derived(
    themeStore.artworkColors?.vibrant ?? themeStore.artworkColors?.accent ?? null,
  );
  const track = $derived<VisualizerTrack | null>(
    trackKey === null ? null : { key: trackKey, accent: trackAccent },
  );

  function isHidden(): boolean {
    return typeof document !== "undefined" && document.hidden;
  }

  /**
   * Hands the preset the latest data. `onset`, `scope`, `detail` and `pcm` belong to one event, so
   * only that event passes them.
   */
  function pushCurrent(
    event: Partial<Pick<VisualizerFrame, "onset" | "scope" | "detail" | "pcm">> = {},
  ): void {
    instance.push({
      bands,
      playing: isPlaying,
      onset: 0,
      scope: null,
      detail: null,
      pcm: null,
      ...event,
    });
  }

  function frame(now: number) {
    rafId = 0;
    if (!isActive || isHidden()) {
      stopLoop();
      return;
    }
    // Too soon: wait for a later frame. lastFrameTime stays, so the next step() covers the gap.
    if (!claimDraw(now)) {
      rafId = requestAnimationFrame(frame);
      return;
    }
    const dtMs = lastFrameTime > 0 ? now - lastFrameTime : 16.67;
    lastFrameTime = now;
    const reducedMotion = prefersReducedMotion();
    const stillMoving = !preview && instance.step(dtMs, reducedMotion);

    const target = prepareCanvas2d(canvas);
    if (target) {
      instance.render(target.ctx, target.width, target.height, { reducedMotion, preview });
    }

    if (stillMoving) {
      rafId = requestAnimationFrame(frame);
    } else {
      lastFrameTime = 0;
    }
  }

  /** Draws on the next animation frame the schedule allows; repeated calls share that one draw. */
  function requestFrame() {
    if (!isActive || isHidden() || rafId) return;
    rafId = requestAnimationFrame(frame);
  }

  function stopLoop() {
    if (rafId) cancelAnimationFrame(rafId);
    rafId = 0;
    lastFrameTime = 0;
  }

  /** Replaces the instance with a fresh one, primed with the current theme and data. */
  function createInstance() {
    instance?.dispose?.();
    instance = activePreset.create(activeSize);
    claimDraw = createDrawSchedule(MAX_FPS[activeSize]);
    instance.setTheme(themeStore.resolvedColors);
    instance.setTrack?.(track);
    const variant = activePreset.variants?.selected();
    if (variant != null) instance.setVariant?.(variant);
    pushCurrent();
    lastFrameTime = 0;
    requestFrame();
    void instance.loaded?.then(requestFrame);
  }

  $effect.pre(() => {
    void activePreset;
    void activeSize;
    untrack(createInstance);
  });

  $effect(() => {
    if (isActive || !activePreset.releaseWhenInactive) return;
    const timer = setTimeout(createInstance, RELEASE_AFTER_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    instance.setTheme(themeStore.resolvedColors);
    untrack(requestFrame);
  });

  $effect(() => {
    instance.setTrack?.(track);
    untrack(requestFrame);
  });

  $effect(() => {
    const variant = activePreset.variants?.selected();
    if (variant == null) return;
    untrack(() => {
      instance.setVariant?.(variant);
      requestFrame();
    });
  });

  // Hold the feeds the preset needs only while active.
  $effect(() => {
    if (!isActive) return;
    const needs = activePreset.needs;
    for (const feed of needs) FEEDS[feed].acquire();
    return () => {
      for (const feed of needs) FEEDS[feed].release();
    };
  });

  $effect(() => {
    void preview;
    if (isActive) {
      untrack(requestFrame);
    } else {
      stopLoop();
    }
  });

  // Playback starting or stopping is data too: a paused preset settles to rest.
  $effect(() => {
    void isPlaying;
    untrack(() => {
      pushCurrent();
      requestFrame();
    });
  });

  function handleVisibilityChange() {
    if (isHidden()) stopLoop();
    else requestFrame();
  }

  onMount(async () => {
    document.addEventListener("visibilitychange", handleVisibilityChange);
    if (canvas && typeof ResizeObserver !== "undefined") {
      resizeObserver = new ResizeObserver(() => requestFrame());
      resizeObserver.observe(canvas);
    }
    // Listening costs nothing while a feed is off: events only flow for feeds held above.
    // A still preview doesn't change with the data, so only live views redraw.
    await Promise.all([
      keepListening(
        listenSpectrum((data) => {
          bands = data.bands;
          pushCurrent({ onset: data.onset });
          if (!preview) requestFrame();
        }),
        "spectrum",
      ),
      keepListening(
        listenScope((data) => {
          pushCurrent({ scope: data });
          if (!preview) requestFrame();
        }),
        "scope",
      ),
      keepListening(
        listenDetail((data) => {
          pushCurrent({ detail: data });
          if (!preview) requestFrame();
        }),
        "detail",
      ),
      keepListening(
        listenPcm((data) => {
          pushCurrent({ pcm: data });
          if (!preview) requestFrame();
        }),
        "pcm",
      ),
    ]);
  });

  async function keepListening(registering: Promise<() => void>, feed: string) {
    try {
      const stop = await registering;
      // Unmounted while the listener was being registered: drop it straight away.
      if (destroyed) stop();
      else unlisteners.push(stop);
    } catch (e) {
      console.error(`Failed to listen for ${feed} data:`, e);
    }
  }

  onDestroy(() => {
    destroyed = true;
    stopLoop();
    instance.dispose?.();
    resizeObserver?.disconnect();
    if (typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    }
    for (const stop of unlisteners) stop();
  });
</script>

<canvas
  bind:this={canvas}
  data-testid={testId}
  data-preset={preset.id}
  data-preview={preview ? "true" : "false"}
  class={className}
  style:cursor={pointerInteractive ? "pointer" : "default"}
  onpointermove={(e) => {
    if (preview || !canvas || !instance.hitTest) {
      pointerInteractive = false;
      return;
    }
    const rect = canvas.getBoundingClientRect();
    pointerInteractive = instance.hitTest(e.clientX - rect.left, e.clientY - rect.top);
  }}
  onpointerleave={() => {
    pointerInteractive = false;
  }}
  onclick={(e) => {
    if (preview || !canvas || !instance.onClick) return;
    const rect = canvas.getBoundingClientRect();
    if (instance.onClick(e.clientX - rect.left, e.clientY - rect.top)) {
      requestFrame();
    }
  }}
></canvas>
