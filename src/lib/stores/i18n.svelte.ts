import {
  BASE_LOCALE,
  catalogChain,
  ensureLocaleCatalogs,
  isLocale,
  legacyLanguageToLocale,
  localeDir,
  manualLanguageForLocale,
  resolveLocale,
  type Locale,
  type ManualLanguage,
  type Messages,
} from "../locales";
import { invoke } from "@tauri-apps/api/core";
import { SEEN_SETTING_KEY } from "./welcome.svelte";
import { createEventScope } from "../utils/eventScope";

export type { Locale };

/**
 * Marks that `language` holds a BCP 47 tag. Builds before the locale registry saved bare
 * "en"/"fr"; without this marker a saved "fr" could not be told apart from a future
 * France-French tag of the same name, so legacy values are only aliased while it is absent.
 */
const LANGUAGE_TAGS_KEY = "language_tags";

/**
 * The first-launch pick from the OS language. Kept apart from `language`, which library sync
 * carries to other PCs and so must only ever hold a language the user chose (#2979).
 */
const DETECTED_LANGUAGE_KEY = "detected_language";

/**
 * The "Luminous updated to v{version}" toast is raised by the backend at launch, before this
 * store exists, so the backend reads the UI-language template cached under this key. It is
 * rewritten whenever the locale is known or changes, which keeps the catalogs the only home of
 * the text.
 */
const UPDATE_NOTIFICATION_KEY = "update_notification_template";

class I18nStore {
  currentLocale = $state<Locale>(BASE_LOCALE);
  /** Whether the saved language has been read, so `currentLocale` is no longer a placeholder. */
  loaded = $state(false);
  // Bumped whenever a dynamically imported locale catalog finishes loading so reactive
  // `t()` / `plural()` readers re-evaluate even if `currentLocale` was already set.
  private catalogRevision = $state(0);
  // Monotonic guard preventing an older in-flight `init()` or `setLocale()` from
  // overwriting a newer locale choice after its async catalog load resolves.
  private localeEpoch = 0;
  private events = createEventScope(import.meta.hot);
  private listenerRegistered = false;

  /** Text direction (`"rtl"` or `"ltr"`) of the active UI locale. */
  get dir(): "ltr" | "rtl" {
    return localeDir(this.currentLocale);
  }

  /** Whether the active UI locale lays out right-to-left. */
  get isRtl(): boolean {
    return this.dir === "rtl";
  }

  /** Language of the user guide the Help view loads. */
  get manualLanguage(): ManualLanguage {
    return manualLanguageForLocale(this.currentLocale);
  }

  async init() {
    await this.loadFromSettings();
    if (!this.listenerRegistered) {
      this.listenerRegistered = true;
      try {
        await this.events.listen("settings-changed", () => {
          void this.loadFromSettings();
        });
      } catch {
        // Event listener unavailable in non-Tauri test environments
      }
    }
  }

