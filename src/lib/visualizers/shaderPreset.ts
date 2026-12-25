/**
 * The "Visualizer engine" visualizer (#3092): plays presets bundled inside the add-on
 * alongside the files in the user's preset folder through an add-on's sandboxed engine.
 * One entry in the selector; clicking the stage moves to the next preset, and the combined
 * catalog forms its variants.
 */
import { invoke } from "@tauri-apps/api/core";
import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { ADDON_VISUALIZERS } from "../addons/catalog";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { i18n } from "../stores/i18n.svelte";
import type { ThemeColors } from "../stores/theme.svelte";
import { palettesEqual, toAddonPalette, type AddonPalette } from "../utils/addonBridge";
import {
  ShaderFrame,
  type BuiltinShaderPreset,
  type FrameSize,
  type PresetFailure,
  type ShaderPresetSource,
} from "./shaderFrame";
import type {
  VisualizerFrame,
  VisualizerInstance,
  VisualizerPreset,
  VisualizerRenderOptions,
  VisualizerSize,
  VisualizerVariants,
} from "./types";

const SHADER_PRESET_ID = "shader-presets";
const FILE_SETTING = "shader_preset_file";
/** A JSON list of variant identifiers, synced across PCs. */
const PINNED_SETTING = "shader_preset_pinned";
/** Reserved prefix for presets bundled in the add-on; cannot appear in relative disk paths. */
const BUILTIN_PREFIX = "builtin:";
/** The still shown in the playbar slot, where the engine never runs. */
const STILL =
  ADDON_VISUALIZERS.find((e) => e.id === "shader-visualizer")?.art[0] ??
  "addons/shader-visualizer-prism-cathedral.png";
/** The engine never draws larger than this; the canvas scales it up. */
const MAX_WIDTH = 1280;
const NOTICE_MS = 4000;
const SILENCE: readonly number[] = new Array<number>(1024).fill(128);

const FAILURE_KEYS: Record<PresetFailure, string> = {
  shaders: "visualizers.shaderSkippedShaders",
  invalid: "visualizers.shaderSkippedInvalid",
  hung: "visualizers.shaderSkippedHung",
};

/** Variants that failed when last tried. Kept on this machine only: it depends on its GPU. */
const FAILED_KEY = "shader_preset_failures";
const failedFiles = new SvelteSet<string>(readFailed());

function readFailed(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(FAILED_KEY) ?? "[]");
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
}

function setFailed(variant: string, failed: boolean): void {
  if (failedFiles.has(variant) === failed) return;
  if (failed) failedFiles.add(variant);
  else failedFiles.delete(variant);
  try {
    localStorage.setItem(FAILED_KEY, JSON.stringify([...failedFiles]));
  } catch (e) {
    console.warn("Could not save the failed shader presets:", e);
  }
}

function builtinIdOf(variant: string): string | null {
  return variant.startsWith(BUILTIN_PREFIX) ? variant.slice(BUILTIN_PREFIX.length) : null;
}

function toBuiltinVariant(id: string): string {
  return `${BUILTIN_PREFIX}${id}`;
}

function fallbackBuiltinName(id: string): string {
  const spaced = id.replace(/[-_]+/g, " ").trim();
  return spaced ? spaced[0].toUpperCase() + spaced.slice(1) : id;
}

function withoutExtension(file: string): string {
  return file.replace(/\.(milk|json)$/i, "");
}

/**
 * Shared catalog of bundled presets advertised by one add-on URL. Populated when the
 * stage's frame finishes `ready` and kept across `releaseWhenInactive` recreations so
 * the variant picker stays responsive and shows exact bundled names.
 */
class BuiltinCatalog {
  private ids: string[] = [];
  private readonly names = new SvelteMap<string, string>();
  private inFlight: Promise<readonly BuiltinShaderPreset[]> | null = null;

  /** Records the active frame's `builtins()` lookup so the picker can await it if opened early. */
  async discover(frame: ShaderFrame): Promise<readonly BuiltinShaderPreset[]> {
    const pending = frame.builtins();
    this.inFlight = pending;
    try {
      const list = [...(await pending)].sort((a, b) =>
        a.name.localeCompare(b.name, undefined, { sensitivity: "base" }),
      );
      if (this.inFlight === pending) {
        this.ids = list.map((b) => b.id);
        this.names.clear();
        for (const item of list) this.names.set(item.id, item.name);
      }
      return list;
    } finally {
      if (this.inFlight === pending) this.inFlight = null;
    }
  }

  /** Ordered bundled variant identifiers (`builtin:<id>`), awaiting an in-flight discovery if any. */
  async variants(): Promise<string[]> {
    if (this.inFlight) {
      await this.inFlight.catch(() => {});
    }
    return this.ids.map(toBuiltinVariant);
  }

  /** Display label for a variant, with its folder/group ahead of `/` for the picker. */
  label(variant: string): string {
    const id = builtinIdOf(variant);
    if (id === null) return withoutExtension(variant);
    const group = i18n.t("visualizers.shaderBundledGroup");
    return `${group}/${this.nameOf(id)}`;
  }

