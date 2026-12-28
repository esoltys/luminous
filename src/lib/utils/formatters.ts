import type { PlayState } from "../types";
import { i18n, formatNumber } from "../stores/i18n.svelte";
import { songDisplayTitle, type TitledSong } from "./songTitle";
import { formatDay } from "./formats";

export { formatNumber };

export function formatDuration(ns: number | null | undefined): string {
  if (!ns) return "0:00";
  const sec = Math.floor(ns / 1_000_000_000);
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}:${s < 10 ? "0" : ""}${s}`;
}

/**
 * "1h 5m" in English. Intl supplies the unit words, so they follow the locale and need no keys.
 * Callers pick their own rounding and pass whole minutes.
 */
export function formatHoursMinutes(totalMinutes: number): string {
  const part = (value: number, unit: "hour" | "minute") =>
    formatNumber(value, { style: "unit", unit, unitDisplay: "narrow" });
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  return hours > 0 ? `${part(hours, "hour")} ${part(minutes, "minute")}` : part(minutes, "minute");
}

export function formatDate(timestamp?: number | null): string {
  if (!timestamp) return "—";
  return formatDay(new Date(timestamp * 1000));
}

/** A tempo for display: whole beats per minute (98.91 shows as 99). `null` when there is none. */
export function formatBpm(bpm?: number | null): string | null {
  if (bpm == null || !Number.isFinite(bpm)) return null;
  const rounded = Math.round(bpm);
  return rounded > 0 ? String(rounded) : null;
}

/**
 * A BPM auto-playlist's range for display, from its spec suffix: "60-90" shows as "60–90 BPM" and
 * the open-ended "150-" as "150+ BPM". `null` when the spec isn't a range.
 */
export function formatBpmRange(spec?: string | null): string | null {
  const match = /^(\d+)-(\d*)$/.exec(spec ?? "");
  if (!match) return null;
  return match[2] ? `${match[1]}–${match[2]} BPM` : `${match[1]}+ BPM`;
}

export function formatFileSize(bytes?: number | null): string {
  if (!bytes) return "—";
  if (bytes >= 1073741824) {
    return `${formatNumber(bytes / 1073741824, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} GB`;
  }
  if (bytes < 1048576) {
    return `${formatNumber(Math.max(1, Math.round(bytes / 1024)))} KB`;
  }
  return `${formatNumber(bytes / 1048576, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} MB`;
}

/** Bytes in the decimal storage units that USB sticks, SD cards and players
 * are sold and labelled in (1 GB = 10⁹ bytes), so a "16 GB" size limit
 * means the 16 GB printed on the stick. Whole values drop the decimal
 * ("16 GB", "12.4 GB"). */
export const STORAGE_MB = 1_000_000;
export const STORAGE_GB = 1_000_000_000;

export function formatStorageSize(bytes: number): string {
  const [value, unit] =
    bytes >= STORAGE_GB ? [bytes / STORAGE_GB, "GB"] : [bytes / STORAGE_MB, "MB"];
  return `${formatNumber(value, { maximumFractionDigits: 1 })} ${unit}`;
}

export function formatSampleRate(hz?: number | null): string {
  if (!hz) return "—";
  return `${formatNumber(hz / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} ${i18n.t("units.khz", {}, "kHz")}`;
}

export function formatBitDepth(bits?: number | null): string {
  if (!bits) return "—";
  return `${bits}-bit`;
}

export function formatChannels(ch?: number | null): string {
  if (!ch) return "—";
  if (ch === 1) return "Mono";
  if (ch === 2) return "Stereo";
  return `${ch} ch`;
}

export function toTitleCase(str: string): string {
  if (!str) return "";
  return str.replace(/\b\w+/g, (txt) => txt.charAt(0).toUpperCase() + txt.slice(1).toLowerCase());
}

export function formatWindowTitle(
  song?: (TitledSong & { artist?: string | null }) | null,
  state?: PlayState,
  appName = "Luminous",
): string {
  if (state !== "playing" || !song) {
    return appName;
  }

  const rawArtist = song.artist?.trim();

  const title = songDisplayTitle(song);
  if (rawArtist) {
    return `${title} - ${rawArtist} - ${appName}`;
  }
  return `${title} - ${appName}`;
}
