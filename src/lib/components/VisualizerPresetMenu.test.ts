import { describe, it, expect, vi, afterEach } from "vitest";
import { render, cleanup } from "@testing-library/svelte";
import VisualizerPresetMenu from "./VisualizerPresetMenu.svelte";

const drawImage = vi.fn();

vi.mock("../visualizers/canvas", async (original) => ({
  ...(await original<typeof import("../visualizers/canvas")>()),
  prepareCanvas2d: () => ({ ctx: { drawImage }, width: 64, height: 20 }),
}));

// Only the engine's preset: the built-in ones draw in code and need a real canvas.
vi.mock("../stores/visualizer.svelte", async () => {
  const { shaderPreset } = await import("../visualizers/shaderPreset");
  const preset = shaderPreset("frame.html");
  return { visualizerStore: { presets: [preset], preset, select: () => {} } };
});

/** Stands in for the engine's still, which jsdom never loads. */
class SlowImage {
  static last: SlowImage;
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  naturalWidth = 0;
  naturalHeight = 0;
  src = "";
  constructor() {
    SlowImage.last = this;
  }
}

describe("visualizer preset menu", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("draws a thumbnail that is still loading when the menu first opens", async () => {
    vi.stubGlobal("Image", SlowImage);
    render(VisualizerPresetMenu, { props: { x: 0, y: 0, onClose: () => {} } });
    const image = SlowImage.last;
    expect(drawImage).not.toHaveBeenCalled();

    Object.assign(image, { naturalWidth: 640, naturalHeight: 360 });
    image.onload?.();

    await vi.waitFor(() => expect(drawImage).toHaveBeenCalledOnce());
  });
});
