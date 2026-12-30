import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, fireEvent, waitFor } from "@testing-library/svelte";
import AutoPlaylistDetailView from "./AutoPlaylistDetailView.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { devicesStore } from "../stores/devices.svelte";
import { tagsStore } from "../stores/tags.svelte";
import { toastStore } from "../stores/toast.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { HEIGHT_BREAKPOINT_PINNED_HEADER_PX } from "../constants";
import { invoke } from "@tauri-apps/api/core";
import type { ConnectedDevice, Playlist, PlaylistItem, PlaylistSizeFit, Song } from "../types";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

function song(id: number, title: string): Song {
  return {
    id,
    source: "local_file",
    filetype: "MP3",
    path: `/music/${id}.mp3`,
    title,
    artist: "Artist",
    album: "Album",
    album_artist: "Artist",
    genre: "Synthwave",
    track: id,
    disc: 1,
    year: 2020,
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

    bpm_detected: false,

    key_detected: false,
  };
}

const songs = [song(1, "Track One"), song(2, "Track Two"), song(3, "Track Three")];
const items: PlaylistItem[] = songs.map((s, i) => ({
  id: 100 + i,
  playlist_id: 5,
  position: i,
  item_type: "song",
  uuid: `uuid-${s.id}`,
  song: s,
}));
const genrePlaylist: Playlist = {
  id: 5,
  name: "Synthwave",
  track_count: 3,
  created: 1_700_000_000,
  updated: 1_700_000_000,
  dynamic_enabled: true,
  dynamic_spec: "tag:Synthwave",
  is_queue: false,
  kind: "system_auto",
  size_limit_bytes: 16_000_000_000,
};
// Track One and Two fit; Track Three starts below the line.
const fit: PlaylistSizeFit = {
  limit_bytes: 16_000_000_000,
  break_index: 2,
  fit_songs: 2,
  fit_bytes: 12_400_000_000,
  total_bytes: 20_000_000_000,
  order: items.map((i) => i.uuid),
  device_id: null,
  device_name: null,
};

let fitAnswer: PlaylistSizeFit | null;

