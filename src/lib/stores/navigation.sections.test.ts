import { describe, it, expect, vi, beforeEach } from "vitest";

const COLLAPSED_KEY = "navigation_collapsedSections";

describe("navigationStore collapsible sidebar sections", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.resetModules();
  });

  it("defaults all four sections to expanded", async () => {
    const { navigationStore } = await import("./navigation.svelte");
    expect(navigationStore.isSectionExpanded("library")).toBe(true);
    expect(navigationStore.isSectionExpanded("playlists")).toBe(true);
    expect(navigationStore.isSectionExpanded("files")).toBe(true);
    expect(navigationStore.isSectionExpanded("radio")).toBe(true);
  });

  it("toggles sections independently and persists to app_state", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const { navigationStore } = await import("./navigation.svelte");

    navigationStore.toggleSection("library");
    expect(navigationStore.isSectionExpanded("library")).toBe(false);
    expect(navigationStore.isSectionExpanded("playlists")).toBe(true);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: COLLAPSED_KEY,
      value: JSON.stringify(["library"]),
    });

    navigationStore.toggleSection("radio");
    expect(navigationStore.isSectionExpanded("radio")).toBe(false);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: COLLAPSED_KEY,
      value: JSON.stringify(["library", "radio"]),
    });

    navigationStore.toggleSection("library");
    expect(navigationStore.isSectionExpanded("library")).toBe(true);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: COLLAPSED_KEY,
      value: JSON.stringify(["radio"]),
    });

    navigationStore.toggleSection("radio");
    expect(navigationStore.isSectionExpanded("radio")).toBe(true);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: COLLAPSED_KEY,
      value: JSON.stringify([]),
    });
  });

  it("restores collapsed sections from localStorage on startup and ignores invalid entries", async () => {
    localStorage.setItem(COLLAPSED_KEY, JSON.stringify(["playlists", "bogus", "files"]));

    const { navigationStore } = await import("./navigation.svelte");
    expect(navigationStore.isSectionExpanded("library")).toBe(true);
    expect(navigationStore.isSectionExpanded("playlists")).toBe(false);
    expect(navigationStore.isSectionExpanded("files")).toBe(false);
    expect(navigationStore.isSectionExpanded("radio")).toBe(true);
  });

  it("falls back to all expanded when localStorage contains malformed JSON", async () => {
    localStorage.setItem(COLLAPSED_KEY, "{not-valid-json");
    const errSpy = vi.spyOn(console, "error").mockImplementation(() => {});

    const { navigationStore } = await import("./navigation.svelte");
    expect(navigationStore.isSectionExpanded("library")).toBe(true);
    expect(navigationStore.isSectionExpanded("playlists")).toBe(true);
    expect(navigationStore.isSectionExpanded("files")).toBe(true);
    expect(navigationStore.isSectionExpanded("radio")).toBe(true);

    errSpy.mockRestore();
  });
});
