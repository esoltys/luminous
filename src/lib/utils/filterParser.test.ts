import { describe, it, expect } from "vitest";
import {
  FILTER_HINT_FIELDS,
  isSmartPlaylistSpec,
  isStationListSpec,
  parseSearchRules,
  stripEnclosingQuotes,
} from "./filterParser";

describe("stripEnclosingQuotes", () => {
  it("strips double enclosing quotes from file picker paths", () => {
    expect(stripEnclosingQuotes('""/home/esoltys/Music/Shortwave/SomaFM PopTron""')).toBe(
      "/home/esoltys/Music/Shortwave/SomaFM PopTron",
    );
  });

  it("strips single enclosing quotes", () => {
    expect(stripEnclosingQuotes('"/home/esoltys/Music/Shortwave/SomaFM PopTron"')).toBe(
      "/home/esoltys/Music/Shortwave/SomaFM PopTron",
    );
    expect(stripEnclosingQuotes("'/home/esoltys/Music/Shortwave/SomaFM PopTron'")).toBe(
      "/home/esoltys/Music/Shortwave/SomaFM PopTron",
    );
  });

  it("preserves internal quotes in path names", () => {
    expect(
      stripEnclosingQuotes(
        '""/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 "The Lizard" Kelowna, BC""',
      ),
    ).toBe('/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 "The Lizard" Kelowna, BC');
  });

  it("preserves internal quotes on Windows paths", () => {
    expect(
      stripEnclosingQuotes('""C:\\Music\\Shortwave\\CKLZ-FM 104.7 "The Lizard" Kelowna, BC""'),
    ).toBe('C:\\Music\\Shortwave\\CKLZ-FM 104.7 "The Lizard" Kelowna, BC');
  });

  it("leaves unquoted paths untouched", () => {
    expect(
      stripEnclosingQuotes('/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 "The Lizard" Kelowna, BC'),
    ).toBe('/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 "The Lizard" Kelowna, BC');
  });
});

describe("isSmartPlaylistSpec", () => {
  it("returns false for a curated genre auto-playlist spec (tag:)", () => {
    expect(isSmartPlaylistSpec("tag:Metal")).toBe(false);
    expect(isSmartPlaylistSpec("artistcountry:CA")).toBe(false);
    expect(isSmartPlaylistSpec("country:ca")).toBe(true);
  });

  it("returns false for a decade auto-playlist spec", () => {
    expect(isSmartPlaylistSpec("decade:1980s")).toBe(false);
  });

  it("returns false for a BPM auto-playlist spec", () => {
    expect(isSmartPlaylistSpec("bpmrange:60-90")).toBe(false);
  });

  it("returns false for an artist tag auto-playlist spec", () => {
    expect(isSmartPlaylistSpec("artisttag:canadian")).toBe(false);
  });

  it("returns false for a language auto-playlist spec", () => {
    expect(isSmartPlaylistSpec("language:eng")).toBe(false);
  });

  it("returns false for the Moment Mix (daypart) auto-playlist spec (#223)", () => {
    expect(isSmartPlaylistSpec("daypart:afternoon:2026-09-09:Indie")).toBe(false);
    expect(isSmartPlaylistSpec("daypart:morning:2026-09-09:")).toBe(false);
  });

  it("returns false for a null/undefined/empty spec", () => {
    expect(isSmartPlaylistSpec(null)).toBe(false);
    expect(isSmartPlaylistSpec(undefined)).toBe(false);
    expect(isSmartPlaylistSpec("")).toBe(false);
  });

  it("returns false for a radio station list spec (radio:)", () => {
    expect(isSmartPlaylistSpec("radio:tag=jazz;country=CA")).toBe(false);
    expect(isStationListSpec("radio:tag=jazz;country=CA")).toBe(true);
    expect(isStationListSpec("genre:rock")).toBe(false);
  });

  it("returns true for a user-authored Smart Playlist rule spec", () => {
    expect(isSmartPlaylistSpec("genre:rock")).toBe(true);
    expect(isSmartPlaylistSpec("artist_tag:canadian")).toBe(true);
    expect(isSmartPlaylistSpec("artist:Miles Davis; rating:>=4")).toBe(true);
    expect(isSmartPlaylistSpec("folder:Radio Downloads")).toBe(true);
    expect(isSmartPlaylistSpec("folder:=/home/music")).toBe(true);
  });
});

