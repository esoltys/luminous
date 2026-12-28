/**
 * What a language and region imply about dates and times (#3401). Pure: callers pass the app
 * language and the computer's preferred languages.
 */

export type WeekStart = "sunday" | "monday" | "saturday";

/**
 * The locale dates and times are written in when a format setting is "default": the app
 * language, taking the computer's region when the app language names none and the computer
 * prefers the same language. Always the Gregorian calendar, as music release dates are.
 */
export function resolveFormatLocale(
  appLocale: string,
  systemLocales: readonly string[] = [],
): string {
  const app = new Intl.Locale(appLocale);
  let region = app.region;
  if (!region) {
    for (const tag of systemLocales) {
      const system = parseLocale(tag);
      if (system?.language === app.language && system.region) {
        region = system.region;
        break;
      }
    }
  }
  return new Intl.Locale(appLocale, { region, calendar: "gregory" }).toString();
}

function parseLocale(tag: string): Intl.Locale | null {
  try {
    return new Intl.Locale(tag);
  } catch {
    return null;
  }
}

type WeekInfo = { firstDay: number };
type LocaleWithWeekInfo = Intl.Locale & { getWeekInfo?: () => WeekInfo; weekInfo?: WeekInfo };

/** The day `locale` begins its week on. Friday-first regions read as Saturday. */
export function localeWeekStart(locale: string): WeekStart {
  const info = new Intl.Locale(locale) as LocaleWithWeekInfo;
  // ISO numbering: 1 is Monday, 7 is Sunday.
  const firstDay = (info.getWeekInfo?.() ?? info.weekInfo)?.firstDay;
  if (firstDay === 1) return "monday";
  if (firstDay === 5 || firstDay === 6) return "saturday";
  return "sunday";
}

export function localeUses24Hour(locale: string): boolean {
  const { hourCycle } = new Intl.DateTimeFormat(locale, { hour: "numeric" }).resolvedOptions();
  return hourCycle === "h23" || hourCycle === "h24";
}