  /** Short display title for the stage notice (no folder prefix or extension). */
  displayName(variant: string): string {
    const id = builtinIdOf(variant);
    if (id !== null) return this.nameOf(id);
    return withoutExtension(variant.slice(variant.lastIndexOf("/") + 1));
  }

  private nameOf(id: string): string {
    return this.names.get(id) ?? fallbackBuiltinName(id);
  }
}

class StillSlot implements VisualizerInstance {
  private image = new Image();

  constructor() {
    this.image.src = STILL;
  }

  setTheme(): void {}
  push(): void {}

  step(): boolean {
    return !this.image.complete;
  }

  render(ctx: CanvasRenderingContext2D, width: number, height: number): void {
    if (!this.image.naturalWidth) return;
    const scale = Math.max(width / this.image.naturalWidth, height / this.image.naturalHeight);
    const w = this.image.naturalWidth * scale;
    const h = this.image.naturalHeight * scale;
    ctx.drawImage(this.image, (width - w) / 2, (height - h) / 2, w, h);
  }
}

class ShaderStage implements VisualizerInstance {
  private frame: ShaderFrame | null = null;
  private current: string | null = null;
  /** The variant last asked for, by the user's saved choice or the list. */
  private requested = appSettingsStore.get(FILE_SETTING) ?? "";
  private picture: ImageBitmap | null = null;
  /** A preset or theme change has arrived that `picture` doesn't show yet. */
  private stale = false;
  /** Set by the first load. Until then the stage holds no frame. */
  private started = false;
  private loading = false;
  private rendering = false;
  private playing = false;
  private reducedMotion = false;
  private left = SILENCE;
  private right = SILENCE;
  private size: FrameSize = { width: 640, height: 360 };
  private notice = "";
  private noticeMs = 0;
  private colors: ThemeColors | null = null;
  private palette: AddonPalette | null = null;
  private disposed = false;

  constructor(
    private readonly url: string,
    private readonly catalog: BuiltinCatalog,
  ) {}

  setVariant(name: string): void {
    if (name === this.requested) return;
    this.requested = name;
    // The first draw, or a load in progress when it finishes, picks this up.
    if (this.started && !this.loading) void this.open(0);
  }

  setTheme(colors: ThemeColors): void {
    this.colors = colors;
    const next = toAddonPalette(colors);
    if (palettesEqual(this.palette, next)) return;
    this.palette = next;
    const blend = this.playing && !this.reducedMotion;
    this.frame?.setTheme(next, { blend });
    // Repaint once even while paused or under reduced motion so theme-adaptive presets update.
    if (this.current !== null) this.stale = true;
  }

  push(data: VisualizerFrame): void {
    this.playing = data.playing;
    if (data.pcm) {
      this.left = data.pcm.left;
      this.right = data.pcm.right;
    }
  }

  onClick(): boolean {
    if (this.loading) return false;
    void this.open(1);
    return true;
  }

  hitTest(): boolean {
    return true;
  }

  step(dtMs: number, reducedMotion: boolean): boolean {
    this.reducedMotion = reducedMotion;
    // Loading starts here rather than in `render`, so this answer keeps the host drawing
    // until the preset arrives, even while paused. Once only: a failure isn't retried.
    if (!this.started) void this.open(0);
    this.noticeMs = Math.max(0, this.noticeMs - dtMs);
    return (
      (this.playing && !reducedMotion) ||
      this.loading ||
      this.rendering ||
      this.stale ||
      this.noticeMs > 0
    );
  }

