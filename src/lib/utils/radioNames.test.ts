import { describe, expect, it } from "vitest";
import { radioCountryName, radioLanguageList, radioLanguageName } from "./radioNames";

describe("radioCountryName (#2538)", () => {
  it("names the ISO code in the UI language", () => {
    expect(radioCountryName("RU", "The Russian Federation", "ru")).toBe("Россия");
    expect(radioCountryName("UA", "Ukraine", "uk")).toBe("Україна");
    expect(radioCountryName("DE", "Germany", "de")).toBe("Deutschland");
  });

  it("falls back to Radio Browser's name, then the code", () => {
    expect(radioCountryName("", "Kosovo", "de")).toBe("Kosovo");
    expect(radioCountryName("ZZ", "", "de")).toBe("ZZ");
    expect(radioCountryName(null, null, "de")).toBe("");
  });
});

describe("radioLanguageName (#2538)", () => {
  it("translates Radio Browser's English names", () => {
    expect(radioLanguageName("german", "de")).toBe("Deutsch");
    expect(radioLanguageName("ukrainian", "uk")).toBe("Українська");
    expect(radioLanguageName("russian", "ru")).toBe("Русский");
    expect(radioLanguageName("english", "fr-CA")).toBe("Anglais");
  });

  it("keeps a name with no ISO 639-1 match, capitalized", () => {
    expect(radioLanguageName("brazilian portuguese", "de")).toBe("Brazilian portuguese");
    expect(radioLanguageName("  ", "de")).toBe("");
  });

  it("translates each of a station's languages", () => {
    expect(radioLanguageList("german,english", "de")).toBe("Deutsch, Englisch");
    expect(radioLanguageList("", "de")).toBe("");
  });
});
