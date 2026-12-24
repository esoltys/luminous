import { describe, it, expect, afterEach, vi } from "vitest";
import {
  getArtistCoverStack,
  songsToCoverStack,
  resolveArtistPortraitUrl,
  resolveArtistLogoUrl,
  resolveArtistBackgroundUrl,
  coverRequestUrl,
  isArtTooLowResolution,
  type CoverSource,
  stationLogoPlacement,
} from "./covers";
import { prefs } from "../stores/prefs.svelte";

describe("getArtistCoverStack", () => {
  it("prefers real album art, front cover first", () => {
    const result = getArtistCoverStack(
      [
        { sample_song_id: 1, art_manual: null, art_automatic: null, art_embedded: false },
        { sample_song_id: 2, art_manual: "covers/b.jpg", art_automatic: null, art_embedded: false },
      ],
      [],
    );

    expect(result).toEqual([
      { songId: 2, artEmbedded: false, artAutomatic: null, artManual: "covers/b.jpg" },
    ]);
  });

  it("falls back to song covers when no album has art", () => {
    const result = getArtistCoverStack(
      [{ sample_song_id: 1, art_manual: null, art_automatic: null, art_embedded: false }],
      [{ id: 10, art_manual: "covers/song.jpg", art_automatic: null, art_embedded: false }],
    );

    expect(result).toEqual(
      songsToCoverStack([
        { id: 10, art_manual: "covers/song.jpg", art_automatic: null, art_embedded: false },
      ]),
    );
  });

  it("returns an empty array when the artist has no art anywhere", () => {
    expect(getArtistCoverStack([], [])).toEqual([]);
  });

  it("falls back to albums with sample_song_id when neither albums nor songs have pre-populated art (#1823)", () => {
    const result = getArtistCoverStack(
      [
        { sample_song_id: 42, art_manual: null, art_automatic: null, art_embedded: false },
        { sample_song_id: 43, art_manual: null, art_automatic: null, art_embedded: false },
      ],
      [
        {
          id: 42,
          album: "WebDAV Album 1",
          art_manual: null,
          art_automatic: null,
          art_embedded: false,
        },
      ],
    );

    expect(result).toHaveLength(2);
    expect(result).toEqual(
      expect.arrayContaining([
        { songId: 42, artEmbedded: false, artAutomatic: null, artManual: null },
        { songId: 43, artEmbedded: false, artAutomatic: null, artManual: null },
      ]),
    );
  });

  it("deduplicates coverless WebDAV songs by album in songsToCoverStack (#1823)", () => {
    const result = songsToCoverStack([
      { id: 1, album: "Album One", art_manual: null, art_automatic: null, art_embedded: false },
      { id: 2, album: "album one", art_manual: null, art_automatic: null, art_embedded: false },
      { id: 3, album: "Album Two", art_manual: null, art_automatic: null, art_embedded: false },
      {
        id: 4,
        album: "Album Three",
        art_manual: null,
        art_automatic: null,
        art_embedded: false,
        art_unset: true,
      },
    ]);

    expect(result).toHaveLength(2);
    expect(result.some((r) => r.songId === 1 || r.songId === 2)).toBe(true);
    expect(result.some((r) => r.songId === 3)).toBe(true);
    expect(result.some((r) => r.songId === 4)).toBe(false);
  });

  it("skips coverless live radio stations in songsToCoverStack so mosaics only use station artwork", () => {
    const result = songsToCoverStack([
      {
        id: 10,
        path: "radio://uuid-1",
        source: "radio_browser",
        isLive: true,
        art_manual: null,
        art_automatic: "https://example.com/logo1.png",
        art_embedded: false,
      },
      {
        id: 11,
        path: "radio://uuid-2",
        source: "radio_browser",
        isLive: true,
        art_manual: null,
        art_automatic: null,
        art_embedded: false,
      },
      {
        id: 12,
        path: "radio://uuid-3",
        source: "radio_browser",
        isLive: true,
        art_manual: "null",
        art_automatic: "   ",
        art_embedded: false,
      },
    ]);

    expect(result).toEqual([
      {
        seed: "song:10",
        songId: 10,
        artEmbedded: false,
        artAutomatic: "https://example.com/logo1.png",
        artManual: null,
        contain: true,
      },
    ]);
  });

  it("randomizes songsToCoverStack across seeds while staying stable within a session (#2530)", () => {
    const songs = Array.from({ length: 20 }, (_, i) => ({
      id: i + 1,
      album: `Album ${i + 1}`,
      art_manual: `covers/${i + 1}.jpg`,
      art_automatic: null,
      art_embedded: false,
    }));

    // Stable across repeated calls without explicit seed (same session)
    expect(songsToCoverStack(songs)).toEqual(songsToCoverStack(songs));

    // Different seeds produce different front covers
    const frontCovers = new Set(
      [1, 2, 3, 4, 5, 6, 7, 8].map((seed) => songsToCoverStack(songs, 6, seed)[0].artManual),
    );
    expect(frontCovers.size).toBeGreaterThan(1);
  });

  it("finds known-art covers even when sparse in a large list beyond the probe limit (#2530)", () => {
    const songs: CoverSource[] = Array.from({ length: 300 }, (_, i) => ({
      id: i + 1,
      album: "Coverless Album",
      art_manual: null,
      art_automatic: null,
      art_embedded: false,
    }));
    songs[250] = {
      id: 251,
      album: "Rare Art Album",
      art_manual: "covers/rare.jpg",
      art_automatic: null,
      art_embedded: false,
    };

    const result = songsToCoverStack(songs, 6, 42);
    expect(result).toHaveLength(2);
    expect(result[0].artManual).toBe("covers/rare.jpg");
  });

  it("deduplicates multi-disc albums with per-disc folder art in songsToCoverStack (#2899)", () => {
    const result = songsToCoverStack([
      {
        id: 1,
        album: "Lost Weekend",
        album_artist: "Phoebe Bridgers",
        art_manual: null,
        art_automatic: "file:///Music/Phoebe Bridgers/Lost Weekend/Disc 1/cover.jpg",
        art_embedded: false,
      },
      {
        id: 2,
        album: "Lost Weekend",
        album_artist: "Phoebe Bridgers",
        art_manual: null,
        art_automatic: "file:///Music/Phoebe Bridgers/Lost Weekend/Disc 2/cover.jpg",
        art_embedded: false,
      },
      {
        id: 3,
        album: "Another Album",
        album_artist: "Other Artist",
        art_manual: null,
        art_automatic: "file:///Music/Other Artist/Another Album/cover.jpg",
        art_embedded: false,
      },
    ]);

    expect(result).toHaveLength(2);
    expect(result.filter((c) => c.songId === 1 || c.songId === 2)).toHaveLength(1);
    expect(result.some((c) => c.songId === 3)).toBe(true);
  });

  it("deduplicates tracks from the same album with per-track embedded art in songsToCoverStack (#2899)", () => {
    const result = songsToCoverStack([
      {
        id: 10,
        album: "Lost Weekend",
        artist: "Phoebe Bridgers",
        art_manual: null,
        art_automatic: null,
        art_embedded: true,
      },
      {
        id: 11,
        album: "Lost Weekend",
        artist: "Phoebe Bridgers",
        art_manual: null,
        art_automatic: null,
        art_embedded: true,
      },
      {
        id: 12,
        album: "Different Record",
        artist: "Other Artist",
        art_manual: null,
        art_automatic: null,
        art_embedded: true,
      },
    ]);

    expect(result).toHaveLength(2);
    expect(result.filter((c) => c.songId === 10 || c.songId === 11)).toHaveLength(1);
    expect(result.some((c) => c.songId === 12)).toBe(true);
  });

  it("keeps distinct artists with the same album title in songsToCoverStack (#2899)", () => {
    const result = songsToCoverStack([
      {
        id: 20,
        album: "Greatest Hits",
        album_artist: "Artist A",
        art_manual: null,
        art_automatic: null,
        art_embedded: true,
      },
      {
        id: 21,
        album: "Greatest Hits",
        album_artist: "Artist B",
        art_manual: null,
        art_automatic: null,
        art_embedded: true,
      },
    ]);

    expect(result).toHaveLength(2);
  });

  it("randomizes getArtistCoverStack across seeds and keeps max=1 aligned with max=6 (#2530)", () => {
    const albums = Array.from({ length: 10 }, (_, i) => ({
      sample_song_id: i + 1,
      art_manual: `covers/album-${i + 1}.jpg`,
      art_automatic: null,
      art_embedded: false,
    }));

    expect(getArtistCoverStack(albums, [], 1)[0]).toEqual(getArtistCoverStack(albums, [], 6)[0]);

    const frontCovers = new Set(
      [10, 20, 30, 40, 50].map((seed) => getArtistCoverStack(albums, [], 6, seed)[0].artManual),
    );
    expect(frontCovers.size).toBeGreaterThan(1);
  });
});

