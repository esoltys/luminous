import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const windowGeometryCallbacks = vi.hoisted(() => [] as Array<() => void>);
const windowState = vi.hoisted(() => ({
  fullscreen: false,
  setFullscreen: vi.fn(async (enabled: boolean) => {
    windowState.fullscreen = enabled;
  }),
  isFullscreen: vi.fn(async () => windowState.fullscreen),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn((cb: () => void) => {
      windowGeometryCallbacks.push(cb);
      return Promise.resolve(() => {});
    }),
    onMoved: vi.fn((cb: () => void) => {
      windowGeometryCallbacks.push(cb);
      return Promise.resolve(() => {});
    }),
    setFullscreen: windowState.setFullscreen,
    isFullscreen: windowState.isFullscreen,
  })),
}));

import { collectionStore } from "./collection.svelte";
import { windowLayoutStore } from "./windowLayout.svelte";

describe("CollectionStore - miniplayer geometry and window-geometry IPC races", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    windowState.fullscreen = false;
    windowLayoutStore.isFullscreen = false;
    // windowGeometryCallbacks is populated once, when the collectionStore
    // singleton's constructor calls initWindowGeometryTracking() at module
    // import time — it must not be cleared per-test, there's no later call
    // that would repopulate it.

    vi.mocked(listen).mockImplementation(async () => () => {});

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "geometry_capture_supported":
          return true;
        case "get_all_app_settings":
          return {};
        default:
          return null;
      }
    });
  });

  it("sends remembered size/position as the toggle target when geometry capture is supported, ignoring any command return value", async () => {
    windowLayoutStore.setMiniplayerGeometry(310, 370, 20, 30);
    windowLayoutStore.setSavedWindowGeometry(1400, 900, 50, 60);

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "geometry_capture_supported") return true;
      return { width: 9999, height: 9999 };
    });

    await windowLayoutStore.enterMiniplayerMode();
    expect(invoke).toHaveBeenCalledWith("enter_miniplayer_mode", {
      width: 310,
      height: 370,
      x: 20,
      y: 30,
    });
    expect(windowLayoutStore.isMiniplayer).toBe(true);
    expect(windowLayoutStore.miniplayerWidth).toBe(310);

    await windowLayoutStore.exitMiniplayerMode();
    expect(invoke).toHaveBeenCalledWith("exit_miniplayer_mode", {
      width: 1400,
      height: 900,
      x: 50,
      y: 60,
    });
    expect(windowLayoutStore.isMiniplayer).toBe(false);
    expect(windowLayoutStore.savedWindowWidth).toBe(1400);
  });

  it("sends no geometry at all when geometry capture is unsupported, letting the backend use its fixed defaults", async () => {
    windowLayoutStore.setMiniplayerGeometry(310, 370, 20, 30);

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "geometry_capture_supported") return false;
      return null;
    });

    await windowLayoutStore.enterMiniplayerMode();
    expect(invoke).toHaveBeenCalledWith("enter_miniplayer_mode", {});
    expect(windowLayoutStore.isMiniplayer).toBe(true);

    await windowLayoutStore.exitMiniplayerMode();
    expect(invoke).toHaveBeenCalledWith("exit_miniplayer_mode", {});
    expect(windowLayoutStore.isMiniplayer).toBe(false);
  });

  it("captures a settled resize/move into the full player's geometry", async () => {
    vi.useFakeTimers();
    try {
      expect(windowLayoutStore.isMiniplayer).toBe(false);
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_window_geometry") return { width: 1500, height: 950, x: 10, y: 20 };
        return null;
      });

      windowGeometryCallbacks.forEach((cb) => cb());
      await vi.advanceTimersByTimeAsync(400);

      expect(windowLayoutStore.savedWindowWidth).toBe(1500);
      expect(windowLayoutStore.savedWindowHeight).toBe(950);
      expect(windowLayoutStore.savedWindowX).toBe(10);
      expect(windowLayoutStore.savedWindowY).toBe(20);
    } finally {
      vi.useRealTimers();
    }
  });

  it("skips geometry capture while a mode toggle is in flight, then captures once settled", async () => {
    // Regression guard for the growth/shrink-per-toggle bug: a resize/move
    // event firing mid-transition (which includes the toggle's own
    // programmatic resize/reposition) must not be captured as genuine.
    vi.useFakeTimers();
    try {
      let resolveEnter: (value: unknown) => void = () => {};
      const pendingEnter = new Promise((resolve) => {
        resolveEnter = resolve;
      });

      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "geometry_capture_supported") return true;
        if (cmd === "enter_miniplayer_mode") return pendingEnter;
        if (cmd === "get_window_geometry") return { width: 1500, height: 950, x: null, y: null };
        return null;
      });

      windowLayoutStore.setMiniplayerGeometry(300, 360);
      const enterPromise = windowLayoutStore.enterMiniplayerMode();

      windowGeometryCallbacks.forEach((cb) => cb());
      await vi.advanceTimersByTimeAsync(400);
      expect(windowLayoutStore.miniplayerWidth).toBe(300);

      resolveEnter(undefined);
      await enterPromise;

      windowGeometryCallbacks.forEach((cb) => cb());
      await vi.advanceTimersByTimeAsync(400);
      expect(windowLayoutStore.miniplayerWidth).toBe(1500);

      await windowLayoutStore.exitMiniplayerMode();
      expect(windowLayoutStore.isMiniplayer).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("blocks exitMiniplayerMode while a prior enterMiniplayerMode call is still in flight", async () => {
    // Rapid back-and-forth toggling (e.g. holding Ctrl+M) could otherwise let
    // exit start reading/resizing the window before enter's own resize IPC
    // call has resolved, corrupting the captured "current size" baseline and
    // compounding into runaway growth on repeated toggles.
    let resolveEnter: (value: unknown) => void = () => {};
    const pendingEnter = new Promise((resolve) => {
      resolveEnter = resolve;
    });
    let exitCallCount = 0;

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "enter_miniplayer_mode") return pendingEnter;
      if (cmd === "exit_miniplayer_mode") {
        exitCallCount++;
        return null;
      }
      return null;
    });

    const enterCall = windowLayoutStore.enterMiniplayerMode();
    expect(windowLayoutStore.isMiniplayer).toBe(true);

    await windowLayoutStore.exitMiniplayerMode();
    expect(exitCallCount).toBe(0);
    expect(windowLayoutStore.isMiniplayer).toBe(true);

    resolveEnter(undefined);
    await enterCall;

    await windowLayoutStore.exitMiniplayerMode();
    expect(exitCallCount).toBe(1);
    expect(windowLayoutStore.isMiniplayer).toBe(false);
  });

  it("toggles fullscreen mode, exits miniplayer first, and suppresses geometry capture while fullscreen", async () => {
    vi.useFakeTimers();
    try {
      windowLayoutStore.setSavedWindowGeometry(1280, 800, 100, 100);
      await windowLayoutStore.enterMiniplayerMode();
      expect(windowLayoutStore.isMiniplayer).toBe(true);

      await windowLayoutStore.toggleFullscreenMode();
      expect(windowLayoutStore.isMiniplayer).toBe(false);
      expect(windowLayoutStore.isFullscreen).toBe(true);
      expect(windowState.setFullscreen).toHaveBeenCalledWith(true);

      // Resize events while fullscreen must not overwrite saved windowed geometry.
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_window_geometry") return { width: 2560, height: 1440, x: 0, y: 0 };
        return null;
      });
      windowGeometryCallbacks.forEach((cb) => cb());
      await vi.advanceTimersByTimeAsync(400);
      expect(windowLayoutStore.savedWindowWidth).toBe(1280);
      expect(windowLayoutStore.savedWindowHeight).toBe(800);

      // Entering miniplayer while fullscreen exits fullscreen first.
      await windowLayoutStore.enterMiniplayerMode();
      expect(windowLayoutStore.isFullscreen).toBe(false);
      expect(windowState.setFullscreen).toHaveBeenCalledWith(false);
      expect(windowLayoutStore.isMiniplayer).toBe(true);

      await windowLayoutStore.exitMiniplayerMode();
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps isMiniplayer true until exit_miniplayer_mode and the restored viewport resize settle (#2517)", async () => {
    const originalInnerWidth = window.innerWidth;
    const originalInnerHeight = window.innerHeight;
    const setViewport = (w: number, h: number) => {
      Object.defineProperty(window, "innerWidth", { configurable: true, value: w });
      Object.defineProperty(window, "innerHeight", { configurable: true, value: h });
      window.dispatchEvent(new Event("resize"));
    };

    try {
      windowLayoutStore.exitImmersiveMode();
      windowLayoutStore.setImmersiveView("visualizer");
      await windowLayoutStore.enterMiniplayerMode();
      setViewport(300, 360);
      expect(windowLayoutStore.isMiniplayer).toBe(true);
      expect(windowLayoutStore.effectiveImmersiveMode).toBe(true);

      let resolveExit: (value: unknown) => void = () => {};
      const pendingExit = new Promise((resolve) => {
        resolveExit = resolve;
      });
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "geometry_capture_supported") return false;
        if (cmd === "exit_miniplayer_mode") return pendingExit;
        return null;
      });

      const exitPromise = windowLayoutStore.exitMiniplayerMode();
      // While the native resize is in flight, isMiniplayer must stay true so the
      // full-player layout does not mount at 300px with forced immersive/visualizer.
      expect(windowLayoutStore.isMiniplayer).toBe(true);

      // Even after exit_miniplayer_mode resolves, if the DOM resize hasn't landed
      // yet, isMiniplayer stays true until the restored viewport arrives.
      resolveExit(undefined);
      await Promise.resolve();
      expect(windowLayoutStore.isMiniplayer).toBe(true);

      setViewport(1280, 800);
      await exitPromise;

      expect(windowLayoutStore.isMiniplayer).toBe(false);
      expect(windowLayoutStore.viewportWidth).toBe(1280);
      expect(windowLayoutStore.isImmersiveForced).toBe(false);
      expect(windowLayoutStore.effectiveImmersiveMode).toBe(false);
    } finally {
      setViewport(originalInnerWidth, originalInnerHeight);
    }
  });

  it("still clears isMiniplayer if exit_miniplayer_mode rejects", async () => {
    await windowLayoutStore.enterMiniplayerMode();
    expect(windowLayoutStore.isMiniplayer).toBe(true);

    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "exit_miniplayer_mode") throw new Error("window error");
      return null;
    });

    await windowLayoutStore.exitMiniplayerMode();
    expect(windowLayoutStore.isMiniplayer).toBe(false);
  });
});
