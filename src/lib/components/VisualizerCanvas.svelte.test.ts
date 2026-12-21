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
});