describe("artist image resolvers (#1276)", () => {
  afterEach(() => {
    prefs.fanartFetchPhoto = true;
    prefs.fanartFetchLogo = true;
    prefs.fanartFetchBackground = true;
  });

  it("shows a fetched photo, logo and background by default", () => {
    expect(resolveArtistPortraitUrl(null, "abc.jpg")).toContain("abc.jpg");
    expect(resolveArtistLogoUrl(null, "abc.jpg")).toContain("abc.jpg");
    expect(resolveArtistBackgroundUrl(null, "abc.jpg")).toContain("abc.jpg");
  });

  const cases = [
    { name: "photo", resolve: resolveArtistPortraitUrl, pref: "fanartFetchPhoto" },
    { name: "logo", resolve: resolveArtistLogoUrl, pref: "fanartFetchLogo" },
    { name: "background", resolve: resolveArtistBackgroundUrl, pref: "fanartFetchBackground" },
  ] as const;

  for (const { name, resolve, pref } of cases) {
    it(`shows a fetched ${name} when no local file exists and its type is on`, () => {
      prefs[pref] = true;
      expect(resolve(null, "abc.jpg")).toContain("abc.jpg");
    });

    it(`prefers a local ${name} file over a fetched one`, () => {
      prefs[pref] = true;
      const url = resolve("C:/Music/Artist/local.jpg", "abc.jpg");
      expect(url).toContain("local.jpg");
      expect(url).not.toContain("abc.jpg");
    });

    it(`hides a fetched ${name} but keeps a local one when its type is turned off`, () => {
      prefs[pref] = false;
      expect(resolve(null, "abc.jpg")).toBeNull();
      expect(resolve("C:/Music/Artist/local.jpg", "abc.jpg")).toContain("local.jpg");
    });
  }
});

