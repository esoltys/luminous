<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { AddonTheme } from "../stores/addons.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { acquireSpectrum, listenSpectrum, releaseSpectrum } from "../utils/spectrumEnable";
  import { prefersReducedMotion } from "../utils/motion";
  import { addonFrameUrl, spectrumMessage, type OverlayMessage } from "../utils/addonBridge";
  import { isLightColor } from "../utils/colorUtils";

  // Mounts an add-on's overlay above the player bar (#1036) or below the top
  // navbar. The overlay runs in a sandboxed iframe with no Tauri IPC; this
  // component is the only thing that talks to it, one-way, through addonBridge.ts.
  let {
    addon,
    slot = "playbar",
  }: { addon: AddonTheme; slot?: "playbar" | "top" | "corner" | "bottom-corner" } = $props();

  let frame = $state<HTMLIFrameElement | undefined>(undefined);
  let loaded = $state(false);

  let entry = $derived(
    slot === "bottom-corner"
      ? (addon.bottomCornerOverlayEntry ?? null)
      : slot === "corner"
        ? (addon.cornerOverlayEntry ?? null)
        : slot === "top"
          ? (addon.topOverlayEntry ?? null)
          : addon.overlayEntry,
  );
  let src = $derived(entry ? addonFrameUrl(addon.id, entry) : null);
  let wantsSpectrum = $derived(addon.capabilities?.includes("spectrum") ?? false);

  function post(message: OverlayMessage) {
    // The frame's origin is opaque, so "*" is the only usable target; messages
    // carry playback info only and nothing in them is secret.
    frame?.contentWindow?.postMessage(message, "*");
  }

  function postSize() {
    if (!frame) return;
    post({
      luminousAddon: 1,
      kind: "size",
      width: frame.clientWidth,
      height: frame.clientHeight,
    });
  }

  let palette = $derived.by(() => {
    const colors = themeStore.resolvedColors;
    return {
      bgMain: colors["bg-main"],
      bgSidebar: colors["bg-sidebar"],
      bgPlayerbar: colors["bg-playerbar"],
      accent: colors["color-accent"],
      accentHover: colors["color-accent-hover"],
      textPrimary: colors["color-text-primary"],
      textSecondary: colors["color-text-secondary"],
      border: colors["color-border"],
      isDark: !isLightColor(colors["bg-main"]),
    };
  });

  let track = $derived.by(() => {
    const song = playerStore.currentSong;
    return song
      ? { title: song.title ?? "", artist: song.artist ?? "", album: song.album ?? "" }
      : null;
  });

  $effect(() => {
    // Reading every field here subscribes the effect to each of them, while
    // palette/track stay memoized across 250ms position ticks (#2819).
    const message: OverlayMessage = {
      luminousAddon: 1,
      kind: "state",
      isPlaying: playerStore.state === "playing",
      positionMs: Math.round(playerStore.positionNanosec / 1_000_000),
      track,
      accent: palette.accent,
      palette,
      reducedMotion: prefersReducedMotion(),
    };
    if (loaded) post(message);
  });

  $effect(() => {
    if (!wantsSpectrum) return;
    acquireSpectrum();
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listenSpectrum((data) => {
      if (loaded && !document.hidden && data.bands.length) {
        post(spectrumMessage(data));
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
      releaseSpectrum();
    };
  });

  $effect(() => {
    void src;
    loaded = false;
  });

  $effect(() => {
    const el = frame;
    if (!el) return;
    const observer = new ResizeObserver(() => {
      if (loaded) postSize();
    });
    observer.observe(el);
    return () => observer.disconnect();
  });

  // Debug builds only (#1426): the backend re-reads an unpacked add-on folder
  // when a file changes. The query string is ignored by the scheme handler and
  // forces a fresh load of the frame.
  onMount(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void listen<string>("addon-dev-reloaded", (event) => {
      if (event.payload === addon.id && src && frame) {
        loaded = false;
        frame.src = `${src}?r=${Date.now()}`;
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  });

  function onLoad() {
    loaded = true;
    postSize();
  }
</script>

{#if src}
  {#key src}
    <iframe
      bind:this={frame}
      {src}
      title={addon.name}
      sandbox="allow-scripts"
      referrerpolicy="no-referrer"
      tabindex="-1"
      aria-hidden="true"
      data-addon-id={addon.id}
      data-addon-slot={slot}
      class={slot === "bottom-corner"
        ? "absolute bottom-0 start-0 w-72 h-56 border-0 bg-transparent pointer-events-none z-30"
        : slot === "corner"
          ? "absolute top-0 end-0 w-72 h-56 border-0 bg-transparent pointer-events-none z-[60]"
          : slot === "top"
            ? "absolute top-full inset-x-0 h-28 w-full border-0 bg-transparent pointer-events-none z-30"
            : "absolute bottom-full inset-x-0 h-60 w-full border-0 bg-transparent pointer-events-none"}
      onload={onLoad}
    ></iframe>
  {/key}
{/if}

<style>
  /* Isolate the cross-origin overlay iframe into its own compositor layer so
     continuous canvas animations don't stall WebView2 wheel hit-testing or
     invalidate underlying scroll regions (#2819). */
  iframe {
    contain: strict;
    will-change: transform;
  }
</style>
