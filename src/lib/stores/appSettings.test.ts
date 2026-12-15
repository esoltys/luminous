import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { appSettingsStore } from "./appSettings.svelte";

describe("appSettingsStore", () => {
  let settingsChangedHandler: (() => void) | null = null;
  let backendSettings: Record<string, string> = {};

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    appSettingsStore.resetForTest();
    settingsChangedHandler = null;
    backendSettings = {};

    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "get_all_app_settings") return { ...backendSettings };
      if (cmd === "set_app_setting") return null;
      return null;
    });

    vi.mocked(listen).mockImplementation(async (event, handler) => {
      if (event === "settings-changed") {
        settingsChangedHandler = handler as () => void;
      }
      return () => {};
    });
  });

  it("hydrates from get_all_app_settings and exposes typed getters", async () => {
    backendSettings = {
      layout_sidebarOpen: "false",
      layout_sidebarWidth: "312",
      navigation_collapsedSections: '["files","radio"]',
    };

    await appSettingsStore.init();

    expect(appSettingsStore.loaded).toBe(true);
    expect(appSettingsStore.getBoolean("layout_sidebarOpen", true)).toBe(false);
    expect(appSettingsStore.getInt("layout_sidebarWidth", 256)).toBe(312);
    expect(appSettingsStore.getJson<string[]>("navigation_collapsedSections", [])).toEqual([
      "files",
      "radio",
    ]);
  });

  it("migrates portable localStorage keys to app_state once and removes them from localStorage", async () => {
    localStorage.setItem("layout_sidebarOpen", "false");
    localStorage.setItem("stats_range", "28d");
    localStorage.setItem("layout_rightPanelOpen", "false");
    // Machine-local geometry must NOT be migrated or removed.
    localStorage.setItem("layout_savedWindowWidth", "1440");

    await appSettingsStore.init();

    expect(appSettingsStore.getBoolean("layout_sidebarOpen", true)).toBe(false);
    expect(appSettingsStore.get("stats_range")).toBe("28d");
    expect(appSettingsStore.getBoolean("layout_rightPanelPinned", true)).toBe(false);

    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "layout_sidebarOpen",
      value: "false",
    });
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "stats_range",
      value: "28d",
    });
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "layout_rightPanelPinned",
      value: "false",
    });

    expect(localStorage.getItem("layout_sidebarOpen")).toBeNull();
    expect(localStorage.getItem("stats_range")).toBeNull();
    expect(localStorage.getItem("layout_rightPanelOpen")).toBeNull();
    expect(localStorage.getItem("layout_savedWindowWidth")).toBe("1440");
  });

  it("does not overwrite existing app_state values with stale localStorage", async () => {
    backendSettings = { stats_range: "1y" };
    localStorage.setItem("stats_range", "7d");

    await appSettingsStore.init();

    expect(appSettingsStore.get("stats_range")).toBe("1y");
    expect(invoke).not.toHaveBeenCalledWith("set_app_setting", {
      key: "stats_range",
      value: "7d",
    });
    expect(localStorage.getItem("stats_range")).toBeNull();
  });

  it("updates reactive cache immediately on set() and persists via set_app_setting", async () => {
    await appSettingsStore.init();

    appSettingsStore.set("visualizer_preset", "waveform");

    expect(appSettingsStore.get("visualizer_preset")).toBe("waveform");
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "visualizer_preset",
      value: "waveform",
    });
  });

  it("reloads settings when settings-changed event fires", async () => {
    backendSettings = { home_discover_view: "cards" };
    await appSettingsStore.init();
    expect(appSettingsStore.get("home_discover_view")).toBe("cards");

    backendSettings = { home_discover_view: "rows" };
    expect(settingsChangedHandler).not.toBeNull();
    settingsChangedHandler!();
    await vi.waitFor(() => {
      expect(appSettingsStore.get("home_discover_view")).toBe("rows");
    });
  });
});
