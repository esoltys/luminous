import { describe, it, expect } from "vitest";
import { localeUses24Hour, localeWeekStart, resolveFormatLocale } from "./localeFormats";

describe("resolveFormatLocale (#3401)", () => {
  it("takes the computer's region when the app language names none", () => {
    expect(resolveFormatLocale("es", ["en-CA", "es-MX"])).toBe("es-MX-u-ca-gregory");
  });

  it("keeps the app language's own region", () => {
    expect(resolveFormatLocale("en-US", ["en-CA"])).toBe("en-US-u-ca-gregory");
  });

  it("ignores the region of another language, and tags it cannot read", () => {
    expect(resolveFormatLocale("de", ["en-CA", "not a tag"])).toBe("de-u-ca-gregory");
  });
});

describe("what a locale implies", () => {
  it("gives its first day of the week", () => {
    expect(localeWeekStart("en-CA")).toBe("sunday");
    expect(localeWeekStart("de-DE")).toBe("monday");
    expect(localeWeekStart("ar-EG")).toBe("saturday");
  });

  it("gives its clock", () => {
    expect(localeUses24Hour("en-US")).toBe(false);
    expect(localeUses24Hour("de-DE")).toBe(true);
  });
});
