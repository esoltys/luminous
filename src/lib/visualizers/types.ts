import type { ThemeColors } from "../stores/theme.svelte";
import type { DetailFrame } from "../utils/detailFeed";
import type { PcmFrame } from "../utils/pcmFeed";
import type { ScopeFrame } from "../utils/scopeFeed";

/**
 * Where a visualizer is drawn. `mini` is the playbar slot (about 96×28 CSS px, on the
 * playbar surface); `full` is the immersive stage. A preset decides how it scales down:
 * the two sizes can differ in data resolution and palette, not just in scale.
 */
export type VisualizerSize = "mini" | "full";

/**
 * A backend data feed a preset reads. The host turns on only the feeds the selected
 * preset needs, so an unused feed costs nothing.
 */
export type VisualizerFeed = "spectrum" | "scope" | "detail" | "pcm";

/** The latest audio data, handed to a preset each time it changes. */
export interface VisualizerFrame {
  /** 32 log-spaced spectrum band levels, linear in dB: 0 at -60 dBFS or less, 1 at full scale. */
  readonly bands: readonly number[];
  /** False while paused or stopped; a preset settles to rest on its own. */
  readonly playing: boolean;
  /** Strength in (0, 1] of a beat detected since the previous frame; 0 means none. */
  readonly onset: number;
  /**
   * New vectorscope data (`scope` feed) that arrived with this push; null when the push
   * carries none, e.g. a playback-state change or a spectrum event.
   */
  readonly scope: ScopeFrame | null;
  /** A new `detail` feed frame that arrived with this push; otherwise null. */
  readonly detail: DetailFrame | null;
  /** A new `pcm` feed frame that arrived with this push; otherwise null. */
  readonly pcm: PcmFrame | null;
}

/** The track a visualizer is showing, for presets that vary with it. */
export interface VisualizerTrack {
  /** Stable while one track plays and different for the next, e.g. to seed a per-track layout. */
  readonly key: string;
  /** Dominant/vibrant album-art accent hex (#RRGGBB) when available, for adaptive highlights. */
  readonly accent?: string | null;
}

export interface VisualizerRenderOptions {
  readonly reducedMotion: boolean;
  /** Draw a still preview instead of live data, e.g. the playbar slot while immersive is open. */
  readonly preview: boolean;
}

/**
 * One running visualizer, created by its preset for a given size. It owns its own state,
 * smoothing and palette; the host only feeds it data and asks it to draw. `render` must
 * not allocate or parse colours: build anything theme-derived in `setTheme`.
 */
export interface VisualizerInstance {
  /**
   * Optional. Called with the preset's selected variant, on creation and whenever it may
   * have changed; the same one again changes nothing.
   */
  setVariant?(name: string): void;
  /** Optional. Called once when the host drops this instance. */
  dispose?(): void;
  /**
   * Set by an instance that loads something before it can draw, such as a picture: resolves
   * when the load ends, and the host then draws again.
   */
  readonly loaded?: Promise<void>;
  /** Called on creation and whenever the theme changes. */
  setTheme(colors: ThemeColors): void;
  /**
   * Optional. Called on creation and whenever the track changes; null when nothing is loaded.
   * It may be called again with the same track, which should change nothing.
   */
  setTrack?(track: VisualizerTrack | null): void;
  /** Called with each new frame of audio data, and when playback starts or stops. */
  push(frame: VisualizerFrame): void;
  /** Optional. Called on canvas click (CSS px relative to canvas); returns true if handled. */
  onClick?(x: number, y: number): boolean;
  /** Optional. True when CSS px `(x, y)` is over an interactive target (shows pointer cursor). */
  hitTest?(x: number, y: number): boolean;
  /**
   * Advances animation by `dtMs`. Returns true while there is motion left to show without
   * new data, so the host keeps drawing; false once another frame would look the same.
   */
  step(dtMs: number, reducedMotion: boolean): boolean;
  render(
    ctx: CanvasRenderingContext2D,
    width: number,
    height: number,
    options: VisualizerRenderOptions,
  ): void;
}

/** Named variations of one preset that the user picks between, such as preset files. */
export interface VisualizerVariants {
  /** Every variant there is now, in the order the preset steps through them. */
  list(): Promise<string[]>;
  /** The saved choice; reading it in an effect follows later changes. */
  selected(): string | null;
  select(name: string): void;
  /**
   * The names the user pinned to the top of the list. May include some that `list` doesn't
   * have now. Reading it in an effect follows later changes.
   */
  pinned(): ReadonlySet<string>;
  /** Pins or unpins one; repeating the same call changes nothing. */
  setPinned(name: string, pinned: boolean): void;
  /** The name to show for one of them, with any folders it is in ahead of it, `/`-separated. */
  label(name: string): string;
  /** Optional. True for one that couldn't be shown when last tried; it can still be picked. */
  failed?(name: string): boolean;
  /** Optional. True when the variant adapts dynamically to the active Luminous theme. */
  themed?(name: string): boolean;
}

/** A selectable visualizer, registered in `registry.ts`. */
export interface VisualizerPreset {
  /** Stable id, saved as the user's choice. */
  readonly id: string;
  /** i18n key of the name shown in the selector. */
  readonly labelKey: string;
  readonly needs: readonly VisualizerFeed[];
  /**
   * Physical screen side for the immersive song header, for a preset whose graphics crowd the
   * other side. The canvas never mirrors for RTL locales, so this side holds in every direction.
   * Omitted: the header follows the UI's reading direction (left in LTR, right in RTL).
   */
  readonly headerSide?: "left" | "right";
  /** Set for a preset with variants; the immersive stage offers a searchable list of them. */
  readonly variants?: VisualizerVariants;
  /**
   * Set for a preset whose instance is expensive to keep: once it has been out of sight for
   * a while, the host replaces it with a new one. Such an instance takes its resources when
   * first drawn (`step`), not when created, so the replacement costs nothing until shown.
   */
  readonly releaseWhenInactive?: boolean;
  create(size: VisualizerSize): VisualizerInstance;
}
