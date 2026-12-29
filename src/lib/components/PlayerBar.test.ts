import "@testing-library/jest-dom";
import { tick } from "svelte";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent, screen } from "@testing-library/svelte";
import { invoke } from "@tauri-apps/api/core";
import PlayerBar from "./PlayerBar.svelte";
import { playerStore } from "../stores/player.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { prefs } from "../stores/prefs.svelte";
import { visualizerStore } from "../stores/visualizer.svelte";
import { DEFAULT_PRESET, listPresets, registerPreset } from "../visualizers/registry.svelte";
import type { VisualizerPreset } from "../visualizers/types";
import type { Song, Playlist } from "../types";

/** The live spectrum, which sits in the right-hand cluster (the seek bar has its own canvas). */
const VISUALIZER_CANVAS = '[data-testid="player-bar-visualizer"] canvas';

/** Opens the dock's "more" menu and clicks the item with the given label. */
async function chooseFromSongMenu(label: string | RegExp) {
  await fireEvent.click(screen.getByTitle("Song menu"));
  await fireEvent.click(screen.getByText(label));
}

describe("PlayerBar.svelte", () => {
  const mockSong: Song = {
    id: 42,
    source: "local_file",
    filetype: "MP3",
    path: "/music/test.mp3",
    title: "Test Track Title",
    artist: "Test Artist",
    album: "Test Album",
    album_artist: "Test Artist",
    composer: "Composer",
    genre: "Rock",
    track: 1,
    disc: 1,
    year: 2024,
    compilation: false,
    length_nanosec: 180_000_000_000,
    beginning_nanosec: 0,
    end_nanosec: 180_000_000_000,
    rating: 4,
    playcount: 5,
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
    playerStore.state = "stopped";
    playerStore.currentSong = undefined;
    playerStore.volume = 0.8;
    playerStore.shuffleMode = "off";
    playerStore.repeatMode = "off";
    // Reset the viewport-driven breakpoint flags so tests that set
    // viewportWidth narrow (to exercise isImmersiveForced) don't leak into
    // later tests via the shared collectionStore singleton.
    windowLayoutStore.viewportWidth = 1280;
    windowLayoutStore.viewportHeight = 800;
    // Reset navigation + immersive state so tests that put the store into
    // "viewing the Queue" (or immersive mode) don't leak into later tests
    // via the shared collectionStore/playlistsStore singletons.
    windowLayoutStore.immersiveMode = false;
    windowLayoutStore.setImmersiveView("cover");
    navigationStore.activeTab = "collection";
    navigationStore.playlistsSubTab = "custom";
    navigationStore.selectedPlaylistId = null;
    playlistsStore.playlists = [];
  });

  it("shows the speed chip only away from normal speed, and resets it on click (#2142)", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    playerStore.playbackSpeed = 1;
    const { queryByTestId, getByTestId } = render(PlayerBar);
    expect(queryByTestId("playback-speed-chip")).not.toBeInTheDocument();

    playerStore.playbackSpeed = 1.25;
    await tick();
    expect(getByTestId("playback-speed-chip")).toHaveTextContent("1.25×");

    await fireEvent.click(getByTestId("playback-speed-chip"));
    expect(invoke).toHaveBeenCalledWith("set_playback_speed", { speed: 1 });
    playerStore.playbackSpeed = 1;
  });

  it("opens the speed panel from the song menu (#2142)", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    const { getByTitle, getByText, findByTestId } = render(PlayerBar);
    await fireEvent.click(getByTitle("Song menu"));
    await fireEvent.mouseEnter(getByText("Playback speed").closest("button")!);
    expect(await findByTestId("playback-speed-panel")).toBeInTheDocument();
  });

  it("renders 'Not Playing' state when currentSong is undefined", () => {
    const { getByText } = render(PlayerBar);
    expect(getByText(/nothing playing/i)).toBeInTheDocument();
  });

  it("renders song title, album title, and artist when a song is active", () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";

    const { getByText } = render(PlayerBar);
    expect(getByText("Test Track Title")).toBeInTheDocument();
    expect(getByText("Test Album")).toBeInTheDocument();
    expect(getByText("Test Artist")).toBeInTheDocument();
  });

  it("shows the filename, not 'Nothing playing', for a playing song with no title tag (#1246, #3195)", () => {
    playerStore.currentSong = { ...mockSong, title: "", artist: "" };
    playerStore.state = "playing";

    const { getByText, queryByText } = render(PlayerBar);
    expect(getByText("test")).toBeInTheDocument();
    expect(getByText("Unknown artist")).toBeInTheDocument();
    expect(queryByText(/nothing playing/i)).not.toBeInTheDocument();
  });

  it("hides the album row entirely when the current song has no album (#428)", () => {
    playerStore.currentSong = { ...mockSong, album: "" };
    playerStore.state = "playing";

    const { queryByText, getByText } = render(PlayerBar);
    expect(getByText("Test Track Title")).toBeInTheDocument();
    expect(queryByText("Test Album")).not.toBeInTheDocument();
    expect(queryByText(/unknown album/i)).not.toBeInTheDocument();
  });

  it("hides the album row when the album is whitespace-only (#428)", () => {
    playerStore.currentSong = { ...mockSong, album: "   " };
    playerStore.state = "playing";

    const { queryByText } = render(PlayerBar);
    expect(queryByText(/unknown album/i)).not.toBeInTheDocument();
  });

  it("navigates to album when album title is clicked", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    const viewAlbumSpy = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});

    const { getByText } = render(PlayerBar);
    const albumLink = getByText("Test Album");
    await fireEvent.click(albumLink);

    expect(viewAlbumSpy).toHaveBeenCalledWith("Test Album");
  });

  it("exits Immersive Mode and navigates to album when album title is clicked while immersive (#909)", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = true;
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");
    const viewAlbumSpy = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});

    const { getByText } = render(PlayerBar);
    await fireEvent.click(getByText("Test Album"));

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(viewAlbumSpy).toHaveBeenCalledWith("Test Album");
  });

  it("exits Immersive Mode and navigates to artist when artist title is clicked while immersive (#909)", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = true;
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");
    const viewArtistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});

    const { getByText } = render(PlayerBar);
    await fireEvent.click(getByText("Test Artist"));

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(viewArtistSpy).toHaveBeenCalledWith("Test Artist");
  });

  const mockQueue: Playlist = {
    id: 1,
    name: "Queue",
    dynamic_enabled: false,
    created: 0,
    updated: 0,
    track_count: 0,
    is_queue: true,
    kind: "queue",
  };

  // #876: cover art now only toggles Immersive View — navigating to the
  // Queue is the dedicated Queue button's job (see the "playbar button row"
  // tests below).

  it("toggles Immersive Mode when the album cover is clicked, regardless of the current view", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = false;
    windowLayoutStore.setImmersiveView("cover");
    navigationStore.activeTab = "collection";

    const toggleImmersiveModeSpy = vi.spyOn(windowLayoutStore, "toggleImmersiveMode");
    const viewPlaylistSpy = vi.spyOn(navigationStore, "viewPlaylist").mockImplementation(() => {});

    const { getByTitle } = render(PlayerBar);
    const coverButton = getByTitle("Immersive mode");
    await fireEvent.click(coverButton);

    expect(toggleImmersiveModeSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(viewPlaylistSpy).not.toHaveBeenCalled();
  });

  it("exits Immersive Mode when the album cover is clicked while immersive", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = true;

    const toggleImmersiveModeSpy = vi.spyOn(windowLayoutStore, "toggleImmersiveMode");

    const { getByTitle } = render(PlayerBar);
    const coverButton = getByTitle("Immersive mode");
    await fireEvent.click(coverButton);

    expect(toggleImmersiveModeSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
  });

  it("toggles the immersive visualizer view and switches the dock canvas to static preview mode when clicked (#2236)", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = false;
    windowLayoutStore.setImmersiveView("cover");

    const { getByTestId, getByTitle } = render(PlayerBar);
    const visualizerBtn = getByTestId("player-bar-visualizer-btn");
    const coverBtn = getByTitle("Immersive mode");

    expect(visualizerBtn).toHaveAttribute("aria-pressed", "false");
    expect(visualizerBtn.querySelector("canvas")).toHaveAttribute("data-preview", "false");

    // 1. Clicking the dock visualizer enters immersive visualizer view and freezes the dock canvas to preview mode
    await fireEvent.click(visualizerBtn);
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("visualizer");
    expect(visualizerBtn).toHaveAttribute("aria-pressed", "true");
    expect(visualizerBtn.querySelector("canvas")).toHaveAttribute("data-preview", "true");

    // 2. Clicking the album cover while in immersive visualizer switches to immersive cover view in place
    await fireEvent.click(coverBtn);
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("cover");
    expect(visualizerBtn).toHaveAttribute("aria-pressed", "false");
    expect(visualizerBtn.querySelector("canvas")).toHaveAttribute("data-preview", "false");

    // 3. Clicking the dock visualizer from immersive cover switches back to immersive visualizer
    await fireEvent.click(visualizerBtn);
    expect(windowLayoutStore.immersiveMode).toBe(true);
    expect(windowLayoutStore.immersiveView).toBe("visualizer");
    expect(visualizerBtn).toHaveAttribute("aria-pressed", "true");

    // 4. Clicking the dock visualizer again while in immersive visualizer exits immersive mode
    await fireEvent.click(visualizerBtn);
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(visualizerBtn).toHaveAttribute("aria-pressed", "false");
    expect(visualizerBtn.querySelector("canvas")).toHaveAttribute("data-preview", "false");
  });

  it("calls playerStore.resume() when play button is clicked in paused/stopped state", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "stopped";
    const resumeSpy = vi.spyOn(playerStore, "resume").mockImplementation(async () => {});

    const { getByTitle } = render(PlayerBar);
    const playBtn = getByTitle("Play");
    await fireEvent.click(playBtn);

    expect(resumeSpy).toHaveBeenCalled();
  });

  it("calls playerStore.pause() when pause button is clicked during playback", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    const pauseSpy = vi.spyOn(playerStore, "pause").mockImplementation(async () => {});

    const { getByTitle } = render(PlayerBar);
    const pauseBtn = getByTitle(/pause/i);
    await fireEvent.click(pauseBtn);

    expect(pauseSpy).toHaveBeenCalled();
  });

  it("triggers previous and next track navigation", async () => {
    playerStore.currentSong = mockSong;
    const prevSpy = vi.spyOn(playerStore, "previous").mockImplementation(async () => {});
    const nextSpy = vi.spyOn(playerStore, "next").mockImplementation(async () => {});

    const { getByTitle } = render(PlayerBar);
    await fireEvent.click(getByTitle(/previous song/i));
    expect(prevSpy).toHaveBeenCalled();

    await fireEvent.click(getByTitle(/next song/i));
    expect(nextSpy).toHaveBeenCalled();
  });

  it("cycles shuffle modes on shuffle button click", async () => {
    const shuffleSpy = vi.spyOn(playerStore, "setShuffleMode").mockImplementation(async () => {});
    const { getAllByTitle } = render(PlayerBar);

    const shuffleBtn = getAllByTitle(/shuffle/i).find((el) => el.querySelector("svg"))!;
    await fireEvent.click(shuffleBtn);

    expect(shuffleSpy).toHaveBeenCalledWith("all");
  });

  it("cycles repeat modes on repeat button click", async () => {
    const repeatSpy = vi.spyOn(playerStore, "setRepeatMode").mockImplementation(async () => {});
    const { getAllByTitle } = render(PlayerBar);

    const repeatBtn = getAllByTitle(/repeat/i).find((el) => el.querySelector("svg"))!;
    await fireEvent.click(repeatBtn);

    expect(repeatSpy).toHaveBeenCalledWith("track");
  });

  it("pairs a mode-type icon beside the Shuffle/Repeat icon for disambiguated modes", () => {
    playerStore.shuffleMode = "all";
    playerStore.repeatMode = "off";
    const { getAllByTitle, rerender } = render(PlayerBar);

    const shuffleBtn = getAllByTitle(/shuffle/i).find((el) => el.querySelector("svg"))!;
    const repeatBtn = getAllByTitle(/repeat/i).find((el) => el.querySelector("svg"))!;

    // "all" shuffle and "off" repeat show only the base transport icon
    expect(shuffleBtn.querySelectorAll("svg").length).toBe(1);
    expect(repeatBtn.querySelectorAll("svg").length).toBe(1);

    playerStore.shuffleMode = "inside_album";
    playerStore.repeatMode = "track";
    rerender({});

    // Disambiguated modes pair a full-size type icon next to the base icon
    expect(shuffleBtn.querySelectorAll("svg").length).toBe(2);
    expect(shuffleBtn.textContent).not.toContain("IA");
    expect(repeatBtn.querySelectorAll("svg").length).toBe(2);
    expect(repeatBtn.textContent).not.toContain("AL");
  });

  it("shows the user-guide description for the active shuffle/repeat mode in the tooltip", () => {
    playerStore.shuffleMode = "artists";
    playerStore.repeatMode = "playlist";
    const { getAllByTitle } = render(PlayerBar);

    expect(
      getAllByTitle(/before moving to a new, randomly selected artist/i).length,
    ).toBeGreaterThan(0);
    expect(
      getAllByTitle(/loop the current queue or playlist indefinitely/i).length,
    ).toBeGreaterThan(0);
  });

  it("does not exit or enter immersive mode from the cover click while width has force-engaged it", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = false;
    windowLayoutStore.viewportWidth = 500; // below BREAKPOINT_MEDIUM_PX (640)

    const toggleImmersiveModeSpy = vi.spyOn(windowLayoutStore, "toggleImmersiveMode");
    const exitImmersiveModeSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");

    const { getByTitle } = render(PlayerBar);
    expect(windowLayoutStore.isImmersiveForced).toBe(true);
    const coverButton = getByTitle("Immersive mode");
    await fireEvent.click(coverButton);

    expect(toggleImmersiveModeSpy).not.toHaveBeenCalled();
    expect(exitImmersiveModeSpy).not.toHaveBeenCalled();
  });

  it("shows and hides controls matching Full, Compact, and Minimal tiers across breakpoints", () => {
    // Tiers: Full (>=640px), Compact (400-640px), Minimal (<400px).
    // Full tier (>=640px):
    windowLayoutStore.viewportWidth = 1280;
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    const { getAllByTitle, getByTitle, queryByTitle, container, unmount } = render(PlayerBar);

    // Full tier has shuffle, repeat, seek row, right toolbar (with volume & miniplayer)
    const shuffleBtn = getAllByTitle(/shuffle/i).find((el) => el.querySelector("svg"))!;
    const repeatBtn = getAllByTitle(/repeat/i).find((el) => el.querySelector("svg"))!;
    expect(shuffleBtn).toBeInTheDocument();
    expect(repeatBtn).toBeInTheDocument();
    const volumeSlider = container.querySelector('input[type="range"]');
    expect(volumeSlider).toBeInTheDocument();
    const rightColumn = container.querySelector('[data-walkthrough-target="player-bar-toolbar"]');
    expect(rightColumn).toBeInTheDocument();
    const seekRow = Array.from(container.querySelectorAll("div")).find((d) =>
      d.className.includes("gap-2.5"),
    )!;
    expect(seekRow).toBeInTheDocument();

    // In Full tier the Mini-player lives in the song menu, not as a dock button
    expect(queryByTitle(/mini-player/i)).toBeNull();

    // Minimal-breakpoint class on previous:
    expect(getByTitle(/previous song/i)).toHaveClass("hidden", "xs:block");

    // Core controls: cover art, play/pause, skip-next
    expect(getByTitle("Immersive mode")).toBeInTheDocument();
    expect(getByTitle(/^pause$/i)).toBeInTheDocument();
    expect(getByTitle(/next song/i)).toBeInTheDocument();

    unmount();

    // Compact tier (<640px):
    windowLayoutStore.viewportWidth = 600;
    const {
      getAllByTitle: getCompactAll,
      queryByTitle: queryCompactByTitle,
      container: compactContainer,
    } = render(PlayerBar);

    // Shuffle, repeat, seek row, and right toolbar unmounted in Compact tier
    expect(queryCompactByTitle(/shuffle/i)).toBeNull();
    expect(queryCompactByTitle(/repeat/i)).toBeNull();
    expect(compactContainer.querySelector('input[type="range"]')).toBeNull();
    expect(
      compactContainer.querySelector('[data-walkthrough-target="player-bar-toolbar"]'),
    ).toBeNull();

    // The song menu button takes over in the Compact tier, so the Mini-player stays reachable
    expect(getCompactAll("Song menu").length).toBe(1);
    expect(queryCompactByTitle(/mini-player/i)).toBeNull();
  });

  it("offers the Mini-player, but not what the window cannot show, from the song menu in the Compact tier (#2042)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 600;
    const toggleSpy = vi
      .spyOn(windowLayoutStore, "toggleMiniplayerMode")
      .mockImplementation(async () => {});
    const utils = render(PlayerBar);

    await fireEvent.click(utils.getByTitle("Song menu"));
    expect(utils.queryByText("Lyrics")).toBeNull();
    expect(utils.queryByText("Song info")).toBeNull();
    expect(utils.queryByText(/^Seek bar:/)).toBeNull();

    await fireEvent.click(utils.getByText("Mini-player"));
    expect(toggleSpy).toHaveBeenCalled();
  });

  it("handles mute toggle correctly", async () => {
    playerStore.volume = 0.8;
    const volSpy = vi.spyOn(playerStore, "setVolume").mockImplementation(async (v) => {
      playerStore.volume = v;
    });

    const { getByRole } = render(PlayerBar);
    const volumeBtn = getByRole("button", { name: /^volume$/i });

    // Mute
    await fireEvent.click(volumeBtn);
    expect(volSpy).toHaveBeenCalledWith(0.0);

    // Unmute
    await fireEvent.click(volumeBtn);
    expect(volSpy).toHaveBeenCalledWith(0.8);
  });

  it("toggles the right (info) panel from the Song info menu item", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.rightPanelOpen = false;
    render(PlayerBar);
    await chooseFromSongMenu("Song info");
    expect(windowLayoutStore.rightPanelOpen).toBe(true);
  });

  it("docks the info sidebar from the menu when it was unpinned, then hides it to the rail on the next choice", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.setRightPanelPinned(false);
    const utils = render(PlayerBar);

    await chooseFromSongMenu("Song info");
    expect(windowLayoutStore.rightPanelPinned).toBe(true);
    expect(windowLayoutStore.rightPanelOpen).toBe(true);

    await chooseFromSongMenu("Song info");
    expect(windowLayoutStore.rightPanelVisible).toBe(false);
    expect(windowLayoutStore.rightPanelPinned).toBe(false);
    expect(windowLayoutStore.rightPanelPeeking).toBe(false);
    windowLayoutStore.setRightPanelPinned(true);
  });

  it("exits Immersive Mode and opens the right panel when Info button is clicked while immersive and panel was closed (#909)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.immersiveMode = true;
    windowLayoutStore.rightPanelOpen = false;
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");

    render(PlayerBar);
    await chooseFromSongMenu("Song info");

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(windowLayoutStore.rightPanelOpen).toBe(true);
  });

  it("exits Immersive Mode and keeps the right panel open when Song info is chosen while immersive and panel was already open (#909)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.immersiveMode = true;
    windowLayoutStore.rightPanelOpen = true;
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");

    render(PlayerBar);
    await chooseFromSongMenu("Song info");

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(windowLayoutStore.rightPanelOpen).toBe(true);
  });

  // #876: the playbar's Menu/Lyrics/Queue button row.

  it("switches to the Lyrics tab when Lyrics is chosen from the song menu", async () => {
    playerStore.currentSong = mockSong;
    navigationStore.activeTab = "collection";

    render(PlayerBar);
    await chooseFromSongMenu("Lyrics");

    expect(navigationStore.activeTab).toBe("lyrics");
  });

  it("exits Immersive Mode and switches to the Lyrics tab when Lyrics is chosen while immersive (#909)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.immersiveMode = true;
    navigationStore.activeTab = "collection";
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");

    render(PlayerBar);
    await chooseFromSongMenu("Lyrics");

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(navigationStore.activeTab).toBe("lyrics");
  });

  it("navigates to the Queue when the Queue button is clicked", async () => {
    playerStore.currentSong = mockSong;
    vi.spyOn(playlistsStore, "requireQueue").mockResolvedValue(mockQueue);
    const selectPlaylistSpy = vi
      .spyOn(playlistsStore, "selectPlaylist")
      .mockImplementation(async () => {});
    const viewPlaylistSpy = vi.spyOn(navigationStore, "viewPlaylist").mockImplementation(() => {});

    const { getByTitle } = render(PlayerBar);
    await fireEvent.click(getByTitle("Queue"));

    expect(selectPlaylistSpy).toHaveBeenCalledWith(mockQueue.id);
    expect(viewPlaylistSpy).toHaveBeenCalledWith(mockQueue.id);
  });

  it("exits Immersive Mode and navigates to the Queue when Queue button is clicked while immersive (#909)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.immersiveMode = true;
    vi.spyOn(playlistsStore, "requireQueue").mockResolvedValue(mockQueue);
    const selectPlaylistSpy = vi
      .spyOn(playlistsStore, "selectPlaylist")
      .mockImplementation(async () => {});
    const viewPlaylistSpy = vi.spyOn(navigationStore, "viewPlaylist").mockImplementation(() => {});
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");

    const { getByTitle } = render(PlayerBar);
    await fireEvent.click(getByTitle("Queue"));

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(selectPlaylistSpy).toHaveBeenCalledWith(mockQueue.id);
    expect(viewPlaylistSpy).toHaveBeenCalledWith(mockQueue.id);
  });

  it("opens the current song's context menu from the Menu button", async () => {
    playerStore.currentSong = mockSong;
    const { getByTitle, getByText } = render(PlayerBar);

    await fireEvent.click(getByTitle("Song menu"));

    expect(getByText(/add to queue/i)).toBeInTheDocument();
  });

  it("exits Immersive Mode when 'Go to artist' is clicked in the song context menu (#909)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.immersiveMode = true;
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");
    const viewArtistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});

    const { getByTitle, getByText } = render(PlayerBar);
    await fireEvent.click(getByTitle("Song menu"));
    await fireEvent.click(getByText(/go to artist/i));

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(viewArtistSpy).toHaveBeenCalledWith("Test Artist");
  });

  it("exits Immersive Mode when 'Go to album' is clicked in the song context menu (#909)", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.immersiveMode = true;
    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");
    const viewAlbumSpy = vi.spyOn(navigationStore, "viewAlbum").mockImplementation(() => {});

    const { getByTitle, getByText } = render(PlayerBar);
    await fireEvent.click(getByTitle("Song menu"));
    await fireEvent.click(getByText(/go to album/i));

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(windowLayoutStore.immersiveMode).toBe(false);
    expect(viewAlbumSpy).toHaveBeenCalledWith("Test Album");
  });

  it("disables the Menu button when nothing is playing", () => {
    playerStore.currentSong = undefined;
    const { getByTitle } = render(PlayerBar);

    expect(getByTitle("Song menu")).toBeDisabled();
  });

  it("drops the spectrum below 1100px, then shuffle and repeat below 768px, keeping the menu", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 1280;
    expect(windowLayoutStore.isDockSpectrumHidden).toBe(false);
    const { queryByTitle, container, unmount } = render(PlayerBar);
    expect(container.querySelector(VISUALIZER_CANVAS)).not.toBeNull();
    expect(queryByTitle(/shuffle/i)).not.toBeNull();
    expect(queryByTitle(/repeat/i)).not.toBeNull();
    unmount();

    // 800px: too narrow for the spectrum (it would overlap the seek bar), but shuffle and repeat stay
    windowLayoutStore.viewportWidth = 800;
    expect(windowLayoutStore.isDockSpectrumHidden).toBe(true);
    expect(windowLayoutStore.isRightPanelAutoHidden).toBe(false);
    const {
      queryByTitle: queryByTitleMedium,
      container: mediumContainer,
      unmount: unmountMedium,
    } = render(PlayerBar);
    expect(mediumContainer.querySelector(VISUALIZER_CANVAS)).toBeNull();
    expect(queryByTitleMedium(/shuffle/i)).not.toBeNull();
    expect(queryByTitleMedium(/repeat/i)).not.toBeNull();
    unmountMedium();

    // 700px is < 768px: right panel auto-hides, Shuffle and Repeat hide too; the menu stays
    windowLayoutStore.viewportWidth = 700;
    expect(windowLayoutStore.isRightPanelAutoHidden).toBe(true);
    const { queryByTitle: queryByTitleNarrow, container: narrowContainer } = render(PlayerBar);
    expect(narrowContainer.querySelector(VISUALIZER_CANVAS)).toBeNull();
    expect(queryByTitleNarrow(/shuffle/i)).toBeNull();
    expect(queryByTitleNarrow(/repeat/i)).toBeNull();
    expect(queryByTitleNarrow("Song menu")).not.toBeNull();
  });

  it("keeps the live spectrum immediately to the left of the Queue button (#2042)", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 1280;
    const { container, getByTitle } = render(PlayerBar);

    const canvas = container.querySelector(VISUALIZER_CANVAS)!;
    const queueBtn = getByTitle("Queue");
    expect(
      canvas.compareDocumentPosition(queueBtn) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    // The slot sits in its preset-selector group (#2245), immediately before
    // the player-bar-toolbar group that starts with the Queue button.
    const toolbar = canvas.closest('[data-testid="player-bar-visualizer"]')!.nextElementSibling!;
    expect(toolbar.getAttribute("data-walkthrough-target")).toBe("player-bar-toolbar");
    expect(toolbar.firstElementChild).toBe(queueBtn);
  });

  it("shows the album and the artist on separate lines (#2042)", () => {
    playerStore.currentSong = mockSong;
    const { getByText } = render(PlayerBar);

    const album = getByText("Test Album");
    const artist = getByText("Test Artist");
    expect(album).not.toBe(artist);
    expect(album.contains(artist)).toBe(false);
    expect(artist.contains(album)).toBe(false);
    expect(album.textContent).not.toContain("Test Artist");
    expect(artist.textContent).not.toContain("Test Album");
  });

  it("lists the Mini-player with its Ctrl+Shift+M shortcut in the song menu (#2042)", async () => {
    playerStore.currentSong = mockSong;
    const toggleSpy = vi
      .spyOn(windowLayoutStore, "toggleMiniplayerMode")
      .mockImplementation(async () => {});
    const utils = render(PlayerBar);

    await fireEvent.click(utils.getByTitle("Song menu"));
    expect(utils.getByText("Ctrl+Shift+M")).toBeInTheDocument();
    expect(utils.getByText("Ctrl+Shift+L")).toBeInTheDocument();
    expect(utils.getByText("Ctrl+D")).toBeInTheDocument();
    expect(utils.queryByText(/picture-in-picture/i)).toBeNull();

    await fireEvent.click(utils.getByText("Mini-player"));
    expect(toggleSpy).toHaveBeenCalled();
  });

  it("lists Fullscreen with its Ctrl+Shift+F shortcut in the song menu and reflects isFullscreen", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.isFullscreen = false;
    const toggleSpy = vi
      .spyOn(windowLayoutStore, "toggleFullscreenMode")
      .mockImplementation(async () => {});
    const utils = render(PlayerBar);

    await fireEvent.click(utils.getByTitle("Song menu"));
    expect(utils.getByText("Ctrl+Shift+F")).toBeInTheDocument();

    await fireEvent.click(utils.getByText("Fullscreen"));
    expect(toggleSpy).toHaveBeenCalled();

    windowLayoutStore.isFullscreen = true;
    await fireEvent.click(utils.getByTitle("Song menu"));
    expect(utils.getByText("Exit fullscreen")).toBeInTheDocument();
    windowLayoutStore.isFullscreen = false;
  });

  it("lists Equalizer with its Ctrl+Shift+E shortcut in the song menu", async () => {
    playerStore.currentSong = mockSong;
    const { navigationStore } = await import("../stores/navigation.svelte");
    const openSpy = vi.spyOn(navigationStore, "openSettings");
    const utils = render(PlayerBar);

    await fireEvent.click(utils.getByTitle("Song menu"));
    expect(utils.getByText("Ctrl+Shift+E")).toBeInTheDocument();

    await fireEvent.click(utils.getByText("Equalizer"));
    expect(openSpy).toHaveBeenCalledWith("equalizer");
  });

  it("removes chrome and applies edge-to-edge styling in playbar-only mode (< 160px tall)", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportHeight = 140;
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(true);

    const { container, unmount } = render(PlayerBar);
    const footer = container.querySelector("footer");
    expect(footer).not.toBeNull();
    expect(footer).toHaveClass("playbar-only-mode");
    expect(footer).toHaveClass("w-full");
    expect(footer).toHaveClass("h-full");
    expect(footer).toHaveClass("rounded-none");
    expect(footer).toHaveClass("border-none");
    expect(footer).not.toHaveClass("rounded-full");
    expect(footer).not.toHaveClass("border-brand-border");
    expect(container.querySelector(".dock-glow-wrapper")).toBeNull();
    unmount();

    // Above 160px: returns to floating dock with half-circle ends and border
    windowLayoutStore.viewportHeight = 500;
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(false);

    const { container: containerNormal } = render(PlayerBar);
    const footerNormal = containerNormal.querySelector("footer");
    expect(footerNormal).not.toBeNull();
    expect(footerNormal).not.toHaveClass("playbar-only-mode");
    expect(footerNormal).not.toHaveClass("rounded-none");
    expect(footerNormal).toHaveClass("rounded-full");
    expect(footerNormal).toHaveClass("border-brand-border");
    expect(footerNormal).toHaveClass("h-20");
    expect(footerNormal).toHaveClass("max-w-[1200px]");
    const glowNormal = containerNormal.querySelector(".dock-glow-wrapper");
    expect(glowNormal).not.toBeNull();
    expect(glowNormal?.querySelector("svg")).not.toBeNull();
  });

  it("hides the Queue button in playbar-only mode (< 160px tall)", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 1024;
    windowLayoutStore.viewportHeight = 140;

    const { queryByTitle, unmount } = render(PlayerBar);
    expect(queryByTitle("Queue")).toBeNull();
    unmount();

    windowLayoutStore.viewportHeight = 500;
    const { getByTitle } = render(PlayerBar);
    expect(getByTitle("Queue")).toBeInTheDocument();
  });

  it("disables immersive toggles, library links, and view-dependent menu items in playbar-only mode", async () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 1280;
    windowLayoutStore.viewportHeight = 140;

    const { getByTitle, getByText, queryByText, getByTestId } = render(PlayerBar);

    expect(getByTitle("Immersive mode")).toBeDisabled();
    expect(getByTestId("player-bar-visualizer-btn")).toBeDisabled();
    expect(getByText(mockSong.album!).closest("button")).toBeNull();
    expect(getByText(mockSong.artist!).closest("button")).toBeNull();

    await fireEvent.click(getByTitle("Song menu"));
    expect(queryByText("Lyrics")).toBeNull();
    expect(queryByText("Song info")).toBeNull();
    expect(queryByText("Equalizer")).toBeNull();
    expect(queryByText("Go to artist")).toBeNull();
    expect(queryByText("Go to album")).toBeNull();
    expect(queryByText("Edit tags")).toBeNull();
    expect(getByText("Mini-player")).toBeInTheDocument();
  });

  it("renders Album and Artist as plain text instead of navigation links when immersive is forced (< 640px wide)", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 500;
    windowLayoutStore.viewportHeight = 800;

    const { getByTitle, getByText } = render(PlayerBar);
    expect(getByTitle("Immersive mode")).toBeDisabled();
    expect(getByText(mockSong.album!).closest("button")).toBeNull();
    expect(getByText(mockSong.artist!).closest("button")).toBeNull();
  });

  it("closes the song menu when its button is pressed again instead of reopening it", async () => {
    playerStore.currentSong = mockSong;
    const { getByTitle, queryByRole } = render(PlayerBar);
    const btn = getByTitle("Song menu");

    // Open: mousedown then click, as a real press does.
    await fireEvent.mouseDown(btn);
    await fireEvent.click(btn);
    expect(queryByRole("menu")).toBeInTheDocument();

    // Press again: the open menu closes on mousedown, and the click must not reopen it.
    await fireEvent.mouseDown(btn);
    await fireEvent.click(btn);
    expect(queryByRole("menu")).not.toBeInTheDocument();

    // A third press opens it again.
    await fireEvent.mouseDown(btn);
    await fireEvent.click(btn);
    expect(queryByRole("menu")).toBeInTheDocument();
  });

  it("exposes Queue drop target and highlights during drag (#1888)", async () => {
    const { songDrag, songsPayload } = await import("../stores/songDrag.svelte");
    songDrag.start(songsPayload([{ id: 10, title: "Track" } as any]), { x: 0, y: 0 });

    const { getByTitle } = render(PlayerBar);
    const queueBtn = getByTitle("Queue");
    expect(queueBtn.getAttribute("data-drop-target")).toBe("queue");

    songDrag.dropTarget = { kind: "queue" };
    await tick();
    expect(queueBtn.className).toContain("text-brand-accent-text");

    songDrag.end();
  });

  it("shows LIVE badge in duration slot and placeholder seek bar for live radio stations", () => {
    playerStore.currentSong = {
      ...mockSong,
      source: "radio_browser",
      path: "radio://station-1",
      isLive: true,
      length_nanosec: undefined,
    };
    playerStore.state = "playing";

    const { container } = render(PlayerBar);
    expect(container.querySelector("[data-live-badge]")).toBeInTheDocument();
    expect(container.querySelector("[data-waveform-container]")).toBeInTheDocument();
  });

  it("navigates to Radio Discover filtered by country when clicking a radio station's country", async () => {
    playerStore.currentSong = {
      ...mockSong,
      title: "Summit 95.7 (Trail)",
      artist: "Canada",
      album: undefined,
      source: "radio_browser",
      path: "radio://station-1",
      isLive: true,
      length_nanosec: undefined,
    };
    playerStore.state = "playing";
    windowLayoutStore.immersiveMode = true;

    const exitImmersiveSpy = vi.spyOn(windowLayoutStore, "exitImmersiveMode");
    const viewArtistSpy = vi.spyOn(navigationStore, "viewArtist").mockImplementation(() => {});
    const viewRadioCountrySpy = vi
      .spyOn(navigationStore, "viewRadioCountry")
      .mockImplementation(() => {});

    const { getByText } = render(PlayerBar);
    await fireEvent.click(getByText("Canada"));

    expect(exitImmersiveSpy).toHaveBeenCalled();
    expect(viewArtistSpy).not.toHaveBeenCalled();
    expect(viewRadioCountrySpy).toHaveBeenCalledWith("station-1", "Canada");
  });

  it("does not offer 'Go to artist' in the song menu for a live radio station", async () => {
    playerStore.currentSong = {
      ...mockSong,
      title: "Summit 95.7 (Trail)",
      artist: "Canada",
      album: undefined,
      source: "radio_browser",
      path: "radio://station-1",
      isLive: true,
      length_nanosec: undefined,
    };

    const { getByTitle, queryByText } = render(PlayerBar);
    await fireEvent.click(getByTitle("Song menu"));

    expect(queryByText(/go to artist/i)).not.toBeInTheDocument();
  });

  describe("visualizer preset selector (#2245)", () => {
    let unregister: (() => void) | null = null;
    let setAside: VisualizerPreset[] = [];

    // These tests drive the selector with a single fake preset beside the voxel spectrum, so
    // the other built-ins are set aside (re-registering restores them at the end of the list).
    beforeEach(() => {
      setAside = listPresets().filter((p) => p !== DEFAULT_PRESET);
      for (const preset of setAside) registerPreset(preset)();
    });

    function registerSecondPreset() {
      unregister = registerPreset({
        id: "fake",
        labelKey: "Fake preset",
        needs: ["spectrum"],
        create: () => ({ setTheme() {}, push() {}, step: () => false, render() {} }),
      });
    }

    afterEach(() => {
      visualizerStore.select("voxel");
      unregister?.();
      unregister = null;
      for (const preset of setAside) registerPreset(preset);
      localStorage.clear();
    });

    it("shows no arrows and no menu while only one preset is registered", async () => {
      playerStore.currentSong = mockSong;
      const { queryByTestId, getByTestId } = render(PlayerBar);
      expect(queryByTestId("visualizer-prev")).toBeNull();
      expect(queryByTestId("visualizer-next")).toBeNull();
      await fireEvent.contextMenu(getByTestId("player-bar-visualizer"));
      expect(screen.queryByRole("menuitemradio")).toBeNull();
    });

    it("shows the arrows once a second preset registers while the bar is showing", async () => {
      playerStore.currentSong = mockSong;
      const { queryByTestId } = render(PlayerBar);
      expect(queryByTestId("visualizer-next")).toBeNull();
      registerSecondPreset();
      await tick();
      expect(queryByTestId("visualizer-next")).toBeInTheDocument();
    });

    it("steps through presets with the arrows, naming the target and flashing the new name", async () => {
      registerSecondPreset();
      playerStore.currentSong = mockSong;
      const { getByTestId, findByTestId } = render(PlayerBar);
      const next = getByTestId("visualizer-next");
      expect(next).toHaveAttribute("aria-label", "Next visualizer: Fake preset");
      expect(next).toHaveAttribute("tabindex", "-1");

      await fireEvent.click(next);
      expect(visualizerStore.preset.id).toBe("fake");
      expect(await findByTestId("visualizer-preset-flash")).toHaveTextContent("Fake preset");
      expect(getByTestId("player-bar-visualizer-btn").querySelector("canvas")).toHaveAttribute(
        "data-preset",
        "fake",
      );

      await fireEvent.click(getByTestId("visualizer-prev"));
      expect(visualizerStore.preset.id).toBe("voxel");
    });

    it("steps with the mouse wheel and announces the [ ] shortcuts", async () => {
      registerSecondPreset();
      playerStore.currentSong = mockSong;
      const { getByTestId } = render(PlayerBar);
      expect(getByTestId("player-bar-visualizer-btn")).toHaveAttribute("aria-keyshortcuts", "[ ]");

      await fireEvent.wheel(getByTestId("player-bar-visualizer"), { deltaY: 100 });
      expect(visualizerStore.preset.id).toBe("fake");
    });

    it("lists presets with thumbnails on right-click and selects the chosen one", async () => {
      registerSecondPreset();
      playerStore.currentSong = mockSong;
      const { getByTestId } = render(PlayerBar);
      await fireEvent.contextMenu(getByTestId("player-bar-visualizer"));

      const options = screen.getAllByRole("menuitemradio");
      expect(options.map((o) => o.getAttribute("data-preset"))).toEqual(["voxel", "fake"]);
      expect(options[0]).toHaveAttribute("aria-checked", "true");
      expect(options[1]).toHaveAttribute("aria-checked", "false");
      expect(options[1].querySelector("canvas")).not.toBeNull();

      await fireEvent.click(options[1]);
      expect(visualizerStore.preset.id).toBe("fake");
      expect(screen.queryByRole("menuitemradio")).toBeNull();
    });
  });

  it("offers the built-in presets (#2247, #2248)", async () => {
    playerStore.currentSong = mockSong;
    const { getByTestId } = render(PlayerBar);
    expect(getByTestId("visualizer-next")).toHaveAttribute(
      "aria-label",
      "Next visualizer: Voxel waterfall",
    );
    await fireEvent.contextMenu(getByTestId("player-bar-visualizer"));
    const options = screen.getAllByRole("menuitemradio");
    expect(options.map((o) => o.getAttribute("data-preset"))).toEqual([
      "voxel",
      "voxel-iso",
      "spectrogram",
      "vectorscope",
      "vu-meter",
      "salmon-run",
    ]);
    expect(options[1]).toHaveTextContent("Voxel waterfall");
    expect(options[2]).toHaveTextContent("Spectrogram");
    expect(options[3]).toHaveTextContent("Vectorscope");
    expect(options[4]).toHaveTextContent("VU meter");
    expect(options[5]).toHaveTextContent("Salmon run");
  });

  it("lists the view commands above the song actions, so they never start below the fold", async () => {
    playerStore.currentSong = mockSong;
    playerStore.state = "playing";
    const { getByTitle } = render(PlayerBar);
    await fireEvent.click(getByTitle("Song menu"));

    const menu = screen.getByRole("menu");
    const items = Array.from(menu.querySelectorAll('[role="menuitem"]')).map((el) =>
      el.textContent?.trim(),
    );
    const indexOf = (text: string) => items.findIndex((l) => l?.includes(text));

    expect(indexOf("Song info")).toBeLessThan(indexOf("Lyrics"));
    expect(indexOf("Lyrics")).toBeLessThan(indexOf("Equalizer"));
    expect(indexOf("Equalizer")).toBeLessThan(indexOf("Playback speed"));
    expect(indexOf("Playback speed")).toBeLessThan(indexOf("Mini-player"));
    expect(indexOf("Mini-player")).toBeLessThan(indexOf("Fullscreen"));
    expect(indexOf("Fullscreen")).toBeLessThan(indexOf("Play song"));

    // Verify a separator sits between Playback speed and Mini-player in the menu
    const miniPlayerItem = screen.getByText("Mini-player").closest('[role="menuitem"]')!;
    const menuItemsContainer = miniPlayerItem.parentElement!;
    const menuChildren = Array.from(menuItemsContainer.children);
    const speedIdx = menuChildren.findIndex((el) => el.textContent?.includes("Playback speed"));
    const miniPlayerIdx = menuChildren.indexOf(miniPlayerItem);
    expect(speedIdx).toBeGreaterThanOrEqual(0);
    expect(
      menuChildren
        .slice(speedIdx + 1, miniPlayerIdx)
        .some((el) => el.classList.contains("border-t")),
    ).toBe(true);
  });

  it("sizes the playbar cover art to align with the 3-line metadata stack (#2696)", () => {
    playerStore.currentSong = mockSong;
    const { container } = render(PlayerBar);
    const coverCluster = container.querySelector('[data-walkthrough-target="player-bar-cover"]');
    expect(coverCluster).toBeInTheDocument();
    const coverBox = coverCluster?.querySelector("button")?.firstElementChild;
    expect(coverBox).toHaveClass("w-16", "h-16");
  });

  it("keeps metadata vertical padding in playbar-only mode so it aligns with cover art", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 1280;
    windowLayoutStore.viewportHeight = 140;
    expect(windowLayoutStore.isPlaybarOnlyMode).toBe(true);

    const { getByText } = render(PlayerBar);
    const albumEl = getByText(mockSong.album!);
    const artistEl = getByText(mockSong.artist!);
    expect(albumEl.tagName).toBe("SPAN");
    expect(artistEl.tagName).toBe("SPAN");
    expect(albumEl).toHaveClass("py-1");
    expect(artistEl).toHaveClass("py-1");
  });

  it("hides star ratings when width collapses the left-side navigation (< 1024px) (#2808)", () => {
    const previousStyle = prefs.ratingStyle;
    try {
      playerStore.currentSong = mockSong;
      prefs.ratingStyle = "stars";

      windowLayoutStore.viewportWidth = 1024;
      expect(windowLayoutStore.isSidebarAutoCollapsed).toBe(false);
      const { queryByLabelText, unmount } = render(PlayerBar);
      expect(queryByLabelText("Rate 3 of 5")).toBeInTheDocument();
      unmount();

      windowLayoutStore.viewportWidth = 1023;
      expect(windowLayoutStore.isSidebarAutoCollapsed).toBe(true);
      const { queryByLabelText: queryStarsNarrow, unmount: unmountNarrow } = render(PlayerBar);
      expect(queryStarsNarrow("Rate 3 of 5")).toBeNull();
      unmountNarrow();

      // In "both" mode, stars hide below 1024px while the compact heart toggle stays
      prefs.ratingStyle = "both";
      const { queryByLabelText: queryBothStars, getByLabelText: getHeartToggle } =
        render(PlayerBar);
      expect(queryBothStars("Rate 3 of 5")).toBeNull();
      expect(getHeartToggle(/favourites/i)).toBeInTheDocument();
    } finally {
      prefs.ratingStyle = previousStyle;
    }
  });

  it("scopes pointer-events-auto to the centered dock pill so wide-window wings stay click-through (#2952)", () => {
    playerStore.currentSong = mockSong;
    windowLayoutStore.viewportWidth = 1768;
    windowLayoutStore.viewportHeight = 1163;

    const { container } = render(PlayerBar);
    const pillRoot = container.firstElementChild as HTMLElement;
    expect(pillRoot).toHaveClass("max-w-[1200px]", "pointer-events-auto");
    expect(container.querySelector(".dock-glow-wrapper")).toHaveClass("pointer-events-none");
  });

  it("keeps seekbar timestamp widths stable across digit changes and rollovers (#3430)", () => {
    playerStore.currentSong = { ...mockSong, length_nanosec: 754_000_000_000 }; // 12:34
    playerStore.positionNanosec = 599_000_000_000; // 9:59

    const { getByText, container, unmount } = render(PlayerBar);
    const elapsedText = getByText("9:59");
    const elapsedSlot = elapsedText.parentElement as HTMLElement;
    expect(elapsedSlot).toHaveClass("tabular-nums", "shrink-0", "text-right", "inline-grid");
    expect(elapsedText).toHaveClass("col-start-1", "row-start-1");

    const reservedSpacer = elapsedSlot.querySelector('[aria-hidden="true"]') as HTMLElement;
    expect(reservedSpacer).toBeInTheDocument();
    expect(reservedSpacer).toHaveClass("col-start-1", "row-start-1", "invisible");
    expect(reservedSpacer).toHaveTextContent("12:34");

    const durationLabel = container.querySelector("[data-waveform-container]")?.parentElement
      ?.nextElementSibling as HTMLElement;
    expect(durationLabel).toHaveClass("tabular-nums", "shrink-0");
    expect(durationLabel).toHaveTextContent("12:34");
    unmount();

    // Live streams have no total duration to reserve.
    playerStore.currentSong = { ...mockSong, isLive: true, length_nanosec: 0 };
    playerStore.positionNanosec = 125_000_000_000; // 2:05
    const { getByText: getLiveText } = render(PlayerBar);
    const liveElapsedSlot = getLiveText("2:05").parentElement as HTMLElement;
    expect(liveElapsedSlot).toHaveClass("tabular-nums", "shrink-0");
    expect(liveElapsedSlot.querySelector('[aria-hidden="true"]')).toBeNull();
  });
});
