import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { LUMINOUS_DARK_COLORS, LUMINOUS_LIGHT_COLORS } from "../stores/theme.svelte";
import type { AddonPalette } from "../utils/addonBridge";
import type { BuiltinShaderPreset, ShaderPresetSource } from "./shaderFrame";
import { shaderPreset } from "./shaderPreset";
import type { VisualizerInstance } from "./types";

const loads: ShaderPresetSource[] = [];
const themeCalls: Array<{ theme: AddonPalette; blend: boolean }> = [];
let answers: Record<string, "shaders" | "invalid" | null> = {};
let mockBuiltins: BuiltinShaderPreset[] = [];
let frames = 0;

function sourceKey(source: ShaderPresetSource): string {
  return source.kind === "builtin" ? `builtin:${source.id}` : source.name;
}

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./shaderFrame", () => ({
  ShaderFrame: class {
    constructor() {
      frames++;
    }
    async builtins() {
      return mockBuiltins;
    }
    setTheme(theme: AddonPalette, options?: { blend?: boolean }) {
      themeCalls.push({ theme, blend: options?.blend ?? true });
    }
    async load(source: ShaderPresetSource) {
      loads.push(source);
      return answers[sourceKey(source)] ?? null;
    }
    async render() {
      renders++;
      return { close: () => {} };
    }
    dispose() {}
  },
}));

let files: string[] = [];
let renders = 0;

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

function shown(instance: VisualizerInstance, reducedMotion = false): string[] {
  const { ctx, text } = context();
  instance.render(ctx, 640, 360, { reducedMotion, preview: false });
  return text;
}

/** Waits for the preset's chain of awaited folder reads and frame replies. */
const settle = () => vi.advanceTimersByTimeAsync(0);

/** A stage that has had its first draw, so it has loaded. */
async function stage(preset = shaderPreset("frame.html")) {
  const instance = preset.create("full");
  instance.step(0, false);
  await settle();
  return instance;
}