  private async loadFromSettings() {
    const epoch = ++this.localeEpoch;
    let targetLocale: Locale | null = null;
    let templateReady = false;
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      if (epoch !== this.localeEpoch) return;
      const chosen = settings?.language;
      const saved = chosen || settings?.[DETECTED_LANGUAGE_KEY];
      const migrating = settings?.[LANGUAGE_TAGS_KEY] !== "1";
      const locale = saved
        ? ((migrating && chosen ? legacyLanguageToLocale(saved) : null) ??
          (isLocale(saved) ? saved : null))
        : null;
      if (locale) {
        targetLocale = locale;
      } else if (!saved && settings?.[SEEN_SETTING_KEY] !== "true") {
        targetLocale = this.resolveSystemLocale();
        fireAndForgetInvoke("set_app_setting", {
          key: DETECTED_LANGUAGE_KEY,
          value: targetLocale,
        });
      }
      if (migrating) {
        if (chosen && locale) {
          fireAndForgetInvoke("set_app_setting", { key: "language", value: locale });
        }
        fireAndForgetInvoke("set_app_setting", { key: LANGUAGE_TAGS_KEY, value: "1" });
      }
      if (targetLocale) {
        await ensureLocaleCatalogs(targetLocale);
        if (epoch !== this.localeEpoch) return;
        this.currentLocale = targetLocale;
        this.catalogRevision++;
      }
      // Only once the saved locale (and its catalog) is known: a failed load must not replace a
      // good cached template with the default language's.
      templateReady = true;
    } catch (e) {
      console.error("Failed to load language settings:", e);
    } finally {
      this.loaded = true;
      if (epoch === this.localeEpoch) {
        this.publishLocale(templateReady);
      }
    }
  }

  /** Publishes the active locale to `<html lang/dir>`, the native tray/window, and optionally the update toast template. */
  private publishLocale(includeUpdateTemplate = true) {
    this.syncDocumentLocale();
    this.pushNativeLabels();
    if (includeUpdateTemplate) this.cacheUpdateNotificationTemplate();
  }

  /** Keep `<html lang>` and `<html dir>` moving together whenever the locale is resolved or changed. */
  private syncDocumentLocale() {
    if (typeof document !== "undefined") {
      document.documentElement.lang = this.currentLocale;
      document.documentElement.dir = this.dir;
    }
  }

  /**
   * First launch only (nothing saved, welcome screen not yet seen): picks the OS language so
   * the welcome screen opens in the user's language. Never called for returning users, so an
   * upgrade cannot switch the language they already have.
   */
  private resolveSystemLocale(): Locale {
    const preferred =
      typeof navigator === "undefined"
        ? []
        : navigator.languages?.length
          ? navigator.languages
          : [navigator.language ?? ""];
    return resolveLocale(preferred);
  }

  async setLocale(locale: Locale) {
    const epoch = ++this.localeEpoch;
    try {
      await ensureLocaleCatalogs(locale);
    } catch (e) {
      console.error(`Failed to load locale catalog for "${locale}":`, e);
      return;
    }
    if (epoch !== this.localeEpoch) return;
    this.currentLocale = locale;
    this.catalogRevision++;
    this.publishLocale();
    try {
      await invoke("set_app_setting", { key: "language", value: locale });
    } catch (e) {
      console.error("Failed to save language settings:", e);
    }
  }

  /** Fire-and-forget: the backend falls back to English when no template is cached. */
  private cacheUpdateNotificationTemplate() {
    const value = this.t("osNotification.appUpdated", { version: "{version}" });
    fireAndForgetInvoke("set_app_setting", { key: UPDATE_NOTIFICATION_KEY, value });
  }

  /** Text the backend shows in the tray menu, taskbar buttons, and window title; fire-and-forget (see `native_labels.rs`). */
  private pushNativeLabels() {
    const labels = {
      playPause: this.t("tray.playPause"),
      play: this.t("playerBar.play"),
      pause: this.t("playerBar.pause"),
      previous: this.t("playerBar.previous"),
      next: this.t("playerBar.next"),
      pauseScrobbling: this.t("listenbrainz.pauseLabel"),
      showHideWindow: this.t("tray.showHideWindow"),
      quit: this.t("tray.quit"),
      unknownSong: this.t("collection.unknownSong", {}, "Unknown Song"),
    };
    fireAndForgetInvoke("set_native_labels", { labels });
  }

  formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return formatNumber(value, options);
  }

  t(key: string, vars: Record<string, any> = {}, fallback?: string): string {
    void this.catalogRevision;
    const keys = key.split(".");
    for (const catalog of catalogChain(this.currentLocale)) {
      const value = lookupKey(catalog, keys);
      if (typeof value === "string") return interpolate(value, vars);
    }

    return fallback !== undefined ? fallback : key;
  }

  /**
   * Counted string: the catalog entry is an object keyed by CLDR plural category
   * (`one`, `few`, `many`, `other`...) and the category comes from `Intl.PluralRules` for the
   * current locale, so callers never decide the form. A locale missing the category falls back
   * to its `other`, then to the next catalog in the chain. `{count}` is the locale-formatted
   * `count` unless `vars` supplies its own.
   */
  plural(key: string, count: number, vars: Record<string, any> = {}, fallback?: string): string {
    void this.catalogRevision;
    const category = pluralCategory(this.currentLocale, count);
    const keys = key.split(".");
    for (const catalog of catalogChain(this.currentLocale)) {
      const value = lookupKey(catalog, keys);
      const form =
        value && typeof value === "object"
          ? ((value as Record<string, unknown>)[category] ??
            (value as Record<string, unknown>).other)
          : undefined;
      if (typeof form === "string")
        return interpolate(form, { count: formatNumber(count), ...vars });
    }
    return fallback !== undefined ? fallback : key;
  }
}

function fireAndForgetInvoke(cmd: string, args: Record<string, unknown>): void {
  // Promise.resolve tolerates test mocks whose `invoke` returns `undefined` instead of a Promise.
  void Promise.resolve(invoke(cmd, args)).catch(() => {});
}

function lookupKey(catalog: Messages, keys: string[]): unknown {
  let value: unknown = catalog;
  for (const k of keys) {
    if (!value || typeof value !== "object") return undefined;
    value = (value as Record<string, unknown>)[k];
  }
  return value;
}

function interpolate(template: string, vars: Record<string, any>): string {
  return template.replace(/{(\w+)}/g, (_, name) => {
    return name in vars ? String(vars[name]) : `{${name}}`;
  });
}

const pluralRulesCache = new Map<string, Intl.PluralRules>();

function pluralCategory(locale: string, count: number): Intl.LDMLPluralRule {
  let rules = pluralRulesCache.get(locale);
  if (!rules) {
    rules = new Intl.PluralRules(locale);
    pluralRulesCache.set(locale, rules);
  }
  return rules.select(count);
}

export const i18n = new I18nStore();

const numberFormatCache = new Map<string, Intl.NumberFormat>();

export function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
  if (!Number.isFinite(value)) return String(value);
  const locale = i18n.currentLocale;
  const key = `${locale}:${JSON.stringify(options ?? {})}`;
  let formatter = numberFormatCache.get(key);
  if (!formatter) {
    formatter = new Intl.NumberFormat(locale, options);
    numberFormatCache.set(key, formatter);
  }
  return formatter.format(value);
}
