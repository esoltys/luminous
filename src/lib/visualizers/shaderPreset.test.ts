import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { shaderPreset } from "./shaderPreset";
import type { VisualizerInstance } from "./types";

const loads: string[] = [];
let answers: Record<string, "shaders" | "invalid" | null> = {};

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./shaderFrame", () => ({
  ShaderFrame: class {
    async load(name: string) {
      loads.push(name);
      return answers[name] ?? null;
    }
    async render() {
      return { close: () => {} };
    }
    dispose() {}
  },
}));

let files: string[] = [];

/** A canvas context that remembers the text drawn on it. */
function context() {
  const text: string[] = [];
  const ctx = {
    fillRect: () => {},
    drawImage: () => {},
    fillText: (line: string) => void text.push(line),
  } as unknown as CanvasRenderingContext2D;
  return { ctx, text };
}

function shown(instance: VisualizerInstance): string[] {
  const { ctx, text } = context();
  instance.render(ctx, 640, 360, { reducedMotion: false, preview: false });
  return text;
}

/** Waits for the preset's chain of awaited folder reads and frame replies. */
const settle = () => vi.advanceTimersByTimeAsync(0);

async function stage() {
  const instance = shaderPreset("frame.html").create("full");
  await settle();
  return instance;
}

describe("shader preset", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    loads.length = 0;
    answers = {};
    files = ["a.milk", "b.milk", "c.milk"];
    vi.mocked(invoke).mockImplementation(async (command: string) =>
      command === "list_shader_presets" ? files : "text",
    );
    appSettingsStore.set("shader_preset_file", "");
  });

  afterEach(() => vi.useRealTimers());

  it("opens the last used file and moves to the next on a click, remembering it", async () => {
    appSettingsStore.set("shader_preset_file", "b.milk");
    const instance = await stage();
    expect(loads).toEqual(["b.milk"]);

    expect(instance.onClick?.(0, 0)).toBe(true);
    await settle();
    expect(loads).toEqual(["b.milk", "c.milk"]);
    expect(appSettingsStore.get("shader_preset_file")).toBe("c.milk");
    expect(shown(instance)).toContain("c");
  });

  it("opens a file picked from the list, once", async () => {
    const instance = await stage();
    instance.setVariant?.("c.milk");
    instance.setVariant?.("c.milk");
    await settle();
    expect(loads).toEqual(["a.milk", "c.milk"]);
  });

  it("passes over a file it cannot play and says why", async () => {
    answers = { "a.milk": "shaders" };
    const instance = await stage();
    expect(loads).toEqual(["a.milk", "b.milk"]);
    expect(shown(instance).join()).toContain("a: presets with shaders");
  });

  it("says how to add presets when the folder is empty", async () => {
    files = [];
    const instance = await stage();
    expect(shown(instance).join()).toContain("No presets yet");
  });

  it("shows a still, without reading the folder, in the player bar", () => {
    vi.mocked(invoke).mockClear();
    shaderPreset("frame.html").create("mini");
    expect(invoke).not.toHaveBeenCalledWith("list_shader_presets");
  });
});
