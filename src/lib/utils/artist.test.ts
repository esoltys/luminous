import { describe, it, expect } from "vitest";
import { classifyRelease, discStarts, getArtistAlbums, getArtistSongs } from "./artist";
import type { AlbumItem, Song } from "../types";

describe("artist utils", () => {
  // Regression coverage for #295: tag casing can drift across files/albums for
  // the same real-world artist (e.g. "The War On Drugs" vs "The War on Drugs"),
  // and the artist detail page must pull in every casing variant.
  describe("getArtistSongs", () => {
    it("matches artist/album_artist case-insensitively", () => {
      const songs = [
        { artist: "The War on Drugs" } as Song,
        { album_artist: "The War On Drugs" } as Song,
        { artist: "Someone Else" } as Song,
      ];
      expect(getArtistSongs(songs, "The War On Drugs")).toHaveLength(2);
    });

    it("returns an empty array when name is null", () => {
      expect(getArtistSongs([{ artist: "Anyone" } as Song], null)).toEqual([]);
    });
  });

  describe("the Unknown artist (blank name)", () => {
    it("has only the songs with neither artist tag", () => {
      const songs = [
        { id: 1 } as Song,
        { id: 2, artist: "" } as Song,
        { id: 3, artist: "A" } as Song,
        { id: 4, album_artist: "B" } as Song,
      ];
      expect(getArtistSongs(songs, "").map((s) => s.id)).toEqual([1, 2]);
    });

    it("has the albums with no artist", () => {
      const albums = [{ album: "None" } as AlbumItem, { album: "B", artist: "B" } as AlbumItem];
      expect(getArtistAlbums(albums, "").map((a) => a.album)).toEqual(["None"]);
    });
  });

  describe("getArtistAlbums", () => {
    it("matches artist case-insensitively and sorts newest first", () => {
      const albums = [
        { artist: "the war on drugs", year: 2014 } as AlbumItem,
        { artist: "The War On Drugs", year: 2017 } as AlbumItem,
        { artist: "Other Artist", year: 2020 } as AlbumItem,
      ];
      const result = getArtistAlbums(albums, "The War on Drugs");
      expect(result.map((a) => a.year)).toEqual([2017, 2014]);
    });
  });
});

describe("discStarts", () => {
  it("has no headings for a single disc without a subtitle", () => {
    expect(discStarts([{ disc: 1 }, { disc: 1 }, {}]).size).toBe(0);
  });

  it("heads each disc of a multi-disc release, with or without a subtitle", () => {
    const starts = discStarts([
      { disc: 1 },
      { disc: 1 },
      { disc: 2, disc_subtitle: null },
      { disc: 2, disc_subtitle: "  BBC Sessions " },
    ]);
    expect([...starts.entries()]).toEqual([
      [0, { disc: 1, subtitle: null }],
      [2, { disc: 2, subtitle: "BBC Sessions" }],
    ]);
  });

  it("heads a single disc that has a subtitle", () => {
    expect([...discStarts([{ disc: 1, disc_subtitle: "The Original Album" }]).values()]).toEqual([
      { disc: 1, subtitle: "The Original Album" },
    ]);
  });
});

describe("classifyRelease", () => {
  const MIN = 60 * 1_000_000_000;

  it("classifies 1-track releases as singles", () => {
    expect(classifyRelease(1, 5 * MIN)).toBe("single");
    expect(classifyRelease(1, 35 * MIN)).toBe("single");
  });

  it("classifies multi-track releases under 30 minutes as EPs", () => {
    expect(classifyRelease(4, 15 * MIN)).toBe("ep");
    expect(classifyRelease(6, null)).toBe("ep");
  });

  it("classifies multi-track releases of 30+ minutes as albums", () => {
    expect(classifyRelease(10, 30 * MIN)).toBe("album");
    expect(classifyRelease(24, 90 * MIN)).toBe("album");
  });
});
