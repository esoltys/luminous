import { describe, it, expect } from "vitest";
import { render, fireEvent, screen } from "@testing-library/svelte";
import HomeRowList from "./HomeRowList.svelte";
import { prefs } from "../stores/prefs.svelte";
import type { HomeItem, Song, AlbumItem, Playlist } from "../types";

function makeSong(overrides: Partial<Song> = {}): Song {
  return {
    id: 1,
    source: "local_file",
    filetype: "MP3",
    title: "Wildflowers",
    artist: "Tom Petty",
    album: "Wildflowers",
    art_embedded: false,
    art_unset: false,
    compilation: false,
    beginning_nanosec: 0,
    end_nanosec: 0,
    rating: -1,
    playcount: 12,
    skipcount: 0,
    length_nanosec: 195_000_000_000,
    added: 1_700_000_000,
    year: 1994,
    unavailable: false,
    loved: 0,
    is_instrumental: false,
    not_included: false,
    isLive: false,

    bpm_detected: false,

    key_detected: false,
    ...overrides,
  };
}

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

function makePlaylist(overrides: Partial<Playlist> = {}): Playlist {
  return {
    id: 1,
    name: "Road Trip",
    dynamic_enabled: false,
    is_queue: false,
    kind: "custom",
    created: 0,
    updated: 0,
    track_count: 5,
    ...overrides,
  };
}

describe("HomeRowList.svelte", () => {
  it("renders a rank numeral, title/year, and artist/rating for song rows in the rank variant", () => {
    const items: HomeItem[] = [{ type: "song", song: makeSong() }];
    const { getByText, queryByText, container } = render(HomeRowList, {
      props: { items, variant: "rank" },
    });

    expect(getByText("01")).toBeInTheDocument();
    expect(getByText("Wildflowers")).toBeInTheDocument();
    expect(getByText("1994")).toBeInTheDocument();
    expect(getByText("Tom Petty")).toBeInTheDocument();
    expect(container.querySelector("[aria-pressed]")).toBeInTheDocument();
    expect(queryByText("Song")).not.toBeInTheDocument();
  });

  it("omits the year when the song has none", () => {
    const items: HomeItem[] = [{ type: "song", song: makeSong({ year: undefined }) }];
    const { getByText, queryByText } = render(HomeRowList, { props: { items, variant: "rank" } });

    expect(getByText("Wildflowers")).toBeInTheDocument();
    expect(queryByText("1994")).not.toBeInTheDocument();
  });

  it("omits the rank numeral in the added variant", () => {
    const items: HomeItem[] = [{ type: "song", song: makeSong() }];
    const { queryByText } = render(HomeRowList, { props: { items, variant: "added" } });

    expect(queryByText("01")).not.toBeInTheDocument();
  });

  it("renders album rows with title/year on top and artist/rating on bottom, matching the Albums grid row layout", () => {
    const items: HomeItem[] = [{ type: "album", album: makeAlbum() }];
    const { getByText, container } = render(HomeRowList, { props: { items, variant: "rank" } });

    expect(getByText("Full Moon Fever")).toBeInTheDocument();
    expect(getByText("Tom Petty")).toBeInTheDocument();
    // Album rows always render star ratings (isAlbum=true), even in heart mode
    expect(container.querySelector('[role="group"][aria-label="Rating"]')).toBeInTheDocument();
  });

  it("keeps the unrated rating control inside a hover/focus `group` so it can be revealed", () => {
    const items: HomeItem[] = [{ type: "album", album: makeAlbum() }];
    const { container } = render(HomeRowList, { props: { items, variant: "rank" } });
    const control = container.querySelector('[role="group"][aria-label="Rating"]')!;
    expect(control).toHaveClass("opacity-0");
    expect(control.closest(".group")).not.toBeNull();
  });

  it("keeps unrated song rating controls hidden inside a hover/focus `group`", () => {
    const prevStyle = prefs.ratingStyle;
    prefs.ratingStyle = "stars";
    try {
      const items: HomeItem[] = [{ type: "song", song: makeSong({ rating: -1 }) }];
      const { container } = render(HomeRowList, { props: { items, variant: "rank" } });
      const control = container.querySelector('[role="group"][aria-label="Rating"]')!;
      expect(control).toHaveClass("opacity-0");
      expect(control.closest(".group")).not.toBeNull();
    } finally {
      prefs.ratingStyle = prevStyle;
    }
  });

  it("omits the year when the album has none", () => {
    const items: HomeItem[] = [{ type: "album", album: makeAlbum({ year: null }) }];
    const { getByText, queryByText } = render(HomeRowList, { props: { items, variant: "rank" } });

    expect(getByText("Full Moon Fever")).toBeInTheDocument();
    expect(queryByText("1989")).not.toBeInTheDocument();
  });

  it("renders playlist rows with a 'Playlist' label, category, and track count", () => {
    const items: HomeItem[] = [{ type: "playlist", playlist: makePlaylist() }];
    const { getByText } = render(HomeRowList, { props: { items, variant: "rank" } });

    expect(getByText("Road Trip")).toBeInTheDocument();
    expect(getByText("Playlist")).toBeInTheDocument();
    expect(getByText("Custom playlist")).toBeInTheDocument();
    expect(getByText("5 songs")).toBeInTheDocument();
  });

  it("labels dynamic playlists with their auto-playlist category", () => {
    const decadeItems: HomeItem[] = [
      {
        type: "playlist",
        playlist: makePlaylist({
          dynamic_enabled: true,
          dynamic_spec: "decade:1990s",
          kind: "system_auto",
        }),
      },
    ];
    const { getByText: getByTextDecade } = render(HomeRowList, {
      props: { items: decadeItems, variant: "rank" },
    });
    expect(getByTextDecade("Decade")).toBeInTheDocument();

    const genreItems: HomeItem[] = [
      {
        type: "playlist",
        playlist: makePlaylist({
          dynamic_enabled: true,
          dynamic_spec: "tag:Rock",
          kind: "system_auto",
        }),
      },
    ];
    const { getByText: getByTextGenre } = render(HomeRowList, {
      props: { items: genreItems, variant: "rank" },
    });
    expect(getByTextGenre("Genre")).toBeInTheDocument();
  });

  it("shows the empty state when there are no items", () => {
    const { getByText } = render(HomeRowList, { props: { items: [], variant: "rank" } });

    expect(getByText(/personalized collections/i)).toBeInTheDocument();
  });

  it("renders the title heading when provided", () => {
    const items: HomeItem[] = [{ type: "song", song: makeSong() }];
    const { getByText } = render(HomeRowList, {
      props: { title: "Top 5 Most Played", items, variant: "rank" },
    });

    expect(getByText("Top 5 Most Played")).toBeInTheDocument();
  });

  it("opens AlbumContextMenu on right-click on an album row", async () => {
    const items: HomeItem[] = [{ type: "album", album: makeAlbum() }];
    const { getByText } = render(HomeRowList, { props: { items, variant: "added" } });

    await fireEvent.contextMenu(getByText("Full Moon Fever"));

    expect(await screen.findByText("Play album")).toBeInTheDocument();
    expect(await screen.findByText("Go to artist")).toBeInTheDocument();
  });

  it("opens SongContextMenu on right-click on a song row", async () => {
    const items: HomeItem[] = [{ type: "song", song: makeSong() }];
    const { getByText } = render(HomeRowList, { props: { items, variant: "rank" } });

    await fireEvent.contextMenu(getByText("Wildflowers"));

    expect(await screen.findByText("Play song")).toBeInTheDocument();
  });
});
