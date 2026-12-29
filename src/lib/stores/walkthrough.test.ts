import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { walkthroughStore } from "./walkthrough.svelte";
import { resetFirstRunSkippedForTests } from "../utils/firstRunSkipped";
import { navigationStore } from "./navigation.svelte";
import { windowLayoutStore } from "./windowLayout.svelte";
import { playerStore } from "./player.svelte";
import { collectionStore } from "./collection.svelte";

const listeners = vi.hoisted(() => new Map<string, () => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, handler: () => void) => {
    listeners.set(event, handler);
    return () => {};
  }),
}));

describe("WalkthroughStore", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetFirstRunSkippedForTests();
    walkthroughStore.isActive = false;
    walkthroughStore.currentStepIndex = 0;
    walkthroughStore.seenStepIds = new Set();
    walkthroughStore.dismissedThisSession = false;
    walkthroughStore.initialized = true;
    // Full-tour tests opt into a populated library + active playback so
    // every step is available; availability-specific tests below override
    // these back down to the empty/nothing-playing state they're testing.
    collectionStore.stats.total_songs = 5;
    playerStore.currentSong = { id: 1 } as any;
    windowLayoutStore.rightPanelOpen = false;
    windowLayoutStore.viewportWidth = 1280;
  });

  it("loads seen steps from the backend on init", async () => {
    vi.mocked(invoke).mockImplementationOnce(async (cmd) => {
      if (cmd === "get_all_app_settings")
        return { walkthrough_seen_steps: "sidebar,top-navigation" };
      return null;
    });

    await walkthroughStore.init();

    expect(walkthroughStore.seenStepIds).toEqual(new Set(["sidebar", "top-navigation"]));
  });

  it("suppresses auto-resume, recording nothing, when first run is skipped", async () => {
    const original = vi.mocked(invoke).getMockImplementation();
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "first_run_skipped") return true;
      if (cmd === "get_all_app_settings") return {};
      return null;
    });
    walkthroughStore.initialized = false;

    await walkthroughStore.init();
    walkthroughStore.resumeIfNeeded();
    const writes = vi
      .mocked(invoke)
      .mock.calls.filter(
        ([cmd, args]) =>
          cmd === "set_app_setting" && /^walkthrough_/.test((args as { key: string }).key),
      );
    vi.mocked(invoke).mockImplementation(original!);

    expect(walkthroughStore.isActive).toBe(false);
    expect(walkthroughStore.dismissedThisSession).toBe(true);
    expect(writes).toEqual([]);
    // An explicit "Take a quick tour" still works.
    walkthroughStore.start();
    expect(walkthroughStore.isActive).toBe(true);
  });

  it("keeps its own seen steps when sync brings another PC's", async () => {
    await walkthroughStore.init();
    walkthroughStore.seenStepIds = new Set(["sidebar"]);
    vi.mocked(invoke).mockImplementationOnce(async () => ({
      walkthrough_seen_steps: "top-navigation",
    }));

    listeners.get("settings-changed")?.();

    await vi.waitFor(() =>
      expect(walkthroughStore.seenStepIds).toEqual(new Set(["sidebar", "top-navigation"])),
    );
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "walkthrough_seen_steps",
      value: "sidebar,top-navigation",
    });
  });

  it("is initialized only once init() has loaded the saved progress, even if loading fails", async () => {
    walkthroughStore.initialized = false;
    vi.mocked(invoke).mockRejectedValueOnce(new Error("backend unavailable"));
    vi.spyOn(console, "error").mockImplementationOnce(() => {});

    const pending = walkthroughStore.init();
    expect(walkthroughStore.initialized).toBe(false);
    await pending;

    expect(walkthroughStore.initialized).toBe(true);
  });

  it("defaults to no seen steps when the backend has no flag", async () => {
    vi.mocked(invoke).mockImplementationOnce(async (cmd) => {
      if (cmd === "get_all_app_settings") return {};
      return null;
    });

    await walkthroughStore.init();

    expect(walkthroughStore.seenStepIds.size).toBe(0);
  });

  it("migrates the legacy walkthrough_completed flag to every step seen", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_all_app_settings") return { walkthrough_completed: "true" };
      return null;
    });

    await walkthroughStore.init();

    expect(walkthroughStore.seenStepIds.size).toBe(walkthroughStore.totalSteps);
    expect(walkthroughStore.hasPendingSteps).toBe(false);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "walkthrough_seen_steps",
      value: expect.stringContaining("sidebar"),
    });
  });

  it("start() activates the tour at the first step", () => {
    walkthroughStore.currentStepIndex = 3;
    walkthroughStore.start();

    expect(walkthroughStore.isActive).toBe(true);
    expect(walkthroughStore.currentStepIndex).toBe(0);
    expect(walkthroughStore.currentStep.id).toBe("sidebar");
  });

  it("next() advances through every step and finishes (persisting all as seen) after the last one", () => {
    walkthroughStore.start();
    const total = walkthroughStore.totalSteps;

    for (let i = 1; i < total; i++) {
      walkthroughStore.next();
      expect(walkthroughStore.currentStepIndex).toBe(i);
      expect(walkthroughStore.isActive).toBe(true);
    }

    walkthroughStore.next();

    expect(walkthroughStore.isActive).toBe(false);
    expect(walkthroughStore.hasPendingSteps).toBe(false);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "walkthrough_seen_steps",
      value: expect.any(String),
    });
  });

  it("prev() moves back a step and does nothing at the first step", () => {
    walkthroughStore.start();
    walkthroughStore.next();
    expect(walkthroughStore.currentStepIndex).toBe(1);

    walkthroughStore.prev();
    expect(walkthroughStore.currentStepIndex).toBe(0);

    walkthroughStore.prev();
    expect(walkthroughStore.currentStepIndex).toBe(0);
  });

  it("skip() deactivates the tour and persists only the steps actually shown", () => {
    walkthroughStore.start();
    walkthroughStore.next(); // top-navigation
    walkthroughStore.skip();

    expect(walkthroughStore.isActive).toBe(false);
    expect(walkthroughStore.seenStepIds).toEqual(new Set(["sidebar", "top-navigation"]));
    // Steps never reached (collection-view onward) stay pending for a future resume.
    expect(walkthroughStore.hasPendingSteps).toBe(true);
  });

  it("the collection-view step's beforeStep switches to the collection tab on an albums/artists sub-tab", () => {
    navigationStore.activeTab = "home";
    navigationStore.activeSubTab = "songs";
    walkthroughStore.start();

    walkthroughStore.next(); // top-navigation
    walkthroughStore.next(); // collection-view

    expect(walkthroughStore.currentStep.id).toBe("collection-view");
    expect(navigationStore.activeTab).toBe("collection");
    expect(["albums", "artists"]).toContain(navigationStore.activeSubTab);
  });

  it("the right-panel step's beforeStep opens the right panel when something is playing and it's closed", () => {
    walkthroughStore.start();

    while (walkthroughStore.currentStep.id !== "right-panel") {
      walkthroughStore.next();
    }

    expect(windowLayoutStore.rightPanelVisible).toBe(true);
  });

  it("leaves the right panel open if it was already open before the tour", () => {
    windowLayoutStore.rightPanelOpen = true;
    walkthroughStore.start();
    while (walkthroughStore.currentStep.id !== "right-panel") walkthroughStore.next();
    expect(windowLayoutStore.rightPanelVisible).toBe(true);

    walkthroughStore.next(); // library-folders — leaving right-panel
    expect(windowLayoutStore.rightPanelVisible).toBe(true);
  });

  it("closes the right panel again as soon as the tour moves past that step, not just at the end", () => {
    windowLayoutStore.rightPanelOpen = false;
    walkthroughStore.start();
    while (walkthroughStore.currentStep.id !== "right-panel") walkthroughStore.next();
    expect(windowLayoutStore.rightPanelVisible).toBe(true);

    // Playback stops right as they move on — no visible PlayerBar left to
    // close the panel with, so the tour must restore it itself here rather
    // than waiting for finish()/skip().
    playerStore.currentSong = undefined;
    walkthroughStore.next(); // library-folders

    expect(windowLayoutStore.rightPanelVisible).toBe(false);
  });

  it("closes the right panel it opened if the tour is skipped while still on that step", () => {
    windowLayoutStore.rightPanelOpen = false;
    walkthroughStore.start();
    while (walkthroughStore.currentStep.id !== "right-panel") walkthroughStore.next();
    expect(windowLayoutStore.rightPanelVisible).toBe(true);

    walkthroughStore.skip();

    expect(windowLayoutStore.rightPanelVisible).toBe(false);
  });

  it("returns to Home when the tour ends on the library-folders step", () => {
    walkthroughStore.start();
    while (walkthroughStore.currentStep.id !== "library-folders") walkthroughStore.next();
    expect(navigationStore.activeTab).toBe("settings");

    walkthroughStore.next(); // finishes the tour

    expect(walkthroughStore.isActive).toBe(false);
    expect(navigationStore.activeTab).toBe("home");
  });

  it("returns to Home when the tour is skipped on the library-folders step", () => {
    walkthroughStore.start();
    while (walkthroughStore.currentStep.id !== "library-folders") walkthroughStore.next();

    walkthroughStore.skip();

    expect(navigationStore.activeTab).toBe("home");
  });

  it("doesn't reopen a panel the user closed themselves mid-step", () => {
    windowLayoutStore.rightPanelOpen = false;
    walkthroughStore.start();
    while (walkthroughStore.currentStep.id !== "right-panel") walkthroughStore.next();
    expect(windowLayoutStore.rightPanelVisible).toBe(true);

    windowLayoutStore.rightPanelOpen = false; // user closes it manually
    walkthroughStore.next(); // library-folders

    expect(windowLayoutStore.rightPanelVisible).toBe(false);
  });

  it("waits for the library to hold songs before auto-resuming", () => {
    walkthroughStore.initialized = true;
    walkthroughStore.dismissedThisSession = false;
    walkthroughStore.isActive = false;
    walkthroughStore.seenStepIds = new Set();
    collectionStore.stats.total_songs = 0;

    walkthroughStore.resumeIfNeeded();
    expect(walkthroughStore.isActive).toBe(false);

    collectionStore.stats.total_songs = 1;
    walkthroughStore.resumeIfNeeded();
    expect(walkthroughStore.isActive).toBe(true);
  });

  describe("skipping steps unavailable in the current app state", () => {
    it("skips collection-view when the library is empty", () => {
      collectionStore.stats.total_songs = 0;
      walkthroughStore.start();

      walkthroughStore.next(); // top-navigation
      walkthroughStore.next(); // would be collection-view, but it's unavailable

      expect(walkthroughStore.currentStep.id).not.toBe("collection-view");
    });

    it("places player-bar-visualizer between player-bar-controls and player-bar-toolbar", () => {
      walkthroughStore.start();
      const ids = walkthroughStore.availableSteps.map((s) => s.id);
      const controlsIdx = ids.indexOf("player-bar-controls");

      expect(ids[controlsIdx + 1]).toBe("player-bar-visualizer");
      expect(ids[controlsIdx + 2]).toBe("player-bar-toolbar");
    });

    it("skips player-bar-visualizer when the dock visualizer is hidden in a narrow window", () => {
      windowLayoutStore.viewportWidth = 900;
      walkthroughStore.start();

      expect(windowLayoutStore.isDockSpectrumHidden).toBe(true);
      expect(walkthroughStore.availableSteps.map((s) => s.id)).not.toContain(
        "player-bar-visualizer",
      );
      expect(walkthroughStore.availableSteps.map((s) => s.id)).toContain("player-bar-toolbar");
    });

    it("skips every player-bar/right-panel step when nothing is playing, landing on library-folders", () => {
      playerStore.currentSong = undefined;
      walkthroughStore.start();

      walkthroughStore.next(); // top-navigation
      walkthroughStore.next(); // collection-view (library still populated)
      walkthroughStore.next(); // skips player-bar-cover/controls/visualizer/toolbar/right-panel in one call
      walkthroughStore.next(); // library-folders

      expect(walkthroughStore.currentStep.id).toBe("library-folders");
    });

    it("finish()es immediately if every remaining step is unavailable", () => {
      collectionStore.stats.total_songs = 0;
      playerStore.currentSong = undefined;
      walkthroughStore.start();

      walkthroughStore.next(); // top-navigation
      walkthroughStore.next(); // support
      walkthroughStore.next(); // library-folders
      expect(walkthroughStore.currentStep.id).toBe("library-folders");

      walkthroughStore.next();

      expect(walkthroughStore.isActive).toBe(false);
    });

    it("prev() steps back over unavailable steps too", () => {
      playerStore.currentSong = undefined;
      walkthroughStore.start();
      walkthroughStore.next(); // top-navigation
      walkthroughStore.next(); // collection-view
      walkthroughStore.next(); // support
      walkthroughStore.next(); // library-folders
      expect(walkthroughStore.currentStep.id).toBe("library-folders");

      walkthroughStore.prev(); // support
      walkthroughStore.prev();

      expect(walkthroughStore.currentStep.id).toBe("collection-view");
    });

    it("availableSteps/currentAvailableIndex reflect only this run's reachable steps", () => {
      collectionStore.stats.total_songs = 0;
      playerStore.currentSong = undefined;
      walkthroughStore.start();

      // sidebar, top-navigation, library-folders — not every step.
      expect(walkthroughStore.availableSteps.map((s) => s.id)).toEqual([
        "sidebar",
        "top-navigation",
        "support",
        "library-folders",
      ]);
      expect(walkthroughStore.currentAvailableIndex).toBe(0);

      walkthroughStore.next();
      expect(walkthroughStore.currentAvailableIndex).toBe(1);
      walkthroughStore.next();
      expect(walkthroughStore.currentAvailableIndex).toBe(2);
      walkthroughStore.next();
      expect(walkthroughStore.currentAvailableIndex).toBe(3);
    });
  });

  describe("resuming across sessions (per-step seen tracking)", () => {
    it("hasPendingSteps is false once every currently-available step has been seen", () => {
      collectionStore.stats.total_songs = 0;
      playerStore.currentSong = undefined;
      walkthroughStore.start();
      while (walkthroughStore.isActive) walkthroughStore.next();

      expect(walkthroughStore.hasPendingSteps).toBe(false);
    });

    it("hasPendingSteps becomes true again once a previously-unavailable step becomes available", () => {
      collectionStore.stats.total_songs = 0;
      playerStore.currentSong = undefined;
      walkthroughStore.start();
      while (walkthroughStore.isActive) walkthroughStore.next();
      expect(walkthroughStore.hasPendingSteps).toBe(false);

      // The library gets its first songs later on.
      collectionStore.stats.total_songs = 3;

      expect(walkthroughStore.hasPendingSteps).toBe(true);
    });

    it("start('resume') only offers steps not yet seen, skipping ones already shown", () => {
      collectionStore.stats.total_songs = 0;
      playerStore.currentSong = undefined;
      walkthroughStore.start();
      while (walkthroughStore.isActive) walkthroughStore.next();

      // Now everything is available (library + playback), but sidebar/top-navigation/
      // library-folders were already seen on the first, emptier run.
      collectionStore.stats.total_songs = 5;
      playerStore.currentSong = { id: 1 } as any;
      walkthroughStore.start("resume");

      expect(walkthroughStore.currentStep.id).toBe("collection-view");
      expect(walkthroughStore.availableSteps.map((s) => s.id)).not.toContain("sidebar");
    });

    it("start('full') replays every available step regardless of prior viewing", () => {
      walkthroughStore.seenStepIds = new Set(["sidebar", "top-navigation"]);
      walkthroughStore.start("full");

      expect(walkthroughStore.currentStep.id).toBe("sidebar");
      expect(walkthroughStore.availableSteps.map((s) => s.id)).toContain("sidebar");
    });

    it("resumeIfNeeded() starts resume mode when initialized and steps are pending", () => {
      walkthroughStore.resumeIfNeeded();

      expect(walkthroughStore.isActive).toBe(true);
      expect(walkthroughStore.currentStep.id).toBe("sidebar");
    });

    it("resumeIfNeeded() does not restart after skip(), even when new steps become available", () => {
      walkthroughStore.start("resume");
      walkthroughStore.skip();

      expect(walkthroughStore.isActive).toBe(false);
      expect(walkthroughStore.hasPendingSteps).toBe(true);

      walkthroughStore.resumeIfNeeded();
      expect(walkthroughStore.isActive).toBe(false);

      // Even if a new step becomes available later in the same session, stay dismissed.
      playerStore.currentSong = { id: 2 } as any;
      walkthroughStore.resumeIfNeeded();
      expect(walkthroughStore.isActive).toBe(false);
    });

    it("manual start('full') clears session dismissal", () => {
      walkthroughStore.start("resume");
      walkthroughStore.skip();
      expect(walkthroughStore.dismissedThisSession).toBe(true);

      collectionStore.stats.total_songs = 0;
      playerStore.currentSong = undefined;
      walkthroughStore.start("full");
      expect(walkthroughStore.dismissedThisSession).toBe(false);
      while (walkthroughStore.isActive) walkthroughStore.next();

      // Now that the manual tour finished on an empty library, adding songs later can auto-resume.
      collectionStore.stats.total_songs = 5;
      walkthroughStore.resumeIfNeeded();
      expect(walkthroughStore.isActive).toBe(true);
      expect(walkthroughStore.currentStep.id).toBe("collection-view");
    });
  });
});
