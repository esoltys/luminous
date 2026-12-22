import { en } from "./en";

export type Messages = { [key: string]: string | Messages };

export type LocaleDef = {
  /** BCP 47 tag; passed straight to Intl and `<html lang>`. */
  tag: string;
  /** Tried for a key this locale lacks, before the base locale. */
  fallback?: string;
  /** Text direction for `<html dir>`; defaults to `"ltr"`. */
  dir?: "ltr" | "rtl";
} & (
  | {
      /** Synchronous catalog for the eagerly bundled base locale. */
      messages: Messages;
      load?: never;
    }
  | {
      /** Dynamic catalog loader for non-base locales so each ships in its own chunk. */
      load: () => Promise<Messages>;
      messages?: never;
    }
);

/** Complete catalog every other locale is measured against and falls back to. */
export const BASE_LOCALE = "en-CA";

/**
 * Every shipped UI locale. A new language is one catalog file plus one entry here;
 * `Locale`, the Settings list, and the saved-setting check all derive from it.
 *
 * Only `BASE_LOCALE` is imported statically so startup never parses ~2 MB of unused
 * translation catalogs; all other locales load on demand via dynamic `import()`.
 *
 * Ordering matters when a language has multiple regional variants: the first entry for
 * a base language is the default for bare-tag fallback in `resolveLocale` and for primary
 * guide assets (`en-CA` before `en-GB`/`en-US`, `fr-CA` before `fr`).
 */
export const LOCALES = [
  { tag: "ar", load: () => import("./ar").then((m) => m.ar), dir: "rtl" },
  { tag: "de", load: () => import("./de").then((m) => m.de) },
  { tag: "en-CA", messages: en },
  { tag: "en-GB", load: () => import("./en-GB").then((m) => m.enGB), fallback: "en-CA" },
  { tag: "en-US", load: () => import("./en-US").then((m) => m.enUS), fallback: "en-CA" },
  { tag: "es", load: () => import("./es").then((m) => m.es) },
  { tag: "fr-CA", load: () => import("./fr").then((m) => m.fr) },
  { tag: "fr", load: () => import("./fr-FR").then((m) => m.frFR) },
  { tag: "hi", load: () => import("./hi").then((m) => m.hi) },
  { tag: "it", load: () => import("./it").then((m) => m.it) },
  { tag: "pt-BR", load: () => import("./pt-BR").then((m) => m.ptBR) },
  { tag: "ru", load: () => import("./ru").then((m) => m.ru) },
  { tag: "uk", load: () => import("./uk").then((m) => m.uk) },
  { tag: "zh-Hans", load: () => import("./zh-Hans").then((m) => m.zhHans) },
] as const satisfies readonly LocaleDef[];

export type Locale = (typeof LOCALES)[number]["tag"];

/** Value `language` held before locales were BCP 47 tags (builds up to this registry). */
const LEGACY_LANGUAGE_ALIASES: Record<string, Locale> = { en: "en-CA", fr: "fr-CA" };

const byTag = new Map<string, LocaleDef>(LOCALES.map((def) => [def.tag, def]));
const loadedCatalogs = new Map<string, Messages>();
for (const def of LOCALES) {
  if ("messages" in def && def.messages) loadedCatalogs.set(def.tag, def.messages);
}
const pendingLoads = new Map<string, Promise<Messages>>();

export function isLocale(tag: unknown): tag is Locale {
  return typeof tag === "string" && byTag.has(tag);
}

/** Text direction (`"rtl"` or `"ltr"`) for a registered locale tag. */
export function localeDir(tag: string): "ltr" | "rtl" {
  return byTag.get(tag)?.dir ?? "ltr";
}

/** Maps a `language` value saved by a pre-registry build to its tag, or null if unknown. */
export function legacyLanguageToLocale(saved: string): Locale | null {
  return LEGACY_LANGUAGE_ALIASES[saved] ?? null;
}

/** Ordered list of registered tags to walk for `tag`, always ending with `BASE_LOCALE`. */
function chainTags(tag: string): string[] {
  const tags: string[] = [];
  const seen = new Set<string>();
  let next: string | undefined = tag;
  while (next && !seen.has(next)) {
    seen.add(next);
    const def = byTag.get(next);
    if (!def) break;
    tags.push(def.tag);
    next = def.fallback;
  }
  if (!seen.has(BASE_LOCALE)) tags.push(BASE_LOCALE);
  return tags;
}

async function loadSingleCatalog(tag: string): Promise<Messages | undefined> {
  const cached = loadedCatalogs.get(tag);
  if (cached) return cached;

  const def = byTag.get(tag);
  if (!def || !def.load) return undefined;

  let pending = pendingLoads.get(tag);
  if (!pending) {
    pending = def.load().then(
      (messages) => {
        loadedCatalogs.set(tag, messages);
        pendingLoads.delete(tag);
        return messages;
      },
      (err) => {
        pendingLoads.delete(tag);
        throw err;
      },
    );
    pendingLoads.set(tag, pending);
  }
  return pending;
}