describe("shader preset", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    loads.length = 0;
    themeCalls.length = 0;
    frames = 0;
    renders = 0;
    answers = {};
    mockBuiltins = [];
    files = ["a.milk", "b.milk", "c.milk"];
    vi.mocked(invoke).mockImplementation(async (command: string) =>
      command === "list_shader_presets" ? files : "text",
    );
    appSettingsStore.set("shader_preset_file", "");
    appSettingsStore.setJson("shader_preset_pinned", []);
  });

  afterEach(() => vi.useRealTimers());

  it("opens the last used file and moves to the next on a click, remembering it", async () => {
    appSettingsStore.set("shader_preset_file", "b.milk");
    const instance = await stage();
    expect(loads.map(sourceKey)).toEqual(["b.milk"]);

    expect(instance.onClick?.(0, 0)).toBe(true);
    await settle();
    expect(loads.map(sourceKey)).toEqual(["b.milk", "c.milk"]);
    expect(appSettingsStore.get("shader_preset_file")).toBe("c.milk");
    expect(shown(instance)).toContain("c");
  });

  it("lists bundled presets alphabetically before user files under the Luminous group and loads them without disk reads", async () => {
    mockBuiltins = [
      { id: "vinyl-sheen", name: "Vinyl Sheen" },
      { id: "acrylic-caustics", name: "Acrylic Caustics" },
      { id: "orbital-crescent", name: "Orbital Crescent" },
    ];
    const preset = shaderPreset("frame.html");
    const instance = await stage(preset);

    expect(loads).toEqual([{ kind: "builtin", id: "acrylic-caustics" }]);
    expect(invoke).not.toHaveBeenCalledWith("read_shader_preset", expect.anything());
    expect(appSettingsStore.get("shader_preset_file")).toBe("builtin:acrylic-caustics");
    expect(shown(instance)).toContain("Acrylic Caustics");

    expect(await preset.variants?.list()).toEqual([
      "builtin:acrylic-caustics",
      "builtin:orbital-crescent",
      "builtin:vinyl-sheen",
      "a.milk",
      "b.milk",
      "c.milk",
    ]);
    expect(preset.variants?.label("builtin:orbital-crescent")).toBe("Luminous/Orbital Crescent");
    expect(preset.variants?.label("pack/a.milk")).toBe("pack/a");
    expect(preset.variants?.themed?.("builtin:orbital-crescent")).toBe(true);
    expect(preset.variants?.themed?.("a.milk")).toBe(false);

    // Clicking cycles through bundled presets in alphabetical order and then into user files.
    expect(instance.onClick?.(0, 0)).toBe(true);
    await settle();
    expect(instance.onClick?.(0, 0)).toBe(true);
    await settle();
    expect(instance.onClick?.(0, 0)).toBe(true);
    await settle();
    expect(loads.map(sourceKey)).toEqual([
      "builtin:acrylic-caustics",
      "builtin:orbital-crescent",
      "builtin:vinyl-sheen",
      "a.milk",
    ]);
  });

  it("plays bundled presets even when the user's preset folder is empty", async () => {
    files = [];
    mockBuiltins = [{ id: "lantern", name: "Lantern" }];
    const instance = await stage();
    expect(loads).toEqual([{ kind: "builtin", id: "lantern" }]);
    expect(shown(instance)).toContain("Lantern");
  });

  it("forwards theme changes to the frame and redraws once when paused", async () => {
    const instance = await stage();
    instance.setTheme(LUMINOUS_DARK_COLORS);
    // Repeated identical theme is a no-op.
    instance.setTheme({ ...LUMINOUS_DARK_COLORS });
    expect(themeCalls).toHaveLength(1);
    expect(themeCalls[0]).toMatchObject({ blend: false, theme: { isDark: true } });

    shown(instance);
    await settle();
    renders = 0;

    // Switching to a light theme while paused triggers a single redraw with blend: false.
    instance.setTheme(LUMINOUS_LIGHT_COLORS);
    expect(themeCalls).toHaveLength(2);
    expect(themeCalls[1]).toMatchObject({ blend: false, theme: { isDark: false } });
    expect(instance.step(0, false)).toBe(true);
    shown(instance);
    await settle();
    expect(renders).toBe(1);

    // While actively playing without reduced motion, theme transitions blend smoothly.
    instance.push({ bands: [], playing: true, onset: 0, scope: null, detail: null, pcm: null });
    instance.setTheme(LUMINOUS_DARK_COLORS);
    expect(themeCalls[2]).toMatchObject({ blend: true, theme: { isDark: true } });

    // Under reduced motion, theme transitions snap instead of blending.
    instance.step(16, true);
    instance.setTheme(LUMINOUS_LIGHT_COLORS);
    expect(themeCalls[3]).toMatchObject({ blend: false, theme: { isDark: false } });
  });

  it("opens a file picked from the list, once", async () => {
    const instance = await stage();
    instance.setVariant?.("c.milk");
    instance.setVariant?.("c.milk");
    await settle();
    expect(loads.map(sourceKey)).toEqual(["a.milk", "c.milk"]);
  });

  it("keeps a file picked while another is still loading", async () => {
    const instance = shaderPreset("frame.html").create("full");
    instance.step(0, false);
    appSettingsStore.set("shader_preset_file", "c.milk");
    instance.setVariant?.("c.milk");
    await settle();
    expect(loads.map(sourceKey)).toEqual(["a.milk", "c.milk"]);
    expect(appSettingsStore.get("shader_preset_file")).toBe("c.milk");
  });

  it("loads nothing until first drawn, then keeps the host drawing while paused", async () => {
    const instance = shaderPreset("frame.html").create("full");
    instance.setVariant?.("b.milk");
    await settle();
    expect(frames).toBe(0);
    expect(loads).toEqual([]);

    expect(instance.step(0, false)).toBe(true);
    await settle();
    expect(loads.map(sourceKey)).toEqual(["b.milk"]);
  });

  it("does not try an empty folder again on later draws", async () => {
    files = [];
    const instance = await stage();
    vi.mocked(invoke).mockClear();
    instance.step(16, false);
    await settle();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("creates no frame when disposed while loading", async () => {
    const instance = shaderPreset("frame.html").create("full");
    instance.step(0, false);
    instance.dispose?.();
    await settle();
    expect(frames).toBe(0);
  });

  it("draws a newly picked file while paused", async () => {
    const instance = await stage();
    shown(instance);
    await settle();
    renders = 0;
    shown(instance);
    expect(renders).toBe(0);

    instance.setVariant?.("b.milk");
    await settle();
    shown(instance);
    expect(renders).toBe(1);
  });

  it("passes over a file it cannot play and says why", async () => {
    answers = { "a.milk": "shaders" };
    const instance = await stage();
    expect(loads.map(sourceKey)).toEqual(["a.milk", "b.milk"]);
    expect(shown(instance).join()).toContain("Skipped a: its shaders");
  });

  it("remembers that a file failed until it plays again", async () => {
    const preset = shaderPreset("frame.html");
    const variants = preset.variants;
    answers = { "a.milk": "shaders" };
    const instance = await stage(preset);
    expect(variants?.failed?.("a.milk")).toBe(true);
    expect(variants?.failed?.("b.milk")).toBe(false);

    answers = {};
    instance.setVariant?.("a.milk");
    await settle();
    expect(variants?.failed?.("a.milk")).toBe(false);
  });

  it("saves pinned presets including bundled ids, and pinning twice changes nothing", () => {
    const variants = shaderPreset("frame.html").variants;
    variants?.setPinned("builtin:orbital-crescent", true);
    variants?.setPinned("builtin:orbital-crescent", true);
    variants?.setPinned("a.milk", true);
    variants?.setPinned("builtin:orbital-crescent", false);
    expect([...(variants?.pinned() ?? [])]).toEqual(["a.milk"]);
    expect(appSettingsStore.get("shader_preset_pinned")).toBe(JSON.stringify(["a.milk"]));
  });

  it("says how to add presets when both bundled catalog and folder are empty", async () => {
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
