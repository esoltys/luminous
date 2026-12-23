import { describe, it, expect, vi } from "vitest";
import { render } from "@testing-library/svelte";
import { flushSync } from "svelte";
import VisualizerCanvas from "./VisualizerCanvas.svelte";
import type { VisualizerPreset } from "../visualizers/types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));

describe("VisualizerCanvas.svelte", () => {
  it("keeps its instance when unrelated state behind the preset prop changes", () => {
    const dispose = vi.fn();
    const create = vi.fn(() => ({
      setTheme: () => {},
      push: () => {},
      step: () => false,
      render: () => {},
      dispose,
    }));
    const preset: VisualizerPreset = { id: "p", labelKey: "p", needs: [], create };
    let settings = $state.raw({ saved: 0 });

    const { unmount } = render(VisualizerCanvas, {
      props: {
        // As a parent passing `preset={store.preset}` does: every read touches the settings.
        get preset() {
          void settings.saved;
          return preset;
        },
        size: "full" as const,
      },
    });
    settings = { saved: 1 };
    flushSync();

    expect(create).toHaveBeenCalledTimes(1);
    expect(dispose).not.toHaveBeenCalled();

    unmount();
    expect(dispose).toHaveBeenCalledTimes(1);
  });

  function countingPreset(releaseWhenInactive: boolean) {
    const dispose = vi.fn();
    const create = vi.fn(() => ({
      setTheme: () => {},
      push: () => {},
      step: () => false,
      render: () => {},
      dispose,
    }));
    const preset: VisualizerPreset = {
      id: "p",
      labelKey: "p",
      needs: [],
      releaseWhenInactive,
      create,
    };
    return { preset, create, dispose };
  }

  it("replaces an expensive instance once it has been inactive for a while", async () => {
    vi.useFakeTimers();
    const { preset, create, dispose } = countingPreset(true);
    const { rerender } = render(VisualizerCanvas, { props: { preset, size: "full" as const } });

    await rerender({ active: false });
    vi.advanceTimersByTime(4900);
    await rerender({ active: true });
    vi.advanceTimersByTime(10_000);
    expect(create).toHaveBeenCalledTimes(1);

    await rerender({ active: false });
    vi.advanceTimersByTime(60_000);
    expect(create).toHaveBeenCalledTimes(2);
    expect(dispose).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });

  it("keeps any other preset's instance while inactive", async () => {
    vi.useFakeTimers();
    const { preset, create } = countingPreset(false);
    const { rerender } = render(VisualizerCanvas, { props: { preset, size: "full" as const } });

    await rerender({ active: false });
    vi.advanceTimersByTime(60_000);
    expect(create).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });
});
