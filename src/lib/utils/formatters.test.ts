import { describe, it, expect, beforeEach } from "vitest";
import {
  formatBpm,
  formatBpmRange,
  toTitleCase,
  formatDuration,
  formatFileSize,
  formatSampleRate,
  formatBitDepth,
  formatChannels,
  formatWindowTitle,
  formatHoursMinutes,
} from "./formatters";
import { i18n } from "../stores/i18n.svelte";

describe("toTitleCase", () => {
  it("capitalizes single-word lowercase tags", () => {
    expect(toTitleCase("canadian")).toBe("Canadian");
  });

  it("capitalizes multi-word tags separated by spaces", () => {
    expect(toTitleCase("folk metal")).toBe("Folk Metal");
    expect(toTitleCase("female vocalists")).toBe("Female Vocalists");
  });

  it("capitalizes hyphenated tags", () => {
    expect(toTitleCase("prog-rock")).toBe("Prog-Rock");
    expect(toTitleCase("singer-songwriter")).toBe("Singer-Songwriter");
  });

  it("handles empty or falsy strings", () => {
    expect(toTitleCase("")).toBe("");
  });
});

describe("formatters", () => {
  it("formats channels", () => {
    expect(formatChannels(1)).toBe("Mono");
    expect(formatChannels(2)).toBe("Stereo");
    expect(formatChannels(6)).toBe("6 ch");
  });

  it("formats duration", () => {
    expect(formatDuration(65_000_000_000)).toBe("1:05");
  });

  it("formats file size according to active locale", () => {
    i18n.currentLocale = "en-CA";
    expect(formatFileSize(1_342_177_280)).toBe("1.3 GB"); // 1.25 GB rounds to 1.3 with 1 fraction digit
    expect(formatFileSize(52_428_800)).toBe("50.0 MB");
    expect(formatFileSize(6_200)).toBe("6 KB");
    expect(formatFileSize(10)).toBe("1 KB");

    i18n.currentLocale = "fr-CA";
    expect(formatFileSize(1_342_177_280)).toBe("1,3 GB");
    expect(formatFileSize(52_428_800)).toBe("50,0 MB");
  });

  it("formats sample rate according to active locale", () => {
    i18n.currentLocale = "en-CA";
    expect(formatSampleRate(44100)).toBe("44.1 kHz");
    expect(formatSampleRate(96000)).toBe("96.0 kHz");

    i18n.currentLocale = "fr-CA";
    expect(formatSampleRate(44100)).toBe("44,1 kHz");
    expect(formatSampleRate(96000)).toBe("96,0 kHz");
  });
});

describe("formatWindowTitle", () => {
  beforeEach(() => {
    i18n.currentLocale = "en-CA";
  });

  it("returns 'Luminous' when stopped or paused, even with a song", () => {
    const song = { title: "Anti-Hero", artist: "Taylor Swift" };
    expect(formatWindowTitle(song, "stopped")).toBe("Luminous");
    expect(formatWindowTitle(song, "paused")).toBe("Luminous");
  });

  it("returns 'Luminous' when song is missing, even if state is playing", () => {
    expect(formatWindowTitle(null, "playing")).toBe("Luminous");
    expect(formatWindowTitle(undefined, "playing")).toBe("Luminous");
  });

  it("formats title and artist when both are present and playing", () => {
    const song = { title: "Starboy", artist: "The Weeknd" };
    expect(formatWindowTitle(song, "playing")).toBe("Starboy - The Weeknd - Luminous");
  });

  it("formats title only when artist is absent or whitespace", () => {
    expect(formatWindowTitle({ title: "Prelude", artist: null }, "playing")).toBe(
      "Prelude - Luminous",
    );
    expect(formatWindowTitle({ title: "Prelude", artist: "" }, "playing")).toBe(
      "Prelude - Luminous",
    );
    expect(formatWindowTitle({ title: "Prelude", artist: "   " }, "playing")).toBe(
      "Prelude - Luminous",
    );
  });

  it("falls back to localized Unknown Song when title is absent or whitespace", () => {
    expect(formatWindowTitle({ title: "", artist: "Queen" }, "playing")).toBe(
      "Unknown Song - Queen - Luminous",
    );
    expect(formatWindowTitle({ title: "   ", artist: null }, "playing")).toBe(
      "Unknown Song - Luminous",
    );
  });

  it("respects French locale for fallback title", async () => {
    await i18n.setLocale("fr-CA");
    expect(formatWindowTitle({ title: "", artist: "Daft Punk" }, "playing")).toBe(
      "Chanson inconnue - Daft Punk - Luminous",
    );
    expect(formatWindowTitle({ title: "", artist: "" }, "playing")).toBe(
      "Chanson inconnue - Luminous",
    );
  });
});

describe("formatHoursMinutes", () => {
  beforeEach(() => {
    i18n.currentLocale = "en-CA";
  });

  it("shows hours and minutes, or minutes alone under an hour", () => {
    expect(formatHoursMinutes(65)).toBe("1h 5min");
    expect(formatHoursMinutes(59)).toBe("59min");
    expect(formatHoursMinutes(0)).toBe("0min");
  });

  it("takes the unit words from the locale instead of English letters", async () => {
    await i18n.setLocale("ru");
    expect(formatHoursMinutes(65)).not.toMatch(/\dh|\dmin/);
    expect(formatHoursMinutes(65)).toMatch(/[ч]/);
  });

  it("localizes the kHz unit in sample rates", async () => {
    expect(formatSampleRate(44100)).toBe("44.1 kHz");
    await i18n.setLocale("ru");
    expect(formatSampleRate(44100)).toBe("44,1 кГц");
  });
});

describe("formatBpm", () => {
  it("rounds to whole beats per minute", () => {
    expect(formatBpm(98.91)).toBe("99");
    expect(formatBpm(120)).toBe("120");
    expect(formatBpm(133.5)).toBe("134");
  });

  it("has nothing to show without a usable tempo", () => {
    expect(formatBpm(null)).toBeNull();
    expect(formatBpm(undefined)).toBeNull();
    expect(formatBpm(0)).toBeNull();
    expect(formatBpm(0.4)).toBeNull();
    expect(formatBpm(NaN)).toBeNull();
  });
});

describe("formatBpmRange", () => {
  it("formats bounded and open-ended ranges", () => {
    expect(formatBpmRange("0-60")).toBe("0–60 BPM");
    expect(formatBpmRange("60-90")).toBe("60–90 BPM");
    expect(formatBpmRange("150-")).toBe("150+ BPM");
  });

  it("returns null for anything that is not a range", () => {
    expect(formatBpmRange("")).toBeNull();
    expect(formatBpmRange(undefined)).toBeNull();
    expect(formatBpmRange("fast")).toBeNull();
  });
});
