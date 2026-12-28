/**
 * Every date and time the app shows is written here, so the Formats settings apply everywhere
 * (#3401). Reads the app language and the preferences, so output updates when either changes.
 */
import { prefs } from "../stores/prefs.svelte";

/** The locale month and weekday names are written in. */
export function formatLocale(): string {
  return prefs.formatLocale;
}

/** A numeric date, in the chosen date format. */
export function formatDay(date: Date): string {
  const format = prefs.dateFormat;
  if (format === "default") return new Intl.DateTimeFormat(formatLocale()).format(date);
  return formatDayAs(date, format);
}

/** A numeric date in one of the explicit date formats. */
export function formatDayAs(date: Date, format: "iso" | "dmy" | "mdy"): string {
  const y = String(date.getFullYear());
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  if (format === "iso") return `${y}-${m}-${d}`;
  return format === "dmy" ? `${d}/${m}/${y}` : `${m}/${d}/${y}`;
}

/** A time of day without seconds, on the chosen clock. */
function formatTime(date: Date): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    hour: "numeric",
    minute: "2-digit",
    hourCycle: prefs.hour24 ? "h23" : "h12",
  }).format(date);
}

/** A numeric date followed by the time. */
export function formatDayAndTime(date: Date): string {
  return `${formatDay(date)}, ${formatTime(date)}`;
}

/** A date with a month name ("Dec 27, 2026") and the time, in the language's wording. */
export function formatNamedDayAndTime(date: Date): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: "medium",
    timeStyle: "short",
    hourCycle: prefs.hour24 ? "h23" : "h12",
  }).format(date);
}

/**
 * The stored time of the last library scan. It holds epoch seconds; builds before #3401 stored
 * already formatted text, which is shown as it is.
 */
export function formatStoredScanTime(stored: string): string {
  return /^\d+$/.test(stored) ? formatDayAndTime(new Date(Number(stored) * 1000)) : stored;
}
