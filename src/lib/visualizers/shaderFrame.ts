/**
 * The sandboxed frame a shader visualizer pack renders in. The frame is an add-on page
 * (`sandbox="allow-scripts"`: opaque origin, no Tauri IPC, no network) that stays hidden
 * and answers one request at a time with a picture.
 *
 * Messages, all carrying `luminousAddon: 1`:
 * - frame → app `ready {builtins?}`, once its scripts have run. `builtins` lists presets
 *   bundled inside the add-on; older bundles omit it.
 * - app → frame `theme {theme, blend}` (fire-and-forget notification, never replied to).
 *   Queued until `ready` so the frame always receives the active theme before its first load.
 * - app → frame `load {name, text, width, height}` (disk file) or
 *   `load {builtinId, width, height}` (bundled preset), answered by `loaded` or
 *   `failed {reason: "shaders" | "invalid"}`.
 * - app → frame `render {left, right, width, height}` (bytes centred on 128), answered by
 *   `frame {bitmap}`.
 */
import type { AddonPalette } from "../utils/addonBridge";

/** Why a preset could not be shown. `hung` means the frame stopped answering. */
export type PresetFailure = "shaders" | "invalid" | "hung";

export interface FrameSize {
  width: number;
  height: number;
}

/** A read-only preset bundled inside the visualizer add-on itself. */
export interface BuiltinShaderPreset {
  /** Stable identifier unique within the add-on (never contains `:` or `/`). */
  readonly id: string;
  /** Display name shown in the variant picker under the bundled group label. */
  readonly name: string;
}

/** Either a user preset file read from disk or a preset bundled in the add-on. */
export type ShaderPresetSource =
  | { readonly kind: "file"; readonly name: string; readonly text: string }
  | { readonly kind: "builtin"; readonly id: string };

interface Reply {
  luminousAddon: 1;
  kind: "ready" | "loaded" | "failed" | "frame";
  reason?: string;
  bitmap?: ImageBitmap;
  builtins?: unknown;
}

/** A frame that takes longer than this to answer is treated as hung. */
const REPLY_TIMEOUT_MS = 5000;

/** Extracts valid `{id, name}` entries from a `ready` message's optional `builtins` list. */
function parseBuiltins(raw: unknown): BuiltinShaderPreset[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const result: BuiltinShaderPreset[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const { id, name } = item as { id?: unknown; name?: unknown };
    if (typeof id !== "string" || typeof name !== "string") continue;
    const trimmedId = id.trim();
    const trimmedName = name.replace(/\s*\/\s*/g, " ").trim();
    if (!trimmedId || !trimmedName || trimmedId.includes(":") || trimmedId.includes("/")) continue;
    if (seen.has(trimmedId)) continue;
    seen.add(trimmedId);
    result.push({ id: trimmedId, name: trimmedName });
  }
  return result;
}

/**
 * One hidden frame. Request/reply calls may overlap: they are sent one at a time, so each
 * gets its own answer. Theme updates are fire-and-forget notifications so older add-on
 * versions that ignore them never time out. A reply that times out leaves the frame hung
 * for good: later calls answer at once, and a picture that still arrives is closed.
 */
export class ShaderFrame {
  private readonly element: HTMLIFrameElement;
  private readonly ready: Promise<Reply | null>;
  /** The newest request; the next one waits for it. */
  private last: Promise<unknown>;
  private settle: ((reply: Reply | null) => void) | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private disposed = false;
  private hung = false;
  private isReady = false;
  private builtinPresets: BuiltinShaderPreset[] = [];
  private latestTheme: { readonly theme: AddonPalette; readonly blend: boolean } | null = null;

  constructor(url: string) {
    const element = document.createElement("iframe");
    element.setAttribute("sandbox", "allow-scripts");
    element.setAttribute("referrerpolicy", "no-referrer");
    element.setAttribute("aria-hidden", "true");
    element.tabIndex = -1;
    element.dataset.shaderFrame = "";
    element.style.cssText =
      "position:fixed;left:-10px;top:0;width:1px;height:1px;border:0;pointer-events:none";
    this.element = element;
    window.addEventListener("message", this.onMessage);
    this.ready = this.nextReply();
    this.last = this.ready;
    element.src = url;
    document.body.appendChild(element);
  }

