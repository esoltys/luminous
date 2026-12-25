import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/svelte";
import ArtistDetailView from "./ArtistDetailView.svelte";
import { collectionStore } from "../stores/collection.svelte";
import { navigationStore } from "../stores/navigation.svelte";
import { picardStore } from "../stores/picard.svelte";
import { windowLayoutStore } from "../stores/windowLayout.svelte";
import { contextStore } from "../stores/context.svelte";
import { prefs } from "../stores/prefs.svelte";
import { invoke } from "@tauri-apps/api/core";
import { tagsStore } from "../stores/tags.svelte";
import { mockIpc } from "../testing/mockIpc";

const SONG = {
  id: 1,
  title: "Song",
  artist: "Shania Twain",
  album: "Album",
  path: "/a.mp3",
  duration: 100,
};

mockIpc((cmd: string, args?: any) => {
  if (cmd === "get_songs_by_artist") return Promise.resolve([SONG]);
  if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
  if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
  if (cmd === "get_artist_profile") {
    return Promise.resolve({
      artist_key: args?.artist || "Shania Twain",
      website: "https://www.shaniatwain.com",
      tags: ["country", "canadian", "pop"],
      social_links: [{ platform: "instagram", handle_or_url: "@shaniatwain" }],
      bio: "Canadian music icon",
    });
  }
  if (cmd === "start_radio") {
    return Promise.resolve({
      songIds: [SONG.id],
      contextName: `${args?.seed?.artist || "Artist"} Radio`,
      seedTitle: args?.seed?.artist || "Artist",
      songCount: 1,
    });
  }
});

