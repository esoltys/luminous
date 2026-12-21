import { createEventScope } from "../utils/eventScope";
import type { Theme } from "./theme.svelte";

/**
 * Lifecycle of an advanced add-on theme (#1036). Platform-agnostic: builds
 * with no Store entitlement path never leave `unavailable`.
 */
export type AddonState =
  "unavailable" | "unowned" | "purchasing" | "downloading" | "owned" | "error";

const ADDON_STATES: readonly AddonState[] = [
  "unavailable",
  "unowned",
  "purchasing",
  "downloading",
  "owned",
  "error",
];

/** Payload of the backend's `addon-state-changed` event. */
export interface AddonStateChange {
  id: string;
  state: AddonState;
  error?: string;
}

const ADDON_ERROR_CODES = new Set([
  "offline",
  "not_entitled",
  "store",
  "upstream",
  "rate_limited",
  "bundle",
  "unsupported_api",
  "reconfirm",
  "internal",
]);

/** Maps a backend error code to its `settings.addonError_*` i18n key. */
export function addonErrorKey(code?: string): string {
  const normalized = code && ADDON_ERROR_CODES.has(code) ? code : "internal";
  return `settings.addonError_${normalized}`;
}

/** Layout areas whose background fill can be customized by a Store add-on. */
export type AppArea = "topBar" | "leftSidebar" | "rightSidebar" | "centralView" | "playbar";

/** Repeating pattern/texture specification declared in an add-on manifest. */
interface AreaBackgroundSpec {
  /** Bundle-relative asset path (e.g. `assets/wrapping-paper.svg`). */
  pattern: string;
  /** CSS `mask-size` / `background-size` (default `"64px 64px"`). */
  size?: string;
  /** Layer opacity in `0..1` (default `0.16`). */
  opacity?: number;
  /** Palette role used to tint the pattern (`"accent"` by default). */
  tint?: "accent" | "accent-hover" | "border" | "text-primary" | "text-secondary";
  /** CSS `mask-repeat` (default `"repeat"`). */
  repeat?: "repeat" | "repeat-x" | "repeat-y" | "no-repeat";
  /** CSS `mask-position` (default `"0 0"`). */
  position?: string;
}

/**
 * A registered add-on: the base palette applies like any other theme (unless
 * `adaptToTheme` is true), and `overlayEntry` / `topOverlayEntry` (if any)
 * name what AddonOverlay mounts above the player bar or below the top navbar.
 * Definitions arrive from decrypted bundle manifests (#1415) — the registry
 * never holds paid assets itself, only what the manifest declares.
 */
export interface AddonTheme {
  /** Namespaced so it can never collide with a predefined or custom theme id. */
  id: string;
  name: string;
  /** Manifest version (e.g. `"1.1.0"`), present once the bundle manifest is loaded. */
  version?: string;
  /**
   * Every theme colour, each `#rrggbb`: the backend refuses a manifest
   * whose palette is missing one (`Palette` in crates/luminous-addons).
   */
  colors: Theme["colors"];
  /** Entry point mounted above the player bar (#1413); null if none. */
  overlayEntry: string | null;
  /** Optional entry point mounted below the top navigation bar; null/undefined if none. */
  topOverlayEntry?: string | null;
  /** Optional entry point mounted over the top-end corner of the app (including the top bar). */
  cornerOverlayEntry?: string | null;
  /** Optional entry point mounted at the bottom-start corner under the player bar. */
  bottomCornerOverlayEntry?: string | null;
  /** Optional manifest opt-ins; `"spectrum"` streams spectrum data to the overlay. */
  capabilities?: string[];
  /** When true, the add-on adapts to the user's current colour theme instead of replacing it. */
  adaptToTheme?: boolean;
  /** Optional per-area repeating background pattern specs. */
  areaBackgrounds?: Partial<Record<AppArea, AreaBackgroundSpec>>;
}

/** Payload of `addon-visualizer-defined`: a verified pack that renders visualizer presets. */
export interface AddonVisualizer {
  id: string;
  name: string;
  version: string;
  /** The pack's page, rendered in a hidden sandboxed frame. */
  visualizerEntry: string;
}

/** Payload of the backend's `addon-price-defined` event: the Store's own price text. */
export interface AddonPrice {
  id: string;
  formatted: string;
  /** Nothing is charged, so the card says "Get" instead of "Buy for ...". */
  isFree: boolean;
}

interface AddonStatus {
  state: AddonState;
  error?: string;
}

type Listener = () => void;

export class AddonsStore {
  /** Registered definitions, keyed by id. */
  themes = $state<Record<string, AddonTheme>>({});
  /** Registered visualizer packs, keyed by id. */
  visualizers = $state<Record<string, AddonVisualizer>>({});
  /** Store price per add-on id, from `addon-price-defined`. Absent until the Store reports one. */
  prices = $state<Record<string, AddonPrice>>({});
  /** Last state reported by the backend, keyed by id. Absent means `unavailable`. */
  statuses = $state<Record<string, AddonStatus>>({});

  private listeners = new Set<Listener>();
  private events = createEventScope(import.meta.hot);

  /**
   * Subscribe to the backend's `addon-state-changed` and `addon-theme-defined`
   * events. State only ever changes from these events — never from the result
   * of an `invoke()`.
   */
  async init() {
    await Promise.all([
      this.events.listen<AddonStateChange>("addon-state-changed", (event) => {
        this.applyEvent(event.payload);
      }),
      this.events.listen<AddonTheme>("addon-theme-defined", (event) => {
        this.register(event.payload);
      }),
      this.events.listen<AddonVisualizer>("addon-visualizer-defined", (event) => {
        this.visualizers[event.payload.id] = event.payload;
        this.notify();
      }),
      this.events.listen<AddonPrice>("addon-price-defined", (event) => {
        this.prices[event.payload.id] = event.payload;
      }),
    ]);
  }

  /** Stops listening to backend events. */
  dispose() {
    this.events.dispose();
  }

  /** @deprecated Use {@link dispose} */
  destroy() {
    this.dispose();
  }

  /** Called by the theme store so a persisted add-on theme is re-applied once it becomes owned. */
  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  register(addon: AddonTheme) {
    this.themes[addon.id] = addon;
    this.notify();
  }

  unregister(id: string) {
    delete this.themes[id];
    delete this.statuses[id];
    this.notify();
  }

  applyEvent(change: AddonStateChange) {
    if (!ADDON_STATES.includes(change.state)) return;
    this.statuses[change.id] = { state: change.state, error: change.error };
    this.notify();
  }

  stateOf(id: string): AddonState {
    return this.statuses[id]?.state ?? "unavailable";
  }

  errorOf(id: string): string | undefined {
    return this.statuses[id]?.error;
  }

  isAddonId(id: string): boolean {
    return id in this.themes;
  }

  /** True only when the add-on is registered and the backend reports it owned. */
  isUsable(id: string): boolean {
    return this.isAddonId(id) && this.stateOf(id) === "owned";
  }

  /** The add-on as a plain Theme, or undefined when it isn't registered. */
  asTheme(id: string): Theme | undefined {
    const addon = this.themes[id];
    if (!addon) return undefined;
    return { id: addon.id, name: addon.name, colors: addon.colors };
  }

  get list(): AddonTheme[] {
    return Object.values(this.themes);
  }

  private notify() {
    for (const listener of this.listeners) listener();
  }
}

export const addonsStore = new AddonsStore();
