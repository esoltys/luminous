import { describe, it, expect } from "vitest";
import {
  shareableLyrics,
  clampLyricsExcerpt,
  extendLyricsExcerpt,
  LYRICS_SHARE_MAX_LINES,
} from "./lyricsShare";

const SYNCED = [
  "[ar:Someone]",
  "[00:01.00]First line",
  "[00:05.00]",
  "[00:08.00]<00:08.00>Second <00:09.00>line",
  "[00:12.00]Third line",
].join("\n");

describe("shareableLyrics", () => {
  it("drops metadata tags, timestamps, word tags and blank gap lines from synced lyrics", () => {
    expect(shareableLyrics(SYNCED).lines).toEqual(["First line", "Second line", "Third line"]);
  });

  it("starts on the line being sung", () => {
    expect(shareableLyrics(SYNCED, 9_000).startIndex).toBe(1);
    expect(shareableLyrics(SYNCED, 20_000).startIndex).toBe(2);
  });

  it("starts on the last line sung during an instrumental gap", () => {
    expect(shareableLyrics(SYNCED, 6_000).startIndex).toBe(0);
  });

  it("starts on the first line before any line is sung, or with no position", () => {
    expect(shareableLyrics(SYNCED, 0).startIndex).toBe(0);
    expect(shareableLyrics(SYNCED).startIndex).toBe(0);
  });

  it("applies the user's sync offset like the Lyrics view does", () => {
    // A +4 s offset shows lines 4 s earlier, so at 8 s the third line (12 s) is already sung.
    expect(shareableLyrics(SYNCED, 8_000, 4_000).startIndex).toBe(2);
  });

  it("splits plain lyrics into lines without the synced:false marker or blank lines", () => {
    const plain = "[synced:false]\nVerse one\r\n\n  Verse two  \n\nChorus";
    expect(shareableLyrics(plain, 30_000)).toEqual({
      lines: ["Verse one", "Verse two", "Chorus"],
      startIndex: 0,
    });
  });

  it("returns no lines for empty lyrics", () => {
    expect(shareableLyrics("")).toEqual({ lines: [], startIndex: 0 });
  });
});

describe("clampLyricsExcerpt", () => {
  it("keeps a window that already fits", () => {
    expect(clampLyricsExcerpt(10, 3, 2)).toEqual({ start: 3, count: 2 });
  });

  it(`holds the count to 1–${LYRICS_SHARE_MAX_LINES}`, () => {
    expect(clampLyricsExcerpt(20, 0, 15)).toEqual({ start: 0, count: LYRICS_SHARE_MAX_LINES });
    expect(clampLyricsExcerpt(20, 0, 0)).toEqual({ start: 0, count: 1 });
    expect(clampLyricsExcerpt(20, 0, -2)).toEqual({ start: 0, count: 1 });
  });

  it("pulls the start back so the window ends at the last line", () => {
    expect(clampLyricsExcerpt(10, 9, 3)).toEqual({ start: 7, count: 3 });
    expect(clampLyricsExcerpt(10, -4, 2)).toEqual({ start: 0, count: 2 });
  });

  it("shortens the window to a song with fewer lines", () => {
    expect(clampLyricsExcerpt(2, 1, 8)).toEqual({ start: 0, count: 2 });
  });

  it("is an empty window for a song with no lines", () => {
    expect(clampLyricsExcerpt(0, 3, 2)).toEqual({ start: 0, count: 0 });
  });
});

describe("extendLyricsExcerpt", () => {
  it("runs from the anchor down or up to the clicked line", () => {
    expect(extendLyricsExcerpt(20, 4, 6)).toEqual({ start: 4, count: 3 });
    expect(extendLyricsExcerpt(20, 4, 2)).toEqual({ start: 2, count: 3 });
    expect(extendLyricsExcerpt(20, 4, 4)).toEqual({ start: 4, count: 1 });
  });

  it("keeps the anchor end when the range is too long", () => {
    expect(extendLyricsExcerpt(30, 2, 25)).toEqual({ start: 2, count: LYRICS_SHARE_MAX_LINES });
    expect(extendLyricsExcerpt(30, 25, 2)).toEqual({
      start: 25 - LYRICS_SHARE_MAX_LINES + 1,
      count: LYRICS_SHARE_MAX_LINES,
    });
  });
});
