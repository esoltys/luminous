import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, fireEvent } from "@testing-library/svelte";
import AlbumDetailView from "./AlbumDetailView.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { playerStore } from "../stores/player.svelte";
import { playlistsStore } from "../stores/playlists.svelte";
import { picardStore } from "../stores/picard.svelte";
import { prefs } from "../stores/prefs.svelte";
import { tasksStore } from "../stores/tasks.svelte";
import { toastStore } from "../stores/toast.svelte";
import { statsExclusionsStore } from "../stores/statsExclusions.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { contextStore } from "../stores/context.svelte";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { tick } from "svelte";

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    innerSize: () => Promise.resolve({ width: 800, height: 600 }),
    outerSize: () => Promise.resolve({ width: 800, height: 600 }),
    listen: vi.fn().mockResolvedValue(() => {}),
    onResized: vi.fn().mockResolvedValue(() => {}),
    onMoved: vi.fn().mockResolvedValue(() => {}),
  }),
}));

describe("AlbumDetailView.svelte - Play vs Shuffle Play Queue navigation", () => {
  const mockAlbumName = "Abbey Road";
  const mockSongs = [
    {
      id: 1,
      title: "Come Together",
      artist: "The Beatles",
      album: "Abbey Road",
      length_nanosec: 259_000_000_000,
    },
    {
      id: 2,
      title: "Something",
      artist: "The Beatles",
      album: "Abbey Road",
      length_nanosec: 183_000_000_000,
    },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    windowLayoutStore.rightPanelOpen = true;
    contextStore.clearAll();
    navigationStore.selectedAlbumName = mockAlbumName;
    navigationStore.activeTab = "collection";
    collectionStore.albums = [];
    playlistsStore.playlists = [
      {
        id: 99,
        name: "Queue",
        track_count: 0,
        created: 100,
        updated: 100,
        dynamic_enabled: false,
        is_queue: true,
        kind: "queue",
      },
    ];

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve(mockSongs);
      }
      if (cmd === "get_all_app_settings") {
        return Promise.resolve({});
      }
      if (cmd === "get_playlists") {
        return Promise.resolve([
          {
            id: 99,
            name: "Queue",
            track_count: 0,
            created: 100,
            updated: 100,
            dynamic_enabled: false,
            is_queue: true,
            kind: "queue",
          },
        ]);
      }
      if (cmd === "create_playlist") {
        return Promise.resolve({
          id: 99,
          name: "Queue",
          track_count: 0,
          created: 100,
          updated: 100,
          dynamic_enabled: false,
          is_queue: true,
          kind: "queue",
        });
      }
      if (cmd === "get_playlist_items") {
        return Promise.resolve([]);
      }
      if (cmd === "set_shuffle_mode" || cmd === "play_songs") {
        return Promise.resolve(undefined);
      }
      return Promise.resolve([]);
    });
  });

  it("does not switch views to Queue when user clicks Play", async () => {
    const viewPlaylistSpy = vi.spyOn(navigationStore, "viewPlaylist");
    const playSongsSpy = vi.spyOn(playerStore, "playSongs");
    const setShuffleSpy = vi.spyOn(playerStore, "setShuffleMode");

    const { getByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });

    // Wait for songs to load
    await new Promise((resolve) => setTimeout(resolve, 50));

    // Find the header "Play" button exactly
    const playButton = getByText("Play").closest("button")!;
    await fireEvent.click(playButton);
    await new Promise((resolve) => setTimeout(resolve, 50));

    expect(setShuffleSpy).toHaveBeenCalledWith("off");
    expect(playSongsSpy).toHaveBeenCalledWith([1, 2], 0, undefined, {
      type: "album",
      album: mockAlbumName,
      albumArtist: "The Beatles",
    });
    expect(viewPlaylistSpy).not.toHaveBeenCalled();
    expect(navigationStore.activeTab).toBe("collection");
  });

  it("does not render Shuffle or + buttons in the quietened header", async () => {
    const { queryByRole, queryByTitle } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });

    await new Promise((resolve) => setTimeout(resolve, 50));

    expect(queryByRole("button", { name: /^Play$/i })).toBeTruthy();
    expect(queryByRole("button", { name: /^Shuffle$/i })).toBeNull();
    expect(queryByTitle("Add all songs to queue")).toBeNull();
  });

  it("adds all album songs to Queue from the overflow menu", async () => {
    playlistsStore.activeCustomPlaylist = null;
    const addSongsSpy = vi.spyOn(playlistsStore, "addSongsToQueue");

    const { getByTitle, findByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });

    await new Promise((resolve) => setTimeout(resolve, 50));

    await fireEvent.click(getByTitle("More actions"));
    const addToQueueItem = await findByText("Add to queue");
    await fireEvent.click(addToQueueItem);
    await new Promise((resolve) => setTimeout(resolve, 50));

    expect(addSongsSpy).toHaveBeenCalledWith([1, 2]);
    expect(invoke).toHaveBeenCalledWith("add_songs_to_queue", { songIds: [1, 2] });
  });

  it("renders genre chips on their own line and begins year on the next line", async () => {
    const songsWithGenreAndYear = [
      {
        id: 1,
        title: "Song 1",
        artist: "Krisu",
        album: "Oxygen for a Dying World",
        genre: "Electronic; Chill Out; Trip-Hop; Lounge",
        year: 2024,
        length_nanosec: 259_000_000_000,
      },
    ];

    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve(songsWithGenreAndYear);
      }
      return Promise.resolve([]);
    });

    const { getByText, getAllByText } = render(AlbumDetailView, {
      props: { albumName: "Oxygen for a Dying World" },
    });

    await new Promise((resolve) => setTimeout(resolve, 50));

    // Verify genre chips are rendered
    const electronicChip = getByText("Electronic");
    const chillOutChip = getByText("Chill Out");
    expect(electronicChip).toBeInTheDocument();
    expect(chillOutChip).toBeInTheDocument();

    // Verify genre container is distinct from the metadata container with year
    const genreContainer = electronicChip.closest("div.flex.flex-wrap.gap-1");
    expect(genreContainer).not.toBeNull();

    const yearElements = getAllByText("2024");
    expect(yearElements.length).toBeGreaterThan(0);
    const headerYear = yearElements[0];
    expect(headerYear).toBeInTheDocument();
    expect(genreContainer?.contains(headerYear)).toBe(false);

    // The metadata row starts with the year
    const metadataRow = headerYear.closest("div.flex.flex-wrap.items-center");
    expect(metadataRow).not.toBeNull();
    expect(metadataRow?.firstElementChild).toBe(headerYear);
  });

  it("opens overflow menu with a single Edit Album Details entry and Open in Picard", async () => {
    picardStore.path = "/mock/picard";
    const { getByTitle, getByText, queryByText, getAllByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });

    await new Promise((resolve) => setTimeout(resolve, 50));

    expect(queryByText("Open in Picard")).toBeNull();

    const moreBtn = getByTitle("More actions");
    await fireEvent.click(moreBtn);
    await new Promise((resolve) => setTimeout(resolve, 50));

    // Regression test for #962: there used to be two near-identical "Edit
    // Album..." entries here (one writing embedded genre, one writing a
    // separate curated tag list) that silently disagreed with each other.
    // Now there's exactly one.
    const editItems = getAllByText("Edit album details…");
    expect(editItems.length).toBe(1);
    const picardItem = getByText("Open in Picard");
    expect(picardItem).toBeInTheDocument();

    await fireEvent.click(picardItem);
    expect(invoke).toHaveBeenCalledWith("open_in_picard", { songIds: [1, 2] });
  });

  it("shows Verify Audio Authenticity only when the album has a local lossless track", async () => {
    const firstSongs = Promise.resolve([
      { ...mockSongs[0], filetype: "MP3", source: "local_file" },
      { ...mockSongs[1], filetype: "FLAC", source: "web_dav" },
    ]);
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? firstSongs : [],
    );

    const { getByTitle, queryByText, unmount } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    await firstSongs;
    await tick();

    await fireEvent.click(getByTitle("More actions"));
    expect(queryByText("Check audio quality")).toBeNull();
    unmount();

    const secondSongs = Promise.resolve([
      { ...mockSongs[0], filetype: "FLAC", source: "collection" },
    ]);
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? secondSongs : [],
    );

    const second = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    await secondSongs;
    await tick();

    await fireEvent.click(second.getByTitle("More actions"));
    expect(second.getByText("Check audio quality")).toBeInTheDocument();
  });

  it("opens the album's CritiqueBrainz release group page from the overflow menu (#1387)", async () => {
    // The test hands the component its songs and awaits the same promise: the
    // component's own `.then` was registered first, so it has run by the time
    // this await returns, and tick() renders the result. No polling.
    const songs = Promise.resolve([{ ...mockSongs[0], musicbrainz_release_group_id: "rg-123" }]);
    vi.mocked(invoke).mockImplementation(async (cmd: string) =>
      cmd === "get_songs_by_album" ? songs : [],
    );
    const { getByTitle, getByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    await songs;
    await tick();

    await fireEvent.click(getByTitle("More actions"));
    const item = getByText("Review on CritiqueBrainz");
    // Enabled only once the album's songs (and their MBID) have loaded.
    expect(item.closest("button")).not.toBeDisabled();
    await fireEvent.click(item);
    expect(openUrl).toHaveBeenCalledWith("https://critiquebrainz.org/release-group/rg-123");
  });

  it("disables Review on CritiqueBrainz when no release group MBID is tagged (#1387)", async () => {
    const { findByTitle, findByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    // Wait for the album's songs to be requested, so "disabled" is the answer to a loaded album.
    await vi.waitFor(() =>
      expect(vi.mocked(invoke).mock.calls.map((call) => call[0])).toContain("get_songs_by_album"),
    );
    await fireEvent.click(await findByTitle("More actions"));
    const item = await findByText("Review on CritiqueBrainz");
    expect(item.closest("button")).toBeDisabled();
  });

  it("shows the CritiqueBrainz community rating in the header (#1387)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_album")
        return [{ ...mockSongs[0], musicbrainz_release_group_id: "rg-123" }];
      if (cmd === "get_song_context")
        return {
          critiquebrainz_rating: 4.2,
          critiquebrainz_review_count: 7,
          critiquebrainz_review_links: [],
        };
      return [];
    });
    collectionStore.albumProfiles = {
      "abbey road": {
        album_key: "abbey road",
        artist_key: "the beatles",
        description: "Classic album",
        links: [],
      },
    };
    const { findByText } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    expect(await findByText("(7)")).toBeInTheDocument();
  });

  it("shows the community rating even when the album has no profile content (#1387)", async () => {
    collectionStore.albumProfiles = {};
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_album")
        return [{ ...mockSongs[0], musicbrainz_release_group_id: "rg-123" }];
      if (cmd === "get_song_context")
        return {
          critiquebrainz_rating: 3.5,
          critiquebrainz_review_count: 2,
          critiquebrainz_review_links: [],
        };
      return [];
    });
    const { findByText } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    expect(await findByText("(2)")).toBeInTheDocument();
  });

  it("falls back to the MusicBrainz community rating when CritiqueBrainz has no rating (#1571)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_album")
        return [{ ...mockSongs[0], musicbrainz_release_group_id: "rg-123" }];
      if (cmd === "get_song_context")
        return {
          mb_rating: 3.75,
          mb_rating_votes: 4,
          critiquebrainz_rating: null,
          critiquebrainz_review_links: [],
        };
      return [];
    });
    collectionStore.albumProfiles = {
      "abbey road": {
        album_key: "abbey road",
        artist_key: "the beatles",
        description: "Classic album",
        links: [],
      },
    };
    const { findByText } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    const votes = await findByText("(4)");
    expect(votes).toBeInTheDocument();
    // Display only: a stray click on the header must never leave the app.
    expect(votes.closest("button, a")).toBeNull();
  });

  describe("info sidebar toggle (#1630)", () => {
    beforeEach(() => {
      collectionStore.albumProfiles = {
        "abbey road": {
          album_key: "abbey road",
          artist_key: "the beatles",
          description: "Classic album",
          links: [],
        },
      };
    });

    it("never renders the description itself, since the info sidebar owns it", async () => {
      const { queryByText } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(queryByText("Classic album")).toBeNull();
    });
  });

  it("heads each disc of a multi-disc album, with its subtitle when tagged (#1940)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return [
          { ...mockSongs[0], disc: 1, track: 1 },
          { ...mockSongs[1], disc: 2, track: 1, disc_subtitle: "BBC Sessions" },
        ];
      }
      if (cmd === "get_all_app_settings") return {};
      return [];
    });
    const { findByRole, getByRole } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });

    expect(await findByRole("separator", { name: "Disc 1" })).toBeInTheDocument();
    expect(getByRole("separator", { name: "Disc 2 — BBC Sessions" })).toBeInTheDocument();
  });

  it("splits a mixed-format album into a section per format (#3379)", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return [
          { ...mockSongs[0], filetype: "MP3", track: 1 },
          { ...mockSongs[1], filetype: "FLAC", track: 1 },
        ];
      }
      if (cmd === "get_all_app_settings") return {};
      return [];
    });
    const { findAllByRole } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });

    const separators = await findAllByRole("separator", { name: /^(FLAC|MP3)$/ });
    expect(separators.map((el) => el.getAttribute("aria-label"))).toEqual(["FLAC", "MP3"]);
  });

  it("shows no disc headings for a single-disc album without a subtitle", async () => {
    const { findByText, queryAllByRole } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    await findByText("Come Together");
    expect(
      queryAllByRole("separator").filter((el) => el.hasAttribute("data-row-divider")),
    ).toHaveLength(0);
  });

  it("opens the album's folder from the overflow menu with View in Files (#1883)", async () => {
    const target = {
      source: { kind: "folder", id: 1 },
      path: ["The Beatles", "Abbey Road"],
      selectedName: null,
      exact: true,
    };
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_songs_by_album") return mockSongs;
      if (cmd === "locate_album_in_files") return target;
      if (cmd === "get_all_app_settings") return {};
      return [];
    });
    const openInFiles = vi.spyOn(navigationStore, "openInFiles").mockImplementation(() => {});
    const { getByTitle, findByText, queryByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });

    await fireEvent.click(getByTitle("More actions"));
    await fireEvent.click(await findByText("View in Files"));

    expect(invoke).toHaveBeenCalledWith("locate_album_in_files", { album: mockAlbumName });
    expect(openInFiles).toHaveBeenCalledWith(target);
    expect(queryByText("View in Files")).toBeNull();
    openInFiles.mockRestore();
  });

  it("toggles album stats exclusion from the overflow menu (#1252)", async () => {
    let excluded: [string, string][] = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      const a = args as { entityType: string; entityKey: string; excluded: boolean } | undefined;
      if (cmd === "set_stats_excluded" && a) {
        excluded = a.excluded ? [[a.entityType, a.entityKey]] : [];
      }
      if (cmd === "get_stats_exclusions") return excluded;
      if (cmd === "get_songs_by_album") return mockSongs;
      if (cmd === "get_all_app_settings") return {};
      return [];
    });
    await statsExclusionsStore.refresh();

    const { getByTitle, getByText, queryByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    await new Promise((resolve) => setTimeout(resolve, 50));

    const moreBtn = getByTitle("More actions");
    await fireEvent.click(moreBtn);
    await new Promise((resolve) => setTimeout(resolve, 50));

    const excludeItem = getByText("Don't include in stats");
    expect(excludeItem).toBeInTheDocument();

    await fireEvent.click(excludeItem);
    await vi.waitFor(() =>
      expect(statsExclusionsStore.isExcluded("album", mockAlbumName)).toBe(true),
    );
    expect(invoke).toHaveBeenCalledWith("set_stats_excluded", {
      entityType: "album",
      entityKey: mockAlbumName,
      excluded: true,
    });

    // Reopen menu to verify label flips to "Include in stats"
    await fireEvent.click(moreBtn);
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(getByText("Include in stats")).toBeInTheDocument();
    expect(queryByText("Don't Include in Stats")).toBeNull();
  });

  it("auto-fetches album details on visit when details_fetched is false and context enrichment is enabled (#1143)", async () => {
    const invokeMock = vi.mocked(invoke);
    collectionStore.albumProfiles = {
      "abbey road": {
        album_key: "abbey road",
        details_fetched: false,
        links: [],
      },
    };

    const songsWithMbid = [
      {
        id: 1,
        title: "Come Together",
        artist: "The Beatles",
        album: "Abbey Road",
        musicbrainz_release_group_id: "rg-123",
      },
    ];

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") return Promise.resolve(songsWithMbid);
      if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
      if (cmd === "retrieve_album_details") {
        return Promise.resolve({
          added_count: 1,
          profile: { album_key: "Abbey Road", details_fetched: true, links: [] },
        });
      }
      return Promise.resolve();
    });

    render(AlbumDetailView, { props: { albumName: mockAlbumName } });

    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("retrieve_album_details", { album: "Abbey Road" });
    });
    // The automatic pass also backfills fanart.tv art, but only what's missing (#1277).
    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("retrieve_album_art", {
        album: "Abbey Road",
        onlyMissing: true,
      });
    });
  });

  it("passes albumKey to retrieve_album_details and retrieve_album_art when provided", async () => {
    const invokeMock = vi.mocked(invoke);
    const beatlesKey = "the beatles\u001fabbey road";
    collectionStore.albumProfiles = {
      [beatlesKey]: { album_key: beatlesKey, details_fetched: false, links: [] },
    };
    const songsWithMbid = [
      {
        id: 1,
        title: "Come Together",
        artist: "The Beatles",
        album: "Abbey Road",
        musicbrainz_release_group_id: "rg-123",
      },
    ];

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") return Promise.resolve(songsWithMbid);
      if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
      if (cmd === "retrieve_album_details") {
        return Promise.resolve({
          added_count: 1,
          profile: { album_key: beatlesKey, details_fetched: true, links: [] },
        });
      }
      return Promise.resolve();
    });

    render(AlbumDetailView, { props: { albumName: mockAlbumName, albumKey: beatlesKey } });

    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("retrieve_album_details", {
        album: "Abbey Road",
        albumKey: beatlesKey,
      });
    });
    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("retrieve_album_art", {
        album: "Abbey Road",
        albumKey: beatlesKey,
        onlyMissing: true,
      });
    });
  });

  it("does not toast when the automatic album details fetch fails", async () => {
    const invokeMock = vi.mocked(invoke);
    collectionStore.albumProfiles = {
      "abbey road": { album_key: "abbey road", details_fetched: false, links: [] },
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve([
          {
            id: 1,
            title: "Come Together",
            artist: "The Beatles",
            album: "Abbey Road",
            musicbrainz_release_group_id: "rg-123",
          },
        ]);
      }
      if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
      if (cmd === "retrieve_album_details") return Promise.reject("error sending request for url");
      return Promise.resolve();
    });
    const warnSpy = vi.spyOn(console, "warn").mockImplementation(() => {});

    render(AlbumDetailView, { props: { albumName: mockAlbumName } });

    await vi.waitFor(() => expect(warnSpy).toHaveBeenCalled());
    expect(tasksStore.tasks.some((t) => t.id === "album-enrichment-abbey road")).toBe(false);
    expect(toastStore.messages.some((m) => m.task?.taskId === "album-enrichment-abbey road")).toBe(
      false,
    );
    warnSpy.mockRestore();
  });

  it("does not auto-fetch album details when details_fetched is already true (#1143)", async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockClear();
    collectionStore.albumProfiles = {
      "abbey road": {
        album_key: "abbey road",
        details_fetched: true,
        links: [],
      },
    };

    const songsWithMbid = [
      {
        id: 1,
        title: "Come Together",
        artist: "The Beatles",
        album: "Abbey Road",
        musicbrainz_release_group_id: "rg-123",
      },
    ];

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") return Promise.resolve(songsWithMbid);
      if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
      return Promise.resolve();
    });

    render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    await new Promise((resolve) => setTimeout(resolve, 50));

    expect(invokeMock).not.toHaveBeenCalledWith("retrieve_album_details", expect.anything());
  });

  describe("song picked from search (#1280)", () => {
    // SongTable windows its rows, so it scrolls the view's scroller to a row
    // by offset rather than calling scrollIntoView on a drawn row (#1898).
    // jsdom has no Tailwind, so give the scroller its overflow, and record
    // every scrollTop written to it (rememberScroll writes 0 for a new key).
    let scrolledTo: number[] = [];
    let style: HTMLStyleElement;
    beforeEach(() => {
      scrolledTo = [];
      style = document.createElement("style");
      style.textContent = ".overflow-y-auto { overflow-y: auto; }";
      document.head.appendChild(style);
      vi.spyOn(Element.prototype, "scrollTop", "set").mockImplementation(function (
        this: Element,
        value: number,
      ) {
        if (this.classList.contains("overflow-y-auto")) scrolledTo.push(value);
      });
    });
    afterEach(() => {
      style.remove();
      vi.restoreAllMocks();
    });

    it("selects the focused song's row, scrolls it into view, and clears the signal", async () => {
      navigationStore.pendingFocusSongId = 2;
      const { container } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
      await new Promise((resolve) => setTimeout(resolve, 50));

      const row = container.querySelector<HTMLElement>('[data-song-row][data-key="2"]')!;
      expect(row.className).toContain("bg-brand-accent/20");
      expect(container.querySelector('[data-song-row][data-key="1"]')!.className).not.toContain(
        "bg-brand-accent/20",
      );
      expect(scrolledTo.some((top) => top > 0)).toBe(true);
      expect(navigationStore.pendingFocusSongId).toBeNull();
    });

    it("clears the signal without selecting anything when the song isn't on this album", async () => {
      navigationStore.pendingFocusSongId = 999;
      const { container } = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
      await new Promise((resolve) => setTimeout(resolve, 50));

      for (const row of container.querySelectorAll("[data-song-row]")) {
        expect(row.className).not.toContain("bg-brand-accent/20");
      }
      expect(scrolledTo.every((top) => top === 0)).toBe(true);
      expect(navigationStore.pendingFocusSongId).toBeNull();
    });
  });

  function renderWithFetchedDetails(profile: Record<string, unknown>) {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockClear();
    collectionStore.albumProfiles = {
      "abbey road": { album_key: "abbey road", details_fetched: true, links: [], ...profile },
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve([
          {
            id: 1,
            title: "Come Together",
            artist: "The Beatles",
            album: "Abbey Road",
            musicbrainz_release_group_id: "rg-123",
          },
        ]);
      }
      if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
      if (cmd === "retrieve_album_art") {
        return Promise.resolve({
          cover_uri: null,
          disc_uri: null,
          profile: {
            album_key: "abbey road",
            details_fetched: true,
            links: [],
            cover_fetched: true,
            disc_fetched: true,
          },
        });
      }
      return Promise.resolve();
    });
    const view = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    return { invokeMock, view };
  }

  it("backfills only fanart.tv art when details were already fetched (#1277)", async () => {
    const { invokeMock } = renderWithFetchedDetails({ cover_fetched: true, disc_fetched: false });

    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("retrieve_album_art", {
        album: "Abbey Road",
        onlyMissing: true,
      });
    });
    expect(invokeMock).not.toHaveBeenCalledWith("retrieve_album_details", expect.anything());
  });

  it("does not backfill fanart.tv art that was attempted or whose type is off (#1277)", async () => {
    prefs.fanartFetchDiscArt = false;
    try {
      const { invokeMock } = renderWithFetchedDetails({ cover_fetched: true, disc_fetched: false });
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(invokeMock).not.toHaveBeenCalledWith("retrieve_album_art", expect.anything());
    } finally {
      prefs.fanartFetchDiscArt = true;
    }
  });

  it("fetches every fanart.tv art type from a manual Retrieve Album Details (#1277)", async () => {
    const { invokeMock, view } = renderWithFetchedDetails({
      cover_fetched: true,
      disc_fetched: true,
    });
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve([
          {
            id: 1,
            title: "Come Together",
            artist: "The Beatles",
            album: "Abbey Road",
            musicbrainz_release_group_id: "rg-123",
          },
        ]);
      }
      if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
      if (cmd === "retrieve_album_details") {
        return Promise.resolve({
          added_count: 0,
          profile: { album_key: "abbey road", details_fetched: true, links: [] },
        });
      }
      if (cmd === "retrieve_album_art") {
        return Promise.resolve({
          cover_uri: null,
          disc_uri: null,
          profile: { album_key: "abbey road", details_fetched: true, links: [] },
        });
      }
      return Promise.resolve();
    });

    await new Promise((resolve) => setTimeout(resolve, 50));
    await fireEvent.click(view.getByTitle("More actions"));
    await fireEvent.click(await view.findByText("Retrieve album details"));

    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("retrieve_album_art", {
        album: "Abbey Road",
        onlyMissing: false,
      });
    });
  });

  it("clicking Refresh Album in overflow menu invokes rescan_songs with album songs, not full library scan", async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve([
          {
            id: 1,
            title: "Come Together",
            artist: "The Beatles",
            album: "Abbey Road",
            disc: 1,
            track: 1,
          },
          {
            id: 2,
            title: "Something",
            artist: "The Beatles",
            album: "Abbey Road",
            disc: 1,
            track: 2,
          },
        ]);
      }
      if (cmd === "rescan_songs") return Promise.resolve();
      return Promise.resolve();
    });

    const refreshLibrarySpy = vi
      .spyOn(collectionStore, "refreshLibrary")
      .mockResolvedValue(undefined as any);
    const startScanSpy = vi.spyOn(collectionStore, "startScan");

    const view = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    await new Promise((resolve) => setTimeout(resolve, 50));

    await fireEvent.click(view.getByTitle("More actions"));
    const refreshBtn = await view.findByText("Refresh album");
    expect(refreshBtn).toBeTruthy();
    await fireEvent.click(refreshBtn);

    expect(invokeMock).toHaveBeenCalledWith("rescan_songs", { songIds: [1, 2] });
    expect(refreshLibrarySpy).toHaveBeenCalled();
    expect(startScanSpy).not.toHaveBeenCalled();
  });

  it("Refresh Album stops quietly when the view moves off the album mid-refresh", async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_album") {
        // Tauri rejects a null `album` before the command runs.
        if (args?.album == null) {
          return Promise.reject(
            "invalid args `album` for command `get_songs_by_album`: invalid type: null",
          );
        }
        return Promise.resolve([
          {
            id: 1,
            title: "Come Together",
            artist: "The Beatles",
            album: "Abbey Road",
            disc: 1,
            track: 1,
          },
        ]);
      }
      return Promise.resolve();
    });

    // The rescan renamed the album on disk, so the reloaded library no longer
    // has it: navigationStore.reconcile() clears selectedAlbumName and
    // CollectionView's prop now reads null while the handler is still awaiting.
    let finishRefresh!: () => void;
    const refreshDone = new Promise<void>((resolve) => (finishRefresh = resolve));
    vi.spyOn(collectionStore, "refreshLibrary").mockReturnValue(refreshDone);
    const toastSpy = vi.spyOn(toastStore, "show");
    const consoleErrorSpy = vi.spyOn(console, "error").mockImplementation(() => {});

    const view = render(AlbumDetailView, { props: { albumName: mockAlbumName } });
    await new Promise((resolve) => setTimeout(resolve, 50));

    await fireEvent.click(view.getByTitle("More actions"));
    await fireEvent.click(await view.findByText("Refresh album"));
    await vi.waitFor(() => expect(collectionStore.refreshLibrary).toHaveBeenCalled());

    await view.rerender({ albumName: null as unknown as string });
    finishRefresh();
    // Let the handler's remaining awaits settle (every mock resolves at once).
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(toastSpy).not.toHaveBeenCalled();
    expect(consoleErrorSpy).not.toHaveBeenCalledWith("Failed to refresh album:", expect.anything());
    consoleErrorSpy.mockRestore();
  });

  it("Refresh Album follows the retargeted album instead of fetching the stale key (#3455)", async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve([
          {
            id: 1,
            title: "Come Together",
            artist: "The Beatles",
            album:
              args?.album === "Abbey Road (Remastered)" ? "Abbey Road (Remastered)" : "Abbey Road",
            disc: 1,
            track: 1,
          },
        ]);
      }
      if (cmd === "rescan_songs") return Promise.resolve();
      return Promise.resolve();
    });

    collectionStore.statsLoaded = true;
    collectionStore.isScanning = false;
    collectionStore.stats = { ...collectionStore.stats!, total_songs: 1 };
    collectionStore.albums = [
      { album: "Abbey Road", album_key: "the beatles\x1fabbey road" } as any,
    ];
    collectionStore.songs = [
      { id: 1, album: "Abbey Road", artist: "The Beatles", compilation: false } as any,
    ];
    navigationStore.viewAlbum("Abbey Road", undefined, "the beatles\x1fabbey road");

    vi.spyOn(collectionStore, "refreshLibrary").mockImplementation(async () => {
      collectionStore.albums = [
        {
          album: "Abbey Road (Remastered)",
          album_key: "the beatles\x1fabbey road (remastered)",
        } as any,
      ];
      collectionStore.songs = [
        {
          id: 1,
          album: "Abbey Road (Remastered)",
          artist: "The Beatles",
          compilation: false,
        } as any,
      ];
    });

    const view = render(AlbumDetailView, {
      props: { albumName: "Abbey Road", albumKey: "the beatles\x1fabbey road" },
    });
    await new Promise((resolve) => setTimeout(resolve, 50));
    invokeMock.mockClear();

    await fireEvent.click(view.getByTitle("More actions"));
    await fireEvent.click(await view.findByText("Refresh album"));
    await vi.waitFor(() =>
      expect(navigationStore.selectedAlbumName).toBe("Abbey Road (Remastered)"),
    );

    expect(navigationStore.selectedAlbumKey).toBe("the beatles\x1fabbey road (remastered)");
    expect(invokeMock).not.toHaveBeenCalledWith("get_songs_by_album", {
      album: "Abbey Road",
      albumKey: "the beatles\x1fabbey road",
    });
  });

  it("passes representative songId to hero CoverStack so WebDAV albums resolve cover art (#1823)", async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_album") {
        return Promise.resolve([
          {
            id: 501,
            title: "WebDAV Track",
            artist: "WebDAV Artist",
            album: mockAlbumName,
            source: "webdav",
            art_embedded: false,
            art_automatic: null,
            art_manual: null,
          },
        ]);
      }
      if (cmd === "get_cover_art_uri") {
        return Promise.resolve("luminous-art://webdav-hero.jpg");
      }
      if (cmd === "get_extended_artwork_for_song") {
        return Promise.resolve({
          count: 0,
          primary_uri: null,
          artist_portrait_uri: null,
          band_logo_uri: null,
          fanart_uri: null,
          items: [],
        });
      }
      return Promise.resolve([]);
    });

    render(AlbumDetailView, { props: { albumName: mockAlbumName } });

    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_cover_art_uri", {
        songId: 501,
        fullResolution: false,
      });
    });
  });

  it("lets the album title column expand into available header space without max-w-xl (#2121)", () => {
    const longTitle = "TRON: Legacy: Original Motion Picture Soundtrack (The Complete Edition)";
    const { getByRole } = render(AlbumDetailView, { props: { albumName: longTitle } });
    const heading = getByRole("heading", { level: 1, name: longTitle });
    expect(heading).toHaveAttribute("title", longTitle);
    const infoColumn = heading.parentElement;
    expect(infoColumn).not.toBeNull();
    expect(infoColumn!.className).toContain("flex-1");
    expect(infoColumn!.className).toContain("min-w-0");
    expect(infoColumn!.className).not.toContain("max-w-xl");
  });

  it("includes Add to playlist in the overflow menu (#2946)", async () => {
    const { getByTitle, findByText, queryByText } = render(AlbumDetailView, {
      props: { albumName: mockAlbumName },
    });
    await fireEvent.click(getByTitle("More actions"));
    expect(await findByText("Add to playlist")).toBeInTheDocument();
    // Header already exposes Play / Pin / Share, so overflow omits them.
    expect(queryByText("Play album")).not.toBeInTheDocument();
    expect(queryByText("Pin to home")).not.toBeInTheDocument();
    expect(queryByText("Share card…")).not.toBeInTheDocument();
  });
});

