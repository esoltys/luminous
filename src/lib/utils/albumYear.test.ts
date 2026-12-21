import { describe, expect, it } from "vitest";
import {
  compareAlbumsByYear,
  formatAlbumWithYear,
  formatAlbumYear,
  getAlbumSortYear,
  getEffectiveAlbumYear,
} from "./albumYear";

describe("albumYear", () => {
  describe("getEffectiveAlbumYear", () => {
    it("prefers originalyear over year when both are set", () => {
      expect(getEffectiveAlbumYear({ originalyear: 1973, year: 2011 })).toBe(1973);
    });

    it("falls back to year when originalyear is missing or non-positive", () => {
      expect(getEffectiveAlbumYear({ originalyear: null, year: 2011 })).toBe(2011);
      expect(getEffectiveAlbumYear({ year: 2011 })).toBe(2011);
      expect(getEffectiveAlbumYear({ originalyear: 0, year: 2011 })).toBe(2011);
      expect(getEffectiveAlbumYear({ originalyear: -5, year: 2011 })).toBe(2011);
      expect(getEffectiveAlbumYear({ originalyear: Number.NaN, year: 2011 })).toBe(2011);
    });

    it("returns null when neither year is valid", () => {
      expect(getEffectiveAlbumYear({ originalyear: null, year: null })).toBeNull();
      expect(getEffectiveAlbumYear({ originalyear: 0, year: 0 })).toBeNull();
      expect(getEffectiveAlbumYear({ originalyear: -1, year: Number.NaN })).toBeNull();
      expect(getEffectiveAlbumYear({})).toBeNull();
    });
  });

  describe("getAlbumSortYear", () => {
    it("prefers originalyear over year when both are set", () => {
      expect(getAlbumSortYear({ originalyear: 1973, year: 2011 })).toBe(1973);
    });

    it("falls back to year when originalyear is null, undefined, or 0", () => {
      expect(getAlbumSortYear({ originalyear: null, year: 2011 })).toBe(2011);
      expect(getAlbumSortYear({ year: 2011 })).toBe(2011);
      expect(getAlbumSortYear({ originalyear: 0, year: 2011 })).toBe(2011);
    });

    it("returns null when neither year is valid", () => {
      expect(getAlbumSortYear({ originalyear: null, year: null })).toBeNull();
      expect(getAlbumSortYear({ originalyear: 0, year: 0 })).toBeNull();
      expect(getAlbumSortYear({})).toBeNull();
    });
  });

  describe("formatAlbumYear", () => {
    it("formats as '{originalyear} ({year})' when both are set and differ", () => {
      expect(formatAlbumYear({ originalyear: 1973, year: 2011 })).toBe("1973 (2011)");
    });

    it("formats a single year when originalyear equals year", () => {
      expect(formatAlbumYear({ originalyear: 1973, year: 1973 })).toBe("1973");
    });

    it("formats whichever year is set when only one is present", () => {
      expect(formatAlbumYear({ originalyear: 1973, year: null })).toBe("1973");
      expect(formatAlbumYear({ originalyear: null, year: 2011 })).toBe("2011");
      expect(formatAlbumYear({ originalyear: 0, year: 2011 })).toBe("2011");
    });

    it("returns empty string when neither year is set", () => {
      expect(formatAlbumYear({ originalyear: null, year: null })).toBe("");
      expect(formatAlbumYear({})).toBe("");
    });
  });

  describe("formatAlbumWithYear", () => {
    it("prefers originalyear without nested parentheses on reissues", () => {
      expect(formatAlbumWithYear("Twelvefour", { originalyear: 2015, year: 2024 })).toBe(
        "Twelvefour (2015)",
      );
    });

    it("falls back to year when originalyear is missing or non-positive", () => {
      expect(formatAlbumWithYear("Twelvefour", { originalyear: null, year: 2015 })).toBe(
        "Twelvefour (2015)",
      );
      expect(formatAlbumWithYear("Twelvefour", { originalyear: 0, year: 2015 })).toBe(
        "Twelvefour (2015)",
      );
      expect(formatAlbumWithYear("Twelvefour", { originalyear: -10, year: 2015 })).toBe(
        "Twelvefour (2015)",
      );
      expect(formatAlbumWithYear("Twelvefour", { originalyear: Number.NaN, year: 2015 })).toBe(
        "Twelvefour (2015)",
      );
    });

    it("omits parentheses when neither year is valid", () => {
      expect(formatAlbumWithYear("Twelvefour", { originalyear: null, year: null })).toBe(
        "Twelvefour",
      );
      expect(formatAlbumWithYear("Twelvefour", { originalyear: 0, year: 0 })).toBe("Twelvefour");
      expect(formatAlbumWithYear("  Twelvefour  ", {})).toBe("Twelvefour");
    });

    it("returns empty string when album name is empty, whitespace-only, or missing", () => {
      expect(formatAlbumWithYear("", { originalyear: 2015 })).toBe("");
      expect(formatAlbumWithYear("   ", { year: 2015 })).toBe("");
      expect(formatAlbumWithYear(null, { originalyear: 2015 })).toBe("");
      expect(formatAlbumWithYear(undefined, { year: 2015 })).toBe("");
    });
  });

  describe("compareAlbumsByYear", () => {
    it("sorts reissues by originalyear in ascending and descending order", () => {
      const reissue = { originalyear: 1973, year: 2011 };
      const middle = { originalyear: null, year: 1995 };
      const undated = { originalyear: null, year: null };

      const asc = [middle, undated, reissue].sort((a, b) => compareAlbumsByYear(a, b, true));
      expect(asc).toEqual([reissue, middle, undated]);

      const desc = [reissue, undated, middle].sort((a, b) => compareAlbumsByYear(a, b, false));
      expect(desc).toEqual([middle, reissue, undated]);
    });

    it("breaks ties on release year when originalyear matches", () => {
      const original = { originalyear: 1973, year: 1973 };
      const remaster = { originalyear: 1973, year: 2011 };

      expect([remaster, original].sort((a, b) => compareAlbumsByYear(a, b, true))).toEqual([
        original,
        remaster,
      ]);
      expect([original, remaster].sort((a, b) => compareAlbumsByYear(a, b, false))).toEqual([
        remaster,
        original,
      ]);
    });
  });
});
