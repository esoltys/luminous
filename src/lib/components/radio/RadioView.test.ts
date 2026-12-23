import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor, within } from "@testing-library/svelte";
import type {
  Playlist,
  RadioDirectoryFacets,
  RadioDirectoryStation,
  RadioDirectoryStatus,
} from "../../types";

vi.mock("svelte-virtual-list-ts", async () => {
  const mod = await import("../__mocks__/VirtualList.svelte");
  return { VirtualList: mod.default };
});

const listeners = vi.hoisted(() => ({}) as Record<string, (event: { payload: any }) => void>);

const mockInvoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: any[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(async () => null),
  save: vi.fn(async () => null),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, handler: (event: { payload: any }) => void) => {
    listeners[eventName] = handler;
    return () => {
      delete listeners[eventName];
    };
  }),
}));

import RadioView from "./RadioView.svelte";
import { radioStore } from "../../stores/radio.svelte";
import { playerStore } from "../../stores/player.svelte";
import { playlistsStore } from "../../stores/playlists.svelte";
import { navigationStore } from "../../stores/navigation.svelte";
import { tasksStore } from "../../stores/tasks.svelte";

function makeStation(overrides: Partial<RadioDirectoryStation> = {}): RadioDirectoryStation {
  return {
    stationuuid: "uuid-1",
    name: "Jazz FM91",
    urlResolved: "https://stream.example/jazz.mp3",
    homepage: "https://jazz.fm",
    favicon: "",
    tags: "jazz,smooth jazz",
    country: "Canada",
    countrycode: "CA",
    language: "english",
    codec: "MP3",
    bitrate: 128,
    hls: false,
    votes: 42,
    clickcount: 100,
    lastcheckok: true,
    changeuuid: "chg-1",
    updatedAt: 1700000000,
    playable: true,
    reducedQuality: false,
    ...overrides,
  };
}

const defaultFacets: RadioDirectoryFacets = {
  tags: [{ name: "jazz", stationcount: 12 }],
  countries: [{ name: "Canada", code: "CA", stationcount: 5 }],
  languages: [{ name: "english", stationcount: 10 }],
  codecs: [{ name: "MP3", stationcount: 8 }],
};

