import type { ColumnGroup } from "../components/ColumnSelector.svelte";
import type { PlaylistItem, RadioDirectoryStation, Song } from "../types";
import { RATING_COLUMN_WIDTH } from "./columnResize";

export type PopularityTier = "veryHigh" | "high" | "average" | "low" | "veryLow";

/**
 * Maps each row key to a quintile popularity tier across `rows`, grouping ties
 * into the same tier so identical click counts always receive the same label.
 */
export function computePopularityTiers(
  rows: readonly { key: string; station: { clickcount: number } }[],
): Map<string, PopularityTier> {
  const map = new Map<string, PopularityTier>();
  if (rows.length === 0) return map;
  const sorted = rows.map((r) => r.station.clickcount).sort((a, b) => a - b);
  const min = sorted[0];
  const max = sorted[sorted.length - 1];
  if (min === max) {
    const tier: PopularityTier = max > 0 ? "average" : "veryLow";
    for (const r of rows) map.set(r.key, tier);
    return map;
  }
  const span = sorted.length - 1;
  const tierByVal = new Map<number, PopularityTier>();
  for (let i = 0; i < sorted.length;) {
    const val = sorted[i];
    let j = i;
    while (j + 1 < sorted.length && sorted[j + 1] === val) j++;
    if (val <= 0) {
      tierByVal.set(val, "veryLow");
    } else {
      const pct = (i + j) / 2 / span;
      const tier: PopularityTier =
        pct >= 0.8
          ? "veryHigh"
          : pct >= 0.6
            ? "high"
            : pct >= 0.4
              ? "average"
              : pct >= 0.2
                ? "low"
                : "veryLow";
      tierByVal.set(val, tier);
    }
    i = j + 1;
  }
  for (const r of rows) {
    map.set(r.key, tierByVal.get(r.station.clickcount) ?? "veryLow");
  }
  return map;
}

/**
 * Resolves a `RadioDirectoryStation` for a playlist item, merging directory
 * metadata when available and falling back to the materialized `Song` fields.
 *
 * Whether the station is offline comes from the item's song alone, which follows
 * each play attempt; `dir` is a cached lookup whose own flag may be stale (#2978).
 *
 * @param missing the item has no playable song at all, as opposed to a station
 *   that is merely offline and can be retried
 */
export function stationForPlaylistItem(
  item: PlaylistItem,
  uuid: string,
  dir: RadioDirectoryStation | undefined,
  missing: boolean,
): RadioDirectoryStation {
  const song = item.song;
  const unavailable = !missing && song?.unavailable === true;
  const fallback: RadioDirectoryStation = {
    stationuuid: uuid || item.uuid,
    name: song?.title || item.url || "",
    urlResolved: song?.stream_url || item.stream_url || item.url || "",
    homepage: song?.url || "",
    favicon: song?.art_manual || "",
    tags: song?.genre ? song.genre.replace(/;/g, ", ") : "",
    country: song?.artist || "",
    countrycode: "",
    language: song?.language || "",
    codec: "",
    bitrate: song?.bitrate ?? 0,
    hls: false,
    votes: 0,
    clickcount: 0,
    lastcheckok: !missing,
    changeuuid: "",
    updatedAt: song?.mtime ?? 0,
    playable: !missing,
    unavailable,
    reducedQuality: false,
  };
  if (!dir) return fallback;
  return {
    ...dir,
    name: dir.name || fallback.name,
    favicon: dir.favicon || fallback.favicon,
    unavailable,
  };
}

/** True when a playable station's last connection attempt failed (#2737). */
export function isStationOffline(
  station: Pick<RadioDirectoryStation, "playable" | "unavailable">,
): boolean {
  return station.playable && station.unavailable === true;
}

/** Accessible action label for a station card, row, or play button. */
export function stationActionLabel(
  station: Pick<RadioDirectoryStation, "name" | "playable" | "unavailable">,
  playing: boolean,
  offlineTooltip: string,
  playingLabel: string,
  playLabel: string,
): string {
  if (playing) return playingLabel;
  if (isStationOffline(station)) return `${station.name} — ${offlineTooltip}`;
  return playLabel;
}

