import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, screen } from "@testing-library/svelte";
import TopTenList from "./TopTenList.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { prefs } from "../stores/prefs.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { StatsTopItem } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn((cmd: string) => {
    if (cmd === "set_song_rating") return Promise.resolve(5);
    if (cmd === "set_album_rating") return Promise.resolve(4);
    if (cmd === "get_cover_art_uri") return Promise.resolve(null);
    if (cmd === "fetch_remote_cover") return Promise.resolve(null);
    return Promise.resolve(null);
  }),
}));

describe("TopTenList.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders a 2-digit rank numeral and item labels", () => {
    const items: StatsTopItem[] = [
      {
        key: "1",
        label: "Song One",
        secondary: "Artist One",
        play_count: 10,
        minutes: 32,
        excluded: false,
        album: "Album One",
        song_id: 101,
        art_embedded: false,
        year: 2021,
        rating: 5,
      },
    ];

    const { getByText } = render(TopTenList, {
      props: {
        title: "Top songs",
        items,
        kind: "song",
      },
    });

    expect(getByText("Top songs")).toBeInTheDocument();
    expect(getByText("01")).toBeInTheDocument();
    expect(getByText("Song One")).toBeInTheDocument();
    expect(getByText("Artist One")).toBeInTheDocument();
    expect(getByText("2021")).toBeInTheDocument();
    expect(getByText("32 min")).toBeInTheDocument();
  });

  it("uses secondaryFallback when secondary is null or empty", () => {
    const items: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Compilation Album",
        secondary: null,
        play_count: 5,
        minutes: 20,
        excluded: false,
        album: null,
        sample_song_id: 202,
      },
    ];

    const { getByText } = render(TopTenList, {
      props: {
        title: "Top albums",
        items,
        kind: "album",
        secondaryFallback: "Various Artists",
      },
    });

    expect(getByText("Compilation Album")).toBeInTheDocument();
    expect(getByText("Various Artists")).toBeInTheDocument();
  });

  it("navigates to album when an album item is clicked", async () => {
    navigationStore.selectedAlbumName = null;
    const items: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Greatest Hits",
        secondary: "Queen",
        play_count: 15,
        minutes: 60,
        excluded: false,
        album: null,
        sample_song_id: 1,
      },
    ];

    const { getByRole } = render(TopTenList, {
      props: {
        items,
        kind: "album",
      },
    });

    await fireEvent.click(getByRole("button", { name: /^Greatest Hits/ }));
    expect(navigationStore.selectedAlbumName).toBe("Greatest Hits");
  });

  it("navigates to artist when an artist item is clicked", async () => {
    navigationStore.selectedArtistName = null;
    const items: StatsTopItem[] = [
      {
        key: "Queen",
        label: "Queen",
        secondary: null,
        play_count: 50,
        minutes: 200,
        excluded: false,
        album: null,
      },
    ];

    const { getByRole } = render(TopTenList, {
      props: {
        items,
        kind: "artist",
      },
    });

    await fireEvent.click(getByRole("button", { name: "Queen" }));
    expect(navigationStore.selectedArtistName).toBe("Queen");
  });

  it("hides the duration column when showDuration is false", () => {
    const items: StatsTopItem[] = [
      {
        key: "1",
        label: "Song One",
        secondary: "Artist One",
        play_count: 10,
        minutes: 32,
        excluded: false,
        album: "Album One",
        song_id: 101,
        art_embedded: false,
        year: 2021,
        rating: 5,
      },
    ];

    const { queryByText } = render(TopTenList, {
      props: {
        items,
        kind: "song",
        showDuration: false,
      },
    });

    expect(queryByText("32 min")).not.toBeInTheDocument();
  });

  it("calls onHeaderClick when the title is clicked", async () => {
    const onHeaderClick = vi.fn();

    const { getByText } = render(TopTenList, {
      props: {
        title: "Top albums",
        items: [],
        kind: "album",
        onHeaderClick,
      },
    });

    await fireEvent.click(getByText("Top albums"));
    expect(onHeaderClick).toHaveBeenCalledOnce();
  });

  it("says how a chart album moved in words, and nothing for items without movement data", () => {
    const items: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Rising Album",
        secondary: "Some Artist",
        play_count: 0,
        minutes: 0,
        excluded: false,
        album: null,
        sample_song_id: 1,
        movement: "rising",
        previous_rank: 3,
        peak_rank: 1,
        weeks_on_chart: 2,
      },
      {
        key: "album_2",
        label: "Ordinary Album",
        secondary: "Another Artist",
        play_count: 5,
        minutes: 10,
        excluded: false,
        album: null,
        sample_song_id: 2,
      },
    ];

    const { getByText, queryByText } = render(TopTenList, {
      props: {
        items,
        kind: "album",
      },
    });

    // Rank 1 now, rank 3 last week: up two places. The weeks on chart live in the tooltip only.
    const movement = getByText("Up 2");
    expect(movement).toHaveAttribute("title", "2 weeks");
    expect(queryByText(/^(Rising|Steady|Falling)$|Peak/)).not.toBeInTheDocument();
  });

  it("labels an album back on the chart after missing last week as a re-entry", () => {
    const items: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Returning Album",
        secondary: "Some Artist",
        play_count: 0,
        minutes: 0,
        excluded: false,
        album: null,
        sample_song_id: 1,
        movement: "reentry",
        previous_rank: null,
        peak_rank: 2,
        weeks_on_chart: 2,
      },
    ];

    const { getByText, queryByText } = render(TopTenList, { props: { items, kind: "album" } });

    expect(getByText("Re-entry")).toHaveAttribute("title", "2 weeks");
    expect(queryByText(/Peak/)).not.toBeInTheDocument();
  });

  it("renders custom emptyText when items array is empty", () => {
    const { getByText } = render(TopTenList, {
      props: {
        items: [],
        kind: "album",
        emptyText: "Custom empty message",
      },
    });

    expect(getByText("Custom empty message")).toBeInTheDocument();
  });

  it("rates a song item and updates the rating in the UI (heart toggle)", async () => {
    prefs.ratingStyle = "heart";
    vi.mocked(invoke).mockImplementation((cmd, args: any) => {
      if (cmd === "set_song_loved") return Promise.resolve(args.loved);
      if (cmd === "set_song_rating") return Promise.resolve(args.rating);
      return Promise.resolve(null);
    });

    const items: StatsTopItem[] = [
      {
        key: "song_1",
        label: "Los Ojos Del Cóndor",
        secondary: "Hermanos Gutiérrez",
        play_count: 10,
        minutes: 40,
        excluded: false,
        album: null,
        song_id: 1,
        rating: -1,
      },
    ];

    const { getByTitle, queryByTestId, getByTestId } = render(TopTenList, {
      props: { items, kind: "song" },
    });

    expect(queryByTestId("favourite-corner-flag")).toBeNull();

    // Click to favorite
    const favButton = getByTitle("Add to favourites");
    await fireEvent.click(favButton);

    expect(invoke).toHaveBeenCalledWith("set_song_loved", {
      songId: 1,
      loved: 1,
    });
    expect(items[0].loved).toBe(1);
    expect(getByTestId("favourite-corner-flag")).toBeInTheDocument();

    // Click again to unfavorite / unset
    const unfavButton = getByTitle("Remove from favourites");
    await fireEvent.click(unfavButton);

    expect(invoke).toHaveBeenCalledWith("set_song_loved", {
      songId: 1,
      loved: 0,
    });
    expect(items[0].loved).toBe(0);
    expect(queryByTestId("favourite-corner-flag")).toBeNull();
  });

  it("always renders stars for album items even in heart mode", () => {
    prefs.ratingStyle = "heart";
    const items: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Los Ojos Del Cóndor",
        secondary: "Hermanos Gutiérrez",
        play_count: 10,
        minutes: 40,
        excluded: false,
        album: null,
        sample_song_id: 1,
        rating: 4,
      },
    ];

    const { queryByTitle, getByLabelText } = render(TopTenList, {
      props: { items, kind: "album" },
    });

    expect(queryByTitle("Add to favourites")).toBeNull();
    expect(getByLabelText("Rate 4 of 5")).toBeInTheDocument();
  });

  it("rates an album item in star mode", async () => {
    prefs.ratingStyle = "stars";
    vi.mocked(invoke).mockImplementation((cmd, args: any) => {
      if (cmd === "set_album_rating") return Promise.resolve(args.rating);
      return Promise.resolve(null);
    });

    const items: StatsTopItem[] = [
      {
        key: "album_1",
        label: "The ArchAndroid",
        secondary: "Janelle Monáe",
        play_count: 8,
        minutes: 35,
        excluded: false,
        album: null,
        sample_song_id: 2,
        rating: -1,
      },
    ];

    const { getByLabelText } = render(TopTenList, {
      props: { items, kind: "album" },
    });

    await fireEvent.click(getByLabelText("Rate 4 of 5"));

    expect(invoke).toHaveBeenCalledWith("set_album_rating", {
      album: "The ArchAndroid",
      rating: 4,
    });
    expect(items[0].rating).toBe(4);
  });

  it("does not render accent bars by default when showAccentBars is false", () => {
    const items: StatsTopItem[] = [
      {
        key: "1",
        label: "Song One",
        secondary: "Artist One",
        play_count: 10,
        minutes: 60,
        excluded: false,
        album: "Album One",
        song_id: 101,
      },
    ];

    const { queryByTestId } = render(TopTenList, {
      props: { items, kind: "song" },
    });

    expect(queryByTestId("stats-accent-bar")).toBeNull();
  });

  it("renders proportional accent bars scaled relative to #1 item when showAccentBars is true", () => {
    const items: StatsTopItem[] = [
      {
        key: "1",
        label: "Song One",
        secondary: "Artist One",
        play_count: 10,
        minutes: 100,
        excluded: false,
        album: "Album One",
        song_id: 101,
      },
      {
        key: "2",
        label: "Song Two",
        secondary: "Artist Two",
        play_count: 5,
        minutes: 50,
        excluded: false,
        album: "Album Two",
        song_id: 102,
      },
      {
        key: "3",
        label: "Song Three",
        secondary: "Artist Three",
        play_count: 1,
        minutes: 0,
        excluded: false,
        album: "Album Three",
        song_id: 103,
      },
    ];

    const { getAllByTestId, queryAllByTestId } = render(TopTenList, {
      props: { items, kind: "song", showAccentBars: true },
    });

    const bars = getAllByTestId("stats-accent-bar");
    // #1 (100 min) -> 100%, #2 (50 min) -> 50%, #3 (0 min) -> no bar rendered
    expect(bars).toHaveLength(2);
    expect(bars[0]).toHaveStyle({ width: "100%" });
    expect(bars[1]).toHaveStyle({ width: "50%" });
  });

  it("falls back to play_count for proportional scaling when minutes are zero", () => {
    const items: StatsTopItem[] = [
      {
        key: "1",
        label: "Song One",
        secondary: "Artist One",
        play_count: 20,
        minutes: 0,
        excluded: false,
        album: "Album One",
        song_id: 101,
      },
      {
        key: "2",
        label: "Song Two",
        secondary: "Artist Two",
        play_count: 5,
        minutes: 0,
        excluded: false,
        album: "Album Two",
        song_id: 102,
      },
    ];

    const { getAllByTestId } = render(TopTenList, {
      props: { items, kind: "song", showAccentBars: true },
    });

    const bars = getAllByTestId("stats-accent-bar");
    expect(bars).toHaveLength(2);
    expect(bars[0]).toHaveStyle({ width: "100%" });
    expect(bars[1]).toHaveStyle({ width: "25%" });
  });

  it("renders proportional accent bars for genre kind when showAccentBars is true", () => {
    const genreItems: StatsTopItem[] = [
      {
        key: "Rock",
        label: "Rock",
        secondary: "30 tracks",
        play_count: 10,
        minutes: 80,
        excluded: false,
        album: null,
      },
    ];

    const { getByTestId } = render(TopTenList, {
      props: { items: genreItems, kind: "genre", showAccentBars: true },
    });
    expect(getByTestId("stats-accent-bar")).toHaveStyle({ width: "100%" });
  });

  it("renders proportional accent bars for album kind when showAccentBars is true", () => {
    const albumItems: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Album One",
        secondary: "Artist One",
        play_count: 10,
        minutes: 120,
        excluded: false,
        album: null,
      },
    ];

    const { getByTestId } = render(TopTenList, {
      props: { items: albumItems, kind: "album", showAccentBars: true },
    });
    expect(getByTestId("stats-accent-bar")).toHaveStyle({ width: "100%" });
  });

  it("renders proportional accent bars for artist kind when showAccentBars is true", () => {
    const artistItems: StatsTopItem[] = [
      {
        key: "Queen",
        label: "Queen",
        secondary: "Rock",
        play_count: 10,
        minutes: 90,
        excluded: false,
        album: null,
      },
    ];

    const { getByTestId } = render(TopTenList, {
      props: { items: artistItems, kind: "artist", showAccentBars: true },
    });
    expect(getByTestId("stats-accent-bar")).toHaveStyle({ width: "100%" });
  });

  it("opens AlbumContextMenu on right-click on an album row", async () => {
    const albumItems: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Album One",
        secondary: "Artist One",
        play_count: 10,
        minutes: 120,
        excluded: false,
        album: null,
      },
    ];

    const { getByText } = render(TopTenList, {
      props: { items: albumItems, kind: "album" },
    });

    await fireEvent.contextMenu(getByText("Album One"));

    expect(await screen.findByText("Play album")).toBeInTheDocument();
    expect(await screen.findByText("Go to artist")).toBeInTheDocument();
  });

  it("omits Go to Artist in AlbumContextMenu when album row uses secondaryFallback", async () => {
    const albumItems: StatsTopItem[] = [
      {
        key: "album_1",
        label: "Compilation Album",
        secondary: null,
        play_count: 5,
        minutes: 20,
        excluded: false,
        album: null,
      },
    ];

    const { getByText } = render(TopTenList, {
      props: { items: albumItems, kind: "album", secondaryFallback: "Various Artists" },
    });

    await fireEvent.contextMenu(getByText("Compilation Album"));

    expect(await screen.findByText("Play album")).toBeInTheDocument();
    expect(screen.queryByText("Go to artist")).not.toBeInTheDocument();
  });

  it("formats album rows with originalyear (year) when both are set and differ", () => {
    const items: StatsTopItem[] = [
      {
        key: "monster",
        label: "Monster",
        secondary: "R.E.M.",
        play_count: 8,
        minutes: 40,
        excluded: false,
        album: null,
        year: 2000,
        originalyear: 1994,
      },
    ];

    const { getByText } = render(TopTenList, {
      props: { title: "Top albums", items, kind: "album" },
    });

    expect(getByText("1994 (2000)")).toBeInTheDocument();
  });
});
