/**
 * The "Visualizer engine" visualizer (#3092): plays the files in the user's preset folder
 * through an add-on's sandboxed engine. One entry in the selector; clicking the stage
 * moves to the next file, and the files are its variants.
 */
import { invoke } from "@tauri-apps/api/core";
import { SvelteSet } from "svelte/reactivity";
import { appSettingsStore } from "../stores/appSettings.svelte";
import { i18n } from "../stores/i18n.svelte";
import type { ThemeColors } from "../stores/theme.svelte";
import { ShaderFrame, type FrameSize, type PresetFailure } from "./shaderFrame";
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
/** A JSON list of file names, synced across PCs. */
const PINNED_SETTING = "shader_preset_pinned";
/** The still shown in the playbar slot, where the engine never runs. */
const STILL = "addons/shader-visualizer-lantern.png";
/** The engine never draws larger than this; the canvas scales it up. */
const MAX_WIDTH = 1280;
const NOTICE_MS = 4000;
const SILENCE: readonly number[] = new Array<number>(1024).fill(128);

const FAILURE_KEYS: Record<PresetFailure, string> = {
  shaders: "visualizers.shaderSkippedShaders",
  invalid: "visualizers.shaderSkippedInvalid",
  hung: "visualizers.shaderSkippedHung",
};

/** Files that failed when last tried. Kept on this machine only: it depends on its GPU. */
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

function setFailed(file: string, failed: boolean): void {
  if (failedFiles.has(file) === failed) return;
  if (failed) failedFiles.add(file);
  else failedFiles.delete(file);
  try {
    localStorage.setItem(FAILED_KEY, JSON.stringify([...failedFiles]));
  } catch (e) {
    console.warn("Could not save the failed shader presets:", e);
  }
}

function withoutExtension(file: string): string {
  return file.replace(/\.(milk|json)$/i, "");
}

/** The file name without folders or extension. */
function displayName(file: string): string {
  return withoutExtension(file.slice(file.lastIndexOf("/") + 1));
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
  /** The file last asked for, by the user's saved choice or the list. */
  private requested = appSettingsStore.get(FILE_SETTING) ?? "";
  private picture: ImageBitmap | null = null;
  /** A preset has loaded that `picture` doesn't show yet. */
  private stale = false;
  /** A file has been asked for. Until then the stage holds no frame. */
  private started = false;
  private loading = false;
  private rendering = false;
  private playing = false;
  private left = SILENCE;
  private right = SILENCE;
  private size: FrameSize = { width: 640, height: 360 };
  private notice = "";
  private noticeMs = 0;
  private colors: ThemeColors | null = null;
  private disposed = false;

  constructor(private readonly url: string) {}

  setVariant(name: string): void {
    if (name === this.requested) return;
    this.requested = name;
    // The first draw, or a load in progress when it finishes, picks this up.
    if (this.started && !this.loading) void this.open(0);
  }

  setTheme(colors: ThemeColors): void {
    this.colors = colors;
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
    // Loading starts here rather than in `render`, so this answer keeps the host drawing
    // until the preset arrives, even while paused. Once only: a failure isn't retried.
    if (!this.started) void this.open(0);
    this.noticeMs = Math.max(0, this.noticeMs - dtMs);
    return (this.playing && !reducedMotion) || this.loading || this.rendering || this.noticeMs > 0;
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
    // A new preset is drawn once even while paused or under reduced motion.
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
      this.say(i18n.t(FAILURE_KEYS.hung, { name: displayName(this.current ?? "") }));
      this.discardFrame();
      this.current = null;
    }
  }

  private discardFrame(): void {
    this.frame?.dispose();
    this.frame = null;
  }

  /**
   * Loads the file `step` places from the current one (0: the last one used), passing
   * over any that fail. The folder is listed again each time, so new files appear.
   */
  private async open(step: 0 | 1): Promise<void> {
    this.started = true;
    this.loading = true;
    const asked = this.requested;
    try {
      const files = await invoke<string[]>("list_shader_presets");
      const from = step ? (this.current ?? asked) : asked;
      const at = files.indexOf(from);
      const start = at < 0 ? 0 : at + step;
      let failure = "";
      for (let tried = 0; tried < files.length && !this.disposed; tried++) {
        const file = files[(start + tried) % files.length];
        const problem = await this.tryLoad(file);
        if (this.disposed) return;
        // A frame that hangs while loading may be the engine's fault, not the file's.
        if (problem !== "hung") setFailed(file, problem !== null);
        if (!problem) {
          this.current = file;
          this.stale = true;
          // Saving over a file picked during this load would undo the pick.
          if (this.requested === asked) {
            this.requested = file;
            appSettingsStore.set(FILE_SETTING, file);
          }
          this.say(failure || displayName(file));
          return;
        }
        failure = i18n.t(FAILURE_KEYS[problem], { name: displayName(file) });
        this.say(failure);
      }
      this.current = null;
      if (!files.length) this.say(i18n.t("visualizers.shaderFolderEmpty"));
    } catch (e) {
      // Dropped while the frame was still starting.
      if (this.disposed) return;
      console.error("Failed to open a shader preset:", e);
      this.say(i18n.t("visualizers.shaderUnavailable"));
    } finally {
      this.loading = false;
      // Another file was picked while this one was loading.
      if (!this.disposed && this.requested !== asked && this.requested !== this.current) {
        void this.open(0);
      }
    }
  }

  private async tryLoad(file: string): Promise<PresetFailure | null> {
    let text: string;
    try {
      text = await invoke<string>("read_shader_preset", { name: file });
    } catch (e) {
      console.warn(`Could not read shader preset ${file}:`, e);
      return "invalid";
    }
    if (this.disposed) return null;
    this.frame ??= new ShaderFrame(this.url);
    const problem = await this.frame.load(file, text, this.size);
    if (problem === "hung") this.discardFrame();
    return problem;
  }
}

function pinnedFiles(): Set<string> {
  const saved = appSettingsStore.getJson<unknown>(PINNED_SETTING, []);
  return new Set(Array.isArray(saved) ? saved : []);
}

const PRESET_FILES: VisualizerVariants = {
  list: () => invoke<string[]>("list_shader_presets"),
  selected: () => appSettingsStore.get(FILE_SETTING) || null,
  select: (name) => appSettingsStore.set(FILE_SETTING, name),
  pinned: pinnedFiles,
  setPinned: (name, pinned) => {
    const files = pinnedFiles();
    if (pinned) files.add(name);
    else files.delete(name);
    appSettingsStore.setJson(PINNED_SETTING, [...files]);
  },
  label: withoutExtension,
  failed: (name) => failedFiles.has(name),
};

/** The preset for a pack whose page is at `url`. */
export function shaderPreset(url: string): VisualizerPreset {
  return {
    id: SHADER_PRESET_ID,
    labelKey: "visualizers.shaderPresets",
    needs: ["pcm"],
    variants: PRESET_FILES,
    releaseWhenInactive: true,
    create(size: VisualizerSize): VisualizerInstance {
      return size === "mini" ? new StillSlot() : new ShaderStage(url);
    },
  };
}
