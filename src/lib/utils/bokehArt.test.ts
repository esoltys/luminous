import { describe, expect, it } from "vitest";
import { bokehBackground } from "./bokehArt";
import { songCoverSeed } from "./covers";

describe("bokehBackground", () => {
  it("gives the same item the same art every time", () => {
    expect(bokehBackground("album-a")).toBe(bokehBackground("album-a"));
  });

  it("gives different items different art", () => {
    expect(bokehBackground("album-a")).not.toBe(bokehBackground("album-b"));
  });

  it("uses a lighter palette on a light theme", () => {
    expect(bokehBackground("album-a", true)).not.toBe(bokehBackground("album-a", false));
  });

  it("is a gradient background value with soft circles over a base gradient", () => {
    const css = bokehBackground("album-a");
    expect(css.match(/radial-gradient/g)).toHaveLength(5);
    expect(css).toContain("linear-gradient(135deg");
    expect(css).not.toContain("url(");
  });
});

describe("songCoverSeed", () => {
  it("is shared by every song of an album and by the album itself", () => {
    const a = songCoverSeed({ id: 1, album: "Low Tide", album_artist: "Kestrel" });
    const b = songCoverSeed({ id: 2, album: "Low Tide", album_artist: "Kestrel" });
    expect(a).toBe(b);
    expect(songCoverSeed({ id: 3, album_key: a })).toBe(a);
  });

  it("falls back to the song when it has no album", () => {
    expect(songCoverSeed({ id: 7 })).toBe("song:7");
  });
});
