import "@testing-library/jest-dom";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render } from "@testing-library/svelte";
import { flushSync } from "svelte";
import WaveformSeekBar from "./WaveformSeekBar.svelte";
import { themeStore } from "../stores/theme.svelte";
import { prefs } from "../stores/prefs.svelte";
import { playerStore } from "../stores/player.svelte";
import type { Song } from "../types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockImplementation((cmd: string) => {
    if (cmd === "get_waveform_data") return Promise.resolve([10, 50, 100, 200, 150]);
    if (cmd === "get_band_waveform_data") return Promise.resolve([100, 150, 200, 50, 80, 120]);
    return Promise.resolve(null);
  }),
}));

describe("WaveformSeekBar.svelte", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    prefs.seekBarMode = "waveform";
    playerStore.currentSong = undefined;
  });

  it("draws a bar per fetched waveform sample once data resolves", async () => {
    playerStore.currentSong = { id: 42, length_nanosec: 1000 } as any;

    const fillRectSpy = vi.fn();
    const roundRectSpy = vi.fn();
    const mockCtx = {
      clearRect: vi.fn(),
      scale: vi.fn(),
      beginPath: vi.fn(),
      roundRect: roundRectSpy,
      fill: vi.fn(),
      fillRect: fillRectSpy,
      createLinearGradient: vi.fn().mockReturnValue({ addColorStop: vi.fn() }),
      fillStyle: "",
    };
    const originalGetContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = vi.fn().mockReturnValue(mockCtx) as any;

    try {
      const { container } = render(WaveformSeekBar);
      expect(container.querySelector("canvas")).toBeInTheDocument();

      // Let the async get_waveform_data invoke resolve and the resulting draw() run.
      await vi.waitFor(() => {
        flushSync();
        expect(
          roundRectSpy.mock.calls.length + fillRectSpy.mock.calls.length,
        ).toBeGreaterThanOrEqual(5);
      });
    } finally {
      HTMLCanvasElement.prototype.getContext = originalGetContext;
    }
  });

  it("resolves valid hex colors from themeStore for canvas drawing without invalid CSS var() strings", async () => {
    themeStore.setTheme("dynamic-artwork");

    const addColorStopSpy = vi.fn();
    const mockCtx = {
      clearRect: vi.fn(),
      scale: vi.fn(),
      beginPath: vi.fn(),
      roundRect: vi.fn(),
      fill: vi.fn(),
      fillRect: vi.fn(),
      createLinearGradient: vi.fn().mockReturnValue({
        addColorStop: addColorStopSpy,
      }),
      fillStyle: "",
    };

    // Spy on getContext to verify canvas 2D context drawing
    const originalGetContext = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = vi.fn().mockReturnValue(mockCtx) as any;

    try {
      render(WaveformSeekBar);

      // Verify that addColorStop received concrete hex color strings, NOT 'var(...)' references
      const colorsPassed = addColorStopSpy.mock.calls.map((call) => call[1]);
      for (const color of colorsPassed) {
        expect(color).not.toContain("var(");
        expect(color).toMatch(/^#|^rgb/);
      }
    } finally {
      HTMLCanvasElement.prototype.getContext = originalGetContext;
    }
  });

  it("renders the placeholder seek bar for a live radio station without seeking on click", () => {
    playerStore.currentSong = {
      id: 99,
      source: "radio_browser",
      path: "radio://station-1",
      isLive: true,
      length_nanosec: undefined,
    } as any;
    playerStore.canSeek = false;
    playerStore.state = "paused";

    const seekSpy = vi.spyOn(playerStore, "seek").mockResolvedValue();
    const rafSpy = vi.spyOn(window, "requestAnimationFrame").mockReturnValue(1);
    try {
      const { container } = render(WaveformSeekBar);
      const el = container.querySelector("[data-waveform-container]") as HTMLElement;
      expect(el).toBeInTheDocument();
      expect(rafSpy).not.toHaveBeenCalled();

      el.dispatchEvent(new MouseEvent("mousedown", { clientX: 50, bubbles: true }));
      expect(seekSpy).not.toHaveBeenCalled();

      playerStore.state = "playing";
    } finally {
      rafSpy.mockRestore();
      seekSpy.mockRestore();
    }
  });

  describe("slider semantics", () => {
    const SEC = 1_000_000_000;

    function renderSlider(canSeek = true, song: Partial<Song> = {}) {
      playerStore.currentSong = { id: 7, length_nanosec: 200 * SEC, ...song } as any;
      playerStore.positionNanosec = 65 * SEC;
      playerStore.canSeek = canSeek;
      const { container } = render(WaveformSeekBar);
      return container.querySelector("[role='slider']") as HTMLElement;
    }

    it("exposes position in seconds and an elapsed-of-total value text", () => {
      const slider = renderSlider();
      expect(slider).toHaveAttribute("tabindex", "0");
      expect(slider).toHaveAttribute("aria-valuemin", "0");
      expect(slider).toHaveAttribute("aria-valuemax", "200");
      expect(slider).toHaveAttribute("aria-valuenow", "65");
      expect(slider).toHaveAttribute("aria-valuetext", "1:05 of 3:20");
      expect(slider).not.toHaveAttribute("aria-disabled");
    });

    it("announces a live station as live, with the elapsed time and no total", () => {
      const slider = renderSlider(false, { isLive: true, length_nanosec: null });
      expect(slider).toHaveAttribute("aria-valuetext", "Live, 1:05 elapsed");
      expect(slider).toHaveAttribute("aria-disabled", "true");

      // Past 100, the maximum assistive technology assumes when none is given.
      playerStore.positionNanosec = 150 * SEC;
      flushSync();
      expect(slider).toHaveAttribute("aria-valuetext", "Live, 2:30 elapsed");
      expect(slider).toHaveAttribute("aria-valuenow", "150");
      expect(slider).toHaveAttribute("aria-valuemax", "150");
    });

    it("announces only the elapsed time for a song of unknown length, and ignores clicks", () => {
      const slider = renderSlider(true, { length_nanosec: null });
      const seek = vi.spyOn(playerStore, "seek").mockResolvedValue();
      slider.dispatchEvent(new MouseEvent("mousedown", { clientX: 50, bubbles: true }));
      expect(seek).not.toHaveBeenCalled();
      seek.mockRestore();
      expect(slider).toHaveAttribute("aria-valuetext", "1:05");
      expect(slider).toHaveAttribute("aria-valuenow", "65");
      expect(slider).toHaveAttribute("aria-valuemax", "65");
      expect(slider).toHaveAttribute("aria-disabled", "true");
    });

    it("follows playback position", () => {
      const slider = renderSlider();
      playerStore.positionNanosec = 120 * SEC;
      flushSync();
      expect(slider).toHaveAttribute("aria-valuenow", "120");
      expect(slider).toHaveAttribute("aria-valuetext", "2:00 of 3:20");
    });

    it.each([
      ["ArrowLeft", -5 * SEC],
      ["ArrowRight", 5 * SEC],
      ["PageUp", -10 * SEC],
      ["PageDown", 10 * SEC],
    ])("%s seeks relatively and claims the key", (key, delta) => {
      const slider = renderSlider();
      const rel = vi.spyOn(playerStore, "seekRelative").mockResolvedValue();
      const ev = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
      slider.dispatchEvent(ev);
      expect(rel).toHaveBeenCalledWith(delta);
      expect(ev.defaultPrevented).toBe(true);
      rel.mockRestore();
    });

    it("Home and End jump to the start and the end", () => {
      const slider = renderSlider();
      const seek = vi.spyOn(playerStore, "seek").mockResolvedValue();
      slider.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true }));
      slider.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
      expect(seek).toHaveBeenNthCalledWith(1, 0);
      expect(seek).toHaveBeenNthCalledWith(2, 200 * SEC);
      seek.mockRestore();
    });

    it("leaves Up/Down alone for the global volume shortcut", () => {
      const slider = renderSlider();
      const ev = new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true, cancelable: true });
      slider.dispatchEvent(ev);
      expect(ev.defaultPrevented).toBe(false);
    });

    it("is disabled and ignores keys when the track cannot be sought", () => {
      const slider = renderSlider(false);
      const rel = vi.spyOn(playerStore, "seekRelative").mockResolvedValue();
      expect(slider).toHaveAttribute("aria-disabled", "true");
      expect(slider).toHaveAttribute("tabindex", "-1");
      const ev = new KeyboardEvent("keydown", {
        key: "ArrowRight",
        bubbles: true,
        cancelable: true,
      });
      slider.dispatchEvent(ev);
      expect(rel).not.toHaveBeenCalled();
      expect(ev.defaultPrevented).toBe(false);
      rel.mockRestore();
    });
  });
});