describe("ArtistDetailView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.artistProfiles = {
      "shania twain": {
        artist_key: "Shania Twain",
        website: "https://www.shaniatwain.com",
        tags: ["country", "canadian", "pop"],
        social_links: [{ platform: "instagram", handle_or_url: "@shaniatwain" }],
        bio: "Canadian music icon",
      },
    };
    // Extended-artwork cache is on the singleton store — must not leak
    // between tests (#98/#761).
    collectionStore.extendedArtworkByArtist = {};
    collectionStore.searchQuery = "";
    windowLayoutStore.rightPanelOpen = true;
    contextStore.clearAll();
  });

  it("renders artist name and quietened action buttons including overflow menu", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    expect(screen.getByText("Shania Twain")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Play$/i })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Shuffle$/i })).toBeNull();
    expect(screen.queryByTitle("Start artist radio")).toBeNull();
    expect(screen.getByTitle("More actions")).toBeTruthy();
  });

  it("clicking Start Artist Radio in overflow menu starts radio for artist", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
    const moreBtn = await screen.findByTitle("More actions");
    await fireEvent.click(moreBtn);

    const radioItem = await screen.findByText("Start artist radio");
    await fireEvent.click(radioItem);
    expect(invoke).toHaveBeenCalledWith("start_radio", {
      seed: { type: "artist", artist: "Shania Twain" },
      limit: null,
    });
  });

  it("exposes Add to Queue and Add to playlist in the overflow menu", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    const moreBtn = screen.getByTitle("More actions");
    await fireEvent.click(moreBtn);

    expect(screen.getByText("Add to queue")).toBeTruthy();
    expect(screen.getByText("Add to playlist")).toBeTruthy();
  });

  it("renders the artist's tags in the header", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    expect(screen.getByText("country")).toBeTruthy();
    expect(screen.getByText("canadian")).toBeTruthy();
    expect(screen.getByText("pop")).toBeTruthy();
  });

  it("names the Unknown artist and offers it no radio (#3307)", async () => {
    render(ArtistDetailView, { props: { artistName: "" } });
    expect(screen.getByRole("heading", { level: 1 }).textContent?.trim()).toBe("Unknown artist");

    await fireEvent.click(screen.getByTitle("More actions"));
    expect(screen.getByText("Add to queue")).toBeTruthy();
    expect(screen.queryByText("Start artist radio")).toBeNull();
  });

  describe("info sidebar toggle (#1630)", () => {
    it("never renders the bio or links itself, since the info sidebar owns them", async () => {
      render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
      await new Promise((resolve) => setTimeout(resolve, 50));

      expect(screen.queryByText("Canadian music icon")).toBeNull();
      expect(screen.queryByText("shaniatwain.com")).toBeNull();
      expect(screen.getByText("country")).toBeTruthy();
    });
  });

  it("clicking tag sets search query to artist-tag filter", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    const tagBtn = screen.getByText("canadian");
    await fireEvent.click(tagBtn);

    expect(collectionStore.searchQuery).toBe("artist-tag:canadian");
    expect(navigationStore.activeSubTab).toBe("artists");
  });

  it("clicking Edit Artist Details in overflow menu opens the ArtistProfileEditor modal", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    const moreBtn = screen.getByTitle("More actions");
    await fireEvent.click(moreBtn);

    const editBtn = screen.getByText("Edit artist details…");
    await fireEvent.click(editBtn);

    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("clicking Open in Picard in overflow menu invokes open_in_picard", async () => {
    picardStore.path = "/mock/picard";
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_artist") {
        return Promise.resolve([
          {
            id: 10,
            title: "Song 1",
            artist: "Shania Twain",
            genre: "Country",
            length_nanosec: 180_000_000_000,
          } as any,
          {
            id: 11,
            title: "Song 2",
            artist: "Shania Twain",
            genre: "Pop",
            length_nanosec: 200_000_000_000,
          } as any,
        ]);
      }
      if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile") return Promise.resolve(null as any);
      return Promise.resolve();
    });

    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
    await new Promise((resolve) => setTimeout(resolve, 50));

    const moreBtn = screen.getByTitle("More actions");
    await fireEvent.click(moreBtn);

    const picardBtn = screen.getByText("Open in Picard");
    await fireEvent.click(picardBtn);

    expect(invokeMock).toHaveBeenCalledWith("open_in_picard", { songIds: [10, 11] });
  });

  it("clicking Refresh Artist in overflow menu invokes rescan_songs with artist songs, not full library scan", async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_artist") {
        return Promise.resolve([
          {
            id: 10,
            title: "Song 1",
            artist: "Shania Twain",
            genre: "Country",
            length_nanosec: 180_000_000_000,
          } as any,
          {
            id: 11,
            title: "Song 2",
            artist: "Shania Twain",
            genre: "Pop",
            length_nanosec: 200_000_000_000,
          } as any,
        ]);
      }
      if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile") return Promise.resolve(null as any);
      if (cmd === "rescan_songs") return Promise.resolve();
      if (cmd === "get_extended_artwork_for_artist") return Promise.resolve({} as any);
      return Promise.resolve();
    });

    const startScanSpy = vi.spyOn(collectionStore, "startScan");
    const refreshLibrarySpy = vi
      .spyOn(collectionStore, "refreshLibrary")
      .mockResolvedValue(undefined as any);

    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
    await new Promise((resolve) => setTimeout(resolve, 50));

    const moreBtn = screen.getByTitle("More actions");
    await fireEvent.click(moreBtn);

    const refreshBtn = screen.getByText("Refresh artist");
    expect(refreshBtn).toBeTruthy();
    await fireEvent.click(refreshBtn);

    expect(invokeMock).toHaveBeenCalledWith("rescan_songs", { songIds: [10, 11] });
    expect(refreshLibrarySpy).toHaveBeenCalled();
    expect(startScanSpy).not.toHaveBeenCalled();
  });

  it("never renders embedded genre chips in the header, even with multi-value genres", async () => {
    // The header used to mirror each song's embedded genre as its own chip
    // row, but that's redundant with the Genres page and every album/song
    // beneath this artist -- the header now shows curated artist-only tags
    // only, so with no artist profile there's nothing to show here at all.
    collectionStore.artistProfiles = {};
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_artist") {
        return Promise.resolve([
          {
            id: 1,
            title: "Song 1",
            artist: "Shania Twain",
            genre: "Country; Pop",
            length_nanosec: 180_000_000_000,
          } as any,
          {
            id: 2,
            title: "Song 2",
            artist: "Shania Twain",
            genre: "Country; Rock",
            length_nanosec: 200_000_000_000,
          } as any,
        ]);
      }
      if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile") return Promise.resolve(null as any);
      return Promise.resolve();
    });

    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    const songsText = await screen.findByText(/2 songs/i);
    expect(songsText).toBeTruthy();

    expect(screen.queryByTitle("Browse Country")).toBeNull();
    expect(screen.queryByTitle("Browse Pop")).toBeNull();
    expect(screen.queryByTitle("Browse Rock")).toBeNull();
  });

  it("shows only artist-only curated tags in the header, hiding ones that duplicate an embedded genre", async () => {
    collectionStore.artistProfiles = {
      "shania twain": {
        artist_key: "Shania Twain",
        website: "https://www.shaniatwain.com",
        tags: ["Country Pop", "Canadian"],
        social_links: [],
      },
    };
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_artist") {
        return Promise.resolve([
          {
            id: 1,
            title: "Song 1",
            artist: "Shania Twain",
            genre: "Country; Canadian; Pop",
            length_nanosec: 180_000_000_000,
          } as any,
        ]);
      }
      if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile") {
        return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
      }
      if (cmd === "get_tags_overview") {
        // "Canadian" is a real genre elsewhere in the library, even though
        // it isn't part of the mocked getter above -- the filter checks
        // against every genre in the library, not just this artist's songs.
        return Promise.resolve({
          tags: [
            { name: "Country", song_count: 1 },
            { name: "Pop", song_count: 1 },
            { name: "Canadian", song_count: 5 },
          ],
          graph: [],
          no_genre_count: 0,
        });
      }
      return Promise.resolve();
    });
    // The store already loaded the empty fixture list when it was imported.
    await tagsStore.load();

    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    // "Country Pop" isn't an embedded genre, so it's artist-only and shown.
    expect(await screen.findByTitle('Filter artists tagged "Country Pop"')).toBeTruthy();

    // "Canadian" duplicates a genre elsewhere in the library, so it's
    // excluded from the header once the global tag list has loaded.
    await waitFor(() => {
      expect(screen.queryByTitle('Filter artists tagged "Canadian"')).toBeNull();
    });

    // Embedded file genres never render here -- that's the Genres page's job.
    expect(screen.queryByTitle("Browse Country")).toBeNull();
    expect(screen.queryByTitle("Browse Pop")).toBeNull();

    // Clicking the artist-only tag sets artist-tag search query
    const curatedTag = screen.getByTitle('Filter artists tagged "Country Pop"');
    await fireEvent.click(curatedTag);
    expect(collectionStore.searchQuery).toBe("artist-tag:Country Pop");
    expect(navigationStore.activeTab).toBe("collection");
    expect(navigationStore.activeSubTab).toBe("artists");
  });

  it("shows every artist-only tag chip with no overflow limit when an artist has many", async () => {
    // Regression test: header chips used to cap at 4 with a "+N" overflow
    // badge (#817) -- there's room to show them all, so that cap was removed.
    collectionStore.artistProfiles = {
      nightwish: {
        artist_key: "Nightwish",
        tags: [
          "Symphonic Metal",
          "Gothic Metal",
          "Power Metal",
          "Heavy Metal",
          "Pop Rock",
          "Finnish",
        ],
        social_links: [],
      },
    };
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation((cmd: string, args?: any) => {
      if (cmd === "get_songs_by_artist") {
        return Promise.resolve([
          {
            id: 1,
            title: "Song 1",
            artist: "Nightwish",
            genre: "Metal",
            length_nanosec: 180_000_000_000,
          } as any,
        ]);
      }
      if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile")
        return Promise.resolve(collectionStore.artistProfiles["nightwish"]);
      return Promise.resolve();
    });

    render(ArtistDetailView, { props: { artistName: "Nightwish" } });

    expect(await screen.findByTitle('Filter artists tagged "Gothic Metal"')).toBeTruthy();
    expect(screen.getByTitle('Filter artists tagged "Heavy Metal"')).toBeTruthy();
    expect(screen.getByTitle('Filter artists tagged "Symphonic Metal"')).toBeTruthy();
    expect(screen.getByTitle('Filter artists tagged "Pop Rock"')).toBeTruthy();
    expect(screen.getByTitle('Filter artists tagged "Power Metal"')).toBeTruthy();
    expect(screen.getByTitle('Filter artists tagged "Finnish"')).toBeTruthy();
    expect(screen.queryByText("+2")).toBeNull();
  });

  describe("extended artist artwork (#98/#761)", () => {
    it("renders a discovered band logo beside the portrait while keeping the text heading", async () => {
      const invokeMock = vi.mocked(invoke);
      invokeMock.mockImplementation((cmd: string, args?: any) => {
        if (cmd === "get_songs_by_artist") return Promise.resolve([SONG] as any);
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile") {
          return Promise.resolve({
            artist_key: args?.artist || "Shania Twain",
            website: "https://www.shaniatwain.com",
            tags: [],
            social_links: [],
            bio: null,
          });
        }
        if (cmd === "get_extended_artwork_for_artist") {
          return Promise.resolve({
            count: 2,
            primary_uri: null,
            artist_portrait_uri: "luminous-art://local/C:/Music/Shania Twain/artist.jpg",
            band_logo_uri: "luminous-art://local/C:/Music/Shania Twain/logo.png",
            fanart_uri: null,
            items: [],
          });
        }
        return Promise.resolve();
      });

      render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

      await waitFor(() => {
        expect(document.querySelector('img[src*="logo.png"]')).toBeTruthy();
      });
      expect(await screen.findByAltText("Shania Twain")).toBeTruthy(); // portrait
      expect(screen.getByRole("heading", { name: "Shania Twain" })).toBeTruthy();
    });

    it("shows the text heading when no band logo was discovered", async () => {
      render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

      expect(await screen.findByRole("heading", { name: "Shania Twain" })).toBeTruthy();
    });
  });

  describe("collapsed header and enrichment", () => {
    it("hides the tags while keeping action buttons visible when detail header is collapsed", async () => {
      const originalHeight = windowLayoutStore.viewportHeight;
      try {
        // Set viewportHeight to less than HEIGHT_BREAKPOINT_SHORT_PX (600)
        windowLayoutStore.viewportHeight = 500;
        expect(windowLayoutStore.isDetailHeaderCollapsed).toBe(true);

        render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
        await new Promise((resolve) => setTimeout(resolve, 50));

        // Action buttons remain visible
        expect(screen.getByRole("button", { name: /^Play$/i })).toBeTruthy();
        expect(screen.getByTitle("More actions")).toBeTruthy();

        // Artist name, tags, and bio profile section are hidden
        expect(screen.queryByText("Shania Twain")).toBeNull();
        expect(screen.queryByText("country")).toBeNull();
        expect(screen.queryByText("canadian")).toBeNull();
        expect(screen.queryByText("pop")).toBeNull();
        expect(screen.queryByText("Canadian music icon")).toBeNull();
        expect(screen.queryByText("LINKS")).toBeNull();
      } finally {
        windowLayoutStore.viewportHeight = originalHeight;
      }
    });

    it("auto-fetches artist info, summary, and image on visit when flags are not set and context enrichment is enabled (#1143)", async () => {
      const invokeMock = vi.mocked(invoke);
      collectionStore.artistProfiles = {
        "shania twain": {
          artist_key: "Shania Twain",
          tags: [],
          social_links: [],
          details_fetched: false,
          image_fetched: false,
        },
      };

      invokeMock.mockImplementation((cmd: string, args?: any) => {
        if (cmd === "get_songs_by_artist") {
          return Promise.resolve([
            {
              id: 1,
              title: "Man! I Feel Like a Woman!",
              artist: "Shania Twain",
              musicbrainz_artist_id: "mbid-123",
            } as any,
          ]);
        }
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
        if (cmd === "retrieve_artist_details") return Promise.resolve({ added_count: 2 });
        if (cmd === "get_song_context")
          return Promise.resolve({ wikipedia_extract: "Bio summary" });
        if (cmd === "retrieve_artist_image") {
          return Promise.resolve({
            uri: "luminous-art://shania.jpg",
            source: "fanart",
            logo_uri: null,
            background_uri: null,
            profile: {
              ...collectionStore.artistProfiles["shania twain"],
              image_fetched: true,
              logo_fetched: true,
              background_fetched: true,
              tags: [],
              social_links: [],
            },
          });
        }
        return Promise.resolve();
      });

      render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
      await waitFor(() => {
        expect(invokeMock).toHaveBeenCalledWith(
          "retrieve_artist_details",
          expect.objectContaining({ artist: "Shania Twain" }),
        );
        expect(invokeMock).toHaveBeenCalledWith(
          "retrieve_artist_image",
          expect.objectContaining({ artist: "Shania Twain" }),
        );
      });
    });

    it("does not auto-fetch artist info or images when details and every image type are already fetched (#1143)", async () => {
      const invokeMock = vi.mocked(invoke);
      invokeMock.mockClear();
      collectionStore.artistProfiles = {
        "shania twain": {
          artist_key: "Shania Twain",
          tags: [],
          social_links: [],
          details_fetched: true,
          image_fetched: true,
          logo_fetched: true,
          background_fetched: true,
        },
      };

      invokeMock.mockImplementation((cmd: string, args?: any) => {
        if (cmd === "get_songs_by_artist") {
          return Promise.resolve([
            {
              id: 1,
              title: "Man! I Feel Like a Woman!",
              artist: "Shania Twain",
              musicbrainz_artist_id: "mbid-123",
            } as any,
          ]);
        }
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
        return Promise.resolve();
      });

      render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
      await new Promise((resolve) => setTimeout(resolve, 50));

      expect(invokeMock).not.toHaveBeenCalledWith("retrieve_artist_details", expect.anything());
      expect(invokeMock).not.toHaveBeenCalledWith("retrieve_artist_image", expect.anything());
    });
    it("backfills only the missing image types, without re-fetching details, when details are already fetched (#1276)", async () => {
      const invokeMock = vi.mocked(invoke);
      invokeMock.mockClear();
      collectionStore.artistProfiles = {
        "shania twain": {
          artist_key: "Shania Twain",
          tags: [],
          social_links: [],
          details_fetched: true,
          image_fetched: true,
          logo_fetched: false,
          background_fetched: false,
        },
      };

      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "get_songs_by_artist") {
          return Promise.resolve([
            {
              id: 1,
              title: "Man! I Feel Like a Woman!",
              artist: "Shania Twain",
              musicbrainz_artist_id: "mbid-123",
            } as any,
          ]);
        }
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
        if (cmd === "retrieve_artist_image") {
          return Promise.resolve({
            uri: null,
            source: null,
            logo_uri: "luminous-art://shania_logo.png",
            background_uri: null,
            profile: {
              ...collectionStore.artistProfiles["shania twain"],
              logo_fetched: true,
              background_fetched: true,
              tags: [],
              social_links: [],
              fetched_logo_filename: "shania_logo.png",
            },
          });
        }
        return Promise.resolve();
      });

      render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
      await waitFor(() => {
        expect(invokeMock).toHaveBeenCalledWith(
          "retrieve_artist_image",
          expect.objectContaining({ artist: "Shania Twain", onlyMissing: true }),
        );
      });
      expect(invokeMock).not.toHaveBeenCalledWith("retrieve_artist_details", expect.anything());
    });

    it("does not backfill the logo or background while they're turned off (#1276)", async () => {
      const invokeMock = vi.mocked(invoke);
      invokeMock.mockClear();
      prefs.fanartFetchLogo = false;
      prefs.fanartFetchBackground = false;
      collectionStore.artistProfiles = {
        "shania twain": {
          artist_key: "Shania Twain",
          tags: [],
          social_links: [],
          details_fetched: true,
          image_fetched: true,
          logo_fetched: false,
          background_fetched: false,
        },
      };

      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "get_songs_by_artist") {
          return Promise.resolve([
            {
              id: 1,
              title: "Man! I Feel Like a Woman!",
              artist: "Shania Twain",
              musicbrainz_artist_id: "mbid-123",
            } as any,
          ]);
        }
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        if (cmd === "is_context_enrichment_enabled") return Promise.resolve(true);
        return Promise.resolve();
      });

      try {
        render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
        await new Promise((resolve) => setTimeout(resolve, 50));
        expect(invokeMock).not.toHaveBeenCalledWith("retrieve_artist_image", expect.anything());
      } finally {
        prefs.fanartFetchLogo = true;
        prefs.fanartFetchBackground = true;
      }
    });

    it("lays album cards out in a responsive grid, each filling its cell", async () => {
      collectionStore.albums = [
        {
          album: "Come On Over",
          artist: "Shania Twain",
          year: 1997,
          track_count: 16,
          disc_count: 1,
          art_embedded: false,
          art_automatic: null,
          art_manual: null,
          rating: -1,
          total_duration_nanosec: 3_600_000_000_000,
        },
      ];

      const invokeMock = vi.mocked(invoke);
      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "get_songs_by_artist") {
          return Promise.resolve([
            {
              id: 1,
              title: "Man! I Feel Like a Woman!",
              album: "Come On Over",
              artist: "Shania Twain",
              length_nanosec: 240_000_000_000,
            } as any,
          ]);
        }
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        return Promise.resolve();
      });

      const { findByText } = render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
      const albumTitle = await findByText("Come On Over");
      const card = albumTitle.closest(".w-full.bg-brand-sidebar");
      expect(card).toBeTruthy();
      expect(card!.closest("[data-testid=card-section-grid]")).toBeTruthy();
    });

    it("shows one Cards/Rows toggle that switches every release section to rows", async () => {
      const release = {
        artist: "Shania Twain",
        year: 1997,
        disc_count: 1,
        art_embedded: false,
        art_automatic: null,
        art_manual: null,
        rating: -1,
      };
      collectionStore.albums = [
        {
          ...release,
          album: "Come On Over",
          track_count: 16,
          total_duration_nanosec: 3_600_000_000_000,
        },
        {
          ...release,
          album: "Short Cuts",
          track_count: 5,
          total_duration_nanosec: 1_200_000_000_000,
        },
      ];
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === "get_songs_by_artist") return Promise.resolve([SONG] as any);
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        return Promise.resolve();
      });
      const setMode = vi.spyOn(prefs, "setArtistReleasesViewMode").mockImplementation(() => {});
      prefs.artistReleasesViewMode = "rows";

      try {
        const { findByText, getAllByRole, container } = render(ArtistDetailView, {
          props: { artistName: "Shania Twain" },
        });
        await findByText("Come On Over");
        await findByText("Short Cuts");

        const grids = container.querySelectorAll("[data-testid=card-section-grid]");
        expect(grids).toHaveLength(2);
        grids.forEach((grid) => expect(grid.className).toContain("minmax(280px,1fr)"));

        const toggles = getAllByRole("button", { name: "Card view" });
        expect(toggles).toHaveLength(1);
        await fireEvent.click(toggles[0]);
        expect(setMode).toHaveBeenCalledWith("cards");
      } finally {
        prefs.artistReleasesViewMode = "cards";
      }
    });

    it("renders an independent view-mode toggle on Playlists featuring when releases are present", async () => {
      const release = {
        artist: "Shania Twain",
        year: 1997,
        art_embedded: false,
        art_automatic: null,
        art_manual: null,
        rating: -1,
      };
      collectionStore.albums = [
        {
          ...release,
          album: "Come On Over",
          track_count: 16,
          disc_count: 1,
          total_duration_nanosec: 3_600_000_000_000,
        },
      ];
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === "get_songs_by_artist") return Promise.resolve([SONG] as any);
        if (cmd === "get_playlists_by_artist")
          return Promise.resolve([
            {
              id: 77,
              name: "Country Hits",
              kind: "custom",
              track_count: 12,
              is_queue: false,
              dynamic_enabled: false,
            },
          ] as any);
        if (cmd === "get_playlist_tracks") return Promise.resolve([] as any);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        return Promise.resolve();
      });
      const setReleasesMode = vi
        .spyOn(prefs, "setArtistReleasesViewMode")
        .mockImplementation(() => {});
      const setPlaylistsMode = vi
        .spyOn(prefs, "setArtistPlaylistsViewMode")
        .mockImplementation(() => {});
      prefs.artistReleasesViewMode = "cards";
      prefs.artistPlaylistsViewMode = "rows";

      try {
        const { findByText, getAllByRole, container } = render(ArtistDetailView, {
          props: { artistName: "Shania Twain" },
        });
        await findByText("Come On Over");
        await findByText("Country Hits");

        const grids = container.querySelectorAll("[data-testid=card-section-grid]");
        expect(grids).toHaveLength(2);
        // Releases stay in cards grid; playlists use rows grid independently.
        expect(grids[0].className).not.toContain("minmax(280px,1fr)");
        expect(grids[1].className).toContain("minmax(280px,1fr)");

        const cardToggles = getAllByRole("button", { name: "Card view" });
        expect(cardToggles).toHaveLength(2);
        await fireEvent.click(cardToggles[1]);
        expect(setPlaylistsMode).toHaveBeenCalledWith("cards");
        expect(setReleasesMode).not.toHaveBeenCalled();

        const rowToggles = getAllByRole("button", { name: "Row view" });
        expect(rowToggles).toHaveLength(2);
        await fireEvent.click(rowToggles[0]);
        expect(setReleasesMode).toHaveBeenCalledWith("rows");
        expect(setPlaylistsMode).toHaveBeenCalledTimes(1);
      } finally {
        prefs.artistReleasesViewMode = "cards";
        prefs.artistPlaylistsViewMode = "cards";
        setReleasesMode.mockRestore();
        setPlaylistsMode.mockRestore();
      }
    });

    it("renders multi-disc albums in the Albums section with disc icons and no Sets section", async () => {
      const release = {
        artist: "Shania Twain",
        year: 1997,
        art_embedded: false,
        art_automatic: null,
        art_manual: null,
        rating: -1,
      };
      collectionStore.albums = [
        {
          ...release,
          album: "Up! (2-Disc)",
          track_count: 38,
          disc_count: 2,
          total_duration_nanosec: 5_400_000_000_000,
        },
        {
          ...release,
          album: "Come On Over",
          track_count: 16,
          disc_count: 1,
          total_duration_nanosec: 3_600_000_000_000,
        },
      ];
      vi.mocked(invoke).mockImplementation((cmd: string) => {
        if (cmd === "get_songs_by_artist") return Promise.resolve([SONG] as any);
        if (cmd === "get_playlists_by_artist") return Promise.resolve([]);
        if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
        if (cmd === "get_artist_profile")
          return Promise.resolve(collectionStore.artistProfiles["shania twain"]);
        return Promise.resolve();
      });

      const { findByText, queryByText, getByTestId } = render(ArtistDetailView, {
        props: { artistName: "Shania Twain" },
      });

      await findByText("Albums (2)");
      await findByText("Up! (2-Disc)");
      await findByText("Come On Over");
      expect(queryByText(/Sets \(/)).toBeNull();
      expect(getByTestId("box-set-disc-icons")).toBeInTheDocument();
    });
  });

  it("lets the artist title column expand into available header space without max-w-xl (#2121)", () => {
    const longArtist = "The Very Long Orchestral Ensemble of Northern Symphonies";
    const { getByRole } = render(ArtistDetailView, {
      props: { artistName: longArtist },
    });
    const heading = getByRole("heading", { level: 1, name: longArtist });
    expect(heading).toHaveAttribute("title", longArtist);
    const infoColumn = heading.parentElement;
    expect(infoColumn).not.toBeNull();
    expect(infoColumn!.className).toContain("flex-1");
    expect(infoColumn!.className).toContain("min-w-0");
    expect(infoColumn!.className).not.toContain("max-w-xl");
  });

  it("lists playlists featuring the artist in Playlists-view order: own first, then auto (#2145)", async () => {
    const base = { created: 0, updated: 0, track_count: 3, is_queue: false };
    const rows = [
      {
        ...base,
        id: 1,
        name: "Rock",
        dynamic_enabled: true,
        dynamic_spec: "tag:Rock",
        is_system: true,
        kind: "system_auto",
      },
      { ...base, id: 2, name: "Zed Mix", dynamic_enabled: false, kind: "custom" },
      { ...base, id: 3, name: "Alpha Mix", dynamic_enabled: false, kind: "custom" },
    ];
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_artist") return Promise.resolve([SONG]);
      if (cmd === "get_playlists_by_artist") return Promise.resolve(rows);
      if (cmd === "get_playlist_tracks") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile") return Promise.resolve(null as any);
      return Promise.resolve();
    });

    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
    const [alpha, zed, rock] = await Promise.all(
      ["Alpha Mix", "Zed Mix", "Rock"].map((n) => screen.findByText(n)),
    );
    const before = (a: Node, b: Node) =>
      Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(before(alpha, zed)).toBe(true);
    expect(before(zed, rock)).toBe(true);
  });

  it("limits Playlists featuring on artist pages to 8 playlists (#2460)", async () => {
    const base = {
      is_queue: false,
      track_count: 3,
      created: 1700000000,
      updated: 1700000000,
      dynamic_enabled: false,
      kind: "custom" as const,
    };
    const rows = Array.from({ length: 10 }, (_, idx) => ({
      ...base,
      id: idx + 1,
      name: `Playlist ${String(idx + 1).padStart(2, "0")}`,
    }));
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === "get_songs_by_artist") return Promise.resolve([SONG]);
      if (cmd === "get_playlists_by_artist") return Promise.resolve(rows);
      if (cmd === "get_playlist_tracks") return Promise.resolve([]);
      if (cmd === "get_compilations_by_artist") return Promise.resolve([]);
      if (cmd === "get_artist_profile") return Promise.resolve(null as any);
      return Promise.resolve();
    });

    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
    expect(await screen.findByText("Playlist 01")).toBeTruthy();
    expect(screen.getByText("Playlist 08")).toBeTruthy();
    expect(screen.queryByText("Playlist 09")).toBeNull();
    expect(screen.queryByText("Playlist 10")).toBeNull();
  });
});