  render(
    ctx: CanvasRenderingContext2D,
    width: number,
    height: number,
    { reducedMotion, preview }: VisualizerRenderOptions,
  ): void {
    const scale = Math.min(1, MAX_WIDTH / width);
    this.size = { width: Math.round(width * scale), height: Math.round(height * scale) };
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, width, height);
    if (this.picture) ctx.drawImage(this.picture, 0, 0, width, height);
    if (this.noticeMs > 0 || !this.picture) this.drawNotice(ctx, width, height);
    // A new preset or theme change is drawn once even while paused or under reduced motion.
    const wanted = !this.picture || this.stale || (this.playing && !reducedMotion && !preview);
    if (wanted && this.current !== null && !this.loading && !this.rendering) void this.draw();
  }

  dispose(): void {
    this.disposed = true;
    this.frame?.dispose();
    this.picture?.close();
  }

  private drawNotice(ctx: CanvasRenderingContext2D, width: number, height: number): void {
    if (!this.notice) return;
    ctx.font = "14px sans-serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = this.colors?.["color-text-primary"] ?? "#fff";
    ctx.shadowColor = "#000";
    ctx.shadowBlur = 6;
    ctx.fillText(this.notice, width / 2, height * 0.82, width - 32);
    ctx.shadowBlur = 0;
  }

  private say(text: string): void {
    this.notice = text;
    this.noticeMs = NOTICE_MS;
  }

  private ensureFrame(): ShaderFrame {
    if (!this.frame) {
      this.frame = new ShaderFrame(this.url);
      if (this.palette) this.frame.setTheme(this.palette, { blend: false });
    }
    return this.frame;
  }

  private async draw(): Promise<void> {
    this.rendering = true;
    this.stale = false;
    const frame = this.frame;
    const picture = await frame?.render(this.left, this.right, this.size);
    this.rendering = false;
    // A frame replaced meanwhile says nothing about the current one.
    if (this.disposed || this.frame !== frame) {
      picture?.close();
    } else if (picture) {
      this.picture?.close();
      this.picture = picture;
    } else {
      if (this.current !== null) setFailed(this.current, true);
      this.say(i18n.t(FAILURE_KEYS.hung, { name: this.catalog.displayName(this.current ?? "") }));
      this.discardFrame();
      this.current = null;
    }
  }

  private discardFrame(): void {
    this.frame?.dispose();
    this.frame = null;
  }

  /**
   * Loads the variant `step` places from the current one (0: the last one used), passing
   * over any that fail. Bundled presets come first, followed by the user's preset folder
   * (listed again each time so new files appear).
   */
  private async open(step: 0 | 1): Promise<void> {
    this.started = true;
    this.loading = true;
    const asked = this.requested;
    try {
      const files = await invoke<string[]>("list_shader_presets");
      if (this.disposed) return;
      const frame = this.ensureFrame();
      const builtins = await this.catalog.discover(frame);
      if (this.disposed) return;
      const variants = [...builtins.map((b) => toBuiltinVariant(b.id)), ...files];
      if (!variants.length) {
        this.discardFrame();
        this.current = null;
        this.say(i18n.t("visualizers.shaderFolderEmpty"));
        return;
      }
      const from = step ? (this.current ?? asked) : asked;
      const at = variants.indexOf(from);
      const start = at < 0 ? 0 : at + step;
      let failure = "";
      for (let tried = 0; tried < variants.length && !this.disposed; tried++) {
        const variant = variants[(start + tried) % variants.length];
        const problem = await this.tryLoad(variant);
        if (this.disposed) return;
        // A frame that hangs while loading may be the engine's fault, not the preset's.
        if (problem !== "hung") setFailed(variant, problem !== null);
        if (!problem) {
          this.current = variant;
          this.stale = true;
          // Saving over a preset picked during this load would undo the pick.
          if (this.requested === asked) {
            this.requested = variant;
            appSettingsStore.set(FILE_SETTING, variant);
          }
          this.say(failure || this.catalog.displayName(variant));
          return;
        }
        failure = i18n.t(FAILURE_KEYS[problem], { name: this.catalog.displayName(variant) });
        this.say(failure);
      }
      this.current = null;
    } catch (e) {
      // Dropped while the frame was still starting.
      if (this.disposed) return;
      console.error("Failed to open a shader preset:", e);
      this.say(i18n.t("visualizers.shaderUnavailable"));
    } finally {
      this.loading = false;
      // Another preset was picked while this one was loading.
      if (!this.disposed && this.requested !== asked && this.requested !== this.current) {
        void this.open(0);
      }
    }
  }

  private async tryLoad(variant: string): Promise<PresetFailure | null> {
    const builtinId = builtinIdOf(variant);
    let source: ShaderPresetSource;
    if (builtinId !== null) {
      source = { kind: "builtin", id: builtinId };
    } else {
      let text: string;
      try {
        text = await invoke<string>("read_shader_preset", { name: variant });
      } catch (e) {
        console.warn(`Could not read shader preset ${variant}:`, e);
        return "invalid";
      }
      if (this.disposed) return null;
      source = { kind: "file", name: variant, text };
    }
    const frame = this.ensureFrame();
    const problem = await frame.load(source, this.size);
    if (problem === "hung") this.discardFrame();
    return problem;
  }
}

function pinnedFiles(): Set<string> {
  const saved = appSettingsStore.getJson<unknown>(PINNED_SETTING, []);
  return new Set(Array.isArray(saved) ? saved : []);
}

function createVariants(catalog: BuiltinCatalog): VisualizerVariants {
  return {
    list: async () => {
      const [builtins, files] = await Promise.all([
        catalog.variants(),
        invoke<string[]>("list_shader_presets"),
      ]);
      return [...builtins, ...files];
    },
    selected: () => appSettingsStore.get(FILE_SETTING) || null,
    select: (name) => appSettingsStore.set(FILE_SETTING, name),
    pinned: pinnedFiles,
    setPinned: (name, pinned) => {
      const files = pinnedFiles();
      if (pinned) files.add(name);
      else files.delete(name);
      appSettingsStore.setJson(PINNED_SETTING, [...files]);
    },
    label: (name) => catalog.label(name),
    failed: (name) => failedFiles.has(name),
    themed: (name) => builtinIdOf(name) !== null,
  };
}

/** The preset for a pack whose page is at `url`. */
export function shaderPreset(url: string): VisualizerPreset {
  const catalog = new BuiltinCatalog();
  return {
    id: SHADER_PRESET_ID,
    labelKey: "visualizers.shaderPresets",
    needs: ["pcm"],
    variants: createVariants(catalog),
    releaseWhenInactive: true,
    create(size: VisualizerSize): VisualizerInstance {
      return size === "mini" ? new StillSlot() : new ShaderStage(url, catalog);
    },
  };
}