/** Compares two radio rows for client-side sorting in Radio Playlists. */
export function compareRadioRows(
  a: { station: RadioDirectoryStation; song?: Song },
  b: { station: RadioDirectoryStation; song?: Song },
  field: string,
  asc: boolean,
): number {
  const dir = asc ? 1 : -1;
  const sa = a.station;
  const sb = b.station;
  const cmpStr = (x: string, y: string) =>
    x.localeCompare(y, undefined, { sensitivity: "base" }) * dir;
  const cmpNum = (x: number, y: number) => (x - y) * dir;
  switch (field) {
    case "name":
      return cmpStr(sa.name, sb.name);
    case "country":
      return cmpStr(sa.country, sb.country);
    case "language":
      return cmpStr(sa.language, sb.language);
    case "tags":
      return cmpStr(sa.tags, sb.tags);
    case "codec":
      return cmpStr(sa.codec, sb.codec);
    case "bitrate":
      return cmpNum(sa.bitrate, sb.bitrate);
    case "clickcount":
      return cmpNum(sa.clickcount, sb.clickcount);
    case "votes":
      return cmpNum(sa.votes, sb.votes);
    case "homepage":
      return cmpStr(sa.homepage, sb.homepage);
    case "url":
      return cmpStr(sa.urlResolved, sb.urlResolved);
    case "status":
      return cmpNum(sa.playable && sa.lastcheckok ? 1 : 0, sb.playable && sb.lastcheckok ? 1 : 0);
    case "rating":
      return cmpNum(a.song?.rating ?? 0, b.song?.rating ?? 0);
    case "playcount":
      return cmpNum(a.song?.playcount ?? 0, b.song?.playcount ?? 0);
    case "lastplayed":
      return cmpNum(a.song?.lastplayed ?? 0, b.song?.lastplayed ?? 0);
    case "added":
      return cmpNum(a.song?.added ?? 0, b.song?.added ?? 0);
    default:
      return 0;
  }
}

export type RadioColumnKey =
  | "name"
  | "country"
  | "language"
  | "tags"
  | "codec"
  | "bitrate"
  | "clickcount"
  | "votes"
  | "homepage"
  | "url"
  | "status"
  | "rating"
  | "playcount"
  | "lastplayed"
  | "added"
  | "saved"
  | "actions";

export type RadioVisibleColumns = Record<RadioColumnKey, boolean>;
export type RadioColumnWidths = Partial<Record<RadioColumnKey, number>>;

export interface RadioTableColumnDef {
  key: RadioColumnKey;
  /** Sort field key used by table sorting (`RadioDirectoryOrder` in Discover, or row property in playlists). */
  sortField?: string;
  label: string;
  /** Default grid track width when no user-resized width is saved. */
  defaultWidth: string;
  /** Column category: the column selector section it is listed under. */
  group: "station" | "stats" | "luminous";
  /** True when the column only carries data for materialized playlist items. */
  playlistOnly?: boolean;
  /** Alignment for numeric/badge/action columns. */
  align?: "left" | "center" | "right";
}

/**
 * Every toggleable column in RadioTable, in left-to-right table order.
 * Shared by the column selector and RadioTable so visibility, order, and
 * sort fields never drift out of sync.
 */
