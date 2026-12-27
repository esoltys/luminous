import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen } from "@testing-library/svelte";
import { createRawSnippet, flushSync } from "svelte";
import AppShell from "./AppShell.svelte";
import { playerStore } from "../stores/player.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { immersiveDock } from "../stores/immersiveDock.svelte";
import type { Song } from "../types";

const emptyChildren = createRawSnippet(() => ({
  render: () => "<div data-testid='shell-child'></div>",
}));

const mockSong: Song = {
  id: 1,
  source: "local_file",
  filetype: "MP3",
  path: "/music/test.mp3",
  title: "Test Track",
  artist: "Test Artist",
  album: "Test Album",
  album_artist: "Test Artist",
  composer: "",
  genre: "Rock",
  track: 1,
  disc: 1,
  year: 2024,
  compilation: false,
  length_nanosec: 180_000_000_000,
  beginning_nanosec: 0,
  end_nanosec: 180_000_000_000,
  rating: 0,
  playcount: 0,
  skipcount: 0,
  art_embedded: false,
  art_unset: false,
  unavailable: false,
  loved: 0,
  is_instrumental: false,
  not_included: false,
  isLive: false,
  bitrate: 320,
  samplerate: 44100,
  channels: 2,
  filesize: 1000,
  mtime: 0,
  bpm_detected: false,
  key_detected: false,
};

describe("AppShell.svelte", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    collectionStore.stats = {
      total_songs: 10,
      total_albums: 5,
      total_artists: 2,
      total_duration_nanosec: 1000,
      total_filesize_bytes: 1000,
      album_art_bytes: 0,
      artist_art_bytes: 0,
      thumbnail_bytes: 0,
    };
    playerStore.shuffleMode = "off";
    playerStore.repeatMode = "off";
    playerStore.currentSong = mockSong;
    navigationStore.activeTab = "home";
    windowLayoutStore.viewportWidth = 1768;
    windowLayoutStore.viewportHeight = 1163;
    windowLayoutStore.isMiniplayer = false;
    windowLayoutStore.rightPanelPinned = false;
    windowLayoutStore.rightPanelPeeking = false;
    windowLayoutStore.exitImmersiveMode();
    immersiveDock.reset();
  });

  afterEach(() => {
    immersiveDock.reset();
    windowLayoutStore.exitImmersiveMode();
    playerStore.currentSong = null;
    vi.useRealTimers();
  });

  it("keeps the full-width floating dock wrappers click-through so underlying controls stay reachable (#2952)", () => {
    render(AppShell, { props: { children: emptyChildren } });

    const dockZone = screen.getByTestId("player-dock-zone");
    const dockMotion = screen.getByTestId("immersive-dock-motion");

    expect(dockZone).toHaveClass("pointer-events-none");
    expect(dockMotion).toHaveClass("immersive-dock");
    expect(dockMotion).not.toHaveClass("immersive-dock-hidden");

    const pillRoot = dockMotion.firstElementChild as HTMLElement;
    expect(pillRoot).toHaveClass("max-w-[1200px]", "pointer-events-auto");
  });

  it("keeps the player bar on the Help page (#3396)", () => {
    navigationStore.activeTab = "help";
    render(AppShell, { props: { children: emptyChildren } });

    expect(screen.getByTestId("player-dock-zone")).toBeInTheDocument();
  });

  it("applies immersive-dock-hidden when the dock auto-hides in immersive mode", () => {
    render(AppShell, { props: { children: emptyChildren } });

    windowLayoutStore.toggleImmersiveMode("cover");
    flushSync();
    vi.advanceTimersByTime(2500);
    flushSync();

    expect(screen.getByTestId("immersive-dock-motion")).toHaveClass("immersive-dock-hidden");
  });

  describe("immersive song progress (#3226)", () => {
    function enterImmersive(view: "cover" | "visualizer") {
      windowLayoutStore.toggleImmersiveMode(view);
      flushSync();
    }
    function hideDock() {
      vi.advanceTimersByTime(2500);
      flushSync();
    }

    it.each(["cover", "visualizer"] as const)(
      "shows the strip in the %s view only once the dock has tucked away",
      (view) => {
        playerStore.positionNanosec = 90_000_000_000;
        render(AppShell, { props: { children: emptyChildren } });
        enterImmersive(view);

        // The dock carries its own seek bar, so the strip stays hidden while it shows.
        expect(screen.getByTestId("immersive-progress")).toHaveClass("opacity-0");

        hideDock();
        expect(screen.getByTestId("immersive-progress")).toHaveClass("opacity-100");
        expect(screen.getByTestId("song-progress-strip-fill").style.width).toBe("50%");
      },
    );

    it("draws no strip for a live stream", () => {
      playerStore.currentSong = { ...mockSong, isLive: true };
      render(AppShell, { props: { children: emptyChildren } });
      enterImmersive("cover");
      hideDock();

      expect(screen.queryByTestId("song-progress-strip")).toBeNull();
    });
  });
});