describe("coverRequestUrl sizing (#1528)", () => {
  it("picks the smallest card-sized copy that covers the box, on both URL forms", () => {
    const url = "http://luminous-art.localhost/album-1.jpg";
    expect(coverRequestUrl(url, { devicePixels: 72 })).toBe(`${url}?w=256`);
    expect(coverRequestUrl(url, { devicePixels: 256 })).toBe(`${url}?w=256`);
    expect(coverRequestUrl(url, { devicePixels: 360 })).toBe(`${url}?w=384`);
    expect(coverRequestUrl("luminous-art://album-1.jpg", { devicePixels: 300 })).toBe(
      "luminous-art://album-1.jpg?w=384",
    );
  });

  it("uses the unsized copy for a box bigger than the largest, or one not measured", () => {
    const url = "http://luminous-art.localhost/album-1.jpg";
    expect(coverRequestUrl(url, { devicePixels: 385 })).toBe(url);
    expect(coverRequestUrl(url, { devicePixels: 0 })).toBe(url);
  });

  it("sizes a folder-art thumbnail", () => {
    const url = "http://luminous-art.localhost/thumb/D%3A%2FMusic%2Fcover.jpg";
    expect(coverRequestUrl(url, { devicePixels: 200 })).toBe(`${url}?w=256`);
  });

  it("leaves originals, remote and mock URLs alone", () => {
    for (const url of [
      "http://luminous-art.localhost/local/D%3A%2Fcover.jpg",
      "luminous-art://embedded/album-1.jpg/D%3A%2Fsong.flac",
      "https://is1-ssl.mzstatic.com/image/600x600.jpg",
      "/covers/album-1.jpg",
    ]) {
      expect(coverRequestUrl(url, { devicePixels: 200 })).toBe(url);
    }
  });
});

describe("coverRequestUrl versioning (#1755)", () => {
  it("adds the version alone or after the size", () => {
    expect(coverRequestUrl("luminous-art://album-1.jpg", { version: 3 })).toBe(
      "luminous-art://album-1.jpg?v=3",
    );
    expect(
      coverRequestUrl("http://luminous-art.localhost/album-1.jpg", {
        devicePixels: 200,
        version: 2,
      }),
    ).toBe("http://luminous-art.localhost/album-1.jpg?w=256&v=2");
  });

  it("versions originals it doesn't size", () => {
    expect(
      coverRequestUrl("luminous-art://local/D%3A%2Fcover.jpg", { devicePixels: 200, version: 1 }),
    ).toBe("luminous-art://local/D%3A%2Fcover.jpg?v=1");
  });

  it("starts the query after a folder-art path that holds a literal ?", () => {
    expect(coverRequestUrl("luminous-art://thumb/a?b.jpg", { devicePixels: 200, version: 1 })).toBe(
      "luminous-art://thumb/a?b.jpg?v=1",
    );
  });

  it("leaves URLs alone at version 0, and remote or mock URLs always", () => {
    expect(coverRequestUrl("luminous-art://album-1.jpg", { version: 0 })).toBe(
      "luminous-art://album-1.jpg",
    );
    expect(coverRequestUrl("https://is1-ssl.mzstatic.com/image/600x600.jpg", { version: 4 })).toBe(
      "https://is1-ssl.mzstatic.com/image/600x600.jpg",
    );
    expect(coverRequestUrl("/covers/album-1.jpg", { version: 4 })).toBe("/covers/album-1.jpg");
  });
});