  /**
   * Resolves once the frame is ready with the presets bundled inside the add-on
   * (an empty list for add-on versions that bundle none). Rejects when the frame
   * never started, matching `load`.
   */
  async builtins(): Promise<readonly BuiltinShaderPreset[]> {
    if (!(await this.ready)) throw new Error("the visualizer frame did not start");
    return this.builtinPresets;
  }

  /**
   * Sends the active Luminous theme palette to the frame. Fire-and-forget: never blocks
   * rendering or times out on older add-on versions. If called before the frame is ready,
   * the latest palette is flushed immediately when `ready` arrives (without blending).
   */
  setTheme(theme: AddonPalette, options?: { readonly blend?: boolean }): void {
    const blend = options?.blend ?? true;
    this.latestTheme = { theme, blend };
    if (this.isReady && !this.disposed && !this.hung) {
      this.post({ kind: "theme", theme, blend });
    }
  }

  /** Rejects when the frame never started, which no other preset would change. */
  async load(source: ShaderPresetSource, size: FrameSize): Promise<PresetFailure | null> {
    if (!(await this.ready)) throw new Error("the visualizer frame did not start");
    const payload =
      source.kind === "builtin"
        ? { kind: "load", builtinId: source.id, ...size }
        : { kind: "load", name: source.name, text: source.text, ...size };
    const reply = await this.ask(payload);
    if (!reply) return "hung";
    if (reply.kind === "loaded") return null;
    return reply.reason === "shaders" ? "shaders" : "invalid";
  }

  /** The next picture, or null when the frame is hung. */
  async render(
    left: readonly number[],
    right: readonly number[],
    size: FrameSize,
  ): Promise<ImageBitmap | null> {
    const reply = await this.ask({ kind: "render", left, right, ...size });
    return reply?.bitmap ?? null;
  }

  dispose(): void {
    this.disposed = true;
    window.removeEventListener("message", this.onMessage);
    this.finish(null);
    this.element.remove();
  }

  private post(message: Record<string, unknown>): void {
    // The frame's origin is opaque, so "*" is the only usable target.
    this.element.contentWindow?.postMessage({ luminousAddon: 1, ...message }, "*");
  }

  private ask(message: Record<string, unknown>): Promise<Reply | null> {
    const reply = this.last.then(() => this.send(message));
    this.last = reply;
    return reply;
  }

  private send(message: Record<string, unknown>): Promise<Reply | null> {
    if (this.disposed || this.hung) return Promise.resolve(null);
    const reply = this.nextReply();
    this.post(message);
    return reply;
  }

  private nextReply(): Promise<Reply | null> {
    return new Promise((resolve) => {
      this.settle = resolve;
      this.timer = setTimeout(() => {
        this.hung = true;
        this.finish(null);
      }, REPLY_TIMEOUT_MS);
    });
  }

  private finish(reply: Reply | null): void {
    clearTimeout(this.timer);
    const settle = this.settle;
    this.settle = null;
    settle?.(reply);
  }

  private readonly onMessage = (event: MessageEvent<Reply>) => {
    if (event.source !== this.element.contentWindow || event.data?.luminousAddon !== 1) return;
    if (event.data.kind === "ready" && !this.isReady) {
      this.isReady = true;
      this.builtinPresets = parseBuiltins(event.data.builtins);
      // Deliver the initial theme before any queued `load` runs so the first frame uses it.
      if (this.latestTheme && !this.disposed && !this.hung) {
        this.post({ kind: "theme", theme: this.latestTheme.theme, blend: false });
      }
    }
    // A picture nobody is waiting for would hold its memory until garbage collection.
    if (this.settle) this.finish(event.data);
    else event.data.bitmap?.close();
  };
}
