import { afterEach, describe, expect, it, vi } from "vitest";
import type { ThemeColors } from "../stores/theme.svelte";
import { SPECTROGRAM_PRESET, buildColorTable } from "./spectrogram";

const COLORS: ThemeColors = {
  "bg-main": "#000000",
  "bg-sidebar": "#000000",
  "bg-playerbar": "#000000",
  "color-accent": "#102030",
  "color-accent-hover": "#102030",
  "color-text-primary": "#a0b0c0",
  "color-text-secondary": "#808080",
  "color-border": "#404040",
};

describe("spectrogram preset (#2860)", () => {
  afterEach(() => vi.restoreAllMocks());

  it("colors silence transparent and full scale with the text color", () => {
    const table = buildColorTable(COLORS);
    expect(table).toHaveLength(256);
    expect(table[0] >>> 24).toBe(0);
    // Little-endian ABGR: opaque #a0b0c0.
    expect(table[255]).toBe(0xffc0b0a0);
    // A quiet cell is the accent, partly transparent.
    expect(table[64] & 0xffffff).toBe(0x302010);
    expect(table[64] >>> 24).toBeLessThan(255);
  });

  it("reads only the detail feed", () => {
    expect(SPECTROGRAM_PRESET.needs).toEqual(["detail"]);
  });

  it("draws the live history and labels the immersive stage without animating", () => {
    const bitmap = {
      createImageData: (width: number, height: number) => ({
        data: new Uint8ClampedArray(width * height * 4),
      }),
      putImageData: vi.fn(),
    };
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(
      bitmap as unknown as ReturnType<HTMLCanvasElement["getContext"]>,
    );
    const instance = SPECTROGRAM_PRESET.create("full");
    instance.setTheme(COLORS);
    instance.push({
      bands: [],
      playing: true,
      onset: 0,
      scope: null,
      detail: { rows: new Array<number>(128).fill(1) },
      pcm: null,
    });
    const ctx = {
      clearRect: vi.fn(),
      drawImage: vi.fn(),
      fillText: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
    };
    instance.render(ctx as unknown as CanvasRenderingContext2D, 1000, 600, {
      reducedMotion: false,
      preview: false,
    });
    expect(instance.step(16, false)).toBe(false);
    // One new column painted.
    expect(bitmap.putImageData).toHaveBeenCalledTimes(1);
    expect(ctx.fillText.mock.calls.map((call) => call[0])).toEqual(["100", "1k", "10k"]);
  });
});
