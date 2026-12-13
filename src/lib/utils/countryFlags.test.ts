import { describe, it, expect } from "vitest";
import { countryFlagUrl } from "./countryFlags";

describe("countryFlagUrl", () => {
  it("resolves circular flag URLs for ISO 3166-1 alpha-2 codes case-insensitively", () => {
    for (const code of ["NL", "nz", "Se", "GB", "US", "ca"]) {
      const url = countryFlagUrl(code);
      expect(url).toBeTruthy();
      expect(typeof url).toBe("string");
    }
  });

  it("ignores surrounding whitespace", () => {
    expect(countryFlagUrl("  us  ")).toEqual(countryFlagUrl("US"));
  });

  it("returns null for empty, invalid, or unknown codes", () => {
    expect(countryFlagUrl(null)).toBeNull();
    expect(countryFlagUrl(undefined)).toBeNull();
    expect(countryFlagUrl("")).toBeNull();
    expect(countryFlagUrl("USA")).toBeNull();
    expect(countryFlagUrl("12")).toBeNull();
    expect(countryFlagUrl("ZZ")).toBeNull();
  });
});