describe("isArtTooLowResolution (#2713)", () => {
  function mockImg(
    naturalWidth: number,
    naturalHeight: number,
    clientWidth = 0,
    clientHeight = 0,
  ): HTMLImageElement {
    return {
      naturalWidth,
      naturalHeight,
      clientWidth,
      clientHeight,
    } as HTMLImageElement;
  }

  it("rejects zero-sized and sub-16px images even before layout", () => {
    expect(isArtTooLowResolution(mockImg(0, 0))).toBe(true);
    expect(isArtTooLowResolution(mockImg(1, 1))).toBe(true);
    expect(isArtTooLowResolution(mockImg(15, 15, 32, 32))).toBe(true);
  });

  it("rejects images upscaled more than 2x in their rendered CSS box", () => {
    expect(isArtTooLowResolution(mockImg(32, 32, 180, 180))).toBe(true);
    expect(isArtTooLowResolution(mockImg(48, 48, 180, 180))).toBe(true);
    expect(isArtTooLowResolution(mockImg(16, 16, 44, 44))).toBe(true);
  });

  it("accepts images within 2x of their rendered CSS box, including wide logos", () => {
    expect(isArtTooLowResolution(mockImg(90, 90, 180, 180))).toBe(false);
    expect(isArtTooLowResolution(mockImg(120, 120, 180, 180))).toBe(false);
    expect(isArtTooLowResolution(mockImg(32, 32, 32, 32))).toBe(false);
    expect(isArtTooLowResolution(mockImg(32, 32, 44, 44))).toBe(false);
    expect(isArtTooLowResolution(mockImg(400, 80, 180, 180))).toBe(false);
  });

  it("accepts >= 16px images when layout dimensions are 0", () => {
    expect(isArtTooLowResolution(mockImg(32, 32, 0, 0))).toBe(false);
  });
});

describe("resolveArtistPortraitUrl with a custom cover (#2748)", () => {
  it("puts a cover the user chose ahead of local and fetched art", async () => {
    const { customCoversStore } = await import("../stores/customCovers.svelte");
    const urlFor = vi.spyOn(customCoversStore, "urlFor").mockReturnValue("http://x/custom.jpg");
    expect(resolveArtistPortraitUrl("C:/Music/Muse/artist.jpg", "abc.jpg", "Muse")).toBe(
      "http://x/custom.jpg",
    );
    expect(urlFor).toHaveBeenCalledWith({ kind: "artist", key: "Muse" });

    urlFor.mockReturnValue(null);
    expect(resolveArtistPortraitUrl("C:/Music/Muse/artist.jpg", "abc.jpg", "Muse")).toContain(
      "artist.jpg",
    );
    urlFor.mockRestore();
  });
});

describe("stationLogoPlacement (#3241)", () => {
  it("fills the frame when the logo needs no more than a 2x stretch", () => {
    expect(stationLogoPlacement(256, 256, 380)).toEqual({ kind: "fill" });
    expect(stationLogoPlacement(190, 100, 380)).toEqual({ kind: "fill" });
  });

  it("puts a smaller logo in the corner at its own size, never enlarged", () => {
    expect(stationLogoPlacement(96, 96, 380)).toEqual({ kind: "corner", sizeCssPx: 96 });
  });

  it("caps the corner logo at 30% of the frame", () => {
    expect(stationLogoPlacement(180, 180, 700)).toEqual({ kind: "corner", sizeCssPx: 180 });
    expect(stationLogoPlacement(180, 180, 500)).toEqual({ kind: "corner", sizeCssPx: 150 });
  });

  it("measures sharpness in device pixels, so a high-DPI screen shows it smaller", () => {
    expect(stationLogoPlacement(120, 120, 380, 2)).toEqual({ kind: "corner", sizeCssPx: 60 });
  });

  it("raises the minimum to 15% of a large frame, so fullscreen never gets a tiny logo", () => {
    expect(stationLogoPlacement(105, 105, 700)).toEqual({ kind: "corner", sizeCssPx: 105 });
    expect(stationLogoPlacement(100, 100, 700)).toEqual({ kind: "none" });
    expect(stationLogoPlacement(57, 57, 380)).toEqual({ kind: "corner", sizeCssPx: 57 });
    expect(stationLogoPlacement(56, 56, 380)).toEqual({ kind: "none" });
  });

  it("drops a logo smaller than 48 CSS px", () => {
    expect(stationLogoPlacement(24, 24, 380)).toEqual({ kind: "none" });
    expect(stationLogoPlacement(80, 80, 380, 2)).toEqual({ kind: "none" });
  });

  it("drops an empty image", () => {
    expect(stationLogoPlacement(0, 0, 380)).toEqual({ kind: "none" });
  });
});
