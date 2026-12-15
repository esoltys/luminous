import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
  })),
}));

import { collectionStore } from "./collection.svelte";
import { windowLayoutStore } from "./windowLayout.svelte";
import { appSettingsStore } from "./appSettings.svelte";

describe("CollectionStore - sidebar/right-panel layout and responsive breakpoints", () => {
  beforeEach(() => {
    vi.clearAllMocks();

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

  describe("info sidebar pinning", () => {
    beforeEach(() => {
      localStorage.clear();
      windowLayoutStore.setRightPanelPinned(true);
    });

    it("toggleRightPanel hides a docked sidebar to the rail, without an overlay", () => {
      windowLayoutStore.toggleRightPanel();
      expect(windowLayoutStore.rightPanelPinned).toBe(false);
      expect(windowLayoutStore.rightPanelPeeking).toBe(false);
      expect(windowLayoutStore.rightPanelVisible).toBe(false);
    });

    it("toggleRightPanel docks the sidebar from the rail or an overlay", () => {
      windowLayoutStore.setRightPanelPinned(false);
      windowLayoutStore.setRightPanelPeeking(false);
      windowLayoutStore.toggleRightPanel();
      expect(windowLayoutStore.rightPanelPinned).toBe(true);

      windowLayoutStore.setRightPanelPinned(false);
      expect(windowLayoutStore.rightPanelPeeking).toBe(true);
      windowLayoutStore.toggleRightPanel();
      expect(windowLayoutStore.rightPanelPinned).toBe(true);
      expect(windowLayoutStore.rightPanelPeeking).toBe(false);
    });

    it("unpinning keeps the sidebar up as an overlay", () => {
      windowLayoutStore.setRightPanelPinned(false);
      expect(windowLayoutStore.rightPanelPeeking).toBe(true);
      expect(windowLayoutStore.rightPanelVisible).toBe(true);
    });

    it("treats the legacy rightPanelOpen name as docked", () => {
      windowLayoutStore.rightPanelOpen = false;
      expect(windowLayoutStore.rightPanelPinned).toBe(false);
      expect(windowLayoutStore.rightPanelPeeking).toBe(false);
      windowLayoutStore.rightPanelOpen = true;
      expect(windowLayoutStore.rightPanelPinned).toBe(true);
    });

    it("persists the pinned state", () => {
      windowLayoutStore.setRightPanelPinned(false);
      expect(invoke).toHaveBeenCalledWith("set_app_setting", {
        key: "layout_rightPanelPinned",
        value: "false",
      });
      windowLayoutStore.setRightPanelPinned(true);
      expect(invoke).toHaveBeenCalledWith("set_app_setting", {
        key: "layout_rightPanelPinned",
        value: "true",
      });
    });

    it("reports hasRightNotch only when unpinned and above the right-panel breakpoint", () => {
      windowLayoutStore.viewportWidth = 1400;
      windowLayoutStore.setRightPanelPinned(true);
      expect(windowLayoutStore.hasRightNotch).toBe(false);

      windowLayoutStore.setRightPanelPinned(false);
      expect(windowLayoutStore.hasRightNotch).toBe(true);

      windowLayoutStore.viewportWidth = 500;
      expect(windowLayoutStore.hasRightNotch).toBe(false);

      windowLayoutStore.viewportWidth = 1400;
      windowLayoutStore.setRightPanelPinned(true);
    });
  });

  it("toggles and persists layout states (sidebar, right panel, immersive mode)", () => {
    windowLayoutStore.sidebarOpen = false;
    windowLayoutStore.setSidebarWidth(300);
    windowLayoutStore.toggleSidebarCompact();
    expect(windowLayoutStore.sidebarOpen).toBe(true);
    expect(windowLayoutStore.sidebarWidth).toBeLessThan(300);
    windowLayoutStore.toggleSidebarCompact();
    expect(windowLayoutStore.sidebarWidth).toBe(300);

    const initialRight = windowLayoutStore.rightPanelVisible;
    windowLayoutStore.toggleRightPanel();
    expect(windowLayoutStore.rightPanelVisible).toBe(!initialRight);

    windowLayoutStore.setRightPanelWidth(320);
    expect(windowLayoutStore.rightPanelWidth).toBe(320);

    windowLayoutStore.immersiveMode = true;
    windowLayoutStore.exitImmersiveMode();
    expect(windowLayoutStore.immersiveMode).toBe(false);
  });

  it("switches between cover and visualizer immersive views in place and toggles off when clicking the active view (#2236)", () => {
    localStorage.clear();
    appSettingsStore.resetForTest();
    windowLayoutStore.immersiveMode = false;
    windowLayoutStore.setImmersiveView("cover");

    // 1. Entering via visualizer from normal view opens immersive visualizer
    windowLayoutStore.toggleImmersiveMode("visualizer");
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("visualizer");
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "layout_immersiveMode",
      value: "true",
    });
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "layout_immersiveView",
      value: "visualizer",
    });

    // 2. Clicking cover while in immersive visualizer switches view in place without exiting immersive mode
    windowLayoutStore.toggleImmersiveMode("cover");
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("cover");
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "layout_immersiveView",
      value: "cover",
    });

    // 3. Clicking visualizer while in immersive cover switches back to visualizer in place
    windowLayoutStore.toggleImmersiveMode("visualizer");
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("visualizer");

    // 4. Clicking visualizer again while already in immersive visualizer exits immersive mode
    windowLayoutStore.toggleImmersiveMode("visualizer");
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "layout_immersiveMode",
      value: "false",
    });

    // 5. Argument-less toggle (e.g. Ctrl+2 hotkey) flips immersiveMode while preserving the last immersiveView
    windowLayoutStore.toggleImmersiveMode();
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("visualizer");
    windowLayoutStore.toggleImmersiveMode();
    expect(windowLayoutStore.immersiveMode).toBe(false);
  });

  it("derives responsive breakpoint flags from viewportWidth/viewportHeight without touching stored preferences", () => {
    windowLayoutStore.sidebarOpen = true;
    windowLayoutStore.setSidebarWidth(300);
    windowLayoutStore.rightPanelOpen = true;
    windowLayoutStore.immersiveMode = false;

    // Large: nothing auto-collapsed.
    windowLayoutStore.viewportWidth = 1200;
    windowLayoutStore.viewportHeight = 800;
    expect(windowLayoutStore.isSidebarAutoCollapsed).toBe(false);
    expect(windowLayoutStore.isRightPanelAutoHidden).toBe(false);
    expect(windowLayoutStore.isImmersiveForced).toBe(false);
    expect(windowLayoutStore.effectiveImmersiveMode).toBe(false);
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(false);

    // Medium (between 768px and 1024px): sidebar auto-collapses, but right panel and playbar controls stay visible.
    windowLayoutStore.viewportWidth = 800;
    expect(windowLayoutStore.isSidebarAutoCollapsed).toBe(true);
    expect(windowLayoutStore.isRightPanelAutoHidden).toBe(false);
    expect(windowLayoutStore.isImmersiveForced).toBe(false);
    expect(windowLayoutStore.sidebarWidth).toBe(300);
    expect(windowLayoutStore.rightPanelOpen).toBe(true);

    // Below 768px: right panel auto-hides. 700px and 640px are still Full tier for PlayerBar.
    windowLayoutStore.viewportWidth = 700;
    expect(windowLayoutStore.isSidebarAutoCollapsed).toBe(true);
    expect(windowLayoutStore.isRightPanelAutoHidden).toBe(true);
    expect(windowLayoutStore.isPlayerBarCompact).toBe(false);
    expect(windowLayoutStore.isImmersiveForced).toBe(false);

    windowLayoutStore.viewportWidth = 640;
    expect(windowLayoutStore.isPlayerBarCompact).toBe(false);
    expect(windowLayoutStore.isImmersiveForced).toBe(false);

    // Below 640px: PlayerBar transitions to Compact tier at the exact same breakpoint where Immersive Mode force-engages.
    windowLayoutStore.viewportWidth = 639;
    expect(windowLayoutStore.isPlayerBarCompact).toBe(true);
    expect(windowLayoutStore.isImmersiveForced).toBe(true);
    expect(windowLayoutStore.effectiveImmersiveMode).toBe(true);

    // Small: immersive force-engages via the derived flag only.
    windowLayoutStore.viewportWidth = 500;
    expect(windowLayoutStore.isPlayerBarCompact).toBe(true);
    expect(windowLayoutStore.isImmersiveForced).toBe(true);
    expect(windowLayoutStore.effectiveImmersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveMode).toBe(false);

    // Widening back out restores the large-tier flags without any stored
    // preference having been mutated along the way.
    windowLayoutStore.viewportWidth = 1200;
    expect(windowLayoutStore.isSidebarAutoCollapsed).toBe(false);
    expect(windowLayoutStore.isRightPanelAutoHidden).toBe(false);
    expect(windowLayoutStore.effectiveImmersiveMode).toBe(false);

    // Height is independent of width: < 160px collapses to playbar-only mode.
    windowLayoutStore.viewportHeight = 140;
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(true);
    windowLayoutStore.viewportHeight = 160;
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(false);
    windowLayoutStore.viewportHeight = 800;
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(false);

    // Pinned playlist headers compact at a taller height than scrolling detail headers (#2273).
    windowLayoutStore.viewportHeight = 700;
    expect(windowLayoutStore.isPinnedHeaderCollapsed).toBe(true);
    expect(windowLayoutStore.isDetailHeaderCollapsed).toBe(false);
    windowLayoutStore.viewportHeight = 760;
    expect(windowLayoutStore.isPinnedHeaderCollapsed).toBe(false);
  });

  it("toggles sidebar compact state between 64px and expanded width", () => {
    windowLayoutStore.sidebarOpen = true;
    windowLayoutStore.setSidebarWidth(256);
    expect(windowLayoutStore.sidebarWidth).toBe(256);

    // Toggle compact -> collapses to 64px
    windowLayoutStore.toggleSidebarCompact();
    expect(windowLayoutStore.sidebarWidth).toBe(64);

    // Toggle compact again -> expands to 256px
    windowLayoutStore.toggleSidebarCompact();
    expect(windowLayoutStore.sidebarWidth).toBe(256);

    // If sidebar was hidden, toggleSidebarCompact opens and expands it
    windowLayoutStore.sidebarOpen = false;
    windowLayoutStore.sidebarWidth = 64;
    windowLayoutStore.toggleSidebarCompact();
    expect(windowLayoutStore.sidebarOpen).toBe(true);
    expect(windowLayoutStore.sidebarWidth).toBe(256);
  });
});
