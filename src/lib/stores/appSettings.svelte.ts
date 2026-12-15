import { invoke } from "@tauri-apps/api/core";
import { createEventScope } from "../utils/eventScope";

/**
 * All portable UI, layout, sort, and view preference keys migrated from
 * browser `localStorage` into SQLite `app_state` (#2922).
 *
 * Machine-local window geometry (`layout_savedWindow*`, `layout_miniplayer*`)
 * is intentionally excluded and stays in `localStorage`.
 */
const PORTABLE_LOCALSTORAGE_KEYS: readonly string[] = [
  "layout_sidebarOpen",
  "layout_rightPanelPinned",
  "layout_sidebarWidth",
  "layout_lastExpandedSidebarWidth",
  "layout_rightPanelWidth",
  "layout_immersiveMode",
  "layout_immersiveView",
  "layout_isMiniplayer",
  "navigation_collapsedSections",
  "sort_song_field",
  "sort_song_asc",
  "sort_album_field",
  "sort_album_asc",
  "sort_artist_field",
  "sort_artist_asc",
  "luminous_visible_columns",
  "luminous_column_widths",
  "luminous_recent_searches",
  "visualizer_preset",
  "sort_auto_playlist_field",
  "sort_auto_playlist_asc",
  "sort_custom_playlist_field",
  "sort_custom_playlist_asc",
  "home_discover_view",
  "miniplayer_show_lyrics",
  "stats_range",
];

const LEGACY_KEY_ALIASES: Record<string, string> = {
  layout_rightPanelPinned: "layout_rightPanelOpen",
};

function safeLocalStorageGet(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  } catch {
    return null;
  }
}

function safeLocalStorageRemove(key: string): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.removeItem(key);
    }
  } catch {
    // Storage unavailable
  }
}

/**
 * Centralized reactive cache for `app_state` settings on the frontend.
 *
 * Hydrates once from `get_all_app_settings`, performs a one-time migration of
 * portable `localStorage` keys into `app_state`, and stays live across remote
 * sync updates via `"settings-changed"`.
 */
class AppSettingsStore {
  private settings = $state<Record<string, string>>({});
  loaded = $state(false);
  private initPromise: Promise<void> | null = null;
  private events = createEventScope(import.meta.hot);
  private changeListeners = new Set<(settings: Record<string, string>) => void>();

  /** Hydrates settings from the backend once and keeps them current across remote sync updates. */
  init(): Promise<void> {
    if (this.initPromise) return this.initPromise;
    this.initPromise = (async () => {
      await this.loadFromBackend(true);
      try {
        await this.events.listen("settings-changed", () => {
          void this.loadFromBackend(false);
        });
      } catch (e) {
        console.error("Failed to subscribe to settings-changed:", e);
      }
    })();
    return this.initPromise;
  }

  /** Reloads all `app_state` settings from the backend without re-running `localStorage` migration. */
  async refresh(): Promise<void> {
    await this.loadFromBackend(false);
  }

  private async loadFromBackend(migrate: boolean): Promise<void> {
    try {
      const fetched = (await invoke<Record<string, string>>("get_all_app_settings")) ?? {};
      const next = migrate ? this.migrateFromLocalStorage(fetched) : fetched;
      this.settings = next;
      this.loaded = true;
      for (const listener of this.changeListeners) {
        listener(next);
      }
    } catch (e) {
      console.error("Failed to load app settings:", e);
    }
  }

  private migrateFromLocalStorage(fetched: Record<string, string>): Record<string, string> {
    if (typeof localStorage === "undefined") return fetched;
    const next = { ...fetched };

    for (const key of PORTABLE_LOCALSTORAGE_KEYS) {
      const lsVal = safeLocalStorageGet(key);
      if (Object.hasOwn(next, key)) {
        if (lsVal !== null) safeLocalStorageRemove(key);
      } else if (lsVal !== null) {
        next[key] = lsVal;
        safeLocalStorageRemove(key);
        invoke("set_app_setting", { key, value: lsVal }).catch((err) => {
          console.error(`Failed to migrate setting '${key}':`, err);
        });
      }
    }

    for (const [canonicalKey, legacyKey] of Object.entries(LEGACY_KEY_ALIASES)) {
      const legacyVal = safeLocalStorageGet(legacyKey);
      if (legacyVal !== null) {
        if (!Object.hasOwn(next, canonicalKey)) {
          next[canonicalKey] = legacyVal;
          invoke("set_app_setting", { key: canonicalKey, value: legacyVal }).catch((err) => {
            console.error(`Failed to migrate legacy '${legacyKey}':`, err);
          });
        }
        safeLocalStorageRemove(legacyKey);
      }
    }

    return next;
  }

  /** Registers a callback invoked whenever settings hydrate or reload from the backend. */
  onChange(cb: (settings: Record<string, string>) => void): () => void {
    this.changeListeners.add(cb);
    return () => {
      this.changeListeners.delete(cb);
    };
  }

  /** Reads a setting string, falling back to `localStorage` only prior to initial hydration. */
  get(key: string): string | undefined {
    if (Object.hasOwn(this.settings, key)) {
      return this.settings[key];
    }
    if (!this.loaded) {
      const ls = safeLocalStorageGet(key);
      if (ls !== null) return ls;
      const legacyKey = LEGACY_KEY_ALIASES[key];
      if (legacyKey) {
        const legacy = safeLocalStorageGet(legacyKey);
        if (legacy !== null) return legacy;
      }
    }
    return undefined;
  }

  /** Reads a boolean setting, returning `defaultValue` when missing or unrecognized. */
  getBoolean(key: string, defaultValue: boolean): boolean {
    const v = this.get(key);
    if (v === "true") return true;
    if (v === "false") return false;
    return defaultValue;
  }

  /** Reads a base-10 integer setting, returning `defaultValue` when missing, NaN, or below `min`. */
  getInt(key: string, defaultValue: number, min?: number): number {
    const v = this.get(key);
    if (v === undefined) return defaultValue;
    const n = parseInt(v, 10);
    if (Number.isNaN(n)) return defaultValue;
    if (min !== undefined && n < min) return defaultValue;
    return n;
  }

  /** Reads a JSON-encoded setting, returning `fallback` when missing or malformed. */
  getJson<T>(key: string, fallback: T): T {
    const v = this.get(key);
    if (!v) return fallback;
    try {
      return JSON.parse(v) as T;
    } catch {
      return fallback;
    }
  }

  /** Updates the reactive cache immediately and persists `key` to `app_state` (fire-and-forget). */
  set(key: string, value: string): void {
    this.settings = { ...this.settings, [key]: value };
    invoke("set_app_setting", { key, value }).catch((err) => {
      console.error(`Failed to persist app setting '${key}':`, err);
    });
  }

  /** Persists a JSON-serializable setting value. */
  setJson(key: string, value: unknown): void {
    this.set(key, JSON.stringify(value));
  }

  /** Resets cached settings and hydration state for unit tests while preserving singleton store listeners. */
  resetForTest(): void {
    this.events.dispose();
    this.events = createEventScope(import.meta.hot);
    this.settings = {};
    this.loaded = false;
    this.initPromise = null;
  }
}

export const appSettingsStore = new AppSettingsStore();