describe("parseSearchRules", () => {
  it("normalizes artist-tag filter to artist_tag with contains operator", () => {
    const rules = parseSearchRules("artist-tag:canadian");
    expect(rules).toEqual([{ field: "artist_tag", op: "contains", value: "canadian" }]);
  });

  it("normalizes lang alias to language with contains or explicit operator", () => {
    expect(parseSearchRules("lang:jpn")).toEqual([
      { field: "language", op: "contains", value: "jpn" },
    ]);
    expect(parseSearchRules("language:=eng")).toEqual([
      { field: "language", op: "=", value: "eng" },
    ]);
  });

  it("normalizes folder, subfolder, directory, path filters to folder", () => {
    expect(parseSearchRules('folder:"Radio Downloads"')).toEqual([
      { field: "folder", op: "contains", value: "Radio Downloads" },
    ]);
    expect(parseSearchRules("path:Downloads/Metal")).toEqual([
      { field: "folder", op: "contains", value: "Downloads/Metal" },
    ]);
  });

  it("parses folder with equals operator and strips outer quotes", () => {
    expect(parseSearchRules('folder:="/home/esoltys/Music/Shortwave/SomaFM PopTron"')).toEqual([
      { field: "folder", op: "=", value: "/home/esoltys/Music/Shortwave/SomaFM PopTron" },
    ]);
  });

  it("parses folder with double-quoted path and equals operator", () => {
    expect(parseSearchRules('folder:=""/home/esoltys/Music/Shortwave/SomaFM PopTron""')).toEqual([
      { field: "folder", op: "=", value: "/home/esoltys/Music/Shortwave/SomaFM PopTron" },
    ]);
  });

  it("parses folder with internal quotes and equals operator", () => {
    expect(
      parseSearchRules(
        'folder:="/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \\"The Lizard\\" Kelowna, BC"',
      ),
    ).toEqual([
      {
        field: "folder",
        op: "=",
        value: '/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 "The Lizard" Kelowna, BC',
      },
    ]);
  });

  it("recovers and strips accumulated triple quotes while preserving equals operator", () => {
    expect(
      parseSearchRules(
        'folder:="\\"\\"\\"/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 \\"The Lizard\\" Kelowna, BC\\"\\"\\""',
      ),
    ).toEqual([
      {
        field: "folder",
        op: "=",
        value: '/home/esoltys/Music/Shortwave/CKLZ-FM 104.7 "The Lizard" Kelowna, BC',
      },
    ]);
  });
});

describe("technical predicates", () => {
  it("passes format and lossless through as rules", () => {
    expect(parseSearchRules("format:flac lossless:true")).toEqual([
      { field: "format", op: "=", value: "flac" },
      { field: "lossless", op: "=", value: "true" },
    ]);
  });

  it("expands a..b ranges into two bounds, either end optional", () => {
    expect(parseSearchRules("year:1970..1979")).toEqual([
      { field: "year", op: ">=", value: "1970" },
      { field: "year", op: "<=", value: "1979" },
    ]);
    expect(parseSearchRules("added:-30d..")).toEqual([{ field: "added", op: ">=", value: "-30d" }]);
    expect(parseSearchRules("bitrate:..192k")).toEqual([
      { field: "bitrate", op: "<=", value: "192k" },
    ]);
  });

  it("leaves text fields and explicit comparators alone", () => {
    expect(parseSearchRules("album:Wait..Now")).toEqual([
      { field: "album", op: "contains", value: "Wait..Now" },
    ]);
  });
});

describe("FILTER_HINT_FIELDS", () => {
  it("lists bpm and key", () => {
    expect(FILTER_HINT_FIELDS).toContain("bpm");
    expect(FILTER_HINT_FIELDS).toContain("key");
  });

  it.each(FILTER_HINT_FIELDS)("the parser accepts %s as a filter field", (field) => {
    const rules = parseSearchRules(`${field}:=1`);
    expect(rules).toHaveLength(1);
    expect(rules[0].field.length).toBeGreaterThan(0);
  });
});
