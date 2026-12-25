import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({
    onResized: vi.fn(() => Promise.resolve(() => {})),
    onMoved: vi.fn(() => Promise.resolve(() => {})),
  })),
}));

import ImmersiveVisualizer from "./ImmersiveVisualizer.svelte";
import { i18n } from "../stores/i18n.svelte";
import { immersiveDock } from "../stores/immersiveDock.svelte";
import { playerStore } from "../stores/player.svelte";
import { salmonRunScore } from "../stores/salmonRunScore.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { visualizerStore } from "../stores/visualizer.svelte";
import { registerPreset } from "../visualizers/registry.svelte";
import type { Song } from "../types";
import type { SpectrumFrame } from "../utils/spectrumEnable";
import type { VisualizerFrame, VisualizerTrack } from "../visualizers/types";

describe("ImmersiveVisualizer.svelte (#2236)", () => {
  const mockSong: Song = {
    id: 42,
    source: "local_file",
    filetype: "FLAC",
    path: "/music/test.flac",
    title: "Neon Horizon",
    artist: "Synthwave Collective",
    album: "Midnight Grid",
    album_artist: "Synthwave Collective",
    composer: "Synthwave Collective",
    genre: "Electronic",
    year: 2026,
    track: 1,
    disc: 1,
    compilation: false,
    length_nanosec: 210_000_000_000,
    beginning_nanosec: 0,
    end_nanosec: 210_000_000_000,
    rating: 5,
    playcount: 3,
    skipcount: 0,
    art_embedded: false,
    art_unset: false,
    unavailable: false,
    loved: 0,
    is_instrumental: false,
    not_included: false,
    isLive: false,

    bpm_detected: false,

    key_detected: false,
  };

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(listen).mockImplementation(async () => () => {});
    vi.mocked(invoke).mockImplementation(async () => null);
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = true;
    windowLayoutStore.setImmersiveView("visualizer");
  });

  it("renders the compact song header and voxel visualizer canvas, and switches to cover view when the thumbnail is clicked", async () => {
    const { getByTestId, getByText, getByTitle, queryByText } = render(ImmersiveVisualizer, {
      active: true,
    });

    expect(getByTestId("immersive-visualizer")).toBeInTheDocument();
    expect(getByTestId("immersive-visualizer-canvas")).toBeInTheDocument();
    const detailsBox = getByTestId("immersive-visualizer-song-details");
    const title = getByText("Neon Horizon");
    const album = getByText("Midnight Grid");
    const artist = getByText("Synthwave Collective");

    // The header is the song itself, with no "Now playing" chip above it.
    expect(queryByText("Now playing")).toBeNull();
    expect(detailsBox).toContainElement(title);
    expect(detailsBox).toContainElement(album);
    expect(detailsBox).toContainElement(artist);
    expect(title.compareDocumentPosition(album) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(album.compareDocumentPosition(artist) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    const thumbBtn = getByTitle("Immersive mode");
    await fireEvent.click(thumbBtn);

    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("cover");
  });

  it("keeps descenders of the leading-none truncated title and artist lines inside their clip box (#2250)", () => {
    const { getByText } = render(ImmersiveVisualizer, { active: true });
    // jsdom has no layout, so assert the mechanism: bottom padding extends the overflow clip box
    // below the 1em line box, and the matching negative margin keeps the header height unchanged.
    for (const line of [getByText("Neon Horizon"), getByText("Synthwave Collective")]) {
      expect(line).toHaveClass("leading-none", "truncate", "pb-[0.2em]", "-mb-[0.2em]");
    }
  });

  it("renders the full-bleed stage without a card background and layers the song header on top (#2695)", () => {
    const { getByTestId } = render(ImmersiveVisualizer, { active: true });
    const root = getByTestId("immersive-visualizer");
    expect(root).toHaveClass("w-full", "h-full", "@container");
    expect(root).not.toHaveClass("max-w-5xl", "max-h-[600px]");

    const stage = getByTestId("immersive-visualizer-stage");
    expect(stage).toHaveClass("absolute", "inset-0", "z-0");
    expect(stage.className).not.toContain("bg-brand-sidebar");
    expect(stage.className).not.toContain("rounded-2xl");
    expect(stage.className).not.toContain("border");

    const header = getByTestId("immersive-visualizer-header");
    expect(header).toHaveClass("relative", "z-10", "pointer-events-none");
  });

  it("subscribes to spectrum-data events and renders on the canvas when active", async () => {
    let spectrumCallback: ((event: { payload: SpectrumFrame }) => void) | undefined;
    vi.mocked(listen).mockImplementation(async (eventName, cb) => {
      if (eventName === "spectrum-data") {
        spectrumCallback = cb as (event: { payload: SpectrumFrame }) => void;
      }
      return () => {};
    });

    const { getByTestId } = render(ImmersiveVisualizer, { active: true });
    expect(getByTestId("immersive-visualizer-canvas")).toBeInTheDocument();
    expect(listen).toHaveBeenCalledWith("spectrum-data", expect.any(Function));

    spectrumCallback?.({ payload: { bands: new Array(32).fill(0.8), onset: 0 } });
  });

  it("turns the spectrum feed on while active and draws the selected preset", () => {
    const { getByTestId } = render(ImmersiveVisualizer, { active: true });
    expect(invoke).toHaveBeenCalledWith("set_visualizer_feed", { feed: "spectrum", enabled: true });
    expect(getByTestId("immersive-visualizer-canvas")).toHaveAttribute("data-preset", "voxel");
  });

  it("runs the detail feed for the spectrogram and listens for its frames (#2860)", () => {
    visualizerStore.select("spectrogram");
    try {
      render(ImmersiveVisualizer, { active: true });
      expect(invoke).toHaveBeenCalledWith("set_visualizer_feed", { feed: "detail", enabled: true });
      expect(listen).toHaveBeenCalledWith("detail-data", expect.any(Function));
    } finally {
      visualizerStore.select("voxel");
      localStorage.clear();
    }
  });

  describe("preset switching (#2245)", () => {
    afterEach(() => {
      visualizerStore.select("voxel");
      localStorage.clear();
    });

    it("redraws with the newly selected preset", async () => {
      const { getByTestId } = render(ImmersiveVisualizer, { active: true });
      visualizerStore.cycle(1);
      await tick();
      expect(getByTestId("immersive-visualizer-canvas")).toHaveAttribute(
        "data-preset",
        "voxel-iso",
      );
    });

    describe("song header side", () => {
      afterEach(async () => {
        await i18n.setLocale("en-CA");
      });

      it("puts the header on the right for the voxel spectrum and the reading-start side otherwise", async () => {
        const { getByTestId } = render(ImmersiveVisualizer, { active: true });
        const header = getByTestId("immersive-visualizer-header");
        expect(header).toHaveAttribute("data-side", "right");
        expect(header).toHaveClass("flex-row-reverse");

        visualizerStore.select("voxel-iso");
        await tick();
        expect(header).toHaveAttribute("data-side", "left");
        expect(header).not.toHaveClass("flex-row-reverse");
      });

      it("keeps the voxel header on the right in an RTL locale without reversing the row", async () => {
        // jsdom has no layout: an RTL row already starts at the right, so reversing it would
        // move the header over the bass columns on the left.
        await i18n.setLocale("ar");
        const { getByTestId } = render(ImmersiveVisualizer, { active: true });
        const header = getByTestId("immersive-visualizer-header");
        expect(header).toHaveAttribute("data-side", "right");
        expect(header).not.toHaveClass("flex-row-reverse");

        visualizerStore.select("voxel-iso");
        await tick();
        expect(header).toHaveAttribute("data-side", "right");
        expect(header).not.toHaveClass("flex-row-reverse");
      });
    });

    it("hands the preset each frame's onset exactly once", async () => {
      const pushed: VisualizerFrame[] = [];
      const unregisterSpy = registerPreset({
        id: "spy",
        labelKey: "Spy preset",
        needs: ["spectrum"],
        create: () => ({
          setTheme() {},
          push: (frame) => void pushed.push(frame),
          step: () => false,
          render() {},
        }),
      });
      let send: ((frame: SpectrumFrame) => void) | undefined;
      vi.mocked(listen).mockImplementation(async (eventName, cb) => {
        if (eventName === "spectrum-data") {
          send = (frame) => (cb as (e: { payload: SpectrumFrame }) => void)({ payload: frame });
        }
        return () => {};
      });
      try {
        visualizerStore.select("spy");
        render(ImmersiveVisualizer, { active: true });
        await tick();
        await tick();
        send?.({ bands: new Array(32).fill(0.5), onset: 0.7 });
        expect(pushed.at(-1)?.onset).toBe(0.7);
        // A later push without new data (playback stopping) carries no stale onset.
        playerStore.state = "paused";
        await tick();
        expect(pushed.at(-1)?.onset).toBe(0);
      } finally {
        unregisterSpy();
      }
    });

    it("hands the preset the track and its cover colours as they change (#2248)", async () => {
      const tracks: (VisualizerTrack | null)[] = [];
      const unregisterSpy = registerPreset({
        id: "track-spy",
        labelKey: "Track spy",
        needs: ["spectrum"],
        create: () => ({
          setTheme() {},
          setTrack: (track) => void tracks.push(track),
          push() {},
          step: () => false,
          render() {},
        }),
      });
      try {
        visualizerStore.select("track-spy");
        render(ImmersiveVisualizer, { active: true });
        await tick();
        expect(tracks.at(-1)).toEqual({ key: "42", accent: null });
        const handedOver = tracks.length;

        // Another copy of the same song is not a new track.
        playerStore.currentSong = { ...mockSong };
        await tick();
        expect(tracks).toHaveLength(handedOver);

        playerStore.currentSong = { ...mockSong, id: 43 };
        await tick();
        expect(tracks.at(-1)).toEqual({ key: "43", accent: null });
      } finally {
        playerStore.currentSong = mockSong;
        unregisterSpy();
      }
    });

    it("keeps the variant picker showing after the player dock hides", async () => {
      vi.useFakeTimers();
      const unregister = registerPreset({
        id: "with-files",
        labelKey: "visualizers.bars",
        needs: [],
        variants: {
          list: async () => ["one"],
          selected: () => "one",
          select: () => {},
          pinned: () => new Set<string>(),
          setPinned: () => {},
          label: (name) => name,
        },
        create: () => ({ setTheme() {}, push() {}, step: () => false, render() {} }),
      });
      try {
        immersiveDock.reveal();
        visualizerStore.select("with-files");
        const { getByRole } = render(ImmersiveVisualizer, { active: true });
        vi.advanceTimersByTime(2500);
        await tick();
        expect(immersiveDock.isHidden).toBe(true);
        const picker = getByRole("button", { name: "one" });
        expect(picker.closest(".opacity-0")).toBeNull();
      } finally {
        unregister();
        vi.useRealTimers();
      }
    });

    it("opens the preset menu on right-click of the stage", async () => {
      const { getByTestId, getAllByRole } = render(ImmersiveVisualizer, { active: true });
      await fireEvent.contextMenu(getByTestId("immersive-visualizer-canvas"));
      expect(getAllByRole("menuitemradio")).toHaveLength(6);
    });

    it("shows the Salmon Run scoreboard at bottom center, keeps score within a song, and resets + celebrates winner on next track", async () => {
      vi.useFakeTimers();
      try {
        immersiveDock.reveal();
        salmonRunScore.reset();
        const { queryByTestId, getByTestId } = render(ImmersiveVisualizer, { active: true });
        expect(queryByTestId("salmon-run-scoreboard")).toBeNull();

        visualizerStore.select("salmon-run");
        await tick();
        expect(getByTestId("salmon-run-scoreboard")).toHaveTextContent("Salmon 0 • Bears 0");
        expect(queryByTestId("salmon-run-winner")).toBeNull();
        expect(getByTestId("salmon-run-overlay")).toHaveClass("bottom-28");

        // Auto-hiding the dock lets the scoreboard settle closer to the bottom edge.
        vi.advanceTimersByTime(2500);
        await tick();
        expect(immersiveDock.isHidden).toBe(true);
        expect(getByTestId("salmon-run-overlay")).toHaveClass("bottom-6");
        immersiveDock.reveal();
        await tick();
        expect(getByTestId("salmon-run-overlay")).toHaveClass("bottom-28");

        salmonRunScore.record("salmon");
        salmonRunScore.record("bear");
        salmonRunScore.record("bear");
        await tick();
        expect(getByTestId("salmon-run-scoreboard")).toHaveTextContent("Salmon 1 • Bears 2");

        // Switching presets and back during the same song preserves the score.
        visualizerStore.select("voxel");
        await tick();
        expect(queryByTestId("salmon-run-scoreboard")).toBeNull();

        visualizerStore.select("salmon-run");
        await tick();
        expect(getByTestId("salmon-run-scoreboard")).toHaveTextContent("Salmon 1 • Bears 2");

        // Advancing to the next track resets the score and celebrates the winner ("bears").
        playerStore.currentSong = { ...mockSong, id: 43 };
        await tick();
        expect(getByTestId("salmon-run-scoreboard")).toHaveTextContent("Salmon 0 • Bears 0");
        expect(getByTestId("salmon-run-winner")).toHaveAttribute("data-winner", "bears");

        vi.advanceTimersByTime(2500);
        await tick();
        expect(queryByTestId("salmon-run-winner")).toBeNull();

        // Salmon ahead on the new song celebrates "salmon" on the next track change.
        salmonRunScore.record("salmon");
        await tick();
        playerStore.currentSong = { ...mockSong, id: 44 };
        await tick();
        expect(getByTestId("salmon-run-winner")).toHaveAttribute("data-winner", "salmon");

        // Switching away before a track change and returning on a new song resets without stale celebration.
        vi.advanceTimersByTime(2500);
        await tick();
        salmonRunScore.record("bear");
        visualizerStore.select("voxel");
        await tick();
        playerStore.currentSong = { ...mockSong, id: 45 };
        await tick();
        visualizerStore.select("salmon-run");
        await tick();
        expect(getByTestId("salmon-run-scoreboard")).toHaveTextContent("Salmon 0 • Bears 0");
        expect(queryByTestId("salmon-run-winner")).toBeNull();
      } finally {
        playerStore.currentSong = mockSong;
        salmonRunScore.reset();
        vi.useRealTimers();
      }
    });
  });
});
