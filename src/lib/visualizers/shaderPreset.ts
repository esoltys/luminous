/**
 * The "Visualizer engine" visualizer (#3092): plays presets bundled inside the add-on
 * alongside the files in the user's preset folder through an add-on's sandboxed engine.
 * One entry in the selector; clicking the stage moves to the next preset, and the combined
 * catalog forms its variants.
 */
import { invoke } from "@tauri-apps/api/core";
import { SvelteMap, SvelteSet } from "svelte/reactivity";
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
/** The still shown in the playbar slot and the visualizer menu, where the engine never runs. */
const STILL = "addons/shader-visualizer-chladni-plate.png";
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
function readFailed(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(FAILED_KEY) ?? "[]");
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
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
 * One preset's variants: the presets bundled in its add-on, then the files in the user's folder,
 * and which of them failed last time. The bundled ones are learnt when the stage's frame is ready
 * and kept across `releaseWhenInactive` recreations so the picker stays responsive.
 */
class ShaderVariantCatalog {
  private readonly failures = new SvelteSet<string>(readFailed());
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

  /** Every variant in playing order, awaiting a discovery already under way. The folder is listed
   * each time so new files appear; pass `listed` when the caller has just listed it. */
  async variants(listed?: string[]): Promise<string[]> {
    const [files] = await Promise.all([
      listed ?? invoke<string[]>("list_shader_presets"),
      this.inFlight?.catch(() => {}),
    ]);
    return [...this.ids.map(toBuiltinVariant), ...files];
  }

  failed(variant: string): boolean {
    return this.failures.has(variant);
  }

  setFailed(variant: string, failed: boolean): void {
    if (this.failures.has(variant) === failed) return;
    if (failed) this.failures.add(variant);
    else this.failures.delete(variant);
    try {
      localStorage.setItem(FAILED_KEY, JSON.stringify([...this.failures]));
    } catch (e) {
      console.warn("Could not save the failed shader presets:", e);
    }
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

type LoadOutcome =
  { kind: "loaded" } | { kind: "failed"; failure: PresetFailure } | { kind: "disposed" };

class StillSlot implements VisualizerInstance {
  private image = new Image();
  readonly loaded: Promise<void>;

  constructor() {
    this.loaded = new Promise((resolve) => {
      this.image.onload = this.image.onerror = () => resolve();
    });
    this.image.src = STILL;
  }

  setTheme(): void {}
  push(): void {}

  step(): boolean {
    return false;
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
  /** `new` until the first load, during which the stage holds no frame. */
  private phase: "new" | "loading" | "ready" | "disposed" = "new";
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

  constructor(
    private readonly url: string,
    private readonly catalog: ShaderVariantCatalog,
  ) {}

  /** A getter, so a check after an `await` isn't narrowed away by one before it. */
  private get disposed(): boolean {
    return this.phase === "disposed";
  }

  private get loading(): boolean {
    return this.phase === "loading";
  }

  setVariant(name: string): void {
    if (name === this.requested) return;
    this.requested = name;
    // The first draw, or a load in progress when it finishes, picks this up.
    if (this.phase === "ready") void this.open(0);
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
    if (this.phase === "new") void this.open(0);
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
    this.phase = "disposed";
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
      if (this.current !== null) this.catalog.setFailed(this.current, true);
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
    if (this.disposed) return;
    this.phase = "loading";
    const asked = this.requested;
    try {
      const files = await invoke<string[]>("list_shader_presets");
      if (this.disposed) return;
      const frame = this.ensureFrame();
      await this.catalog.discover(frame);
      if (this.disposed) return;
      const variants = await this.catalog.variants(files);
      if (this.disposed) return;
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
        const outcome = await this.tryLoad(variant);
        if (outcome.kind === "disposed" || this.disposed) return;
        const problem = outcome.kind === "failed" ? outcome.failure : null;
        // A frame that hangs while loading may be the engine's fault, not the preset's.
        if (problem !== "hung") this.catalog.setFailed(variant, problem !== null);
        if (problem === null) {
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
      if (!this.disposed) {
        this.phase = "ready";
        // Another preset was picked while this one was loading.
        if (this.requested !== asked && this.requested !== this.current) void this.open(0);
      }
    }
  }

  private async tryLoad(variant: string): Promise<LoadOutcome> {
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
        return { kind: "failed", failure: "invalid" };
      }
      if (this.disposed) return { kind: "disposed" };
      source = { kind: "file", name: variant, text };
    }
    const frame = this.ensureFrame();
    const problem = await frame.load(source, this.size);
    if (problem === "hung") this.discardFrame();
    return problem === null ? { kind: "loaded" } : { kind: "failed", failure: problem };
  }
}

function pinnedVariants(): Set<string> {
  const saved = appSettingsStore.getJson<unknown>(PINNED_SETTING, []);
  return new Set(Array.isArray(saved) ? saved : []);
}

function createVariants(catalog: ShaderVariantCatalog): VisualizerVariants {
  return {
    list: () => catalog.variants(),
    selected: () => appSettingsStore.get(FILE_SETTING) || null,
    select: (name) => appSettingsStore.set(FILE_SETTING, name),
    pinned: pinnedVariants,
    setPinned: (name, pinned) => {
      const names = pinnedVariants();
      if (pinned) names.add(name);
      else names.delete(name);
      appSettingsStore.setJson(PINNED_SETTING, [...names]);
    },
    label: (name) => catalog.label(name),
    failed: (name) => catalog.failed(name),
    themed: (name) => builtinIdOf(name) !== null,
  };
}

/** The preset for a pack whose page is at `url`. */
export function shaderPreset(url: string): VisualizerPreset {
  const catalog = new ShaderVariantCatalog();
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