describe("AutoPlaylistDetailView size limit and sort (#344)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.searchQuery = "";
    collectionStore.directories = [];
    playlistsStore.playlists = [genrePlaylist];
    fitAnswer = fit;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_playlist_tracks") return items;
      if (cmd === "get_playlist_size_fit") return fitAnswer;
      if (cmd === "get_favourite_songs") return songs;
      return [];
    });
  });

  const genreView = { kind: "genre" as const, selector: "Synthwave", playlistId: 5 };

  it("draws the backing playlist's break above the first song that doesn't fit", async () => {
    const { findByRole, getByText, getByTitle, queryByRole } = render(AutoPlaylistDetailView, {
      view: genreView,
    });
    const brk = await findByRole("separator", {
      name: "16 GB limit · 2 songs above fit · 7.6 GB below",
    });
    expect(brk.nextElementSibling).toHaveTextContent("Track Three");
    expect(getByText("12.4 GB of 16 GB used")).toBeInTheDocument();
    expect(queryByRole("button", { name: /Limit 16 GB/ })).toBeNull();

    await fireEvent.click(getByTitle("More actions"));
    expect(await findByRole("menuitem", { name: /16 GB/ })).toBeInTheDocument();
  });

  it("scrolls only the song table, so the header and column headings stay put (#2273)", async () => {
    const { findByText, getByTestId } = render(AutoPlaylistDetailView, { view: genreView });
    const scroller = getByTestId("autoplaylist-song-scroll");
    expect(scroller).toContainElement(await findByText("Track One"));
    expect(scroller).not.toContainElement(getByTestId("autoplaylist-header"));
  });

  it("shrinks its pinned header to the actions on a short window, leaving the table room (#2273)", async () => {
    windowLayoutStore.viewportHeight = HEIGHT_BREAKPOINT_PINNED_HEADER_PX - 1;
    try {
      const { findByText, getByTestId, queryByRole, getByRole } = render(AutoPlaylistDetailView, {
        view: genreView,
      });
      await findByText("Track One");
      expect(queryByRole("heading", { level: 1 })).toBeNull();
      expect(getByTestId("autoplaylist-header")).toContainElement(
        getByRole("button", { name: "Play" }),
      );
    } finally {
      windowLayoutStore.viewportHeight = HEIGHT_BREAKPOINT_PINNED_HEADER_PX + 200;
    }
  });

  it("hides the break when the fit was computed for a different order", async () => {
    fitAnswer = { ...fit, order: ["uuid-2", "uuid-1", "uuid-3"] };
    const { findByText, queryByRole } = render(AutoPlaylistDetailView, { view: genreView });
    await findByText("Track Three");
    expect(queryByRole("separator", { name: /16 GB limit/ })).toBeNull();
  });

  it("persists a sort on the backing playlist instead of sorting locally", async () => {
    const sortSpy = vi.spyOn(playlistsStore, "setSort").mockResolvedValue();
    const { findByText, getByRole } = render(AutoPlaylistDetailView, { view: genreView });
    await findByText("Track Three");
    await fireEvent.click(getByRole("button", { name: /^Title/ }));
    expect(sortSpy).toHaveBeenCalledWith(5, "title", true);
  });

  it.each([
    ["country", "artistcountry:CA", { selector: "CA" }],
    ["language", "language:da", { selector: "da" }],
  ] as const)(
    "offers the fill-mode tabs on a %s auto-playlist and applies the picked mode",
    async (kind, spec, selector) => {
      playlistsStore.playlists = [
        { ...genrePlaylist, name: "X", dynamic_spec: spec, population_mode: "all" },
      ];
      const modeSpy = vi.spyOn(playlistsStore, "setPlaylistPopulationMode").mockResolvedValue();
      const { findByRole, findByText } = render(AutoPlaylistDetailView, {
        view: { kind, ...selector, playlistId: 5 },
      });
      await findByText("Track Three");
      const tabs = await findByRole("tablist", { name: "Playing from" });
      expect(tabs).toBeInTheDocument();
      const favourites = Array.from(tabs.querySelectorAll('[role="tab"]')).find((t) =>
        /favourite/i.test(t.textContent ?? ""),
      ) as HTMLElement;
      await fireEvent.click(favourites);
      await waitFor(() => expect(modeSpy).toHaveBeenCalledWith(5, "favourites"));
    },
  );

  it("shows an error toast when changing an auto-playlist's population mode fails", async () => {
    playlistsStore.playlists = [
      { ...genrePlaylist, name: "X", dynamic_spec: "artistcountry:CA", population_mode: "all" },
    ];
    const modeSpy = vi
      .spyOn(playlistsStore, "setPlaylistPopulationMode")
      .mockRejectedValue(new Error("db locked"));
    const toastErrorSpy = vi.spyOn(toastStore, "error");
    const consoleErrorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      const { findByRole, findByText } = render(AutoPlaylistDetailView, {
        view: { kind: "country", selector: "CA", playlistId: 5 },
      });
      await findByText("Track Three");
      const tabs = await findByRole("tablist", { name: "Playing from" });
      const favourites = Array.from(tabs.querySelectorAll('[role="tab"]')).find((t) =>
        /favourite/i.test(t.textContent ?? ""),
      ) as HTMLElement;
      await fireEvent.click(favourites);
      await waitFor(() => {
        expect(toastErrorSpy).toHaveBeenCalledWith(
          "Couldn't change which songs play from this playlist.",
          "db locked",
          undefined,
        );
      });
    } finally {
      modeSpy.mockRestore();
      toastErrorSpy.mockRestore();
      consoleErrorSpy.mockRestore();
    }
  });

  it("sorts Favourites locally and offers no size limit there", async () => {
    playlistsStore.playlists = [];
    const sortSpy = vi.spyOn(playlistsStore, "setSort").mockResolvedValue();
    const { findByText, getByRole, queryByRole, getAllByText } = render(AutoPlaylistDetailView, {
      view: { kind: "favourites" as const },
    });
    await findByText("Track Three");
    expect(queryByRole("button", { name: "Size limit" })).toBeNull();

    await fireEvent.click(getByRole("button", { name: /^Title/ }));
    await fireEvent.click(getByRole("button", { name: /^Title/ }));
    expect(sortSpy).not.toHaveBeenCalled();
    await waitFor(() =>
      expect(getAllByText(/^Track (One|Two|Three)$/).map((e) => e.textContent)).toEqual([
        "Track Two",
        "Track Three",
        "Track One",
      ]),
    );
  });
});