describe("AlbumDetailView.svelte - top bar search (#3196)", () => {
  const songs = [
    { id: 1, title: "Come Together", artist: "The Beatles", album: "Abbey Road" },
    { id: 2, title: "Something", artist: "The Beatles", album: "Abbey Road" },
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    navigationStore.selectedAlbumName = "Abbey Road";
    collectionStore.albums = [];
    collectionStore.searchQuery = "";
    vi.mocked(invoke).mockImplementation((cmd: string) =>
      Promise.resolve(cmd === "get_songs_by_album" ? songs : []),
    );
  });

  afterEach(() => {
    collectionStore.searchQuery = "";
  });

  it("filters the tracks and stays on the album", async () => {
    const { findByText, queryByText } = render(AlbumDetailView, {
      props: { albumName: "Abbey Road" },
    });
    await findByText("Come Together");

    await collectionStore.search("some");
    await tick();

    expect(navigationStore.selectedAlbumName).toBe("Abbey Road");
    expect(queryByText("Come Together")).toBeNull();
    expect(queryByText("Something")).toBeInTheDocument();
  });

  it("plays the whole album from the Play button while filtered", async () => {
    const playSongs = vi.spyOn(playerStore, "playSongs").mockResolvedValue(undefined);
    const { findByText, getByText } = render(AlbumDetailView, {
      props: { albumName: "Abbey Road" },
    });
    await findByText("Come Together");
    await collectionStore.search("some");
    await tick();

    await fireEvent.click(getByText("Play").closest("button")!);

    await vi.waitFor(() => expect(playSongs).toHaveBeenCalled());
    expect(playSongs.mock.calls[0][0]).toEqual([1, 2]);
    playSongs.mockRestore();
  });

  it("offers to reset the search when no track matches", async () => {
    const { findByText, getByText } = render(AlbumDetailView, {
      props: { albumName: "Abbey Road" },
    });
    await findByText("Come Together");
    await collectionStore.search("zzz");
    await tick();

    await fireEvent.click(getByText(/Reset search/).closest("button")!);
    await tick();

    expect(collectionStore.searchQuery).toBe("");
    expect(getByText("Come Together")).toBeInTheDocument();
  });
});

