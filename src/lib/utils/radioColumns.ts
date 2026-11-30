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
  /** Column category for grouping in RadioColumnSelector. */
  group: "station" | "stats" | "luminous";
  /** True when the column only carries data for materialized playlist items. */
  playlistOnly?: boolean;
  /** Alignment for numeric/badge/action columns. */
  align?: "left" | "center" | "right";
}

/**
 * Every toggleable column in RadioTable, in left-to-right table order.
 * Shared by RadioColumnSelector and RadioTable so visibility, order, and
 * sort fields never drift out of sync.
 */
export const RADIO_TABLE_COLUMNS: RadioTableColumnDef[] = [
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
    defaultWidth: "82px",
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
    defaultWidth: "90px",
    group: "stats",
    align: "right",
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
    defaultWidth: "96px",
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
