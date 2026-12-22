<!--
  @component
  Canvas-backed seek bar synced to `playerStore`, rendering either a classic amplitude waveform,
  a three-band frequency waveform, or a flat progress bar (falling back to a narrow bar below
  450px). Supports pointer scrubbing, keyboard seeking (Arrow keys = 5s, Page Up/Down = 10s),
  and an animated live-stream indicator when playing radio. Takes no props.
-->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { playerStore } from "../stores/player.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { isLiveSong } from "../types";
  import { formatDuration } from "../utils/formatters";

  const CANVAS_BAR_HEIGHT_PX = 28;
  const NARROW_WIDTH_BREAKPOINT_PX = 450;
  // Keyboard steps. Page Up / Page Down match the window-level seek shortcuts in +page.svelte.
  const ARROW_SEEK_STEP_NS = 5_000_000_000;
  const PAGE_SEEK_STEP_NS = 10_000_000_000;

  // Fixed layer colors for the low/mid/high band waveform (bands mode). These
  // are a deliberate exception to the "accent is the only interactive-emphasis
  // hue" convention — like the mood colors they replace, they
  // encode frequency-band data rather than interactive state, so they're kept
  // visually distinct from accentColor (the progress cap below still uses
  // accentColor so "this is progress" stays legible against these bands).
  const LOW_BAND_COLOR = "#3b82f6"; // blue — bass/sub-bass
  const MID_BAND_COLOR = "#f59e0b"; // amber — vocals/snares/mid instruments
  const HIGH_BAND_COLOR = "#f9fafb"; // white — hi-hats/cymbals/transients

  const isLive = $derived(isLiveSong(playerStore.currentSong));

  let containerEl = $state<HTMLDivElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let waveformData = $state<number[]>([]);
  let bandData = $state<number[]>([]);
  let isDragging = $state(false);

  // Guards a slow, still-in-flight request from a previously-skipped-past
  // track from overwriting waveformData after a newer track has already
  // taken over (e.g. the in-flight request settles just after another skip).
  let waveformRequestId = 0;
  let bandRequestId = 0;

  /** Height (0-255) of each bar of the flat strip shown for a song with no waveform. */
  const NO_WAVEFORM_BAR = 60;

  let isLoadingWaveform = $state(false);
  let isLoadingBands = $state(false);
  let pulseAngle = $state(0);
  let animFrameId: number | null = null;

  function isAnimatingLive(): boolean {
    return isLive && playerStore.state === "playing";
  }

  function startLoadingAnimation() {
    if (animFrameId !== null) return;
    function step() {
      if (isLoadingWaveform || isLoadingBands || isAnimatingLive()) {
        pulseAngle = (pulseAngle + 0.08) % (Math.PI * 2);
        draw();
        animFrameId = requestAnimationFrame(step);
      } else {
        if (animFrameId !== null) {
          cancelAnimationFrame(animFrameId);
          animFrameId = null;
        }
        draw();
      }
    }
    animFrameId = requestAnimationFrame(step);
  }

  // Fetch waveform when current song changes. get_waveform_data() falls back
  // to a full offline decode of the audio file (decode_all_samples) on a
  // cache miss, which is expensive — rapid-fire skips must not each trigger
  // one, or a burst of skips queues up several concurrent full-file decodes
  // that compete with real-time playback for CPU/disk and can make the
  // whole app feel stuck until they drain. Debounced in the $effect below.
  async function loadWaveform(songId: number | undefined) {
    const requestId = ++waveformRequestId;
    if (songId === undefined) {
      waveformData = [];
      isLoadingWaveform = false;
      draw();
      return;
    }
    isLoadingWaveform = true;
    startLoadingAnimation();
    try {
      const data = await invoke<number[] | null>("get_waveform_data", { song_id: songId, songId });
      if (requestId !== waveformRequestId) return; // superseded by a newer track
      if (data) {
        waveformData = data;
      }
    } catch (e) {
      if (requestId !== waveformRequestId) return;
      console.error("Failed to load waveform:", e);
    } finally {
      if (requestId === waveformRequestId) {
        isLoadingWaveform = false;
        draw();
      }
    }
  }

  // Same cache-miss-triggers-full-decode cost as loadWaveform above, so it
  // gets the same request-id guard and debounce treatment.
  async function loadBands(songId: number | undefined) {
    const requestId = ++bandRequestId;
    if (songId === undefined) {
      bandData = [];
      isLoadingBands = false;
      draw();
      return;
    }
    isLoadingBands = true;
    bandData = [];
    startLoadingAnimation();
    try {
      const data = await invoke<number[] | null>("get_band_waveform_data", {
        song_id: songId,
        songId,
      });
      if (requestId !== bandRequestId) return;
      bandData = data ?? [];
    } catch (e) {
      if (requestId !== bandRequestId) return;
      console.error("Failed to load band waveform:", e);
      bandData = [];
    } finally {
      if (requestId === bandRequestId) {
        isLoadingBands = false;
        draw();
      }
    }
  }

  function draw() {
    if (typeof document !== "undefined" && document.hidden) return;
    if (!canvas || !containerEl) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const width = containerEl.clientWidth || 300;
    const height = CANVAS_BAR_HEIGHT_PX;
    if (width === 0) return;

    if (canvas.width !== width * dpr || canvas.height !== height * dpr) {
      canvas.width = width * dpr;
      canvas.height = height * dpr;
    }

    if (ctx.save) ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, width, height);

    const songLength = playerStore.currentSong?.length_nanosec || 1;
    const progressPct = playerStore.positionNanosec / songLength;

    const colors = themeStore.resolvedColors;
    const accentColor = colors["color-accent"];
    const hoverColor = colors["color-accent-hover"];
    const borderCol = colors["color-border"];

    if (prefs.seekBarMode === "bands") {
      drawBands(ctx, width, height, progressPct, accentColor);
    } else {
      drawWaveform(ctx, width, height, progressPct, accentColor, hoverColor, borderCol);
    }
    if (ctx.restore) ctx.restore();
  }

  function drawWaveform(
    ctx: CanvasRenderingContext2D,
    width: number,
    height: number,
    progressPct: number,
    accentColor: string,
    hoverColor: string,
    borderCol: string,
  ) {
    // The scan animation is for a waveform that is on its way. A song that
    // will never have one (a streamed OneDrive, WebDAV or Subsonic song) gets
    // a flat strip that still shows how far along it is.
    const isPlaceholder = isLoadingWaveform;
    const data = isPlaceholder
      ? Array(150).fill(0)
      : waveformData.length > 0
        ? waveformData
        : Array(150).fill(NO_WAVEFORM_BAR);
    const barGap = width < NARROW_WIDTH_BREAKPOINT_PX ? 0.5 : 1.0;
    const minBarWidth = 1.0;

    // Determine how many bars can cleanly fit in `width` without overflowing or truncating.
    const maxBarsFit = Math.floor((width + barGap) / (minBarWidth + barGap));
    const numBars = Math.min(data.length, Math.max(10, maxBarsFit));

    // Downsample using peak-hold if container width is too narrow for all data points
    let bars: number[];
    if (numBars < data.length) {
      bars = new Array(numBars);
      for (let j = 0; j < numBars; j++) {
        const start = Math.floor((j * data.length) / numBars);
        const end = Math.max(start + 1, Math.floor(((j + 1) * data.length) / numBars));
        let maxVal = 0;
        for (let k = start; k < end && k < data.length; k++) {
          if (data[k] > maxVal) maxVal = data[k];
        }
        bars[j] = maxVal;
      }
    } else {
      bars = data;
    }

    const barWidth = Math.max(0.5, (width - (numBars - 1) * barGap) / numBars);

    const gradPlayed = ctx.createLinearGradient(0, height, 0, 0);
    gradPlayed.addColorStop(0, accentColor);
    gradPlayed.addColorStop(1, hoverColor);

    const textSecCol = themeStore.resolvedColors["color-text-secondary"];

    for (let i = 0; i < numBars; i++) {
      let val: number;
      if (isPlaceholder) {
        // Animated wave pattern indicating waveform scanning/decoding in progress
        const sine = Math.sin(pulseAngle + (i / numBars) * Math.PI * 4);
        val = 0.25 + 0.2 * sine;
        ctx.fillStyle = accentColor;
        ctx.globalAlpha = 0.4 + 0.35 * Math.sin(pulseAngle + (i / numBars) * Math.PI * 3);
      } else {
        val = bars[i] / 255.0;
        const barPct = i / numBars;
        if (barPct <= progressPct) {
          ctx.globalAlpha = 1.0;
          ctx.fillStyle = gradPlayed;
        } else {
          ctx.globalAlpha = 0.45;
          ctx.fillStyle = textSecCol;
        }
      }

      const barHeight = Math.max(2, val * height * 0.85);
      const x = i * (barWidth + barGap);
      const y = (height - barHeight) / 2;

      if (barWidth >= 2 && ctx.roundRect) {
        ctx.beginPath();
        ctx.roundRect(x, y, barWidth, barHeight, 1);
        ctx.fill();
      } else {
        ctx.fillRect(x, y, barWidth, barHeight);
      }
    }
    ctx.globalAlpha = 1.0;
  }

  function drawBands(
    ctx: CanvasRenderingContext2D,
    width: number,
    height: number,
    progressPct: number,
    accentColor: string,
  ) {
    const totalPoints = bandData.length > 0 ? Math.floor(bandData.length / 3) : 150;
    const segWidth = width / totalPoints;

    // Still decoding/generating (or nothing loaded yet for this track): show
    // the same pulsing scan animation as drawWaveform's placeholder, instead
    // of silently rendering nothing (all-zero bands) while data is in flight.
    if (!isLoadingBands && bandData.length === 0) {
      // No bands will arrive (a streamed song): the flat progress strip.
      drawWaveform(ctx, width, height, progressPct, accentColor, accentColor, accentColor);
      return;
    }
    const isPlaceholder = isLoadingBands || bandData.length === 0;

    for (let s = 0; s < totalPoints; s++) {
      const x = s * segWidth;
      const w = segWidth + 0.5;

      if (isPlaceholder) {
        const sine = Math.sin(pulseAngle + (s / totalPoints) * Math.PI * 4);
        const barH = Math.max(2, (0.25 + 0.2 * sine) * height * 0.85);
        ctx.globalAlpha = 0.4 + 0.35 * Math.sin(pulseAngle + (s / totalPoints) * Math.PI * 3);
        ctx.fillStyle = accentColor;
        ctx.fillRect(x, (height - barH) / 2, w, barH);
        continue;
      }

      // Full per-point resolution (no downsampling/averaging) — unlike a
      // single blended mood color, the layered low/mid/high bands benefit
      // from the finer time resolution: exactly what makes transient hits
      // (hi-hats, drum spikes) precisely locatable rather than smeared
      // across an averaged region.
      const low = bandData[s * 3];
      const mid = bandData[s * 3 + 1];
      const high = bandData[s * 3 + 2];

      const segPct = s / totalPoints;
      const played = segPct <= progressPct;
      // Unplayed columns are dimmed as a whole (not blended toward a
      // per-theme gray — these are fixed structural colors, not mood-derived
      // ones) so the progress line remains the only cue that changes hue.
      const alpha = played ? 1.0 : 0.4;
      const center = height / 2;

      // Blue low-band layer: the outer envelope, centered and symmetric
      // top/bottom like a standard audio waveform — this is the layer
      // expected to be present almost continuously (bassline), so it reads
      // as the strip's base shape.
      const lowH = Math.max(2, (low / 255) * height * 0.9);
      ctx.globalAlpha = alpha;
      ctx.fillStyle = LOW_BAND_COLOR;
      ctx.fillRect(x, center - lowH / 2, w, lowH);

      // Amber mid-band layer: overlaid on top of the blue envelope, same
      // center line, narrower. Appearing/disappearing here is what makes
      // vocal entrances and instrumental (vocal-free) sections legible,
      // independent of the bassline underneath.
      const midH = (mid / 255) * height * 0.75;
      if (midH > 1.5) {
        ctx.globalAlpha = alpha * 0.85;
        ctx.fillStyle = MID_BAND_COLOR;
        ctx.fillRect(x, center - midH / 2, w, midH);
      }

      // White high-band layer: thin spike markers at the top and bottom
      // tips of the treble envelope, not a filled bar — this is what reads
      // as a sharp transient (hi-hat/cymbal hit) rather than competing with
      // the amber layer's area underneath it.
      const highH = (high / 255) * height;
      if (highH > 1.5) {
        ctx.globalAlpha = alpha * 0.95;
        ctx.fillStyle = HIGH_BAND_COLOR;
        ctx.fillRect(x, center - highH / 2 - 1, w, 2);
        ctx.fillRect(x, center + highH / 2 - 1, w, 2);
      }

      if (played) {
        ctx.globalAlpha = 1.0;
        ctx.fillStyle = accentColor;
        ctx.fillRect(x, 0, w, 1.5);
      }
    }
    ctx.globalAlpha = 1.0;
  }

  // React to changes in currentSong (or a mode toggle) using Svelte 5
  // $effect. Debounced: the cleanup callback cancels the pending timer
  // whenever songId/mode changes again before it fires, so a burst of rapid
  // skips only ever loads data for whichever track the user actually
  let loadedSongId: number | undefined = undefined;
  let loadedMode: string | undefined = undefined;

  $effect(() => {
    const song = playerStore.currentSong;
    const songId = song?.id;
    const mode = prefs.seekBarMode;

    if (isLive) {
      if (songId !== loadedSongId || mode !== loadedMode) {
        loadedSongId = songId;
        loadedMode = mode;
        waveformData = [];
        bandData = [];
      }
      if (playerStore.state === "playing") {
        startLoadingAnimation();
      }
      return;
    }

    if (songId !== loadedSongId || mode !== loadedMode) {
      loadedSongId = songId;
      loadedMode = mode;
      if (mode === "bands") {
        bandData = [];
        loadBands(songId);
      } else {
        waveformData = [];
        loadWaveform(songId);
      }
    }
  });

  $effect(() => {
    // Redraw whenever position, length, theme, artwork colors, mode, or data updates
    const _pos = playerStore.positionNanosec;
    const _state = playerStore.state;
    const _len = playerStore.currentSong?.length_nanosec;
    const _theme = themeStore.activeThemeId;
    const _art = themeStore.artworkColors;
    const _mode = prefs.seekBarMode;
    const _wave = waveformData;
    const _bands = bandData;
    draw();
  });

  $effect(() => {
    if (typeof document === "undefined") return;
    const handleVisibilityChange = () => {
      if (!document.hidden) {
        draw();
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => {
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  });

  $effect(() => {
    if (typeof ResizeObserver === "undefined" || !containerEl) return;
    let rafId: number | undefined;
    const observer = new ResizeObserver(() => {
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(() => {
        draw();
      });
    });
    observer.observe(containerEl);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
      observer.disconnect();
    };
  });

  // Handle seek actions (click / drag)
  function seekToX(clientX: number) {
    if (!canvas || seekableNs === null) return;
    const rect = canvas.getBoundingClientRect();
    const x = Math.max(0, Math.min(clientX - rect.left, rect.width));
    const pct = x / rect.width;
    playerStore.seek(pct * seekableNs);
  }

  function handleMouseDown(e: MouseEvent) {
    if (seekableNs === null) return;
    isDragging = true;
    seekToX(e.clientX);
  }

  function handleMouseMove(e: MouseEvent) {
    if (isDragging) {
      seekToX(e.clientX);
    }
  }

  function handleMouseUp() {
    isDragging = false;
  }

  // Slider contract for assistive tech: the value is the playback position in whole seconds.
  /** Null when there is no total: a live stream, or a song whose length isn't known. */
  const totalNs = $derived(isLive ? null : playerStore.currentSong?.length_nanosec || null);
  /** The length the user can seek within, or null when seeking isn't possible. */
  const seekableNs = $derived(playerStore.canSeek ? totalNs : null);
  // With no total the range ends at the current position, so the bar sits at its end (the live
  // edge). Neither attribute can be left out: a slider requires aria-valuenow, and a missing
  // aria-valuemax means 100, which the position would pass.
  const rangeEndNs = $derived(totalNs ?? playerStore.positionNanosec);
  const valueNowSec = $derived(Math.floor(Math.min(playerStore.positionNanosec, rangeEndNs) / 1e9));
  const valueMaxSec = $derived(Math.floor(rangeEndNs / 1e9));
  const valueText = $derived.by(() => {
    const elapsed = formatDuration(playerStore.positionNanosec);
    if (isLive) {
      return i18n.t("playerBar.seekBarLiveValueText", { elapsed }, "Live, {elapsed} elapsed");
    }
    if (totalNs === null) return elapsed;
    return i18n.t(
      "playerBar.seekBarValueText",
      { elapsed, total: formatDuration(totalNs) },
      "{elapsed} of {total}",
    );
  });

  // Handled keys call preventDefault(), which the window-level shortcuts honor, so the
  // Left/Right arrows seek here instead of skipping tracks while the bar has focus.
  function handleKeyDown(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || seekableNs === null) return;
    let request: Promise<void>;
    switch (e.key) {
      case "ArrowLeft":
        request = playerStore.seekRelative(-ARROW_SEEK_STEP_NS);
        break;
      case "ArrowRight":
        request = playerStore.seekRelative(ARROW_SEEK_STEP_NS);
        break;
      case "PageUp":
        request = playerStore.seekRelative(-PAGE_SEEK_STEP_NS);
        break;
      case "PageDown":
        request = playerStore.seekRelative(PAGE_SEEK_STEP_NS);
        break;
      case "Home":
        request = playerStore.seek(0);
        break;
      case "End":
        request = playerStore.seek(seekableNs);
        break;
      default:
        return;
    }
    e.preventDefault();
    request.catch((err) => console.error("Failed to seek:", err));
  }
</script>

<svelte:window onmouseup={handleMouseUp} onmousemove={handleMouseMove} />

<div
  bind:this={containerEl}
  onmousedown={handleMouseDown}
  onkeydown={handleKeyDown}
  role="slider"
  tabindex={seekableNs === null ? -1 : 0}
  aria-label={i18n.t("playerBar.seekBarLabel", {}, "Seek")}
  aria-valuemin={0}
  aria-valuemax={valueMaxSec}
  aria-valuenow={valueNowSec}
  aria-valuetext={valueText}
  aria-disabled={seekableNs === null ? "true" : undefined}
  data-waveform-container
  data-waveform-loading={isLoadingWaveform || isLoadingBands ? "true" : "false"}
  class="relative flex-1 h-7 overflow-hidden flex items-center group select-none focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-brand-accent"
  title={prefs.seekBarMode === "bands" && !isLive
    ? i18n.t(
        "playerBar.bandsLegend",
        {},
        "Frequency bands — blue = low (bass), amber = mid (vocals/snares/leads), white = high (hi-hats/cymbals/transients); taller bands carry more energy",
      )
    : undefined}
>
  <canvas bind:this={canvas} class="block w-full h-7 opacity-100"></canvas>
</div>
