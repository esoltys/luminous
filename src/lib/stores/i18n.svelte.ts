import {
  BASE_LOCALE,
  catalogChain,
  isLocale,
  legacyLanguageToLocale,
  localeDir,
  manualLanguageForLocale,
  resolveLocale,
  type Locale,
  type ManualLanguage,
} from "../locales";
import { invoke } from "@tauri-apps/api/core";
import { SEEN_SETTING_KEY } from "./welcome.svelte";

export type { Locale };

/**
 * Marks that `language` holds a BCP 47 tag. Builds before the locale registry saved bare
 * "en"/"fr"; without this marker a saved "fr" could not be told apart from a future
 * France-French tag of the same name, so legacy values are only aliased while it is absent.
 */
const LANGUAGE_TAGS_KEY = "language_tags";

/**
 * The "Luminous updated to v{version}" toast is raised by the backend at launch, before this
 * store exists, so the backend reads the UI-language template cached under this key. It is
 * rewritten whenever the locale is known or changes, which keeps the catalogs the only home of
 * the text.
 */
const UPDATE_NOTIFICATION_KEY = "update_notification_template";

class I18nStore {
  currentLocale = $state<Locale>(BASE_LOCALE);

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
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      const saved = settings?.language;
      const migrating = settings?.[LANGUAGE_TAGS_KEY] !== "1";
      const locale = saved
        ? ((migrating ? legacyLanguageToLocale(saved) : null) ?? (isLocale(saved) ? saved : null))
        : null;
      if (locale) this.currentLocale = locale;
      else if (!saved && settings?.[SEEN_SETTING_KEY] !== "true") this.adoptSystemLocale();
      if (migrating) {
        if (locale)
          void invoke("set_app_setting", { key: "language", value: locale }).catch(() => {});
        void invoke("set_app_setting", { key: LANGUAGE_TAGS_KEY, value: "1" }).catch(() => {});
      }
      // Only once the saved locale is known: a failed load must not replace a good
      // cached template with the default language's.
      this.cacheUpdateNotificationTemplate();
    } catch (e) {
      console.error("Failed to load language settings:", e);
    } finally {
      this.syncDocumentLocale();
      this.pushNativeLabels();
    }
  }

  /** Keep `<html lang>` and `<html dir>` moving together whenever the locale is resolved or changed. */
  private syncDocumentLocale() {
    if (typeof document !== "undefined") {
      document.documentElement.lang = this.currentLocale;
      document.documentElement.dir = localeDir(this.currentLocale);
    }
  }

  /**
   * First launch only (nothing saved, welcome screen not yet seen): use the OS language and
   * persist it, so the welcome screen opens in the user's language and the choice sticks.
   * Never runs for returning users, so an upgrade cannot switch the language they already have.
   */
  private adoptSystemLocale() {
    const preferred =
      typeof navigator === "undefined"
        ? []
        : navigator.languages?.length
          ? navigator.languages
          : [navigator.language ?? ""];
    this.currentLocale = resolveLocale(preferred);
    void invoke("set_app_setting", { key: "language", value: this.currentLocale }).catch(() => {});
  }

  async setLocale(locale: Locale) {
    this.currentLocale = locale;
    this.syncDocumentLocale();
    this.pushNativeLabels();
    try {
      await invoke("set_app_setting", { key: "language", value: locale });
    } catch (e) {
      console.error("Failed to save language settings:", e);
    }
    this.cacheUpdateNotificationTemplate();
  }

  /** Fire-and-forget: the backend falls back to English when no template is cached. */
  private cacheUpdateNotificationTemplate() {
    const value = this.t("osNotification.appUpdated", { version: "{version}" });
    void invoke("set_app_setting", { key: UPDATE_NOTIFICATION_KEY, value }).catch(() => {});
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
    void invoke("set_native_labels", { labels }).catch(() => {});
  }

  formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return formatNumber(value, options);
  }

  t(key: string, vars: Record<string, any> = {}, fallback?: string): string {
    const keys = key.split(".");
    let value: any;
    for (const catalog of catalogChain(this.currentLocale)) {
      value = catalog;
      for (const k of keys) {
        value = value && typeof value === "object" ? value[k] : undefined;
      }
      if (typeof value === "string") break;
    }

    if (typeof value !== "string") {
      return fallback !== undefined ? fallback : key;
    }

    return interpolate(value, vars);
  }

  /**
   * Counted string: the catalog entry is an object keyed by CLDR plural category
   * (`one`, `few`, `many`, `other`...) and the category comes from `Intl.PluralRules` for the
   * current locale, so callers never decide the form. A locale missing the category falls back
   * to its `other`, then to the next catalog in the chain. `{count}` is the locale-formatted
   * `count` unless `vars` supplies its own.
   */
  plural(key: string, count: number, vars: Record<string, any> = {}, fallback?: string): string {
    const category = pluralCategory(this.currentLocale, count);
    const keys = key.split(".");
    for (const catalog of catalogChain(this.currentLocale)) {
      let value: any = catalog;
      for (const k of keys) {
        value = value && typeof value === "object" ? value[k] : undefined;
      }
      const form =
        value && typeof value === "object" ? (value[category] ?? value.other) : undefined;
      if (typeof form === "string")
        return interpolate(form, { count: formatNumber(count), ...vars });
    }
    return fallback !== undefined ? fallback : key;
  }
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
