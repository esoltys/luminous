/**
 * The sandboxed frame a shader visualizer pack renders in. The frame is an add-on page
 * (`sandbox="allow-scripts"`: opaque origin, no Tauri IPC, no network) that stays hidden
 * and answers one request at a time with a picture.
 *
 * Messages, all carrying `luminousAddon: 1`:
 * - frame → app `ready`, once its scripts have run.
 * - app → frame `load {name, text, width, height}`, answered by `loaded` or
 *   `failed {reason: "shaders" | "invalid"}`.
 * - app → frame `render {left, right, width, height}` (bytes centred on 128), answered by
 *   `frame {bitmap}`.
 */

/** Why a preset could not be shown. `hung` means the frame stopped answering. */
export type PresetFailure = "shaders" | "invalid" | "hung";

export interface FrameSize {
  width: number;
  height: number;
}

interface Reply {
  luminousAddon: 1;
  kind: "ready" | "loaded" | "failed" | "frame";
  reason?: string;
  bitmap?: ImageBitmap;
}

/** A frame that takes longer than this to answer is treated as hung. */
const REPLY_TIMEOUT_MS = 5000;

/**
 * One hidden frame. Calls may overlap: requests are sent one at a time, so each gets its
 * own answer. A reply that times out leaves the frame hung for good: later calls answer
 * at once, and a picture that still arrives is closed. Dispose of it and make another.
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

  /** Rejects when the frame never started, which no other preset would change. */
  async load(name: string, text: string, size: FrameSize): Promise<PresetFailure | null> {
    if (!(await this.ready)) throw new Error("the visualizer frame did not start");
    const reply = await this.ask({ kind: "load", name, text, ...size });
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

  private ask(message: Record<string, unknown>): Promise<Reply | null> {
    const reply = this.last.then(() => this.send(message));
    this.last = reply;
    return reply;
  }

  private send(message: Record<string, unknown>): Promise<Reply | null> {
    if (this.disposed || this.hung) return Promise.resolve(null);
    const reply = this.nextReply();
    // The frame's origin is opaque, so "*" is the only usable target.
    this.element.contentWindow?.postMessage({ luminousAddon: 1, ...message }, "*");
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
    // A picture nobody is waiting for would hold its memory until garbage collection.
    if (this.settle) this.finish(event.data);
    else event.data.bitmap?.close();
  };
}
