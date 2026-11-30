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

  it("toggles sections independently and persists to localStorage", async () => {
    const { navigationStore } = await import("./navigation.svelte");

    navigationStore.toggleSection("library");
    expect(navigationStore.isSectionExpanded("library")).toBe(false);
    expect(navigationStore.isSectionExpanded("playlists")).toBe(true);
    expect(JSON.parse(localStorage.getItem(COLLAPSED_KEY)!)).toEqual(["library"]);

    navigationStore.toggleSection("radio");
    expect(navigationStore.isSectionExpanded("radio")).toBe(false);
    expect(JSON.parse(localStorage.getItem(COLLAPSED_KEY)!)).toEqual(["library", "radio"]);

    navigationStore.toggleSection("library");
    expect(navigationStore.isSectionExpanded("library")).toBe(true);
    expect(JSON.parse(localStorage.getItem(COLLAPSED_KEY)!)).toEqual(["radio"]);

    navigationStore.toggleSection("radio");
    expect(navigationStore.isSectionExpanded("radio")).toBe(true);
    expect(localStorage.getItem(COLLAPSED_KEY)).toBeNull();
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
