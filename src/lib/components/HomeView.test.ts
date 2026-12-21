import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor, fireEvent } from "@testing-library/svelte";
import { tick } from "svelte";
import HomeView from "./HomeView.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { MixSummary, HomeItem, AlbumItem, TopAlbumItem, ScanProgress, Song } from "../types";

function makeAlbum(overrides: Partial<AlbumItem> = {}): AlbumItem {
  return {
    artist: "Tom Petty",
    album: "Full Moon Fever",
    year: 1989,
    track_count: 12,
    disc_count: 1,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    genre: "Rock",
    rating: -1,
    total_duration_nanosec: 0,
    ...overrides,
  };
}

function makeTopAlbum(
  overrides: Partial<TopAlbumItem> = {},
  albumOverrides: Partial<AlbumItem> = {},
): TopAlbumItem {
  return {
    album: makeAlbum({ album: "Full Moon Fever", sample_song_id: 1, ...albumOverrides }),
    rank: 1,
    previous_rank: null,
    peak_rank: 1,
    weeks_on_chart: 1,
    movement: "new",
    period_start: 1_700_000_000,
    ...overrides,
  };
}

// Captures listen() callbacks by event name so tests can fire them directly,
// mirroring how the real backend would emit scan-progress/library-changed.
const { listenCallbacks } = vi.hoisted(() => ({
  listenCallbacks: {} as Record<string, (event: { payload: unknown }) => void>,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((event: string, callback: (e: { payload: unknown }) => void) => {
    listenCallbacks[event] = callback;
    return Promise.resolve(() => {});
  }),
}));

let mockTopAlbums: TopAlbumItem[] = [];
let mockRecentlyAdded: HomeItem[] = [];
let mockFeaturedAlbums: HomeItem[] = [];
let mockMixes: MixSummary[] = [];

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn((cmd: string, args?: any) => {
    if (cmd === "get_top_albums") return Promise.resolve(mockTopAlbums);
    if (cmd === "get_recently_added") return Promise.resolve(mockRecentlyAdded);
    if (cmd === "get_featured_albums") return Promise.resolve(mockFeaturedAlbums);
    if (cmd === "get_mixes") return Promise.resolve(mockMixes);
    // collectionStore initializes itself on module load and expects this shape.
    if (cmd === "get_library_snapshot")
      return Promise.resolve({ songs: [], albums: [], artists: [] });
    return Promise.resolve([]);
  }),
}));

