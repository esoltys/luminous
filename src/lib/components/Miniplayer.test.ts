import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import Miniplayer from "./Miniplayer.svelte";
import { playerStore } from "../stores/player.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { prefs } from "../stores/prefs.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { Song } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(null),
}));

describe("Miniplayer.svelte", () => {
  const mockSong: Song = {
    id: 101,
    source: "local_file",
    filetype: "FLAC",
    path: "/music/ambient.flac",
    title: "Starlight Echoes",
    artist: "Lunar Drift",
    album: "Solaris",
    album_artist: "Lunar Drift",
    genre: "Ambient",
    compilation: false,
    length_nanosec: 240_000_000_000,
    beginning_nanosec: 0,
    end_nanosec: 240_000_000_000,
    rating: 5,
    playcount: 12,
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

  beforeEach(async () => {
    vi.clearAllMocks();
    vi.mocked(invoke).mockReset().mockResolvedValue(null);
    localStorage.clear();
    const { appSettingsStore } = await import("../stores/appSettings.svelte");
    appSettingsStore.resetForTest();
    window.HTMLElement.prototype.scrollIntoView = vi.fn();
    window.HTMLElement.prototype.scrollTo = vi.fn();
    playerStore.state = "stopped";
    playerStore.currentSong = undefined;
    playerStore.completedSession = null;
    playerStore.volume = 0.8;
    playerStore.shuffleMode = "off";
    playerStore.repeatMode = "off";
    prefs.ratingStyle = "heart";
    windowLayoutStore.isMiniplayer = true;
    playerStore.playlistIndex = null;
    playerStore.playlistTotal = 0;
  });

  it("renders idle layout with current song title and artist", () => {
    playerStore.currentSong = mockSong;
    const { getAllByText } = render(Miniplayer);
    expect(getAllByText("Starlight Echoes").length).toBeGreaterThan(0);
    expect(getAllByText("Lunar Drift").length).toBeGreaterThan(0);
  });

  it("renders queue progress indicator in non-hover layout when playing in multi-track queue (#1605)", () => {
    playerStore.currentSong = mockSong;
    playerStore.playlistIndex = 3;
    playerStore.playlistTotal = 10;
    const { getByText, getByTitle } = render(Miniplayer);
    expect(getByText("3/10")).toBeInTheDocument();
    expect(getByTitle("Song 3 of 10")).toBeInTheDocument();
  });

  it("omits queue progress indicator when playing a single standalone track or stopped (#1605)", () => {
    playerStore.currentSong = mockSong;
    playerStore.playlistIndex = 1;
    playerStore.playlistTotal = 1;
    const { queryByText } = render(Miniplayer);
    expect(queryByText("1/1")).toBeNull();
  });

  it("shows song progress along the cover art, but not for live streams (#3222)", () => {
    playerStore.currentSong = mockSong;
    playerStore.positionNanosec = 60_000_000_000;
    const first = render(Miniplayer);
    expect(first.getByTestId("song-progress-strip-fill").style.width).toBe("25%");
    first.unmount();

    playerStore.currentSong = { ...mockSong, isLive: true };
    const live = render(Miniplayer);
    expect(live.queryByTestId("song-progress-strip")).toBeNull();
  });

  it("toggles play/pause when play button is clicked", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "paused";
    const resumeSpy = vi.spyOn(playerStore, "resume").mockResolvedValue();

    const { getByTitle } = render(Miniplayer);
    const playBtn = getByTitle("Play");
    await fireEvent.click(playBtn);

    expect(resumeSpy).toHaveBeenCalled();
  });

  it("cycles shuffle and repeat modes pairing a mode-type icon beside the transport icon", async () => {
    playerStore.currentSong = mockSong;
    const { getByTitle } = render(Miniplayer);

    const shuffleBtn = getByTitle(/Shuffle:/i);
    const repeatBtn = getByTitle(/Repeat:/i);

    // off / off: only the base transport icon
    expect(shuffleBtn.querySelectorAll("svg").length).toBe(1);
    expect(repeatBtn.querySelectorAll("svg").length).toBe(1);

    // Click shuffle -> all (still no type icon) -> inside_album (DiscAlbum pairs with Shuffle)
    await fireEvent.click(shuffleBtn); // all
    expect(shuffleBtn.querySelectorAll("svg").length).toBe(1);
    await fireEvent.click(shuffleBtn); // inside_album
    expect(shuffleBtn.querySelectorAll("svg").length).toBe(2);

    // Click repeat -> track (Music pairs with Repeat) -> album (DiscAlbum pairs with Repeat)
    await fireEvent.click(repeatBtn); // track
    expect(repeatBtn.querySelectorAll("svg").length).toBe(2);
    await fireEvent.click(repeatBtn); // album
    expect(repeatBtn.querySelectorAll("svg").length).toBe(2);
  });

  it("shows the user-guide description for the active shuffle/repeat mode in the tooltip", () => {
    playerStore.currentSong = mockSong;
    playerStore.shuffleMode = "artists";
    playerStore.repeatMode = "playlist";
    const { getByTitle } = render(Miniplayer);

    expect(getByTitle(/before moving to a new, randomly selected artist/i)).toBeInTheDocument();
    expect(getByTitle(/loop the current queue or playlist indefinitely/i)).toBeInTheDocument();
  });

  it("renders the song rating widget and toggles favourite for the current song", async () => {
    playerStore.currentSong = { ...mockSong, loved: 1 };
    const lovedSpy = vi.spyOn(playerStore, "setLovedCurrent").mockResolvedValue(undefined as any);

    const { getByTitle } = render(Miniplayer);
    const heartBtn = getByTitle("Remove from favourites");
    await fireEvent.click(heartBtn);

    expect(lovedSpy).toHaveBeenCalledWith(0);
  });

  it("rates current song in stars mode", async () => {
    prefs.ratingStyle = "stars";
    playerStore.currentSong = mockSong;
    const rateSpy = vi.spyOn(playerStore, "rateCurrent").mockResolvedValue(undefined as any);

    const { getByLabelText } = render(Miniplayer);
    await fireEvent.click(getByLabelText("Rate 4 of 5"));

    expect(rateSpy).toHaveBeenCalledWith(4);
  });

  it("exits miniplayer mode when restore button is clicked or Escape is pressed", async () => {
    playerStore.currentSong = mockSong;
    const exitSpy = vi.spyOn(windowLayoutStore, "exitMiniplayerMode");

    const { getByTitle, getByRole } = render(Miniplayer);
    const restoreBtn = getByTitle(/Restore Full Window/i);
    await fireEvent.click(restoreBtn);

    expect(exitSpy).toHaveBeenCalled();

    const region = getByRole("group", { name: "Miniplayer" });
    await fireEvent.keyDown(region, { key: "Escape" });
    expect(exitSpy).toHaveBeenCalledTimes(2);
  });

  it("adjusts volume via the slider and mutes/unmutes via the volume button", async () => {
    playerStore.currentSong = mockSong;
    vi.mocked(invoke).mockImplementation(async (cmd, args) =>
      cmd === "set_volume" ? (args as { volume: number }).volume : null,
    );
    const setVolumeSpy = vi.spyOn(playerStore, "setVolume");

    const { getByTitle, getByLabelText } = render(Miniplayer);

    const slider = getByLabelText("Volume slider") as HTMLInputElement;
    await fireEvent.input(slider, { target: { value: "0.4" } });
    expect(setVolumeSpy).toHaveBeenCalledWith(0.4);
    // The store keeps the level the backend reports applying.
    await vi.waitFor(() => expect(playerStore.volume).toBe(0.4));

    const muteBtn = getByTitle("Volume");
    await fireEvent.click(muteBtn);
    expect(setVolumeSpy).toHaveBeenCalledWith(0.0);

    await fireEvent.click(muteBtn);
    expect(setVolumeSpy).toHaveBeenLastCalledWith(0.4);
  });

  it("handles mouse enter/leave and applies opaque background on Linux", async () => {
    playerStore.currentSong = mockSong;
    const { getByRole, container } = render(Miniplayer);

    const group = getByRole("group", { name: "Miniplayer" });
    const hoverMask = container.querySelector(".absolute.inset-0.z-30") as HTMLElement;
    expect(hoverMask).toBeInTheDocument();

    // Initially pointer events none and hidden
    expect(hoverMask.className).toContain("opacity-0");

    window.innerWidth = 1000;
    window.innerHeight = 800;

    // Pointer enter inside window bounds activates hover mask
    await fireEvent.pointerEnter(group, { clientX: 100, clientY: 100 });
    expect(hoverMask.className).toContain("opacity-100");

    // Pointer leave deactivates hover mask
    await fireEvent.pointerLeave(group);
    expect(hoverMask.className).toContain("opacity-0");

    // Blurred on every platform with GPU compositing; app.css-level
    // :root.no-gpu-compositing makes it opaque without it.
    expect(hoverMask.className).toContain("bg-brand-main/85");
    expect(hoverMask.className).toContain("backdrop-blur-md");
  });

  it("toggles lyrics view and persists in app_state when lyrics button is clicked", async () => {
    playerStore.currentSong = mockSong;
    const { getByTitle } = render(Miniplayer);

    const lyricsToggleBtn = getByTitle("Show live lyrics");
    expect(lyricsToggleBtn).toBeInTheDocument();

    await fireEvent.click(lyricsToggleBtn);
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "miniplayer_show_lyrics",
      value: "true",
    });
    expect(getByTitle("Show cover art")).toBeInTheDocument();

    await fireEvent.click(getByTitle("Show cover art"));
    expect(invoke).toHaveBeenCalledWith("set_app_setting", {
      key: "miniplayer_show_lyrics",
      value: "false",
    });
    expect(getByTitle("Show live lyrics")).toBeInTheDocument();
  });

  it("renders synchronized live lyrics and highlights the active line", async () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    playerStore.currentSong = {
      ...mockSong,
      lyrics: "[00:01.00] Starlight shining\n[00:05.00] Echoes in the dark\n[00:10.00] Fading away",
    };
    playerStore.positionNanosec = 6_000_000_000; // 6 seconds in -> line index 1 active

    const { getByText } = render(Miniplayer);

    const activeLine = getByText("Echoes in the dark").closest("p")!;
    expect(activeLine).toBeInTheDocument();
    expect(activeLine.className).toContain("text-brand-text-primary");

    const futureLine = getByText("Fading away").closest("p")!;
    expect(futureLine).toBeInTheDocument();
    expect(futureLine.className).toContain("text-brand-text-secondary/35");
  });

  it("seeks playback position when a lyric line is clicked", async () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    playerStore.currentSong = {
      ...mockSong,
      lyrics: "[00:01.00] First verse\n[00:10.00] Second verse",
    };
    const seekSpy = vi.spyOn(playerStore, "seek").mockResolvedValue();

    const { getByText } = render(Miniplayer);
    const lineTwo = getByText("Second verse");
    await fireEvent.click(lineTwo);

    // 10.00s = 10_000_000_000 ns
    expect(seekSpy).toHaveBeenCalledWith(10_000_000_000);
  });

  it("exits on Escape pressed anywhere, so the group needs no tabindex (#2640)", async () => {
    playerStore.currentSong = mockSong;
    const exitSpy = vi.spyOn(windowLayoutStore, "exitMiniplayerMode");

    const { getByRole } = render(Miniplayer);
    expect(getByRole("group", { name: "Miniplayer" })).not.toHaveAttribute("tabindex");

    await fireEvent.keyDown(document.body, { key: "Escape" });
    expect(exitSpy).toHaveBeenCalledTimes(1);
  });

  it("makes each synced lyric line a button that seeks (#2640)", async () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    playerStore.currentSong = {
      ...mockSong,
      lyrics: "[00:01.00] First verse\n[00:10.00] Second verse",
    };
    const seekSpy = vi.spyOn(playerStore, "seek").mockResolvedValue();

    const { getByRole } = render(Miniplayer);
    const button = getByRole("button", { name: "Second verse" });
    expect(button.tagName).toBe("BUTTON");
    await fireEvent.click(button);
    expect(seekSpy).toHaveBeenCalledWith(10_000_000_000);
  });

  it("does not render static plain-text lyrics and shows 'No live lyrics available'", () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    playerStore.currentSong = {
      ...mockSong,
      lyrics: "[synced:false]\nThis is static plain text lyrics without timestamps.",
    };

    const { queryByText, getByText } = render(Miniplayer);

    expect(queryByText("This is static plain text lyrics without timestamps.")).toBeNull();
    expect(getByText("No live lyrics available")).toBeInTheDocument();
  });

  it("shows instrumental indicator when track is marked instrumental", () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    playerStore.currentSong = {
      ...mockSong,
      is_instrumental: true,
      lyrics: "[00:01.00] Some lyrics",
    };

    const { getByText, queryByText } = render(Miniplayer);

    expect(getByText("Instrumental song")).toBeInTheDocument();
    expect(queryByText("Some lyrics")).toBeNull();
  });

  it("does not enter an infinite loop when online lyrics cannot be found (#1395)", async () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_lyrics") {
        return Promise.reject("no lyrics found on any online provider");
      }
      return Promise.resolve(0 as any);
    });

    playerStore.currentSong = {
      ...mockSong,
      lyrics: undefined,
    };

    const { getByText } = render(Miniplayer);

    // Give microtasks and promises time to settle
    await new Promise((resolve) => setTimeout(resolve, 50));

    const getLyricsCalls = invokeMock.mock.calls.filter(([cmd]) => cmd === "get_lyrics");
    expect(getLyricsCalls.length).toBe(1);
    expect(getByText("No live lyrics available")).toBeInTheDocument();
  });

  it("unpacks lyrics text and source from structured LyricsPayload", async () => {
    localStorage.setItem("miniplayer_show_lyrics", "true");
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_lyrics") {
        return Promise.resolve({
          text: "[00:01.00] Synced line",
          source: "lrclib",
        } as any);
      }
      return Promise.resolve(0 as any);
    });

    playerStore.currentSong = {
      ...mockSong,
      lyrics: undefined,
    };

    const { getByText } = render(Miniplayer);

    await waitFor(() => {
      expect(getByText("Synced line")).toBeInTheDocument();
    });
    expect(playerStore.currentSong?.lyrics).toBe("[00:01.00] Synced line");
    expect(playerStore.currentSong?.lyrics_source).toBe("lrclib");
  });

  describe("Window drag (#1603)", () => {
    it("starts a window drag through the start_window_drag command when the grabber is pressed", async () => {
      playerStore.currentSong = mockSong;
      const { getByTitle } = render(Miniplayer);

      await fireEvent.pointerDown(getByTitle("Drag window"));

      expect(invoke).toHaveBeenCalledWith("start_window_drag");
    });

    it("drags from the session-complete screen's grabber too", async () => {
      playerStore.currentSong = undefined;
      playerStore.completedSession = {
        contextName: "Queue",
        isQueue: true,
        songIds: [101, 102],
        trackCount: 2,
      };
      const { getByTitle, container } = render(Miniplayer);

      await fireEvent.pointerDown(getByTitle("Drag window"));

      expect(invoke).toHaveBeenCalledWith("start_window_drag");
      expect(container.querySelector("[data-tauri-drag-region]")).toBeNull();
    });

    it("has no data-tauri-drag-region, which would start a second, unpermitted drag", () => {
      playerStore.currentSong = mockSong;
      const { container } = render(Miniplayer);

      expect(container.querySelector("[data-tauri-drag-region]")).toBeNull();
    });

    it("logs a failed drag instead of leaving the rejection unhandled", async () => {
      playerStore.currentSong = mockSong;
      const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
      vi.mocked(invoke).mockImplementation((cmd) =>
        cmd === "start_window_drag" ? Promise.reject("drag refused") : Promise.resolve(null),
      );
      const { getByTitle } = render(Miniplayer);

      await fireEvent.pointerDown(getByTitle("Drag window"));

      const logged = [...errorSpy.mock.calls];
      errorSpy.mockRestore();
      expect(logged).toContainEqual([expect.stringContaining("drag"), "drag refused"]);
    });
  });

  describe("Session Wrap & Queue Completion (#1379)", () => {
    it("renders the Session Wrap completion card when a queue session concludes", () => {
      playerStore.currentSong = undefined;
      playerStore.completedSession = {
        contextName: "Queue",
        isQueue: true,
        songIds: [101, 102],
        trackCount: 2,
      };

      const { getByText, queryByText, getByTitle, getAllByTitle } = render(Miniplayer);

      expect(getByText("Queue complete")).toBeInTheDocument();
      expect(getByText("2 songs played")).toBeInTheDocument();
      expect(getByTitle("Shuffle library")).toBeInTheDocument();
      expect(getByTitle("Replay")).toBeInTheDocument();
      expect(getAllByTitle("Restore full window (Ctrl+Shift+M)").length).toBeGreaterThan(0);
      expect(queryByText("Nothing playing")).toBeNull();
    });

    it("triggers replayCompletedSession when Replay is clicked", async () => {
      playerStore.currentSong = undefined;
      playerStore.completedSession = {
        contextName: "Queue",
        isQueue: true,
        songIds: [101, 102],
        trackCount: 2,
      };
      const replaySpy = vi.spyOn(playerStore, "replayCompletedSession").mockResolvedValue();

      const { getByTitle } = render(Miniplayer);
      const replayBtn = getByTitle("Replay");
      await fireEvent.click(replayBtn);

      expect(replaySpy).toHaveBeenCalled();
    });

    it("triggers shuffleLibrary when Shuffle Library is clicked", async () => {
      playerStore.currentSong = undefined;
      playerStore.completedSession = {
        contextName: "Queue",
        isQueue: true,
        songIds: [101, 102],
        trackCount: 2,
      };
      collectionStore.songs = [mockSong];
      const shuffleSpy = vi.spyOn(playerStore, "shuffleLibrary").mockResolvedValue();

      const { getByTitle } = render(Miniplayer);
      const shuffleBtn = getByTitle("Shuffle library");
      await fireEvent.click(shuffleBtn);

      expect(shuffleSpy).toHaveBeenCalledWith([mockSong]);
    });

    it("restores full window when Library is clicked", async () => {
      playerStore.currentSong = undefined;
      playerStore.completedSession = {
        contextName: "Queue",
        isQueue: true,
        songIds: [101, 102],
        trackCount: 2,
      };
      const exitSpy = vi.spyOn(windowLayoutStore, "exitMiniplayerMode").mockResolvedValue();

      const { getByText } = render(Miniplayer);
      const libraryBtn = getByText("Library").closest("button")!;
      await fireEvent.click(libraryBtn);

      expect(exitSpy).toHaveBeenCalled();
    });
  });

  it("shows LIVE badge and hides seek bar for live radio stations (#2004)", () => {
    playerStore.currentSong = {
      ...mockSong,
      source: "radio_browser",
      path: "radio://station-1",
      isLive: true,
      length_nanosec: undefined,
    };
    playerStore.state = "playing";

    const { container } = render(Miniplayer);
    expect(container.querySelector("[data-live-badge]")).toBeInTheDocument();
    expect(container.querySelector("[data-waveform-container]")).not.toBeInTheDocument();
  });
});
