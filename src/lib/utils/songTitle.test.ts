import { describe, expect, it } from "vitest";
import { songDisplayTitle, songSortTitle, songTitleOrFileName } from "./songTitle";
import { compareSongs } from "./songSort";
import type { Song } from "../types";

describe("songTitleOrFileName", () => {
  it("prefers the title tag", () => {
    expect(songTitleOrFileName({ title: "Original Sin", path: "/m/001.wav" })).toBe("Original Sin");
  });

  it("falls back to the filename without its extension", () => {
    const path = "G:\\music\\001-Kirill Pokrovsky-Original Sin.wav";
    expect(songDisplayTitle({ title: "  ", path })).toBe("001-Kirill Pokrovsky-Original Sin");
    expect(songTitleOrFileName({ path: "/m/.hidden" })).toBe(".hidden");
  });

  it("ignores a path that is a URI", () => {
    expect(songDisplayTitle({ path: "https://radio.example.com/live.mp3" })).toBe("Unknown song");
  });
});

describe("title sorting", () => {
  it("orders untitled songs by their filename", () => {
    const songs = [
      { title: "Cello" },
      { path: "/m/beta.wav" },
      { path: "/m/x.wav", titlesort: "Delta" },
      { title: "Alpha" },
    ] as Song[];
    const sorted = [...songs].sort((a, b) => compareSongs(a, b, "title", true));
    expect(sorted.map((s) => songSortTitle(s))).toEqual(["Alpha", "beta", "Cello", "Delta"]);
  });
});
