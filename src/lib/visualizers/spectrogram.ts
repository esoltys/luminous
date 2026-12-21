import type { ThemeColors } from "../stores/theme.svelte";
import { hexToRgb, mixRgb } from "../utils/colorUtils";
import { DETAIL_HIGH_HZ, DETAIL_LOW_HZ } from "../utils/detailFeed";
import { SpectrogramEngine } from "./spectrogramEngine";
import type {
  VisualizerFrame,
  VisualizerInstance,
  VisualizerPreset,
  VisualizerRenderOptions,
  VisualizerSize,
} from "./types";

/** History length and frequency detail per view. A column is one data frame, ~30 a second. */
const HISTORY: Record<VisualizerSize, { columns: number; rows: number }> = {
  mini: { columns: 96, rows: 28 },
  full: { columns: 450, rows: 128 },
};
/** Under reduced motion the picture moves this many columns at a time, about 5 times a second. */
const REDUCED_STEP_COLUMNS = 6;
/** The frequencies labelled on the immersive stage. */
const LABELS: readonly { hz: number; text: string }[] = [
  { hz: 100, text: "100" },
  { hz: 1000, text: "1k" },
  { hz: 10_000, text: "10k" },
];
const FONT = '500 12px "Fira Sans", system-ui, sans-serif';

/**
 * The color of each of the 256 levels as a canvas pixel (little-endian ABGR): silence is
 * transparent, then the theme accent, then the primary text color for the loudest, which
 * contrasts with the backdrop on light and dark themes alike.
 */
export function buildColorTable(colors: ThemeColors): Uint32Array {
  const accent = hexToRgb(colors["color-accent"]);
  const hot = hexToRgb(colors["color-text-primary"]);
  return Uint32Array.from({ length: 256 }, (_, level) => {
    const t = level / 255;
    const { r, g, b } = mixRgb(accent, hot, (t - 0.45) / 0.45);
    const a = Math.round(Math.min(1, t * 2) * 255);
    return ((a << 24) | (b << 16) | (g << 8) | r) >>> 0;
  });
}

/**
 * A history as a bitmap, one pixel per cell, in the same ring of columns as the engine's.
 * Only columns that are new since the last draw are painted.
 */
class HistoryImage {
  private canvas: HTMLCanvasElement | null = null;
  private context: CanvasRenderingContext2D | null = null;
  private image: ImageData | null = null;
  private pixels: Uint32Array | null = null;
  /** Columns painted so far; the newest one shown is `painted - 1`. */
  private painted = 0;

  constructor(readonly engine: SpectrogramEngine) {}

  /** Forget what was painted, so the next draw recolors the whole history. */
  invalidate(): void {
    this.painted = 0;
  }

  private ensureCanvas(): boolean {
    if (this.pixels) return true;
    if (typeof document === "undefined") return false;
    const canvas = document.createElement("canvas");
    canvas.width = this.engine.columns;
    canvas.height = this.engine.rows;
    const context = canvas.getContext("2d");
    if (!context) return false;
    this.canvas = canvas;
    this.context = context;
    this.image = context.createImageData(canvas.width, canvas.height);
    this.pixels = new Uint32Array(this.image.data.buffer);
    return true;
  }

  private paintUpTo(head: number, colors: Uint32Array): void {
    const { columns, rows, count } = this.engine;
    for (let i = Math.max(this.painted, count - columns); i < head; i++) {
      const slot = i % columns;
      for (let row = 0; row < rows; row++) {
        // Row 0 is the lowest frequency, drawn at the bottom.
        this.pixels![(rows - 1 - row) * columns + slot] = colors[this.engine.level(i, row)];
      }
      this.context!.putImageData(this.image!, 0, 0, slot, 0, 1, rows);
    }
    this.painted = Math.max(this.painted, head);
  }