describe("ArtistDetailView - top bar search (#3196)", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    collectionStore.searchQuery = "";
    navigationStore.selectedArtistName = "Shania Twain";
  });

  afterEach(() => {
    collectionStore.searchQuery = "";
  });

  it("stays on the artist and offers to reset when nothing matches", async () => {
    render(ArtistDetailView, { props: { artistName: "Shania Twain" } });

    await collectionStore.search("zzz");

    const reset = await screen.findByRole("button", { name: /Reset search/ });
    expect(navigationStore.selectedArtistName).toBe("Shania Twain");

    await fireEvent.click(reset);
    expect(collectionStore.searchQuery).toBe("");
  });

  it("does not judge the next artist by the previous artist's tracks", async () => {
    const enrichment = vi.spyOn(collectionStore, "isContextEnrichmentEnabled");
    enrichment.mockResolvedValue(false);
    prefs.onlineEnabled = true;
    collectionStore.artistProfiles["shania twain"] = {
      artist_key: "Shania Twain",
      details_fetched: true,
      image_fetched: true,
      logo_fetched: true,
      background_fetched: true,
      tags: [],
      social_links: [],
    };
    const answer = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation((cmd: string, args?: any) => {
      if (cmd !== "get_songs_by_artist") return answer(cmd, args);
      // The second artist's tracks never arrive.
      return args.artist === "Shania Twain"
        ? Promise.resolve([{ ...SONG, musicbrainz_artist_id: "mbid-1" }])
        : new Promise(() => {});
    });

    const view = render(ArtistDetailView, { props: { artistName: "Shania Twain" } });
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("get_songs_by_artist", expect.anything()),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    await view.rerender({ artistName: "Someone Else" });
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(enrichment).not.toHaveBeenCalled();
    vi.mocked(invoke).mockImplementation(answer);
    enrichment.mockRestore();
  });
});
