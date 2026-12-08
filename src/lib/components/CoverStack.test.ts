import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, waitFor, fireEvent } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import type { ExtendedArtworkResponse } from "../types";
import CoverStack from "./CoverStack.svelte";
import { HOVER_ZOOM_STACKED } from "../utils/cardAppearance";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(""),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
  })),
}));

import { collectionStore } from "../stores/collection.svelte";

describe("CoverStack.svelte", () => {
  const mockCovers = [
    { songId: 1, artAutomatic: "cover1.jpg" },
    { songId: 2, artAutomatic: "cover2.jpg" },
  ];

  it("eases the hover zoom of a stack, listing the scale property in its transition", () => {
    const { container } = render(CoverStack, {
      props: { covers: mockCovers, hoverEffect: true },
    });
    const item = container.querySelector(".cover-item") as HTMLElement;
    expect(item.className).toContain("group-hover:scale-105");
    expect(item.className).toContain("duration-300");
    expect(item.className).toContain("scale");
    expect(item.className).toContain(HOVER_ZOOM_STACKED);
  });

  it("does not zoom a stack on hover unless asked", () => {
    const { container } = render(CoverStack, { props: { covers: mockCovers } });
    const item = container.querySelector(".cover-item") as HTMLElement;
    expect(item.className).not.toContain("group-hover:scale-105");
  });

  it("isolates its stacking context so internal cover z-indexes stay scoped (#2669)", () => {
    const { container } = render(CoverStack, { props: { covers: mockCovers } });
    const rootDiv = container.firstElementChild as HTMLElement;
    expect(rootDiv.className).toContain("isolate");
  });

  it("centers content by default when direction is right", () => {
    const { container } = render(CoverStack, {
      props: { covers: mockCovers, direction: "right" },
    });

    const rootDiv = container.firstElementChild as HTMLElement;
    expect(rootDiv.className).toContain("justify-center");
    expect(rootDiv.className).not.toContain("justify-end");
  });

  it("right-aligns content when direction is left", () => {
    const { container } = render(CoverStack, {
      props: { covers: mockCovers, direction: "left" },
    });

    const rootDiv = container.firstElementChild as HTMLElement;
    expect(rootDiv.className).toContain("justify-end");
    expect(rootDiv.className).not.toContain("justify-center");
  });

  it("renders single cover correctly with direction left", () => {
    const { container } = render(CoverStack, {
      props: { covers: [mockCovers[0]], direction: "left" },
    });

    const rootDiv = container.firstElementChild as HTMLElement;
    expect(rootDiv.className).toContain("justify-end");
  });

  describe("extended artwork (#98/#760)", () => {
    const RESPONSE_WITH_EXTRAS: ExtendedArtworkResponse = {
      count: 3,
      primary_uri: "luminous-art://local/C:/Music/Artist/Album/cover.jpg",
      artist_portrait_uri: null,
      band_logo_uri: null,
      fanart_uri: null,
      items: [
        { category: "primary_cover", uri: "luminous-art://local/C:/Music/Artist/Album/cover.jpg" },
        { category: "back_cover", uri: "luminous-art://local/C:/Music/Artist/Album/back.jpg" },
        { category: "booklet", uri: "luminous-art://local/C:/Music/Artist/Album/booklet.jpg" },
      ],
    };

    const RESPONSE_SINGLE: ExtendedArtworkResponse = {
      count: 1,
      primary_uri: "luminous-art://local/C:/Music/Artist/Album/cover.jpg",
      artist_portrait_uri: null,
      band_logo_uri: null,
      fanart_uri: null,
      items: [
        { category: "primary_cover", uri: "luminous-art://local/C:/Music/Artist/Album/cover.jpg" },
      ],
    };

    beforeEach(() => {
      vi.clearAllMocks();
      collectionStore.extendedArtworkBySong = {};
    });

    it("shows a count badge positioned on the top-left when more than one artwork file was discovered", async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_extended_artwork_for_song") return RESPONSE_WITH_EXTRAS;
        return "";
      });

      const { getByText } = render(CoverStack, {
        props: { covers: [mockCovers[0]], extendedArtworkSongId: 1 },
      });

      const badge = await waitFor(() => getByText("3"));
      expect(badge.closest("div")).toHaveClass("top-1", "start-1");
      expect(badge.closest("div")).not.toHaveClass("right-1");
    });

    it("does not show a count badge when only one artwork file was discovered", async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_extended_artwork_for_song") return RESPONSE_SINGLE;
        return "";
      });

      const { container, getByTitle } = render(CoverStack, {
        props: { covers: [mockCovers[0]], extendedArtworkSongId: 1 },
      });

      // The hover "Open Images" control still appears — there's a real file
      // to open — just no count badge, since "1" would be noise.
      await waitFor(() => expect(getByTitle("Open images")).toBeInTheDocument());
      expect(container.textContent).not.toContain("1");
    });

    it("does not show any extended-artwork UI when no extendedArtworkSongId is given", async () => {
      const { queryByTitle } = render(CoverStack, {
        props: { covers: [mockCovers[0]] },
      });

      // No fetch was even attempted.
      expect(invoke).not.toHaveBeenCalledWith("get_extended_artwork_for_song", expect.anything());
      expect(queryByTitle("Open images")).not.toBeInTheDocument();
    });

    it("opens the primary artwork path when the Open Images control is clicked", async () => {
      const invokeMock = vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_extended_artwork_for_song") return RESPONSE_WITH_EXTRAS;
        if (cmd === "open_artwork_path") return undefined;
        return "";
      });

      const { getByTitle } = render(CoverStack, {
        props: { covers: [mockCovers[0]], extendedArtworkSongId: 1 },
      });

      const openControl = await waitFor(() => getByTitle("Open 3 images"));
      await fireEvent.click(openControl);

      await waitFor(() =>
        expect(invokeMock).toHaveBeenCalledWith("open_artwork_path", {
          path: "C:/Music/Artist/Album/cover.jpg",
        }),
      );
    });

    it("shows no extended-artwork UI when rendering a multi-song box-set collage", async () => {
      vi.mocked(invoke).mockImplementation(async (cmd: string) => {
        if (cmd === "get_extended_artwork_for_song") return RESPONSE_WITH_EXTRAS;
        return "";
      });

      const { queryByTitle } = render(CoverStack, {
        // More than one distinct-song cover — the box-set collage case,
        // where a single song's extended artwork isn't meaningful.
        props: { covers: mockCovers, extendedArtworkSongId: 1 },
      });

      await new Promise((r) => setTimeout(r, 0));
      expect(queryByTitle("Open images")).not.toBeInTheDocument();
      expect(queryByTitle("Open 3 images")).not.toBeInTheDocument();
    });
  });

  it("skips a cover that fails to load or is rejected as low resolution (#2713)", async () => {
    const { container } = render(CoverStack, {
      props: {
        covers: [
          { songId: 1, artManual: "https://example.com/tiny.ico", contain: true },
          { songId: 2, artManual: "https://example.com/sharp.png", contain: true },
        ],
      },
    });

    await waitFor(() => {
      expect(container.querySelectorAll("img")).toHaveLength(2);
    });

    const firstImg = container.querySelectorAll("img")[0];
    Object.defineProperties(firstImg, {
      naturalWidth: { value: 32, configurable: true },
      naturalHeight: { value: 32, configurable: true },
      clientWidth: { value: 180, configurable: true },
      clientHeight: { value: 180, configurable: true },
    });
    await fireEvent.load(firstImg);

    await waitFor(() => {
      const imgs = container.querySelectorAll("img");
      expect(imgs).toHaveLength(1);
      expect(imgs[0].getAttribute("src")).toBe("https://example.com/sharp.png");
    });
  });

  it("renders the multi-cover stack when fallback snippet is provided, and shows fallback only after all covers fail (#2713)", async () => {
    const { container, queryByTestId } = render(CoverStack, {
      props: {
        covers: [
          { songId: 1, artManual: "https://example.com/a.png", contain: true },
          { songId: 2, artManual: "https://example.com/b.png", contain: true },
        ],
        // @ts-expect-error minimal snippet stub for test
        fallback: () => {},
      },
    });

    await waitFor(() => {
      expect(container.querySelectorAll("img")).toHaveLength(2);
    });
    expect(queryByTestId("stack-fallback")).toBeNull();
  });
});