const RADIO_TABLE_COLUMNS: RadioTableColumnDef[] = [
  {
    key: "name",
    sortField: "name",
    label: "radio.columnName",
    defaultWidth: "2.2fr",
    group: "station",
  },
  {
    key: "country",
    sortField: "country",
    label: "radio.columnCountry",
    defaultWidth: "1.2fr",
    group: "station",
  },
  {
    key: "language",
    sortField: "language",
    label: "radio.columnLanguage",
    defaultWidth: "1fr",
    group: "station",
  },
  {
    key: "tags",
    sortField: "tags",
    label: "radio.columnTags",
    defaultWidth: "1.8fr",
    group: "station",
  },
  {
    key: "codec",
    sortField: "codec",
    label: "radio.columnCodec",
    // Fits the widest common cell, an "AAC+" chip beside an "HLS" badge (~89px).
    defaultWidth: "96px",
    group: "station",
  },
  {
    key: "bitrate",
    sortField: "bitrate",
    label: "radio.columnBitrate",
    defaultWidth: "84px",
    group: "station",
    align: "right",
  },
  {
    key: "clickcount",
    sortField: "clickcount",
    label: "radio.columnPopularity",
    defaultWidth: "100px",
    group: "stats",
    align: "left",
  },
  {
    key: "votes",
    sortField: "votes",
    label: "radio.columnVotes",
    defaultWidth: "76px",
    group: "stats",
    align: "right",
  },
  {
    key: "homepage",
    sortField: "homepage",
    label: "radio.columnHomepage",
    defaultWidth: "1.4fr",
    group: "station",
  },
  {
    key: "url",
    sortField: "url",
    label: "radio.columnStreamUrl",
    defaultWidth: "1.6fr",
    group: "station",
  },
  {
    key: "status",
    sortField: "status",
    label: "radio.columnStatus",
    defaultWidth: "88px",
    group: "stats",
    align: "center",
  },
  {
    key: "rating",
    sortField: "rating",
    label: "collection.columnRating",
    defaultWidth: RATING_COLUMN_WIDTH.stars,
    group: "luminous",
    playlistOnly: true,
    align: "center",
  },
  {
    key: "playcount",
    sortField: "playcount",
    label: "collection.columnPlayCount",
    defaultWidth: "70px",
    group: "luminous",
    playlistOnly: true,
    align: "right",
  },
  {
    key: "lastplayed",
    sortField: "lastplayed",
    label: "collection.columnLastPlayed",
    defaultWidth: "110px",
    group: "luminous",
    playlistOnly: true,
    align: "right",
  },
  {
    key: "added",
    sortField: "added",
    label: "collection.columnAdded",
    defaultWidth: "110px",
    group: "luminous",
    playlistOnly: true,
    align: "right",
  },
  {
    key: "saved",
    label: "radio.columnSaved",
    defaultWidth: "72px",
    group: "luminous",
    align: "center",
  },
  {
    key: "actions",
    label: "collection.columnActions",
    defaultWidth: "72px",
    group: "luminous",
    align: "center",
  },
];

const RADIO_COLUMN_GROUP_LABELS: Record<RadioTableColumnDef["group"], string> = {
  station: "radio.columnGroupStation",
  stats: "radio.columnGroupDirectory",
  luminous: "Luminous",
};

/** The columns a radio table in `mode` offers, in table order. */
export function radioColumnsFor(mode: "discover" | "playlist" | string): RadioTableColumnDef[] {
  return RADIO_TABLE_COLUMNS.filter((col) => mode === "playlist" || !col.playlistOnly);
}

/** `columns` split into the column selector's sections. */
export function radioColumnGroups(
  columns: readonly RadioTableColumnDef[],
): ColumnGroup<RadioColumnKey>[] {
  return (Object.keys(RADIO_COLUMN_GROUP_LABELS) as RadioTableColumnDef["group"][]).map(
    (group) => ({
      label: RADIO_COLUMN_GROUP_LABELS[group],
      columns: columns.filter((col) => col.group === group),
    }),
  );
}

export const DEFAULT_RADIO_VISIBLE_COLUMNS: RadioVisibleColumns = {
  name: true,
  country: true,
  language: false,
  tags: true,
  codec: true,
  bitrate: true,
  clickcount: true,
  votes: false,
  homepage: false,
  url: false,
  status: false,
  rating: false,
  playcount: false,
  lastplayed: false,
  added: false,
  saved: true,
  actions: false,
};
