import "@testing-library/jest-dom";
import { formatDate } from "../utils/formatters";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import CollectionView from "./CollectionView.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { prefs } from "../stores/prefs.svelte";
import { pinnedStore } from "../stores/pinned.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { Song, AlbumItem, ArtistItem } from "../types";

describe("CollectionView.svelte", () => {
  const mockSongs: Song[] = [
    {
      id: 1,
      source: "local_file",
      filetype: "MP3",
      path: "/music/song1.mp3",
      title: "Alpha Song",
      artist: "Band A",
      album: "Album 1",
      album_artist: "Band A",
      composer: undefined,
      genre: "Rock",
      track: 1,
      disc: 1,
      year: 2021,
      compilation: false,
      length_nanosec: 200_000_000_000,
      beginning_nanosec: 0,
      end_nanosec: 200_000_000_000,
      rating: 5,
      playcount: 10,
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
    },
    {
      id: 2,
      source: "local_file",
      filetype: "MP3",
      path: "/music/song2.mp3",
      title: "Beta Song",
      artist: "Band B",
      album: "Album 2",
      album_artist: "Band B",
      composer: undefined,
      genre: "Pop",
      track: 2,
      disc: 1,
      year: 2022,
      compilation: false,
      length_nanosec: 180_000_000_000,
      beginning_nanosec: 0,
      end_nanosec: 180_000_000_000,
      rating: 3,
      playcount: 2,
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
    },
  ];

  const mockAlbums: AlbumItem[] = [
    {
      album: "Album 1",
      artist: "Band A",
      year: 2021,
      track_count: 1,
      disc_count: 1,
      art_embedded: false,
      art_automatic: null,
      art_manual: null,
      rating: -1,
      total_duration_nanosec: 0,
    },
  ];

  const mockArtists: ArtistItem[] = [
    {
      name: "Band A",
      album_count: 1,
      song_count: 1,
      genre: "Rock",
    },
    {
      name: "Band B",
      album_count: 1,
      song_count: 1,
      genre: "Pop",
    },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.songs = mockSongs;
    collectionStore.albums = mockAlbums;
    collectionStore.artists = mockArtists;
    collectionStore.stats = {
      total_songs: 2,
      total_albums: 1,
      total_artists: 2,
      total_duration_nanosec: 380_000_000_000,
      total_filesize_bytes: 10_000_000,
      album_art_bytes: 0,
      artist_art_bytes: 0,
      thumbnail_bytes: 0,
    };
    navigationStore.activeSubTab = "songs";
    navigationStore.selectedAlbumName = null;
    navigationStore.selectedArtistName = null;
    collectionStore.searchQuery = "";
    prefs.albumsViewMode = "cards";
    prefs.artistsViewMode = "cards";
  });

  it("does not render top category filter pills in CollectionView", () => {
    const { queryByRole } = render(CollectionView);
    expect(queryByRole("button", { name: /artists \(/i })).toBeNull();
    expect(queryByRole("button", { name: /albums \(/i })).toBeNull();
    expect(queryByRole("button", { name: /songs \(/i })).toBeNull();
  });

  it("renders songs in Songs view sub-tab", () => {
    navigationStore.activeSubTab = "songs";
    const { getByText } = render(CollectionView);

    expect(getByText("Alpha Song")).toBeInTheDocument();
    expect(getByText("Beta Song")).toBeInTheDocument();
  });

  it("renders albums in Albums view sub-tab", () => {
    navigationStore.activeSubTab = "albums";
    const { getByText } = render(CollectionView);

    expect(getByText("Album 1")).toBeInTheDocument();
  });

  it("renders artists without genre chips in Artists view sub-tab", () => {
    navigationStore.activeSubTab = "artists";
    const { getByText, queryByText } = render(CollectionView);

    expect(getByText("Band A")).toBeInTheDocument();
    expect(getByText("Band B")).toBeInTheDocument();
    expect(queryByText("Rock")).toBeNull();
    expect(queryByText("Pop")).toBeNull();
  });

  // Every mounted artist card looks up its portrait and loads covers, so a
  // large library must not mount them all at once (#1968).
  it.each(["cards", "rows"] as const)(
    "mounts only a viewport's worth of a large artist list (%s)",
    (mode) => {
      const many: ArtistItem[] = Array.from({ length: 2000 }, (_, i) => ({
        name: `Artist ${String(i).padStart(4, "0")}`,
        album_count: 1,
        song_count: 1,
      }));
      collectionStore.artists = many;
      navigationStore.activeSubTab = "artists";
      prefs.artistsViewMode = mode;
      const { getByText, queryAllByText } = render(CollectionView);

      expect(getByText("Artist 0000")).toBeInTheDocument();
      const mounted = queryAllByText(/^Artist \d{4}$/).length;
      expect(mounted).toBeGreaterThan(0);
      expect(mounted).toBeLessThan(100);
    },
  );

  it("renders Sort: Genre options in Artists sub-tab", () => {
    navigationStore.activeSubTab = "artists";
    const { getByText } = render(CollectionView);

    expect(getByText("▲ Genre")).toBeInTheDocument();
    expect(getByText("▼ Genre")).toBeInTheDocument();
  });

  it("displays empty state when no songs match search query", () => {
    navigationStore.activeSubTab = "songs";
    collectionStore.songs = [];
    collectionStore.searchQuery = "NonexistentTrack";

    const { getByText } = render(CollectionView);
    expect(getByText(/all results filtered out|no songs found/i)).toBeInTheDocument();
  });

  it("opens context menu on right-click of a song row", async () => {
    navigationStore.activeSubTab = "songs";
    const { getByText, getAllByText } = render(CollectionView);

    const songRow = getByText("Alpha Song").closest("div[ondblclick], div.grid")!;
    await fireEvent.contextMenu(songRow);

    expect(getByText("Play song")).toBeInTheDocument();
    expect(getAllByText("Add to playlist")[0]).toBeInTheDocument();
  });

  it.each(["cards", "rows"] as const)(
    "opens the artist context menu on right-click of an artist in %s view, and pins/unpins it",
    async (mode) => {
      // Stateful pin backend, so the menu's pin label reflects what the
      // Pin click actually persisted rather than a pre-seeded fixture.
      const pinned = new Set<string>();
      vi.mocked(invoke).mockImplementation(async (cmd: string, args?: any) => {
        switch (cmd) {
          case "pin_item":
            pinned.add(args.refKey);
            return null;
          case "unpin_item":
            pinned.delete(args.refKey);
            return null;
          case "get_pinned_items":
            return [...pinned].map((name) => ({ type: "artist", artist: { name } }));
          default:
            return [];
        }
      });
      await pinnedStore.refresh();

      navigationStore.activeSubTab = "artists";
      prefs.artistsViewMode = mode;
      const { getByText, queryByText, findByText } = render(CollectionView);

      // The shell listens for the context menu on the whole card, so the name is a fair target.
      const card = getByText("Band A");
      await fireEvent.contextMenu(card);

      expect(getByText("Play artist")).toBeInTheDocument();
      expect(getByText("Add to queue")).toBeInTheDocument();
      await fireEvent.click(getByText("Pin to home"));
      expect(queryByText("Play artist")).toBeNull();

      await vi.waitFor(() => expect(pinnedStore.isPinned("artist", "Band A")).toBe(true));
      await fireEvent.contextMenu(card);
      await fireEvent.click(await findByText("Unpin from home"));

      await vi.waitFor(() => expect(pinnedStore.isPinned("artist", "Band A")).toBe(false));
      expect(navigationStore.selectedArtistName).toBeNull();
    },
  );

  it("defaults to Cards view in Albums sub-tab", () => {
    navigationStore.activeSubTab = "albums";
    const { getByText } = render(CollectionView);

    // AlbumCard renders the title as a clickable LinkButton; the row view doesn't.
    expect(getByText("Album 1").closest("button")).not.toBeNull();
  });

  it("switches Albums sub-tab to the compact Rows view when the Rows toggle is clicked", async () => {
    navigationStore.activeSubTab = "albums";
    const { getByText, getByTitle } = render(CollectionView);

    await fireEvent.click(getByTitle("Row view"));

    expect(prefs.albumsViewMode).toBe("rows");
    expect(getByText("Album 1").closest("button")).toBeNull();
  });

  it("switches Artists sub-tab to the compact Rows view independently of Albums", async () => {
    navigationStore.activeSubTab = "artists";
    const { getByTitle } = render(CollectionView);

    await fireEvent.click(getByTitle("Row view"));

    expect(prefs.artistsViewMode).toBe("rows");
    expect(prefs.albumsViewMode).toBe("cards");
  });

  it("renders Sort: Date Added options in Albums sub-tab", () => {
    navigationStore.activeSubTab = "albums";
    const { getByText } = render(CollectionView);

    expect(getByText("▲ Date added")).toBeInTheDocument();
    expect(getByText("▼ Date added")).toBeInTheDocument();
  });

  it("renders each artist in a multi-value credit as its own clickable name when album_artist is empty", async () => {
    navigationStore.activeSubTab = "songs";
    collectionStore.songs = [
      {
        ...mockSongs[0],
        artist: "Evergrey; Mikael Stanne",
        album_artist: "",
      },
    ];

    const { getByText } = render(CollectionView);

    expect(getByText("Evergrey")).toBeInTheDocument();
    const stanneButton = getByText("Mikael Stanne").closest("button")!;
    expect(stanneButton).not.toBeNull();

    // When album_artist is unset, clicking the second name navigates using
    // just that name, not the full "Evergrey; Mikael Stanne" credit.
    await fireEvent.click(stanneButton);
    expect(navigationStore.selectedArtistName).toBe("Mikael Stanne");
  });

  it("links multi-value track artist credit to album_artist when album_artist is set", async () => {
    navigationStore.activeSubTab = "songs";
    collectionStore.songs = [
      {
        ...mockSongs[0],
        artist: "Evergrey; Mikael Stanne",
        album_artist: "Evergrey",
      },
    ];

    const { getByRole } = render(CollectionView);

    const creditButton = getByRole("button", { name: "Evergrey, Mikael Stanne" });
    await fireEvent.click(creditButton);
    expect(navigationStore.selectedArtistName).toBe("Evergrey");
  });

  it("does not use font-mono for the date added column in songs view", () => {
    navigationStore.activeSubTab = "songs";
    collectionStore.visibleColumns.added = true;
    mockSongs[0].added = 1700000000;
    // formatDateAdded falls back to the absolute date for anything
    // more than 6 days old, which renders in whatever locale the test
    // environment defaults to (not necessarily en-US) — compute the
    // expected string the same way rather than hardcoding one locale's format.
    const expectedDate = formatDate(1700000000);
    const { getByText } = render(CollectionView);

    const addedCell = getByText(expectedDate).closest("div");
    expect(addedCell).not.toBeNull();
    expect(addedCell).not.toHaveClass("font-mono");
  });

  it("renders the alphabet scrubber in Artists view when >= 15 artists are sorted by name (#1973)", () => {
    navigationStore.activeSubTab = "artists";
    const manyArtists: ArtistItem[] = Array.from({ length: 20 }, (_, i) => ({
      name: `${String.fromCharCode(65 + (i % 26))} Artist ${i}`,
      album_count: 1,
      song_count: 1,
      genre: "Rock",
    }));
    collectionStore.artists = manyArtists;

    const { getByTestId } = render(CollectionView);
    expect(getByTestId("alphabet-scrubber")).toBeInTheDocument();
  });

  it("hides the alphabet scrubber in Artists view when sorted by non-alphabetical popularity (#1973)", async () => {
    navigationStore.activeSubTab = "artists";
    const manyArtists: ArtistItem[] = Array.from({ length: 20 }, (_, i) => ({
      name: `${String.fromCharCode(65 + (i % 26))} Artist ${i}`,
      album_count: 1,
      song_count: 1,
      genre: "Rock",
      total_playcount: i * 5,
    }));
    collectionStore.artists = manyArtists;

    const { queryByTestId, container } = render(CollectionView);
    // Find sort select and change to popularity
    const select = container.querySelector("select");
    if (select) {
      await fireEvent.change(select, { target: { value: "total_playcount-true" } });
    }
    expect(queryByTestId("alphabet-scrubber")).toBeNull();
  });
  describe("Artists A-Z scrubber bounds (#2105)", () => {
    async function renderArtistsWithScrubber() {
      // The artist sort persists in app_state; an earlier test leaves it on popularity.
      const { appSettingsStore } = await import("../stores/appSettings.svelte");
      appSettingsStore.set("sort_artist_field", "name");
      navigationStore.activeSubTab = "artists";
      collectionStore.artists = Array.from({ length: 20 }, (_, i) => ({
        name: `${String.fromCharCode(65 + (i % 26))} Artist ${i}`,
        album_count: 1,
        song_count: 1,
        genre: "Rock",
      }));
      return render(CollectionView);
    }

    it("stops where the playbar begins via the shared dock inset", async () => {
      const { getByTestId } = await renderArtistsWithScrubber();
      // The inset itself (112px with a song, 1.5rem without) comes from the layout.
      expect(getByTestId("alphabet-scrubber-bounds")).toHaveClass("bottom-dock");
    });
  });
});