/**
 * Ensures the catalog for `tag` and every catalog in its fallback chain are loaded into memory.
 * Concurrent calls for the same locale share a single in-flight import.
 */
export async function ensureLocaleCatalogs(tag: string): Promise<void> {
  const missing = chainTags(tag).filter((t) => !loadedCatalogs.has(t));
  if (missing.length === 0) return;
  await Promise.all(missing.map((t) => loadSingleCatalog(t)));
}

/**
 * Loaded catalogs to search for a key, most specific first, always ending at the base locale.
 * Unloaded catalogs are skipped until `ensureLocaleCatalogs(tag)` finishes, so callers always
 * fall back cleanly to `BASE_LOCALE`.
 */
export function catalogChain(tag: string): Messages[] {
  const chain: Messages[] = [];
  for (const t of chainTags(tag)) {
    const messages = loadedCatalogs.get(t);
    if (messages) chain.push(messages);
  }
  return chain;
}

/** A locale's name in its own language, e.g. "Français (Canada)". */
export function localeLabel(tag: string): string {
  try {
    const name = new Intl.DisplayNames(tag, { type: "language", languageDisplay: "standard" }).of(
      tag,
    );
    if (name) return name.charAt(0).toLocaleUpperCase(tag) + name.slice(1);
  } catch {
    // Intl.DisplayNames unavailable or tag rejected: fall through to the bare tag.
  }
  return tag;
}

/** Locales listed first in the language picker, in this order. */
const PINNED_LOCALES: readonly Locale[] = ["en-CA", "fr-CA"];

/**
 * The language picker's options: the pinned locales, then everything else sorted by its
 * own-language label, collated with one fixed locale so a non-Latin script does not reorder the list. The picker draws a separator between the groups when `rest` is non-empty.
 */
export function localePickerGroups(): { pinned: Locale[]; rest: Locale[] } {
  const tags = LOCALES.map((def) => def.tag);
  const pinned = PINNED_LOCALES.filter((tag) => tags.includes(tag));
  const rest = tags
    .filter((tag) => !pinned.includes(tag))
    .sort((a, b) => localeLabel(a).localeCompare(localeLabel(b), BASE_LOCALE));
  return { pinned, rest };
}

/**
 * Best shipped locale for a preference-ordered list of BCP 47 tags (e.g. `navigator.languages`).
 * Per tag: the exact locale, else the locale named by its bare language (`fr-BE` gives `fr`),
 * else the first locale of that language (`en-AU` gives `en-CA`); the first tag that matches
 * anything wins. An empty or wholly unsupported list gives `BASE_LOCALE`, so it never fails.
 */
export function resolveLocale(preferred: readonly string[]): Locale {
  const tags = LOCALES.map((def) => def.tag);
  const find = (wanted: string) => tags.find((tag) => tag.toLowerCase() === wanted);
  for (const raw of preferred) {
    const lower = raw.toLowerCase();
    const language = lower.split("-")[0];
    const match =
      find(lower) ??
      find(language) ??
      tags.find((tag) => tag.toLowerCase().split("-")[0] === language);
    if (match) return match;
  }
  return BASE_LOCALE;
}

/** User guide languages in `docs/user-guide/luminous-user-guide-{code}.html`, published to the web: one per UI language. */
export const MANUAL_LANGUAGES = [
  "EN",
  "FR",
  "DE",
  "ES",
  "IT",
  "RU",
  "UK",
  "PT",
  "HI",
  "ZH",
  "AR",
] as const;

export type ManualLanguage = (typeof MANUAL_LANGUAGES)[number];

/** The manual language implied by a UI locale, by base language (`fr-CA` gives FR); English when no guide matches. */
export function manualLanguageForLocale(tag: string): ManualLanguage {
  const base = tag.toLowerCase().split("-")[0].toUpperCase();
  return MANUAL_LANGUAGES.find((code) => code === base) ?? "EN";
}

/**
 * Heading anchor of each language's section in `TERMS.md` and `PRIVACY.md`, which hold every
 * language in one file. Same languages as the guide, so a regional variant reads its base
 * language's text. GitHub derives an anchor by lowercasing the `## ` heading.
 */
const LEGAL_SECTION_ANCHORS: Record<ManualLanguage, string> = {
  EN: "english",
  FR: "français",
  DE: "deutsch",
  ES: "español",
  IT: "italiano",
  RU: "русский",
  UK: "українська",
  PT: "português",
  HI: "हिन्दी",
  ZH: "简体中文",
  AR: "العربية",
};

/** URL of the Terms or Privacy document on GitHub, opened at the section for `tag`'s language. */
export function legalDocUrl(doc: "terms" | "privacy", tag: string): string {
  const file = doc === "terms" ? "TERMS.md" : "PRIVACY.md";
  const anchor = LEGAL_SECTION_ANCHORS[manualLanguageForLocale(tag)];
  return `https://github.com/esoltys/luminous/blob/main/${file}#${encodeURIComponent(anchor)}`;
}