describe("HomeView.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    navigationStore.selectedMixKey = null;
    for (const key of Object.keys(listenCallbacks)) delete listenCallbacks[key];
    mockTopAlbums = [];
    mockRecentlyAdded = [];
    mockFeaturedAlbums = [];
    mockMixes = [];
    collectionStore.stats = {
      total_songs: 0,
      total_artists: 0,
      total_albums: 0,
      total_duration_nanosec: 0,
      total_filesize_bytes: 0,
      album_art_bytes: 0,
      artist_art_bytes: 0,
      thumbnail_bytes: 0,
    };
    collectionStore.songs = [];
    collectionStore.albums = [];
    collectionStore.libraryLoaded = true;
  });

  it("fetches all three curated home queries on mount", async () => {
    render(HomeView);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_top_albums", { limit: 10 });
      expect(invoke).toHaveBeenCalledWith("get_recently_added", { limit: 10 });
      expect(invoke).toHaveBeenCalledWith("get_featured_albums", { limit: 5 });
    });
  });

  it("renders the library sections while mixes are still being built", async () => {
    mockRecentlyAdded = [{ type: "album", album: makeAlbum() }];
    // Never settles, like a ListenBrainz lookup that hasn't answered yet.
    mockMixes = new Promise<MixSummary[]>(() => {}) as unknown as MixSummary[];

    render(HomeView);

    await waitFor(() => {
      expect(screen.getAllByText("Full Moon Fever").length).toBeGreaterThan(0);
    });
  });

  it("keeps the current content on screen while a library change reloads it", async () => {
    mockRecentlyAdded = [{ type: "album", album: makeAlbum() }];
    render(HomeView);
    await waitFor(() => {
      expect(screen.getAllByText("Full Moon Fever").length).toBeGreaterThan(0);
    });

    listenCallbacks["scan-progress"]({ payload: { phase: "done" } });
    await tick();

    expect(screen.getAllByText("Full Moon Fever").length).toBeGreaterThan(0);
  });

  it("shows LibraryWelcome and hides the time-of-day greeting when the library is genuinely empty", async () => {
    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText("Play your music")).toBeInTheDocument();
    });
    expect(screen.queryByRole("heading", { level: 1 })).not.toBeInTheDocument();
  });

  it("fills the view with LibraryWelcome when it is the only section (#2939)", async () => {
    render(HomeView);

    const title = await screen.findByRole("heading", { name: "Play your music" });
    expect(title.closest(".py-8.justify-center:not(.flex-col)")).toHaveClass("min-h-[65vh]");
  });

  it("puts LibraryWelcome above Mixes, without reserving the viewport (#2939)", async () => {
    mockMixes = [
      {
        key: "on_repeat",
        kind: { type: "on_repeat" },
        seedArtists: [],
        songCount: 15,
        coverSongs: [],
        updated: 1_700_000_000,
      },
    ];

    render(HomeView);

    const mixes = await screen.findByRole("heading", { name: "Mixes" });
    const title = screen.getByRole("heading", { name: "Play your music" });
    expect(title.compareDocumentPosition(mixes)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(title.closest(".py-8.justify-center:not(.flex-col)")).not.toHaveClass("min-h-[65vh]");
  });

  it("does not show LibraryWelcome once recentlyAdded has content, even with zero plays", async () => {
    mockRecentlyAdded = [{ type: "album", album: makeAlbum() }];

    render(HomeView);

    await waitFor(() => {
      expect(screen.getAllByText("Full Moon Fever").length).toBeGreaterThan(0);
    });
    expect(screen.queryByText("Play your music")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toBeInTheDocument();
  });

  it("shows the Explore your library row when there is no play history, and hides it once there is", async () => {
    mockFeaturedAlbums = [{ type: "album", album: makeAlbum({ album: "Discover Me" }) }];

    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText("Explore your library")).toBeInTheDocument();
    });
  });

  it("hides the Explore your library row in favor of Top Albums once play history exists", async () => {
    mockTopAlbums = [makeTopAlbum({}, { album: "Chart Topper", artist: "Tom Petty" })];
    mockFeaturedAlbums = [{ type: "album", album: makeAlbum({ album: "Discover Me" }) }];

    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText(/^Top albums this week/)).toBeInTheDocument();
      expect(screen.getByText("Chart Topper")).toBeInTheDocument();
    });
    expect(screen.queryByText("Explore your library")).not.toBeInTheDocument();
  });

  it("navigates to the Stats view when the Top Albums heading is clicked", async () => {
    mockTopAlbums = [makeTopAlbum({}, { album: "Chart Topper", artist: "Tom Petty" })];
    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText(/^Top albums this week/)).toBeInTheDocument();
    });

    screen.getByText(/^Top albums this week/).click();

    expect(navigationStore.activeTab).toBe("stats");
  });

  it("shows the chart week's compact date range as a quieter suffix on the Top Albums heading", async () => {
    mockTopAlbums = [
      makeTopAlbum({ period_start: 1_700_000_000 }, { album: "Chart Topper", artist: "Tom Petty" }),
    ];
    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText(/^Nov 14\s*[–-]\s*20$/)).toBeInTheDocument();
    });
    expect(screen.getByText(/^Top albums this week/)).toBeInTheDocument();
  });

  it("draws list rows without a box, separated by a hairline", async () => {
    mockTopAlbums = [makeTopAlbum({}, { album: "Chart Topper" })];
    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText("Chart Topper")).toBeInTheDocument();
    });

    // The row is the shell around the stretched button that names it.
    const row = screen.getByRole("button", { name: /^Chart Topper/ }).parentElement;
    expect(row).not.toBeNull();
    expect(row!.classList).not.toContain("bg-brand-sidebar");
    expect(row!.classList).not.toContain("rounded-lg");
    expect(row!.classList).toContain("border-b");
  });

  it("ranks Top Albums with a plain number and says in words how an album moved", async () => {
    mockTopAlbums = [
      makeTopAlbum({ rank: 1, movement: "new" }, { album: "Fresh One" }),
      makeTopAlbum({ rank: 2, movement: "rising", previous_rank: 4 }, { album: "Climber" }),
      makeTopAlbum({ rank: 3, movement: "falling", previous_rank: 2 }, { album: "Slider" }),
      makeTopAlbum({ rank: 4, movement: "steady", previous_rank: 4 }, { album: "Holder" }),
    ];
    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText("Fresh One")).toBeInTheDocument();
    });

    expect(screen.getByText("1")).toBeInTheDocument();
    expect(screen.queryByText("01")).not.toBeInTheDocument();
    expect(screen.getByText("New this week")).toBeInTheDocument();
    expect(screen.getByText("Up 2")).toBeInTheDocument();
    expect(screen.getByText("Down 1")).toBeInTheDocument();
    // Steady albums say nothing, and the old "Peak #n" line is gone.
    expect(screen.queryByText("Steady")).not.toBeInTheDocument();
    expect(screen.queryByText(/Peak/)).not.toBeInTheDocument();
  });

  it("refreshes curated data when a scan-progress 'done' event fires", async () => {
    render(HomeView);

    await waitFor(() => {
      expect(listenCallbacks["scan-progress"]).toBeDefined();
    });
    vi.mocked(invoke).mockClear();

    const doneEvent: ScanProgress = { phase: "done", scanned: 10, total: 10, silent: false };
    listenCallbacks["scan-progress"]({ payload: doneEvent });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_top_albums", { limit: 10 });
    });
  });

  it("refreshes Top Albums when an album is excluded from or restored to stats", async () => {
    render(HomeView);

    await waitFor(() => {
      expect(listenCallbacks["stats-exclusions-changed"]).toBeDefined();
    });
    vi.mocked(invoke).mockClear();

    listenCallbacks["stats-exclusions-changed"]({ payload: undefined });

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_top_albums", { limit: 10 });
    });
  });

  it("reloads only Top Albums, once, after a burst of song-stats-changed events", async () => {
    vi.useFakeTimers();
    try {
      render(HomeView);

      await vi.waitFor(() => {
        expect(listenCallbacks["song-stats-changed"]).toBeDefined();
      });
      await vi.advanceTimersByTimeAsync(0);
      vi.mocked(invoke).mockClear();

      // The shapes the backend sends: a full stats payload (plays, skips,
      // ratings, loves) and a bare event from duplicate resolution.
      const stats = {
        song_id: 1,
        playcount: 3,
        skipcount: 0,
        lastplayed: 1_700_000_000,
        rating: 80,
        loved: 0,
      };
      mockTopAlbums = [makeTopAlbum({}, { album: "Now Playing" })];
      listenCallbacks["song-stats-changed"]({ payload: stats });
      listenCallbacks["song-stats-changed"]({ payload: null });
      listenCallbacks["song-stats-changed"]({ payload: { ...stats, playcount: 4 } });
      expect(invoke).not.toHaveBeenCalledWith("get_top_albums", expect.anything());

      await vi.advanceTimersByTimeAsync(500);

      const commands = vi.mocked(invoke).mock.calls.map(([cmd]) => cmd);
      expect(commands.filter((cmd) => cmd === "get_top_albums")).toHaveLength(1);
      expect(commands).not.toContain("get_recently_added");
      expect(commands).not.toContain("get_featured_albums");
    } finally {
      vi.useRealTimers();
    }
    expect(await screen.findByText("Now Playing")).toBeInTheDocument();
  });

  it("debounces rapid library-changed events into a single refresh", async () => {
    vi.useFakeTimers();
    try {
      render(HomeView);

      await vi.waitFor(() => {
        expect(listenCallbacks["library-changed"]).toBeDefined();
      });
      vi.mocked(invoke).mockClear();

      // Simulate a burst of per-file library-changed events during a scan.
      for (let i = 0; i < 20; i++) {
        listenCallbacks["library-changed"]({ payload: undefined });
      }
      expect(invoke).not.toHaveBeenCalled();

      await vi.advanceTimersByTimeAsync(500);

      const topAlbumsCalls = vi
        .mocked(invoke)
        .mock.calls.filter(([cmd]) => cmd === "get_top_albums");
      expect(topAlbumsCalls).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("matches detail view header top whitespace using pt-6", () => {
    const { container } = render(HomeView);
    const greetingHeading = container.querySelector("h1");
    expect(greetingHeading).toBeInTheDocument();
    expect(greetingHeading?.parentElement).toHaveClass("pt-6");
    expect(greetingHeading?.parentElement).not.toHaveClass("pt-8");
  });

  it("renders Mixes cards (On repeat, Rewind, Daily Mixes) when returned and hides section when empty", async () => {
    render(HomeView);
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith("get_mixes");
    });
    expect(screen.queryByText("Mixes")).not.toBeInTheDocument();

    mockMixes = [
      {
        key: "on_repeat",
        kind: { type: "on_repeat" },
        seedArtists: [],
        songCount: 15,
        coverSongs: [],
        updated: 1_700_000_000,
      },
      {
        key: "rewind",
        kind: { type: "rewind" },
        seedArtists: [],
        songCount: 20,
        coverSongs: [],
        updated: 1_700_000_000,
      },
      {
        key: "daily:1",
        kind: { type: "daily", number: 1 },
        seedArtists: ["Artist One", "Artist Two"],
        songCount: 25,
        coverSongs: [],
        updated: 1_700_000_000,
      },
    ];
    render(HomeView);
    await waitFor(() => {
      expect(screen.getByText("Mixes")).toBeInTheDocument();
      expect(screen.getByText("On Repeat")).toBeInTheDocument();
      expect(screen.getByText("Rewind")).toBeInTheDocument();
      expect(screen.getByText("Daily Mix 1")).toBeInTheDocument();
      // Mixes defaults to compact single-label mode, so subtitle is hidden.
      expect(screen.queryByText("Artist One, Artist Two")).not.toBeInTheDocument();
    });

    await fireEvent.click(screen.getByTitle("Card view"));
    await waitFor(() => {
      expect(screen.getByText("Artist One, Artist Two")).toBeInTheDocument();
    });

    await fireEvent.contextMenu(screen.getByText("On Repeat"));
    await waitFor(() => {
      expect(screen.getByText("Play")).toBeInTheDocument();
      expect(screen.queryByText("Shuffle")).not.toBeInTheDocument();
      expect(screen.getByText("Save as playlist…")).toBeInTheDocument();
    });

    // Compact/full view toggle on Mixes section
    const rowsBtn = screen.getByTitle("Row view");
    await fireEvent.click(rowsBtn);
    await waitFor(() => {
      expect(screen.getByTestId("card-section-grid")).toHaveClass("gap-2");
    });
  });

  it("formats Top albums this week with originalyear (year) when both are set and differ", async () => {
    mockTopAlbums = [
      makeTopAlbum({}, { album: "Monster", artist: "R.E.M.", year: 2000, originalyear: 1994 }),
    ];

    render(HomeView);

    await waitFor(() => {
      expect(screen.getByText("Monster")).toBeInTheDocument();
      expect(screen.getByText("1994 (2000)")).toBeInTheDocument();
    });
  });

  it("opens a Mix when clicking its card button (#2669)", async () => {
    navigationStore.selectedMixKey = null;
    mockMixes = [
      {
        key: "on_repeat",
        kind: { type: "on_repeat" },
        seedArtists: [],
        songCount: 15,
        coverSongs: [
          {
            id: 1,
            title: "A",
            art_embedded: false,
            art_automatic: "a.jpg",
            art_manual: null,
          } as Song,
          {
            id: 2,
            title: "B",
            art_embedded: false,
            art_automatic: "b.jpg",
            art_manual: null,
          } as Song,
        ],
        updated: 1_700_000_000,
      },
    ];

    render(HomeView);
    const mixButton = await screen.findByRole("button", { name: /^On Repeat/ });
    await fireEvent.click(mixButton);

    expect(navigationStore.selectedMixKey).toBe("on_repeat");
  });

  it("promotes the Home scroll container to its own compositor layer (#2955)", () => {
    const { container } = render(HomeView);
    const scroller = container.querySelector(".overflow-y-auto");
    expect(scroller).not.toBeNull();
    expect(scroller).toHaveClass("scroll-layer");
  });
});