describe("AlbumDetailView.svelte - selection under a search (#3196)", () => {
  afterEach(() => {
    collectionStore.searchQuery = "";
  });

  it("deselects tracks the query hides", async () => {
    const songs = [
      { id: 1, title: "Come Together", artist: "The Beatles", album: "Abbey Road" },
      { id: 2, title: "Something", artist: "The Beatles", album: "Abbey Road" },
    ];
    collectionStore.searchQuery = "";
    vi.mocked(invoke).mockImplementation((cmd: string) =>
      Promise.resolve(cmd === "get_songs_by_album" ? songs : []),
    );
    const { findByText, queryByText } = render(AlbumDetailView, {
      props: { albumName: "Abbey Road" },
    });
    await fireEvent.click(await findByText("Come Together"));
    expect(queryByText(/1 selected|1 song selected/i)).toBeInTheDocument();

    await collectionStore.search("some");
    await tick();

    expect(queryByText(/selected/i)).not.toBeInTheDocument();
  });
});

describe("AlbumDetailView.svelte - an album in two formats", () => {
  const file = (id: number, filetype: string, track: number, title: string) => ({
    id,
    filetype,
    track,
    title,
    album: "Stellaris: Nomads",
    length_nanosec: 60_000_000_000,
  });
  const songs = [
    file(1, "MP3", 1, "Arrival"),
    file(2, "FLAC", 1, "Arrival"),
    file(3, "MP3", 2, "Drift"),
    file(4, "MP3", 3, "Home"),
    file(5, "FLAC", 3, "Home"),
  ];

  beforeEach(() => {
    vi.clearAllMocks();
    navigationStore.selectedAlbumName = "Stellaris: Nomads";
    collectionStore.albums = [];
    vi.mocked(invoke).mockImplementation((cmd: string) =>
      Promise.resolve(cmd === "get_songs_by_album" ? songs : []),
    );
  });

  it("counts and plays each song once, preferring lossless", async () => {
    const playSongs = vi.spyOn(playerStore, "playSongs").mockResolvedValue(undefined);
    const { findByText, getByText } = render(AlbumDetailView, {
      props: { albumName: "Stellaris: Nomads" },
    });
    await findByText("3 songs");

    await fireEvent.click(getByText("Play").closest("button")!);

    await vi.waitFor(() => expect(playSongs).toHaveBeenCalled());
    expect(playSongs.mock.calls[0][0]).toEqual([2, 3, 5]);
    playSongs.mockRestore();
  });

  it("starts a double-click with the clicked copy", async () => {
    const playSongs = vi.spyOn(playerStore, "playSongs").mockResolvedValue(undefined);
    const { findAllByText } = render(AlbumDetailView, {
      props: { albumName: "Stellaris: Nomads" },
    });
    // The FLAC section is listed first, so the second "Home" is the MP3.
    const home = await findAllByText("Home");

    await fireEvent.dblClick(home[1]);

    await vi.waitFor(() => expect(playSongs).toHaveBeenCalled());
    expect(playSongs.mock.calls[0].slice(0, 2)).toEqual([[2, 3, 4], 2]);
    playSongs.mockRestore();
  });
});
