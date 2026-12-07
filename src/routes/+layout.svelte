<script lang="ts">
  import "../app.css";
  import AppShell from "../lib/components/AppShell.svelte";
  import { collectionStore } from "../lib/stores/collection.svelte";
  import { navigationStore } from "../lib/stores/navigation.svelte";
  import { immersiveViewForShortcut, isFallbackEscape } from "../lib/utils/globalShortcuts";
  import { windowLayoutStore } from "../lib/stores/windowLayout.svelte";
  import { openerStore } from "../lib/stores/opener.svelte";
  import { playerStore } from "../lib/stores/player.svelte";
  import { i18n } from "../lib/stores/i18n.svelte";
  import { toastStore } from "../lib/stores/toast.svelte";
  import { prefs } from "../lib/stores/prefs.svelte";
  import { tagsStore } from "../lib/stores/tags.svelte";
  import { hierarchySidecarStore } from "../lib/stores/hierarchySidecar.svelte";
  import { updaterStore } from "../lib/stores/updater.svelte";
  import { picardStore } from "../lib/stores/picard.svelte";
  import { ffmpegStore } from "../lib/stores/ffmpeg.svelte";
  import { scrobblerStore } from "../lib/stores/scrobbler.svelte";
  import { organizeStore } from "../lib/stores/organizer.svelte";
  import { walkthroughStore } from "../lib/stores/walkthrough.svelte";
  import { welcomeStore } from "../lib/stores/welcome.svelte";
  import { formatWindowTitle } from "../lib/utils/formatters";
  import { publishScrollbarWidth } from "../lib/utils/scrollbarWidth";
  import { FrontendErrorReporter } from "../lib/utils/frontendError";
  import { tagEditorStore } from "../lib/stores/tagEditor.svelte";
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { invoke } from "@tauri-apps/api/core";

  let { children } = $props();

  let isShortcutsModalOpen = $state(false);
  // "Luminous Debug" when LUMINOUS_REMOTE_DEVTOOLS is set backend-side, so a
  // remote-devtools session is never mistaken for a normal instance in the
  // titlebar/taskbar — the Rust setup() hook can't set this once itself
  // because the $effect below re-asserts the title on every playback change.
  let windowTitleAppName = $state("Luminous");

  // Set for the couple of frames after a keyboard shortcut changes the
  // layout, so the panel slides, sidebar width and immersive flip snap
  // straight to the result — the key asks for the result, not the journey.
  let instantLayout = $state(false);
  function instantly(change: () => void) {
    instantLayout = true;
    change();
    // Two frames: the first style recalc after the change must still see
    // `.instant-layout`, or the transition starts anyway.
    requestAnimationFrame(() => requestAnimationFrame(() => (instantLayout = false)));
  }

  // Keep the webview's document.title in sync with Now Playing track status (#29).
  // The backend's sync_window_title owns the native OS window title (via set_title)
  // so the two writers cannot race or disagree when the window is minimized (#2317).
  $effect(() => {
    void i18n.currentLocale;
    const title = formatWindowTitle(playerStore.currentSong, playerStore.state, windowTitleAppName);
    if (typeof document !== "undefined") {
      document.title = title;
    }
  });

  // Auto-resumes the walkthrough in "resume" mode (see the onMount comment
  // near welcomeStore.init()/walkthroughStore.init()) whenever a
  // previously-unavailable step becomes reachable — most notably right when
  // the user presses Play for the first time, so the player-bar/right-panel
  // steps don't have to wait for a relaunch to be offered. Gated on
  // collectionStore.statsLoaded (not the moment welcomeStore/walkthroughStore
  // resolve) since those are single settings round-trips that finish well
  // before a freshly-scanned library's stats do — checking earlier would see
  // a stale total_songs === 0. The `isActive` guard keeps this from
  // re-triggering while a resumed run is already showing, and it's
  // otherwise self-limiting: once every currently-available step has been
  // seen, hasPendingSteps goes false and this becomes a no-op until
  // something new (more songs, playback) makes another step reachable.
  $effect(() => {
    if (walkthroughStore.isActive) return;
    if (!welcomeStore.initialized || !welcomeStore.hasSeen) return;
    if (!walkthroughStore.initialized) return;
    if (!collectionStore.statsLoaded) return;
    void playerStore.currentSong;
    if (walkthroughStore.hasPendingSteps) {
      walkthroughStore.start("resume");
    }
  });

  $effect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = i18n.currentLocale;
    }
  });

  onMount(() => {
    publishScrollbarWidth();
    // The toast stack paints nothing until this resolves, so a notification type the
    // user turned off never shows at startup, even if raised before this point.
    void toastStore.loadPreferences();
    i18n.init();
    prefs.init();
    // The very first launch shows WelcomeScreen instead of auto-popping the
    // tour — its "Get Started" button is what starts the tour. Returning
    // users who already passed the welcome gate auto-resume in "resume"
    // mode, which only offers steps not yet seen (see walkthrough.svelte.ts)
    // — so a step that was unreachable on an earlier, emptier run (e.g. the
    // player-bar steps before anything ever played) gets offered once it
    // becomes reachable, without re-showing ones already seen. Skippable in
    // one click via the overlay's Skip button or Escape.
    welcomeStore.init();
    walkthroughStore.init();
    tagsStore.load().catch((err) => console.error("Failed to load tags:", err));
    hierarchySidecarStore
      .init()
      .catch((err) => console.error("Failed to load the default library:", err));
    updaterStore.init();
    picardStore.init();
    ffmpegStore.init();
    scrobblerStore.init();
    organizeStore.init();
    void getCurrentWindow()
      .show()
      .catch(() => {});
    invoke<boolean>("is_remote_devtools_enabled")
      .then((enabled) => {
        if (enabled) windowTitleAppName = "Luminous Debug";
      })
      .catch(() => {});

    // Scripting surface is installed in dev servers or the non-release capture flavor.
    // In production release builds (MODE === 'production'), this branch statically folds to false
    // and Rolldown dead-code eliminates the dynamic import and the entire scripting module.
    const isScriptingEnabled = import.meta.env.DEV || import.meta.env.MODE === "capture";
    if (isScriptingEnabled) {
      import("../lib/scripting").then(({ installScriptingApi, registerDialogHostControls }) => {
        installScriptingApi();
        registerDialogHostControls({
          openShortcuts: () => {
            isShortcutsModalOpen = true;
          },
          openTagEditor: (songId: number) => {
            tagEditorStore.open(songId);
          },
          closeAll: () => {
            isShortcutsModalOpen = false;
            tagEditorStore.close();
          },
          isShortcutsOpen: () => isShortcutsModalOpen,
          isTagEditorOpen: () => tagEditorStore.isOpen,
        });
      });
    }

    function handleGlobalHotkeys(e: KeyboardEvent) {
      if (windowLayoutStore.isFullscreen && isFallbackEscape(e)) {
        // Defer past synchronous keydown listeners on document/window so transient
        // layers mounted after +layout (modals, menus, popovers, search) get first
        // claim on Escape via e.preventDefault().
        queueMicrotask(() => {
          if (!e.defaultPrevented && windowLayoutStore.isFullscreen) {
            void windowLayoutStore.setFullscreenMode(false);
          }
        });
        return;
      }

      if (e.key === "F11" && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
        e.preventDefault();
        void windowLayoutStore.toggleFullscreenMode();
        return;
      }

      if (!(e.ctrlKey || e.metaKey)) return;
      // AltGr arrives as Ctrl+Alt on Windows. It types characters such as [ and ] on German
      // and French layouts (the visualizer keys, #2245), so it is never a Ctrl shortcut here.
      if (e.ctrlKey && e.altKey) return;

      const immersiveView = immersiveViewForShortcut(e);
      if (immersiveView) {
        e.preventDefault();
        if (playerStore.currentSong && windowLayoutStore.canToggleImmersive) {
          instantly(() => windowLayoutStore.toggleImmersiveMode(immersiveView));
        }
        return;
      }

      switch (e.key.toLowerCase()) {
        case "f":
          if (!e.shiftKey) break;
          e.preventDefault();
          void windowLayoutStore.toggleFullscreenMode();
          break;
        case "m":
          if (!e.shiftKey) break;
          e.preventDefault();
          windowLayoutStore.toggleMiniplayerMode();
          break;
        case "e":
          if (!e.shiftKey) break;
          e.preventDefault();
          windowLayoutStore.exitImmersiveMode();
          navigationStore.openSettings("equalizer");
          break;
        case ",":
          e.preventDefault();
          navigationStore.activeTab = "settings";
          break;
        case "[":
          e.preventDefault();
          navigationStore.goBack();
          break;
        case "]":
          e.preventDefault();
          navigationStore.goForward();
          break;
        case "1":
          e.preventDefault();
          instantly(() => windowLayoutStore.toggleSidebarCompact());
          break;
        case "3":
        case "i":
          e.preventDefault();
          instantly(() => windowLayoutStore.toggleRightPanel());
          break;
        case "/":
          e.preventDefault();
          isShortcutsModalOpen = !isShortcutsModalOpen;
          break;
        case "o":
          e.preventDefault();
          openerStore.openFileDialog();
          break;
      }
    }
    const detachDragDrop = openerStore.attachDragDrop();

    const handleWindowFocus = () => {
      // When restoring from minimized or background occlusion on Windows,
      // nudge the layout engine to ensure WebView2 invalidates and repaints
      // any suspended DirectComposition surfaces (#441, #789).
      requestAnimationFrame(() => {
        void document.body.offsetHeight;
        window.dispatchEvent(new Event("resize"));
      });
    };
    window.addEventListener("focus", handleWindowFocus);

    let focusUnlisten: (() => void) | undefined;
    getCurrentWindow()
      .onFocusChanged?.(({ payload: focused }) => {
        if (focused) {
          handleWindowFocus();
        }
      })
      ?.then((unlisten) => {
        focusUnlisten = unlisten;
      })
      .catch((e) => {
        console.warn("Failed to attach window focus listener:", e);
      });

    window.addEventListener("keydown", handleGlobalHotkeys);

    // Forwards uncaught JS errors/rejections to the backend crash log (#684)
    // with benign notice filtering and burst repeat-collapsing (#1261) — without
    // this, a frontend crash a user hits when not running from a terminal
    // leaves no trace anywhere for a bug report to point to.
    const errorReporter = new FrontendErrorReporter();
    window.addEventListener("error", errorReporter.handleWindowError);
    window.addEventListener("unhandledrejection", errorReporter.handleUnhandledRejection);

    return () => {
      window.removeEventListener("keydown", handleGlobalHotkeys);
      window.removeEventListener("focus", handleWindowFocus);
      window.removeEventListener("error", errorReporter.handleWindowError);
      window.removeEventListener("unhandledrejection", errorReporter.handleUnhandledRejection);
      errorReporter.flush();
      detachDragDrop();
      focusUnlisten?.();
    };
  });
</script>

<AppShell bind:shortcutsModalOpen={isShortcutsModalOpen} {instantLayout}>
  {@render children()}
</AppShell>
