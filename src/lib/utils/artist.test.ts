import { describe, it, expect } from "vitest";
import {
  albumHeadings,
  classifyRelease,
  getArtistAlbums,
  getArtistSongs,
  albumSongsToQueue,
  inAlbumOrder,
  oneCopyPerSong,
} from "./artist";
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

describe("inAlbumOrder", () => {
  it("lists by format alphabetically, then disc, then track", () => {
    const songs = inAlbumOrder([
      { filetype: "MP3", disc: 1, track: 1 },
      { filetype: "FLAC", disc: 2, track: 1 },
      { filetype: "FLAC", track: 2 },
      { filetype: "MP3", disc: 1, track: 2 },
      { filetype: "FLAC", disc: 1, track: 1 },
    ] as Song[]);
    expect(songs.map((s) => `${s.filetype} ${s.disc ?? 1}-${s.track}`)).toEqual([
      "FLAC 1-1",
      "FLAC 1-2",
      "FLAC 2-1",
      "MP3 1-1",
      "MP3 1-2",
    ]);
  });
});

describe("albumHeadings", () => {
  const headings = (songs: Partial<Song>[]) => [...albumHeadings(songs as Song[]).entries()];

  it("has none for one format on a single disc without a subtitle", () => {
    expect(
      headings([
        { disc: 1, filetype: "FLAC" },
        { disc: 1, filetype: "FLAC" },
      ]),
    ).toEqual([]);
  });

  it("heads each disc of a multi-disc release, with or without a subtitle", () => {
    expect(
      headings([
        { disc: 1 },
        { disc: 1 },
        { disc: 2 },
        { disc: 2, disc_subtitle: "  BBC Sessions " },
      ]),
    ).toEqual([
      [0, { format: null, disc: 1, subtitle: null }],
      [2, { format: null, disc: 2, subtitle: "BBC Sessions" }],
    ]);
  });

  it("heads a single disc that has a subtitle", () => {
    expect(headings([{ disc: 1, disc_subtitle: "The Original Album" }])).toEqual([
      [0, { format: null, disc: 1, subtitle: "The Original Album" }],
    ]);
  });

  it("heads each format of a single-disc album", () => {
    expect(headings([{ filetype: "FLAC" }, { filetype: "FLAC" }, { filetype: "MP3" }])).toEqual([
      [0, { format: "FLAC", disc: null, subtitle: null }],
      [2, { format: "MP3", disc: null, subtitle: null }],
    ]);
  });

  it("combines format and disc, even for a format that has only disc 1", () => {
    expect(
      headings([
        { filetype: "FLAC", disc: 1 },
        { filetype: "FLAC", disc: 2 },
        { filetype: "MP3", disc: 1 },
      ]),
    ).toEqual([
      [0, { format: "FLAC", disc: 1, subtitle: null }],
      [1, { format: "FLAC", disc: 2, subtitle: null }],
      [2, { format: "MP3", disc: 1, subtitle: null }],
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

describe("one copy of each song", () => {
  const file = (id: number, filetype: string, track: number, more: Partial<Song> = {}) =>
    ({ id, filetype, disc: 1, track, title: `Song ${track}`, ...more }) as Song;
  const ids = (songs: Song[]) => songs.map((s) => s.id);

  it("prefers lossless, keeping a song that exists in only one format", () => {
    const songs = [file(1, "MP3", 1), file(2, "MP3", 2), file(3, "FLAC", 1)];
    expect(ids(albumSongsToQueue(songs))).toEqual([3, 2]);
  });

  it("then prefers bit depth, sample rate and bitrate", () => {
    const pick = (a: Partial<Song>, b: Partial<Song>) =>
      ids(oneCopyPerSong([file(1, "FLAC", 1, a), file(2, "WAV", 1, b)]));
    expect(pick({ bitdepth: 16, samplerate: 96000 }, { bitdepth: 24 })).toEqual([2]);
    expect(pick({ samplerate: 48000 }, { samplerate: 96000 })).toEqual([2]);
    expect(pick({ bitrate: 1400 }, { bitrate: 900 })).toEqual([1]);
  });

  it("matches titles ignoring case and spacing", () => {
    const songs = [
      file(1, "MP3", 1, { title: " The  Stars " }),
      file(2, "FLAC", 1, { title: "the stars", disc: null }),
    ];
    expect(ids(oneCopyPerSong(songs))).toEqual([2]);
  });

  it("keeps files that differ in disc, track or title, or have no title", () => {
    const songs = [
      file(1, "FLAC", 1),
      file(2, "MP3", 1, { disc: 2 }),
      file(3, "MP3", 2, { title: "Song 1" }),
      file(4, "MP3", 1, { title: "Mistagged" }),
      file(5, "FLAC", 3, { title: "" }),
      file(6, "MP3", 3, { title: "" }),
    ];
    expect(ids(oneCopyPerSong(songs))).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it("keeps two files of the same format", () => {
    const songs = [file(1, "FLAC", 1), file(2, "FLAC", 1), file(3, "MP3", 1)];
    expect(ids(oneCopyPerSong(songs))).toEqual([1, 2]);
  });

  it("never prefers an unavailable or not included file", () => {
    const songs = [
      file(1, "FLAC", 1, { unavailable: true }),
      file(2, "MP3", 1),
      file(3, "FLAC", 2, { not_included: true }),
      file(4, "MP3", 2),
      file(5, "MP3", 3, { not_included: true }),
    ];
    expect(ids(albumSongsToQueue(songs))).toEqual([2, 4]);
  });

  it("takes the chosen copy for its own song, in that song's place", () => {
    const songs = [file(1, "FLAC", 1), file(2, "FLAC", 2), file(3, "MP3", 1), file(4, "MP3", 2)];
    expect(ids(oneCopyPerSong(songs, songs[3]))).toEqual([1, 4]);
  });
});