describe("AutoPlaylistDetailView genre aliases (#1994)", () => {
  let aliases: { alias: string; canonical: string; song_count: number }[];

  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.searchQuery = "";
    collectionStore.directories = [];
    playlistsStore.playlists = [genrePlaylist];
    tagsStore.genreAliases = [];
    aliases = [{ alias: "Syn Wave", canonical: "Synthwave", song_count: 2 }];
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_playlist_tracks") return items;
      if (cmd === "get_genre_aliases") return aliases;
      return [];
    });
  });

  it("lists the aliases rolled into the viewed genre and opens the dialog from a chip", async () => {
    const openSpy = vi.spyOn(tagsStore, "openAliasDialog").mockImplementation(() => {});
    const { findByRole } = render(AutoPlaylistDetailView, {
      view: { kind: "genre" as const, selector: "Synthwave", playlistId: 5 },
    });
    await fireEvent.click(await findByRole("button", { name: "Manage alias Syn Wave" }));
    expect(openSpy).toHaveBeenCalledWith("Syn Wave");
  });

  it("omits the row when the genre has no aliases", async () => {
    aliases = [];
    const { findByText, queryByText } = render(AutoPlaylistDetailView, {
      view: { kind: "genre" as const, selector: "Synthwave", playlistId: 5 },
    });
    await findByText("Track Three");
    expect(queryByText("Includes aliases")).toBeNull();
  });

  it("names the canonical genre when the viewed genre is an alias", async () => {
    const { findByRole, queryByText } = render(AutoPlaylistDetailView, {
      view: { kind: "genre" as const, selector: "Syn Wave", playlistId: 5 },
    });
    expect(await findByRole("button", { name: "Synthwave" })).toBeInTheDocument();
    expect(queryByText("Includes aliases")).toBeNull();
  });

  it("renders Play without Shuffle and moves Size Limit into the overflow menu (#2119)", async () => {
    const { findByRole, findByTitle, findByText, queryByRole } = render(AutoPlaylistDetailView, {
      view: { kind: "genre" as const, selector: "Synthwave", playlistId: 5 },
    });
    expect(await findByRole("button", { name: /^Play$/i })).toBeInTheDocument();
    expect(queryByRole("button", { name: /^Shuffle$/i })).toBeNull();

    await fireEvent.click(await findByTitle("More actions"));
    expect(await findByText(/Size Limit:/i)).toBeInTheDocument();
  });

  it("renders an expanded fit-mode cover mosaic without a tinted border frame (#2753)", async () => {
    const { findByText } = render(AutoPlaylistDetailView, {
      view: { kind: "genre" as const, selector: "Synthwave", playlistId: 5 },
    });
    await findByText("Track Three");

    const mosaic = document.querySelector(".h-36.flex-1.justify-end");
    expect(mosaic).not.toBeNull();
    expect(mosaic?.parentElement).toHaveClass("flex-1", "justify-end");
    expect(mosaic?.parentElement).not.toHaveClass("p-3.5", "border");
  });

  it("includes Add to queue and Add to device in the overflow menu (#2949)", async () => {
    devicesStore.devices = [{ id: "dev1", defaultName: "Walkman", profile: {} } as ConnectedDevice];
    vi.spyOn(devicesStore, "refreshSyncState").mockResolvedValue(null);
    try {
      const { findByTitle, findByRole, queryByText } = render(AutoPlaylistDetailView, {
        view: { kind: "genre" as const, selector: "Synthwave", playlistId: 5 },
      });
      await fireEvent.click(await findByTitle("More actions"));
      expect(await findByRole("menuitem", { name: "Add to queue" })).toBeInTheDocument();
      expect(queryByText(/Walkman/)).not.toBeNull();
    } finally {
      devicesStore.devices = [];
      vi.restoreAllMocks();
    }
  });
});
