import { describe, it, expect, beforeEach } from "vitest";
import { formatDay, formatDayAndTime, formatStoredScanTime } from "./formats";
import { prefs } from "../stores/prefs.svelte";
import { i18n } from "../stores/i18n.svelte";

const date = new Date(2026, 11, 5, 18, 30);

describe("formats (#3401)", () => {
  beforeEach(() => {
    i18n.currentLocale = "en-US";
    prefs.dateFormat = "default";
    prefs.timeFormat = "default";
  });

  it("follows the app language by default", () => {
    expect(formatDay(date)).toBe("12/5/2026");
    expect(formatDayAndTime(date)).toMatch(/^12\/5\/2026, 6:30\sPM$/);
  });

  it("uses the chosen date format and clock", () => {
    prefs.timeFormat = "24";
    for (const [format, expected] of [
      ["iso", "2026-12-05"],
      ["dmy", "05/12/2026"],
      ["mdy", "12/05/2026"],
    ] as const) {
      prefs.dateFormat = format;
      expect(formatDayAndTime(date)).toBe(`${expected}, 18:30`);
    }
  });

  it("formats a stored scan time, and leaves text from older builds alone", () => {
    prefs.dateFormat = "iso";
    prefs.timeFormat = "24";
    expect(formatStoredScanTime(String(date.getTime() / 1000))).toBe("2026-12-05, 18:30");
    expect(formatStoredScanTime("12/1/2026, 9:00:00 AM")).toBe("12/1/2026, 9:00:00 AM");
  });
});
