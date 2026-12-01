/**
 * Radio Browser names countries and languages in English (#2538). Countries come with an
 * ISO 3166-1 code, named here in the UI language; languages come only as lowercase English
 * names ("german"), which are matched to an ISO 639-1 code by naming every two-letter code
 * in English once. Filters keep Radio Browser's own codes and names; only the label changes.
 */
import { countryDisplayName } from "./country";

let englishToCode: Map<string, string> | null = null;

/** Lowercase English language name -> ISO 639-1 code, built once from `Intl.DisplayNames`. */
function languageCodes(): Map<string, string> {
  if (englishToCode) return englishToCode;
  englishToCode = new Map();
  try {
    const en = new Intl.DisplayNames(["en"], { type: "language", fallback: "none" });
    const letters = "abcdefghijklmnopqrstuvwxyz";
    for (const a of letters) {
      for (const b of letters) {
        const code = a + b;
        try {
          const name = en.of(code);
          if (name && !englishToCode.has(name.toLowerCase()))
            englishToCode.set(name.toLowerCase(), code);
        } catch {
          // Not a language code.
        }
      }
    }
  } catch {
    // No Intl.DisplayNames: every language keeps its English name.
  }
  return englishToCode;
}

function capitalize(text: string, locale: string): string {
  return text.charAt(0).toLocaleUpperCase(locale) + text.slice(1);
}

/** A station's or facet's country in `locale`, else Radio Browser's name, else the code. */
export function radioCountryName(
  code: string | null | undefined,
  name: string | null | undefined,
  locale: string,
): string {
  return countryDisplayName(code, locale) || name?.trim() || code?.trim() || "";
}

/** One Radio Browser language name ("german") in `locale` ("Deutsch"), else capitalized as given. */
export function radioLanguageName(name: string | null | undefined, locale: string): string {
  const clean = name?.trim();
  if (!clean) return "";
  const code = languageCodes().get(clean.toLowerCase());
  if (code) {
    try {
      const local = new Intl.DisplayNames([locale, "en"], {
        type: "language",
        fallback: "none",
      }).of(code);
      if (local) return capitalize(local, locale);
    } catch {
      // Fall through to the English name.
    }
  }
  return capitalize(clean, locale);
}

/** A station's comma-separated languages ("german,english") in `locale`. */
export function radioLanguageList(names: string | null | undefined, locale: string): string {
  return (names ?? "")
    .split(",")
    .map((n) => radioLanguageName(n, locale))
    .filter(Boolean)
    .join(", ");
}
