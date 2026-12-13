import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent, screen } from "@testing-library/svelte";
import PinnedRow from "./PinnedRow.svelte";
import { pinnedStore } from "../stores/pinned.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { prefs } from "../stores/prefs.svelte";
import type { PinnedItem, Song, AlbumItem, ArtistItem, Playlist, AutoPlaylistItem } from "../types";

describe("PinnedRow.svelte", () => {
  const mockSong: Song = {
    id: 101,
    source: "local_file",
    filetype: "FLAC",
    title: "Paranoid Android",
    artist: "Radiohead",
    album: "OK Computer",
    art_embedded: false,
    art_unset: false,
    compilation: false,
    beginning_nanosec: 0,
    end_nanosec: 0,
    rating: 5,
    playcount: 42,
    skipcount: 1,
    length_nanosec: 387_000_000_000,
    added: 1_700_000_000,
    year: 1997,
    unavailable: false,
    loved: 0,
    is_instrumental: false,
    not_included: false,
    isLive: false,

    bpm_detected: false,

    key_detected: false,
  };

  const mockAlbum: AlbumItem = {
    album: "OK Computer",
    artist: "Radiohead",
    year: 1997,
    track_count: 12,
    disc_count: 1,
    art_embedded: false,
    art_automatic: null,
    art_manual: null,
    genre: "Alternative",
    rating: 5,
    total_duration_nanosec: 0,
  };

  const mockArtist: ArtistItem = {
    name: "Portishead",
    album_count: 3,
    song_count: 30,
    genre: "Trip Hop",
  };

  const mockPlaylist: Playlist = {
    id: 42,
    name: "My Best Songs",
    dynamic_enabled: false,
    is_queue: false,
    kind: "custom",
    created: 0,
    updated: 0,
    track_count: 15,
  };

  const mockAutoPlaylist: AutoPlaylistItem = {
    kind: "favourites",
    trackCount: 20,
  };

  const allItems: PinnedItem[] = [
    { type: "album", album: mockAlbum },
    { type: "song", song: mockSong },
    { type: "artist", artist: mockArtist },
    { type: "playlist", playlist: mockPlaylist },
    { type: "auto_playlist", autoPlaylist: mockAutoPlaylist },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    pinnedStore.items = [...allItems];
    prefs.pinnedViewMode = "cards";
  });

  it("renders every pinned item type as a row when the pinned view mode is rows", () => {
    prefs.pinnedViewMode = "rows";
    const { getByText, getAllByText, container } = render(PinnedRow);

    expect(getByText("OK Computer")).toBeInTheDocument();
    expect(getByText("Paranoid Android")).toBeInTheDocument();
    expect(getByText("Portishead")).toBeInTheDocument();
    expect(getAllByText("My Best Songs")[0]).toBeInTheDocument();
    expect(getAllByText("Favourite Songs")[0]).toBeInTheDocument();
    expect(container.querySelectorAll("[data-pinned-index]")).toHaveLength(5);
    expect(container.querySelector('[data-testid="card-section-grid"]')!.className).toContain(
      "minmax(280px,1fr)",
    );
  });

  it("saves the layout chosen with the header toggle", async () => {
    const setMode = vi.spyOn(prefs, "setPinnedViewMode").mockImplementation(() => {});
    const { getByRole } = render(PinnedRow);

    await fireEvent.click(getByRole("button", { name: "Row view" }));

    expect(setMode).toHaveBeenCalledWith("rows");
  });

  it("renders pinned cards when items exist", () => {
    const { getByText, getAllByText } = render(PinnedRow);

    expect(getByText("OK Computer")).toBeInTheDocument();
    expect(getByText("Paranoid Android")).toBeInTheDocument();
    expect(getByText("Portishead")).toBeInTheDocument();
    expect(getAllByText("My Best Songs")[0]).toBeInTheDocument();
    expect(getAllByText("Favourite Songs")[0]).toBeInTheDocument();
  });

  describe("drag ghost", () => {
    // jsdom has no elementFromPoint; each test points it at the card under the cursor.
    const originalElementFromPoint = document.elementFromPoint;
    afterEach(() => {
      document.elementFromPoint = originalElementFromPoint;
    });

    function pinned(container: HTMLElement, index: number): HTMLElement {
      return container.querySelector<HTMLElement>(`[data-pinned-index="${index}"]`)!;
    }

    it("does not appear for a click that never moves", async () => {
      const { container } = render(PinnedRow);
      await fireEvent.pointerDown(pinned(container, 2), {
        button: 0,
        pointerId: 1,
        clientX: 10,
        clientY: 10,
      });
      expect(screen.queryByTestId("pinned-drag-ghost")).toBeNull();
      await fireEvent.pointerUp(window);
      expect(screen.queryByTestId("pinned-drag-ghost")).toBeNull();
    });

    it("follows the drag with the item's name and lights up only over another pin", async () => {
      const reorder = vi.spyOn(pinnedStore, "reorder").mockImplementation(async () => {});
      const { container } = render(PinnedRow);
      await fireEvent.pointerDown(pinned(container, 2), {
        button: 0,
        pointerId: 1,
        clientX: 10,
        clientY: 10,
      });

      // Still over its own slot: dropping here changes nothing.
      document.elementFromPoint = () => pinned(container, 2);
      await fireEvent.pointerMove(window, { clientX: 40, clientY: 40 });
      const ghost = screen.getByTestId("pinned-drag-ghost");
      expect(ghost).toHaveTextContent("Portishead");
      expect(ghost).not.toHaveAttribute("data-over-target");

      document.elementFromPoint = () => pinned(container, 0);
      await fireEvent.pointerMove(window, { clientX: 80, clientY: 40 });
      expect(ghost).toHaveAttribute("data-over-target");

      document.elementFromPoint = () => null;
      await fireEvent.pointerMove(window, { clientX: 900, clientY: 900 });
      await fireEvent.pointerUp(window);
      expect(screen.queryByTestId("pinned-drag-ghost")).toBeNull();
      expect(reorder).not.toHaveBeenCalled();
    });

    it("arms a drag when pointerDown originates on CardShell's primary button (#2669)", async () => {
      const reorder = vi.spyOn(pinnedStore, "reorder").mockImplementation(async () => {});
      const { container } = render(PinnedRow);
      const primaryButton = pinned(container, 2).querySelector(
        "[data-card-primary]",
      ) as HTMLElement;
      expect(primaryButton).not.toBeNull();

      await fireEvent.pointerDown(primaryButton, {
        button: 0,
        pointerId: 1,
        clientX: 10,
        clientY: 10,
      });

      document.elementFromPoint = () => pinned(container, 0);
      await fireEvent.pointerMove(window, { clientX: 80, clientY: 40 });
      expect(screen.getByTestId("pinned-drag-ghost")).toHaveTextContent("Portishead");

      await fireEvent.pointerUp(window);
      expect(reorder).toHaveBeenCalledOnce();
    });
  });

  it("opens AlbumContextMenu on right-click on album card", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const { getByText } = render(PinnedRow);

    const albumEl = getByText("OK Computer");
    await fireEvent.contextMenu(albumEl);

    expect(await screen.findByText("Play album")).toBeInTheDocument();
    expect(await screen.findByText("Unpin from home")).toBeInTheDocument();
  });

  it("opens SongContextMenu on right-click on song card", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const { getByText } = render(PinnedRow);

    const songEl = getByText("Paranoid Android");
    await fireEvent.contextMenu(songEl);

    expect(await screen.findByText("Play song")).toBeInTheDocument();
    expect(await screen.findByText("Unpin from home")).toBeInTheDocument();
  });

  it("opens ArtistContextMenu on right-click on artist card", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const { getByText } = render(PinnedRow);

    const artistEl = getByText("Portishead");
    await fireEvent.contextMenu(artistEl);

    expect(await screen.findByText("Play artist")).toBeInTheDocument();
    expect(await screen.findByText("Unpin from home")).toBeInTheDocument();
  });

  it("opens PlaylistCardContextMenu on right-click on playlist card", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const { getByRole } = render(PinnedRow);

    const playlistEl = getByRole("button", { name: /^My Best Songs/ });
    await fireEvent.contextMenu(playlistEl);

    expect(await screen.findByText("Play playlist")).toBeInTheDocument();
    expect(await screen.findByText("Unpin from home")).toBeInTheDocument();
  });

  it("opens AutoPlaylistContextMenu on right-click on auto-playlist card", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const { getByRole } = render(PinnedRow);

    const autoPlEl = getByRole("button", { name: /^Favourite Songs/ });
    await fireEvent.contextMenu(autoPlEl);

    expect(await screen.findByText("Play playlist")).toBeInTheDocument();
    expect(await screen.findByText("Unpin from home")).toBeInTheDocument();
  });

  it("unpins item from Home when clicking Unpin from Home in context menu", async () => {
    vi.spyOn(pinnedStore, "isPinned").mockReturnValue(true);
    const toggleSpy = vi.spyOn(pinnedStore, "toggle").mockResolvedValue();
    const { getByText } = render(PinnedRow);

    const albumEl = getByText("OK Computer");
    await fireEvent.contextMenu(albumEl);

    const unpinBtn = await screen.findByText("Unpin from home");
    await fireEvent.click(unpinBtn);

    expect(toggleSpy).toHaveBeenCalledWith("album", "OK Computer");
  });

  it("hides pinned playlists and auto-playlists that have no songs", () => {
    pinnedStore.items = [
      { type: "album", album: mockAlbum },
      { type: "playlist", playlist: { ...mockPlaylist, track_count: 0 } },
      { type: "auto_playlist", autoPlaylist: { kind: "favourites", trackCount: 0 } },
    ];
    const { getByText, queryByText } = render(PinnedRow);

    expect(getByText("OK Computer")).toBeInTheDocument();
    expect(queryByText("My Best Songs")).not.toBeInTheDocument();
    expect(queryByText("Favourite Songs")).not.toBeInTheDocument();
  });

  it("hides the whole row when every pin is an empty playlist", () => {
    pinnedStore.items = [
      { type: "auto_playlist", autoPlaylist: { kind: "daypart", trackCount: 0 } },
      { type: "auto_playlist", autoPlaylist: { kind: "favourites", trackCount: 0 } },
    ];
    const { queryByText } = render(PinnedRow);

    expect(queryByText("Pinned")).not.toBeInTheDocument();
  });

  it("navigates to and selects custom playlist when clicking a pinned playlist card", async () => {
    playlistsStore.playlists = [
      { id: 1, name: "Queue", is_queue: true, track_count: 0 } as Playlist,
      { id: 42, name: "My Best Songs", is_queue: false, track_count: 15 } as Playlist,
    ];
    playlistsStore.activePlaylistId = 1;
    navigationStore.activeTab = "home";

    const { getByRole } = render(PinnedRow);
    const playlistCard = getByRole("button", { name: /^My Best Songs/ });
    await fireEvent.click(playlistCard);

    expect(navigationStore.activeTab).toBe("playlists");
    expect(navigationStore.selectedPlaylistId).toBe(42);
    expect(playlistsStore.activePlaylistId).toBe(42);
  });

  it("navigates to a different custom playlist from Home when Queue was previously active", async () => {
    const playlistA: Playlist = {
      id: 42,
      name: "Playlist A",
      is_queue: false,
      kind: "custom",
      track_count: 10,
    } as Playlist;
    const playlistB: Playlist = {
      id: 84,
      name: "Playlist B",
      is_queue: false,
      kind: "custom",
      track_count: 5,
    } as Playlist;
    const queuePlaylist: Playlist = {
      id: 1,
      name: "Queue",
      is_queue: true,
      kind: "queue",
      track_count: 0,
    } as Playlist;

    playlistsStore.playlists = [queuePlaylist, playlistA, playlistB];
    pinnedStore.items = [
      { type: "playlist", playlist: playlistA },
      { type: "playlist", playlist: playlistB },
    ];

    // Simulate scenario: User played Playlist A, so Queue is active
    playlistsStore.activePlaylistId = 1;
    navigationStore.selectedPlaylistId = 1;
    navigationStore.activeTab = "home";

    const { getByRole } = render(PinnedRow);
    const playlistBCard = getByRole("button", { name: /^Playlist B/ });
    await fireEvent.click(playlistBCard);

    expect(navigationStore.activeTab).toBe("playlists");
    expect(navigationStore.selectedPlaylistId).toBe(84);
    expect(playlistsStore.activePlaylistId).toBe(84);
  });

  it("stretches every pinned card and row to equal height across the grid", () => {
    prefs.pinnedViewMode = "rows";
    const { container } = render(PinnedRow);

    const grid = container.querySelector('[data-testid="card-section-grid"]')!;
    expect(grid.className).toContain("auto-rows-fr");

    const wrappers = container.querySelectorAll("[data-pinned-index]");
    expect(wrappers.length).toBeGreaterThan(0);
    for (const wrapper of wrappers) {
      expect(wrapper.className).toContain("h-full");
      expect(wrapper.className).toContain("[&>*:first-child]:h-full");
    }
  });
});