  /**
   * Draws the history into the rectangle, newest at the right edge, moving `step` columns at
   * a time.
   */
  draw(
    ctx: CanvasRenderingContext2D,
    colors: Uint32Array,
    x: number,
    y: number,
    width: number,
    height: number,
    step: number,
  ): void {
    if (!this.ensureCanvas()) return;
    this.paintUpTo(Math.floor(this.engine.count / step) * step, colors);
    const { columns, rows } = this.engine;
    // The ring slot after the newest column holds the oldest, which goes on the left.
    const split = this.painted % columns;
    const olderWidth = ((columns - split) / columns) * width;
    // Smoothing would blend the other side of the ring into each piece's edge.
    ctx.save();
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(this.canvas!, split, 0, columns - split, rows, x, y, olderWidth, height);
    if (split > 0) {
      ctx.drawImage(this.canvas!, 0, 0, split, rows, x + olderWidth, y, width - olderWidth, height);
    }
    ctx.restore();
  }
}

/** A made-up passage for the still preview: a bass line, a rising sweep and a steady beat. */
function previewHistory(columns: number, rows: number): SpectrogramEngine {
  const engine = new SpectrogramEngine(columns, rows);
  const levels = new Array<number>(rows);
  for (let column = 0; column < columns; column++) {
    const t = column / columns;
    const bass = 0.12 + 0.05 * Math.floor((t * 8) % 3);
    const sweep = 0.3 + 0.55 * t;
    const beat = column % Math.max(1, Math.round(columns / 16)) === 0;
    for (let row = 0; row < rows; row++) {
      const f = row / rows;
      const tone = (centre: number) => Math.max(0, 1 - Math.abs(f - centre) * 18);
      levels[row] = Math.min(
        1,
        Math.max(0.95 * tone(bass), 0.7 * tone(sweep), beat ? 0.55 * (1 - f) : 0.25 * (0.5 - f)),
      );
    }
    engine.push(levels);
  }
  return engine;
}

class SpectrogramInstance implements VisualizerInstance {
  private readonly live: HistoryImage;
  private still: HistoryImage | null = null;
  private colors!: Uint32Array;
  private labelColor = "";

  constructor(private readonly size: VisualizerSize) {
    const { columns, rows } = HISTORY[size];
    this.live = new HistoryImage(new SpectrogramEngine(columns, rows));
  }

  setTheme(colors: ThemeColors): void {
    this.colors = buildColorTable(colors);
    this.labelColor = colors["color-text-primary"];
    this.live.invalidate();
    this.still?.invalidate();
  }

  push(frame: VisualizerFrame): void {
    if (frame.detail) this.live.engine.push(frame.detail.rows);
  }

  /** The picture moves only when a frame arrives, so there is nothing to animate between. */
  step(): boolean {
    return false;
  }

  render(
    ctx: CanvasRenderingContext2D,
    width: number,
    height: number,
    options: VisualizerRenderOptions,
  ): void {
    if (width <= 0 || height <= 0) return;
    ctx.clearRect(0, 0, width, height);
    let history = this.live;
    if (options.preview) {
      const { columns, rows } = HISTORY[this.size];
      history = this.still ??= new HistoryImage(previewHistory(columns, rows));
    }
    const step = options.reducedMotion ? REDUCED_STEP_COLUMNS : 1;
    if (this.size === "mini") {
      history.draw(ctx, this.colors, 0, 0, width, height, step);
      return;
    }
    // Clear of the song header above and the floating player bar below.
    const top = Math.min(128, height * 0.25);
    const plotHeight = height - top - Math.min(120, height * 0.25);
    const left = 44;
    history.draw(ctx, this.colors, left, top, width - left - 16, plotHeight, step);

    ctx.fillStyle = this.labelColor;
    ctx.font = FONT;
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    for (const { hz, text } of LABELS) {
      const position = Math.log(hz / DETAIL_LOW_HZ) / Math.log(DETAIL_HIGH_HZ / DETAIL_LOW_HZ);
      ctx.fillText(text, left - 8, top + (1 - position) * plotHeight);
    }
  }
}

/** The last few seconds of sound: time runs right to left, pitch bottom to top. */
export const SPECTROGRAM_PRESET: VisualizerPreset = {
  id: "spectrogram",
  labelKey: "visualizers.spectrogram",
  needs: ["detail"],
  create(size: VisualizerSize): VisualizerInstance {
    return new SpectrogramInstance(size);
  },
};