describe("RadioView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    for (const key of Object.keys(listeners)) {
      delete listeners[key];
    }
    radioStore.dispose();
    tasksStore.clearTask("radio-directory-sync");
    radioStore.subView = "discover";
    radioStore.searchQuery = "";
    radioStore.selectedCountry = null;
    radioStore.selectedLanguage = null;
    radioStore.selectedCodec = null;
    playerStore.state = "stopped";
    playerStore.currentSong = undefined;
  });

  it("shows opt-in card when not downloaded and triggers sync on click", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: Math.floor(Date.now() / 1000),
      lastFullSyncAt: Math.floor(Date.now() / 1000),
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "sync_radio_directory") {
        return { mode: "full", upserted: 1, removed: 0, totalStations: 1, syncedAt: 1700000000 };
      }
      return null;
    });

    render(RadioView);

    const optInCard = await screen.findByTestId("radio-opt-in-card");
    expect(optInCard).toBeInTheDocument();

    const downloadBtn = screen.getByTestId("radio-download-index-btn");
    await fireEvent.click(downloadBtn);

    expect(mockInvoke).toHaveBeenCalledWith("sync_radio_directory");
  });

  it("shows syncing progress state from radio-directory-sync-progress events", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: false,
      stationCount: 0,
      playableStationCount: 0,
      lastSyncedAt: null,
      lastFullSyncAt: null,
      nextAutoSyncAt: null,
      syncInProgress: true,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      return null;
    });

    render(RadioView);

    const progress = await screen.findByTestId("radio-sync-progress");
    expect(progress).toBeInTheDocument();

    listeners["radio-directory-sync-progress"]?.({
      payload: { mode: "full", fetchedStations: 250, page: 3, done: false },
    });

    await waitFor(() => {
      expect(screen.getByText(/250/)).toBeInTheDocument();
    });
  });

  it("shows offline error banner when sync fails", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: false,
      stationCount: 0,
      playableStationCount: 0,
      lastSyncedAt: null,
      lastFullSyncAt: null,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: "DNS lookup failed",
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      return null;
    });

    render(RadioView);

    const errBanner = await screen.findByTestId("radio-sync-error");
    expect(errBanner).toHaveTextContent("Couldn't update the station directory.");
    expect(errBanner).not.toHaveTextContent("DNS lookup failed");
  });

  it("marks an HE-AAC station that plays at reduced quality", async () => {
    const heAac = makeStation({
      stationuuid: "uuid-aacp",
      name: "AAC+ Station",
      codec: "AAC+",
      bitrate: 48,
      reducedQuality: true,
    });
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status")
        return {
          optedIn: true,
          stationCount: 1,
          playableStationCount: 1,
          lastSyncedAt: Math.floor(Date.now() / 1000),
          lastFullSyncAt: Math.floor(Date.now() / 1000),
          nextAutoSyncAt: null,
          syncInProgress: false,
          lastError: null,
          attributionUrl: "https://www.radio-browser.info",
        } satisfies RadioDirectoryStatus;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [heAac];
      return null;
    });

    render(RadioView);

    expect(await screen.findByText("Reduced quality")).toBeInTheDocument();
    expect(screen.queryByText("Unsupported")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Play AAC+ Station" })).toBeEnabled();
  });

  it("renders Discover stations, empty filter state, and Show unsupported toggle", async () => {
    const playableStation = makeStation({
      stationuuid: "uuid-1",
      name: "Jazz FM91",
      playable: true,
    });
    const unsupportedStation = makeStation({
      stationuuid: "uuid-2",
      name: "HLS Stream",
      hls: true,
      playable: false,
    });

    const staleTs = Math.floor(Date.now() / 1000) - 48 * 3600;
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 2,
      playableStationCount: 1,
      lastSyncedAt: staleTs,
      lastFullSyncAt: staleTs,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: any) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") {
        if (args?.query?.tag === "empty-tag") return [];
        if (args?.query?.hideUnsupported === false) return [playableStation, unsupportedStation];
        return [playableStation];
      }
      if (cmd === "save_radio_station") return null;
      if (cmd === "play_radio_station") return { id: 99, title: "Jazz FM91" };
      return null;
    });

    render(RadioView);

    await waitFor(() => {
      expect(screen.getByText("Jazz FM91")).toBeInTheDocument();
    });
    expect(screen.getByText(/Updated 2d ago/)).toBeInTheDocument();
    expect(screen.queryByTestId("radio-stale-indicator")).not.toBeInTheDocument();

    // Select "All formats (incl. unsupported)" in Formats dropdown -> passes hideUnsupported: false.
    const codecSelect = screen.getByLabelText("Filter by format");
    await fireEvent.change(codecSelect, { target: { value: "__all__" } });

    await waitFor(() => {
      expect(screen.getByText("HLS Stream")).toBeInTheDocument();
      expect(screen.getByText("Unsupported")).toBeInTheDocument();
    });

    // Select "Exclude HLS" in HLS dropdown -> passes hls: false to query_radio_directory.
    const hlsSelect = screen.getByLabelText("Filter by HLS");
    await fireEvent.change(hlsSelect, { target: { value: "0" } });
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "query_radio_directory",
        expect.objectContaining({
          query: expect.objectContaining({ hls: false }),
        }),
      );
    });

    // Save and Play actions
    const saveBtns = screen.getAllByRole("button", { name: "Pin station" });
    await fireEvent.click(saveBtns[0]);
    expect(mockInvoke).toHaveBeenCalledWith("save_radio_station", { stationuuid: "uuid-1" });

    const playBtn = screen.getByRole("button", { name: "Play Jazz FM91" });
    await fireEvent.click(playBtn);
    expect(mockInvoke).toHaveBeenCalledWith("play_radio_station", { stationuuid: "uuid-1" });
  });

  it("renders My stations empty and populated states", async () => {
    const saved = makeStation({ stationuuid: "uuid-saved", name: "CBC Music" });
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: Math.floor(Date.now() / 1000),
      lastFullSyncAt: Math.floor(Date.now() / 1000),
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    let returnSaved = false;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return returnSaved ? [saved] : [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [];
      return null;
    });

    render(RadioView);

    radioStore.subView = "my_stations";

    const emptyBox = await screen.findByTestId("radio-saved-empty");
    expect(emptyBox).toBeInTheDocument();

    returnSaved = true;
    await radioStore.loadMyStations();

    await waitFor(() => {
      expect(screen.getByText("CBC Music")).toBeInTheDocument();
    });
  });

  it("creates a station list from Discover and returns to My stations", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 5,
      playableStationCount: 5,
      lastSyncedAt: Math.floor(Date.now() / 1000) - 3600,
      lastFullSyncAt: Math.floor(Date.now() / 1000) - 3600,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [];
      if (cmd === "get_radio_station_list_tags") {
        return {
          tags: [{ name: "Folk Metal", stationcount: 14 }],
          suggestedFromLibrary: [{ name: "Folk Metal", stationcount: 14 }],
        };
      }
      if (cmd === "create_radio_station_list") {
        return {
          id: 99,
          name: "Folk Metal",
          track_count: 14,
          dynamic_enabled: true,
          dynamic_spec: "radio:tag=Folk Metal;order=clickcount;limit=100",
          is_system: false,
          is_queue: false,
          created: 1000,
          updated: 1000,
        };
      }
      if (cmd === "get_playlists") return [];
      return null;
    });

    render(RadioView);

    const newBtn = await screen.findByRole("button", { name: "New smart radio playlist…" });
    await fireEvent.click(newBtn);

    const modal = await screen.findByTestId("station-list-modal");
    expect(modal).toBeInTheDocument();

    const suggestions = await screen.findByTestId("station-list-suggestions");
    const folkBtn = suggestions.querySelector("button");
    expect(folkBtn).not.toBeNull();
    await fireEvent.click(folkBtn!);

    const saveBtn = screen.getByRole("button", { name: "Save" });
    await fireEvent.click(saveBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("create_radio_station_list", {
        name: "Folk Metal",
        spec: {
          tags: ["Folk Metal"],
          country: null,
          lang: null,
          codec: null,
          hls: null,
          minBitrate: null,
          order: "clickcount",
          limit: 100,
        },
      });
    });
    await waitFor(() => expect(radioStore.subView).toBe("my_stations"));
    // The button and the directory's station count belong to Discover only.
    expect(screen.queryByRole("button", { name: "New radio playlist" })).not.toBeInTheDocument();
    expect(screen.queryByText(/5 stations/)).not.toBeInTheDocument();
  });

  it("shows the Top stations chart with its week and movement", async () => {
    const station = makeStation({ stationuuid: "uuid-top", name: "Chart FM" });
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") {
        return { optedIn: true, stationCount: 5, playableStationCount: 5, lastError: null };
      }
      if (cmd === "get_top_radio_stations") {
        return {
          periodStart: Date.UTC(2026, 10, 15) / 1000,
          items: [{ station, previousRank: null, weeksOnChart: 1, movement: "new" }],
        };
      }
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      return [];
    });
    radioStore.subView = "my_stations";

    render(RadioView);

    const section = await screen.findByTestId("radio-top-stations-section");
    expect(await within(section).findByText("Chart FM")).toBeInTheDocument();
    expect(section).toHaveTextContent("Top stations this week");
    expect(section).toHaveTextContent(/Nov 15\s*.\s*21/);
    expect(section).toHaveTextContent("New this week");

    await fireEvent.click(within(section).getByRole("button", { name: /Chart FM/ }));
    expect(mockInvoke).toHaveBeenCalledWith("play_radio_station", { stationuuid: "uuid-top" });
  });

  it("lists an imported station list as a playlist card that opens it (#2279)", async () => {
    const imported = {
      id: 4,
      name: "soma_fm",
      track_count: 43,
      dynamic_enabled: false,
      dynamic_spec: null,
      is_system: false,
      is_queue: false,
      kind: "station_list",
      created: 1000,
      updated: 1000,
    };
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") {
        return {
          optedIn: false,
          stationCount: 0,
          playableStationCount: 0,
          lastSyncedAt: null,
          lastFullSyncAt: null,
          nextAutoSyncAt: null,
          syncInProgress: false,
          lastError: null,
          attributionUrl: "https://www.radio-browser.info",
        };
      }
      if (cmd === "get_radio_playlist_ids") return [4];
      if (cmd === "get_playlists") return [imported];
      return [];
    });
    const savedPlaylists = playlistsStore.playlists;
    playlistsStore.playlists = [imported] as unknown as Playlist[];
    const viewPlaylist = vi.spyOn(navigationStore, "viewPlaylist").mockImplementation(() => {});
    try {
      render(RadioView);
      radioStore.subView = "my_stations";

      const section = await screen.findByTestId("radio-station-lists-section");
      await within(section).findByText("soma_fm");
      // Station lists default to compact single-label mode; switch to full cards to verify the count.
      expect(section).not.toHaveTextContent("43 stations");
      await fireEvent.click(within(section).getByRole("button", { name: "Card view" }));
      expect(section).toHaveTextContent("43 stations");
      await fireEvent.click(within(section).getByRole("button", { name: /^soma_fm/ }));
      expect(viewPlaylist).toHaveBeenCalledWith(4);
    } finally {
      viewPlaylist.mockRestore();
      playlistsStore.playlists = savedPlaylists;
    }
  });

  it("toggles play, pause, and resume when clicking a pinned station card", async () => {
    const saved = makeStation({ stationuuid: "uuid-saved", name: "CBC Music" });
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: Math.floor(Date.now() / 1000),
      lastFullSyncAt: Math.floor(Date.now() / 1000),
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [saved];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [];
      if (cmd === "play_radio_station") {
        playerStore.currentSong = { id: 99, title: "CBC Music", path: "radio://uuid-saved" } as any;
        playerStore.state = "playing";
        return playerStore.currentSong;
      }
      if (cmd === "pause") {
        playerStore.state = "paused";
        return null;
      }
      if (cmd === "resume") {
        playerStore.state = "playing";
        return null;
      }
      return null;
    });

    radioStore.subView = "my_stations";
    render(RadioView);

    const playBtn = await screen.findByRole("button", { name: "Play CBC Music" });
    await fireEvent.click(playBtn);

    expect(mockInvoke).toHaveBeenCalledWith("play_radio_station", { stationuuid: "uuid-saved" });
    expect(radioStore.isPlayingStation("uuid-saved")).toBe(true);

    // Pause by clicking the card while playing — must not re-invoke play_radio_station.
    const pauseBtn = await screen.findByRole("button", { name: "Playing CBC Music" });
    await fireEvent.click(pauseBtn);

    expect(mockInvoke).toHaveBeenCalledWith("pause");
    expect(radioStore.isPlayingStation("uuid-saved")).toBe(false);

    // Resume by clicking the card while paused — must call resume, not play_radio_station.
    const resumeBtn = await screen.findByRole("button", { name: "Play CBC Music" });
    await fireEvent.click(resumeBtn);

    expect(mockInvoke).toHaveBeenCalledWith("resume");
    expect(radioStore.isPlayingStation("uuid-saved")).toBe(true);
    expect(mockInvoke.mock.calls.filter(([cmd]) => cmd === "play_radio_station")).toHaveLength(1);

    // If playback stops while the station is still currentSong, clicking restarts via play_radio_station.
    playerStore.state = "stopped";
    expect(radioStore.isPlayingStation("uuid-saved")).toBe(false);
    await fireEvent.click(await screen.findByRole("button", { name: "Play CBC Music" }));
    expect(mockInvoke.mock.calls.filter(([cmd]) => cmd === "play_radio_station")).toHaveLength(2);
  });

  it("opens AddStationModal from My stations and adds a custom station", async () => {
    const customStation = makeStation({
      stationuuid: "custom-123",
      name: "My Custom FM",
      urlResolved: "https://custom.example/live.mp3",
      tags: "indie",
    });
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: Math.floor(Date.now() / 1000),
      lastFullSyncAt: Math.floor(Date.now() / 1000),
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "add_custom_radio_station") return customStation;
      return null;
    });

    render(RadioView);
    radioStore.subView = "discover";

    await fireEvent.click(await screen.findByTestId("radio-overflow-btn"));
    const addBtn = await screen.findByRole("menuitem", { name: "Add station…" });
    await fireEvent.click(addBtn);

    const nameInput = await screen.findByTestId("add-station-name");
    const urlInput = screen.getByTestId("add-station-url");
    const tagsInput = screen.getByTestId("add-station-tags");
    await fireEvent.input(nameInput, { target: { value: "My Custom FM" } });
    await fireEvent.input(urlInput, { target: { value: "https://custom.example/live.pls" } });
    await fireEvent.input(tagsInput, { target: { value: "indie" } });

    await fireEvent.click(screen.getByTestId("add-station-submit"));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("add_custom_radio_station", {
        name: "My Custom FM",
        url: "https://custom.example/live.pls",
        tags: "indie",
      });
    });
    radioStore.subView = "my_stations";
    expect(await screen.findByText("My Custom FM")).toBeInTheDocument();
  });

  it("edits a custom station from its context menu", async () => {
    const customStation = makeStation({
      stationuuid: "custom-123",
      name: "My Custom FM",
      urlResolved: "https://custom.example/live.mp3",
      tags: "indie",
    });
    const updatedStation = makeStation({
      stationuuid: "custom-123",
      name: "Updated FM",
      urlResolved: "https://custom.example/hd.mp3",
      tags: "jazz",
    });
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: Math.floor(Date.now() / 1000),
      lastFullSyncAt: Math.floor(Date.now() / 1000),
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [customStation];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "update_custom_radio_station") return updatedStation;
      return null;
    });

    radioStore.subView = "my_stations";
    render(RadioView);

    const card = await screen.findByTestId("radio-station-row-card");
    await fireEvent.contextMenu(card);

    const editItem = await screen.findByRole("menuitem", { name: "Edit station…" });
    await fireEvent.click(editItem);

    expect(radioStore.editingStation).toEqual(customStation);
    // AddStationModal for editingStation is hosted globally in +layout.svelte
    const { default: AddStationModal } = await import("./AddStationModal.svelte");
    const modal = render(AddStationModal, {
      station: radioStore.editingStation,
      onClose: () => radioStore.closeStationEditor(),
    });

    const nameInput = await screen.findByTestId("add-station-name");
    const urlInput = screen.getByTestId("add-station-url");
    const tagsInput = screen.getByTestId("add-station-tags");
    expect((nameInput as HTMLInputElement).value).toBe("My Custom FM");

    await fireEvent.input(nameInput, { target: { value: "Updated FM" } });
    await fireEvent.input(urlInput, { target: { value: "https://custom.example/hd.mp3" } });
    await fireEvent.input(tagsInput, { target: { value: "jazz" } });
    await fireEvent.click(screen.getByTestId("add-station-submit"));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("update_custom_radio_station", {
        stationuuid: "custom-123",
        name: "Updated FM",
        url: "https://custom.example/hd.mp3",
        tags: "jazz",
      });
    });
    expect(await screen.findByText("Updated FM")).toBeInTheDocument();
    modal.unmount();
  });

  it("toggles Pinned stations between cards and compact rows and reorders them (#2209)", async () => {
    const s1 = makeStation({ stationuuid: "uuid-1", name: "Alpha FM" });
    const s2 = makeStation({ stationuuid: "uuid-2", name: "Beta Radio" });
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: Math.floor(Date.now() / 1000),
      lastFullSyncAt: Math.floor(Date.now() / 1000),
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [s1, s2];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      return null;
    });

    radioStore.savedStations = [];
    radioStore.subView = "my_stations";
    render(RadioView);

    // Pinned stations default to rows mode.
    expect(await screen.findAllByTestId("radio-station-row-card")).toHaveLength(2);
    expect(screen.queryByTestId("radio-station-card")).toBeNull();

    const cardsBtn = screen.getByRole("button", { name: "Card view" });
    await fireEvent.click(cardsBtn);

    expect(await screen.findAllByTestId("radio-station-card")).toHaveLength(2);
    expect(screen.queryByTestId("radio-station-row-card")).toBeNull();

    await radioStore.reorderSavedStations(["uuid-2", "uuid-1"]);
    expect(radioStore.savedStations.map((s) => s.stationuuid)).toEqual(["uuid-2", "uuid-1"]);
    expect(mockInvoke).toHaveBeenCalledWith("reorder_saved_stations", {
      order: ["uuid-2", "uuid-1"],
    });
  });

  it("reports task progress and completion when refreshing index from overflow menu (#2437)", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 100,
      playableStationCount: 95,
      lastSyncedAt: 1700000000,
      lastFullSyncAt: 1700000000,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    let resolveSync!: (value: any) => void;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [makeStation()];
      if (cmd === "sync_radio_directory") {
        return new Promise((resolve) => {
          resolveSync = resolve;
        });
      }
      return null;
    });

    render(RadioView);

    const overflowBtn = await screen.findByTestId("radio-overflow-btn");
    await fireEvent.click(overflowBtn);

    const refreshItem = await screen.findByText("Refresh index");
    await fireEvent.click(refreshItem);

    const startedTask = tasksStore.tasks.find((t) => t.id === "radio-directory-sync");
    expect(startedTask?.status).toBe("running");
    expect(startedTask?.label).toBe("Refreshing station index…");

    listeners["radio-directory-sync-progress"]?.({
      payload: { mode: "incremental", fetchedStations: 300, page: 2, done: false },
    });

    await waitFor(() => {
      const updated = tasksStore.tasks.find((t) => t.id === "radio-directory-sync");
      expect(updated?.label).toContain("300");
      expect(updated?.label).toContain("2");
    });

    resolveSync({
      mode: "incremental",
      upserted: 12,
      removed: 0,
      totalStations: 112,
      syncedAt: 1700000100,
    });

    await waitFor(() => {
      const done = tasksStore.tasks.find((t) => t.id === "radio-directory-sync");
      expect(done?.status).toBe("done");
      expect(done?.label).toContain("112");
    });
  });

  it("marks the radio-directory-sync task failed when refresh errors (#2437)", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 100,
      playableStationCount: 95,
      lastSyncedAt: 1700000000,
      lastFullSyncAt: 1700000000,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [makeStation()];
      if (cmd === "sync_radio_directory") {
        throw new Error("Network timeout");
      }
      return null;
    });

    render(RadioView);

    const overflowBtn = await screen.findByTestId("radio-overflow-btn");
    await fireEvent.click(overflowBtn);
    await fireEvent.click(await screen.findByText("Refresh index"));

    await waitFor(() => {
      const failed = tasksStore.tasks.find((t) => t.id === "radio-directory-sync");
      expect(failed?.status).toBe("failed");
      expect(failed?.error).toContain("Couldn't update the station directory.");
    });
  });

  it("places Import Radio Playlist in the overflow menu instead of the toolbar (#2527)", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: 1700000000,
      lastFullSyncAt: 1700000000,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [makeStation()];
      return null;
    });

    render(RadioView);

    const overflowBtn = await screen.findByTestId("radio-overflow-btn");
    expect(screen.queryByText("Import radio playlist…")).not.toBeInTheDocument();

    await fireEvent.click(overflowBtn);
    expect(await screen.findByText("Import radio playlist…")).toBeInTheDocument();
  });

  it("reserves pb-dock bottom clearance around Discover so the table clears the playbar", async () => {
    const status: RadioDirectoryStatus = {
      optedIn: true,
      stationCount: 1,
      playableStationCount: 1,
      lastSyncedAt: 1700000000,
      lastFullSyncAt: 1700000000,
      nextAutoSyncAt: null,
      syncInProgress: false,
      lastError: null,
      attributionUrl: "https://www.radio-browser.info",
    };

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_radio_directory_status") return status;
      if (cmd === "get_saved_radio_stations") return [];
      if (cmd === "get_recent_radio_stations") return [];
      if (cmd === "get_radio_playlist_ids") return [];
      if (cmd === "get_radio_directory_facets") return defaultFacets;
      if (cmd === "query_radio_directory") return [makeStation()];
      return null;
    });

    render(RadioView);

    const discoverView = await screen.findByTestId("radio-discover-view");
    const radioView = screen.getByTestId("radio-view");
    const discoverBody = radioView.children[1] as HTMLElement;
    expect(discoverBody).toContainElement(discoverView);
    expect(discoverBody).toHaveClass("pb-dock");
    expect(discoverBody).not.toHaveClass("pb-4");
  });

  describe("reordering pinned stations and radio playlists (#2938)", () => {
    const originalElementFromPoint = document.elementFromPoint;

    afterEach(() => {
      document.elementFromPoint = originalElementFromPoint;
    });

    function makeStatus(): RadioDirectoryStatus {
      return {
        optedIn: true,
        stationCount: 10,
        playableStationCount: 10,
        lastSyncedAt: 1700000000,
        lastFullSyncAt: 1700000000,
        nextAutoSyncAt: null,
        syncInProgress: false,
        lastError: null,
        attributionUrl: "https://www.radio-browser.info",
      };
    }

    function makeStationList(id: number, name: string): Playlist {
      return {
        id,
        name,
        dynamic_enabled: false,
        dynamic_spec: "radio_manual",
        is_queue: false,
        kind: "station_list",
        created: id,
        updated: id,
        track_count: 2,
      };
    }

    it("drags a pinned station starting from CardShell's primary button (#2669/#2938)", async () => {
      const s1 = makeStation({ stationuuid: "uuid-1", name: "Station One" });
      const s2 = makeStation({ stationuuid: "uuid-2", name: "Station Two" });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "get_radio_directory_status") return makeStatus();
        if (cmd === "get_saved_radio_stations") return [s1, s2];
        if (cmd === "get_recent_radio_stations") return [];
        if (cmd === "get_radio_playlist_ids") return [];
        return null;
      });
      radioStore.savedStations = [];
      radioStore.subView = "my_stations";
      const { container } = render(RadioView);

      await waitFor(() => {
        expect(container.querySelectorAll("[data-saved-station-index]")).toHaveLength(2);
      });
      const first = container.querySelector<HTMLElement>('[data-saved-station-index="0"]')!;
      const second = container.querySelector<HTMLElement>('[data-saved-station-index="1"]')!;
      const primaryBtn = first.querySelector<HTMLElement>("[data-card-primary]")!;
      expect(primaryBtn).not.toBeNull();

      await fireEvent.pointerDown(primaryBtn, {
        button: 0,
        pointerId: 1,
        clientX: 10,
        clientY: 10,
      });
      document.elementFromPoint = () => second;
      await fireEvent.pointerMove(window, { clientX: 60, clientY: 60 });
      expect(screen.getByTestId("saved-station-drag-ghost")).toHaveTextContent("Station One");
      await fireEvent.pointerUp(window);

      expect(mockInvoke).toHaveBeenCalledWith("reorder_saved_stations", {
        order: ["uuid-2", "uuid-1"],
      });
    });

    it("reorders pinned stations with Alt+ArrowDown and ignores same-slot drop", async () => {
      const s1 = makeStation({ stationuuid: "uuid-1", name: "Station One" });
      const s2 = makeStation({ stationuuid: "uuid-2", name: "Station Two" });
      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "get_radio_directory_status") return makeStatus();
        if (cmd === "get_saved_radio_stations") return [s1, s2];
        if (cmd === "get_recent_radio_stations") return [];
        if (cmd === "get_radio_playlist_ids") return [];
        return null;
      });
      radioStore.savedStations = [];
      radioStore.subView = "my_stations";
      const { container } = render(RadioView);

      await waitFor(() => {
        expect(container.querySelectorAll("[data-saved-station-index]")).toHaveLength(2);
      });
      const first = container.querySelector<HTMLElement>('[data-saved-station-index="0"]')!;
      const primaryBtn = first.querySelector<HTMLElement>("[data-card-primary]")!;

      // Dropping onto itself is a no-op.
      await fireEvent.pointerDown(primaryBtn, {
        button: 0,
        pointerId: 1,
        clientX: 10,
        clientY: 10,
      });
      document.elementFromPoint = () => first;
      await fireEvent.pointerMove(window, { clientX: 40, clientY: 40 });
      await fireEvent.pointerUp(window);
      expect(mockInvoke).not.toHaveBeenCalledWith("reorder_saved_stations", expect.anything());

      // Keyboard reorder moves station 0 -> 1.
      await fireEvent.keyDown(primaryBtn, { key: "ArrowDown", altKey: true });
      expect(mockInvoke).toHaveBeenCalledWith("reorder_saved_stations", {
        order: ["uuid-2", "uuid-1"],
      });
    });

    it("drags and Alt+Arrow reorders radio playlists starting from CardShell's primary button", async () => {
      const p1 = makeStationList(10, "Morning Radio");
      const p2 = makeStationList(20, "Late Night Radio");
      const custom: Playlist = {
        id: 30,
        name: "My Custom",
        dynamic_enabled: false,
        is_queue: false,
        kind: "custom",
        created: 30,
        updated: 30,
        track_count: 5,
      };
      playlistsStore.playlists = [p1, custom, p2];

      mockInvoke.mockImplementation(async (cmd: string) => {
        if (cmd === "get_radio_directory_status") return makeStatus();
        if (cmd === "get_saved_radio_stations") return [];
        if (cmd === "get_recent_radio_stations") return [];
        if (cmd === "get_radio_playlist_ids") return [10, 20];
        if (cmd === "get_playlist_tracks") return [];
        if (cmd === "get_playlists") return playlistsStore.playlists;
        return null;
      });
      radioStore.subView = "my_stations";
      const { container } = render(RadioView);

      await waitFor(() => {
        expect(container.querySelectorAll("[data-station-list-index]")).toHaveLength(2);
      });
      const first = container.querySelector<HTMLElement>('[data-station-list-index="0"]')!;
      const second = container.querySelector<HTMLElement>('[data-station-list-index="1"]')!;
      const primaryBtn = first.querySelector<HTMLElement>("[data-card-primary]")!;
      expect(primaryBtn).not.toBeNull();

      await fireEvent.pointerDown(primaryBtn, {
        button: 0,
        pointerId: 1,
        clientX: 10,
        clientY: 10,
      });
      document.elementFromPoint = () => second;
      await fireEvent.pointerMove(window, { clientX: 60, clientY: 60 });
      expect(screen.getByTestId("station-list-drag-ghost")).toHaveTextContent("Morning Radio");
      await fireEvent.pointerUp(window);

      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith("reorder_playlists", { order: [20, 10] });
      });
      // Custom playlist stays in its middle slot.
      expect(playlistsStore.playlists.map((p) => p.id)).toEqual([20, 30, 10]);

      // Alt+ArrowDown moves the first slot back to swap again.
      const updatedFirstBtn = container.querySelector<HTMLElement>(
        '[data-station-list-index="0"] [data-card-primary]',
      )!;
      mockInvoke.mockClear();
      await fireEvent.keyDown(updatedFirstBtn, { key: "ArrowDown", altKey: true });
      await waitFor(() => {
        expect(mockInvoke).toHaveBeenCalledWith("reorder_playlists", { order: [10, 20] });
      });
      expect(playlistsStore.playlists.map((p) => p.id)).toEqual([10, 30, 20]);
    });
  });
});
