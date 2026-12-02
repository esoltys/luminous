import type { ColumnGroup } from "../components/ColumnSelector.svelte";
import type { AudioIssueColumnKey, AudioIssueSortField } from "../stores/audioHealth.svelte";
import { formatNumber, i18n } from "../stores/i18n.svelte";
import type { AudioIssueCategory, AudioIssueItem, AudioIssueSeverity } from "../types";
import { formatDateAdded } from "./date";
import { formatBitDepth, formatDuration, formatFileSize, formatSampleRate } from "./formatters";
import { describeIntegrityCode } from "./integrityReason";
import { describeProvenanceCode } from "./provenanceCopy";

export interface AudioIssueColumnDef {
  key: AudioIssueColumnKey;
  field?: AudioIssueSortField;
  label: string;
  headerLabel: string;
  defaultWidth: string;
  align?: "left" | "center";
}

/**
 * Every toggleable column in the Audio Health & Provenance table, in
 * left-to-right display order. Shared by `ColumnSelector`, `SortableHeader`,
 * and `AudioIssueTable` grid sizing.
 */
export const AUDIO_ISSUE_COLUMNS: readonly AudioIssueColumnDef[] = [
  {
    key: "title",
    field: "title",
    label: "collection.columnTitle",
    headerLabel: "collection.tableHeaderTitle",
    defaultWidth: "minmax(180px, 1.8fr)",
  },
  {
    key: "artist",
    field: "artist",
    label: "collection.columnArtist",
    headerLabel: "collection.tableHeaderArtist",
    defaultWidth: "minmax(120px, 1.2fr)",
  },
  {
    key: "album",
    field: "album",
    label: "collection.columnAlbum",
    headerLabel: "collection.tableHeaderAlbum",
    defaultWidth: "minmax(120px, 1.2fr)",
  },
  {
    key: "format",
    field: "format",
    label: "collection.columnFormat",
    headerLabel: "collection.tableHeaderFormat",
    defaultWidth: "84px",
    align: "center",
  },
  {
    key: "detail",
    field: "detail",
    label: "curation.columnDetail",
    headerLabel: "curation.tableHeaderDetail",
    defaultWidth: "minmax(150px, 1.4fr)",
  },
  {
    key: "severity",
    field: "severity",
    label: "curation.columnSeverity",
    headerLabel: "curation.tableHeaderSeverity",
    defaultWidth: "96px",
    align: "center",
  },
  {
    key: "issue",
    field: "issue",
    label: "curation.columnIssue",
    headerLabel: "curation.tableHeaderIssue",
    defaultWidth: "160px",
  },
  {
    key: "category",
    field: "category",
    label: "curation.columnCategory",
    headerLabel: "curation.tableHeaderCategory",
    defaultWidth: "108px",
    align: "center",
  },
  {
    key: "samplerate",
    field: "samplerate",
    label: "collection.columnSampleRate",
    headerLabel: "collection.tableHeaderSampleRate",
    defaultWidth: "104px",
    align: "center",
  },
  {
    key: "bitdepth",
    field: "bitdepth",
    label: "collection.columnBitDepth",
    headerLabel: "collection.tableHeaderBitDepth",
    defaultWidth: "88px",
    align: "center",
  },
  {
    key: "bitrate",
    field: "bitrate",
    label: "collection.columnBitrate",
    headerLabel: "collection.tableHeaderBitrate",
    defaultWidth: "88px",
    align: "center",
  },
  {
    key: "filesize",
    field: "filesize",
    label: "collection.columnFileSize",
    headerLabel: "collection.tableHeaderFileSize",
    defaultWidth: "92px",
    align: "center",
  },
  {
    key: "duration",
    field: "duration",
    label: "collection.columnDuration",
    headerLabel: "collection.tableHeaderDuration",
    defaultWidth: "72px",
    align: "center",
  },
  {
    key: "path",
    field: "path",
    label: "collection.columnPath",
    headerLabel: "collection.tableHeaderPath",
    defaultWidth: "220px",
  },
  {
    key: "added",
    field: "added",
    label: "collection.columnAdded",
    headerLabel: "collection.tableHeaderAdded",
    defaultWidth: "110px",
    align: "center",
  },
  {
    key: "checked",
    field: "checked",
    label: "curation.columnChecked",
    headerLabel: "curation.tableHeaderChecked",
    defaultWidth: "110px",
    align: "center",
  },
  {
    key: "actions",
    label: "collection.columnActions",
    headerLabel: "collection.tableHeaderActions",
    defaultWidth: "120px",
    align: "center",
  },
];

/** ColumnSelector sections for the Audio Health & Provenance table. */
export const AUDIO_ISSUE_COLUMN_GROUPS: readonly ColumnGroup<AudioIssueColumnKey>[] = [
  {
    label: "curation.columnSelectorHealth",
    columns: [
      { key: "category", label: "curation.columnCategory" },
      { key: "checked", label: "curation.columnChecked" },
      { key: "detail", label: "curation.columnDetail" },
      { key: "issue", label: "curation.columnIssue" },
      { key: "severity", label: "curation.columnSeverity" },
    ],
  },
  {
    label: "collection.columnSelectorMetatags",
    columns: [
      { key: "album", label: "collection.columnAlbum" },
      { key: "artist", label: "collection.columnArtist" },
      { key: "bitdepth", label: "collection.columnBitDepth" },
      { key: "bitrate", label: "collection.columnBitrate" },
      { key: "filesize", label: "collection.columnFileSize" },
      { key: "format", label: "collection.columnFormat" },
      { key: "path", label: "collection.columnPath" },
      { key: "samplerate", label: "collection.columnSampleRate" },
      { key: "title", label: "collection.columnTitle" },
    ],
  },
  {
    label: "Luminous",
    columns: [
      { key: "actions", label: "collection.columnActions" },
      { key: "added", label: "collection.columnAdded" },
      { key: "duration", label: "collection.columnDuration" },
    ],
  },
];

const SEVERITY_RANK: Record<AudioIssueSeverity, number> = {
  high: 0,
  medium: 1,
  low: 2,
};

export interface AudioIssueGroup {
  issueCode: string;
  category: AudioIssueCategory;
  severity: AudioIssueSeverity;
  label: string;
  description: string;
  hint: string;
  items: AudioIssueItem[];
  collapsed: boolean;
}

export type AudioIssueRow =
  | {
      kind: "group";
      key: string;
      group: AudioIssueGroup;
    }
  | {
      kind: "item";
      key: string;
      item: AudioIssueItem;
      groupIndex: number;
    };

export interface AudioIssueFilter {
  query: string;
  severity: "all" | AudioIssueSeverity;
  category: "all" | AudioIssueCategory;
}

/** Composite row key (`song_id:issue_code`) so multi-issue tracks never collide. */
export function audioIssueRowKey(item: Pick<AudioIssueItem, "song" | "issue_code">): string {
  return `${item.song.id}:${item.issue_code}`;
}

/** Localized short label for a severity level. */
export function severityLabel(severity: AudioIssueSeverity): string {
  switch (severity) {
    case "high":
      return i18n.t("curation.severityHigh", {}, "High");
    case "medium":
      return i18n.t("curation.severityMedium", {}, "Medium");
    case "low":
      return i18n.t("curation.severityLow", {}, "Low");
  }
}

/** Localized short label for an issue category. */
function categoryLabel(category: AudioIssueCategory): string {
  return category === "integrity"
    ? i18n.t("curation.categoryIntegrity", {}, "Integrity")
    : i18n.t("curation.categoryProvenance", {}, "Provenance");
}

const REMEDIATION_HINT_KEYS: Record<string, [key: string, fallback: string]> = {
  empty_file: ["curation.hintReplaceOrRemove", "Remove or replace from a clean backup."],
  unrecognized_format: [
    "curation.hintCheckOrReplace",
    "Check the file extension or replace from a clean copy.",
  ],
  no_playable_audio: ["curation.hintReplaceClean", "Replace from a clean copy."],
  incomplete_file: ["curation.hintRedownload", "Re-download or replace from a clean backup."],
  damaged_audio_data: ["curation.hintReplaceClean", "Replace from a clean copy."],
  unreadable_stream: ["curation.hintReplaceClean", "Replace from a clean copy."],
  minor_truncation: [
    "curation.hintCheckEnding",
    "Listen to the ending and replace only if audio cuts off.",
  ],
  checksum_mismatch: [
    "curation.hintResaveFlac",
    "Plays normally; ignore or re-save the FLAC header to clear.",
  ],
  suspected_lossy: [
    "curation.hintSourceCheck",
    "Verify the source release or replace with an authentic lossless copy.",
  ],
  suspected_upsampled: [
    "curation.hintSourceCheck",
    "Verify the source release or replace with an authentic lossless copy.",
  ],
  padded_bit_depth: [
    "curation.hintPaddedOptional",
    "No audio loss; optionally re-encode to native bit depth to save space.",
  ],
};

/** Returns localized `{ label, description, hint }` for an `issue_code`. */
function describeAudioIssueGroup(
  item: Pick<AudioIssueItem, "category" | "issue_code" | "error_detail">,
): { label: string; description: string; hint: string } {
  const base =
    item.category === "provenance"
      ? describeProvenanceCode(item.issue_code)
      : describeIntegrityCode(item.issue_code, item.error_detail);
  const hintEntry = REMEDIATION_HINT_KEYS[item.issue_code];
  const hint = hintEntry ? i18n.t(hintEntry[0], {}, hintEntry[1]) : "";
  return { ...base, hint };
}

function khz(hz: number): string {
  return formatNumber(hz / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
}

/**
 * Formats a concise, single-line per-song detail string for the `Detail` column
 * (e.g. `~16.0 kHz cutoff`, `44.1 → 96 kHz`, `16-in-24 bit`, `0 bytes`, or error string).
 */
export function formatAudioIssueDetail(item: AudioIssueItem): string {
  if (item.issue_code === "suspected_lossy" && item.cutoff_hz != null) {
    return i18n.t("curation.detailCutoff", { khz: khz(item.cutoff_hz) }, "~{khz} kHz cutoff");
  }
  if (
    item.issue_code === "suspected_upsampled" &&
    item.effective_sample_rate != null &&
    item.song.samplerate
  ) {
    return `${khz(item.effective_sample_rate)} → ${khz(item.song.samplerate)} kHz`;
  }
  if (
    item.issue_code === "padded_bit_depth" &&
    item.effective_bit_depth != null &&
    item.song.bitdepth
  ) {
    return i18n.t(
      "curation.detailPaddedBits",
      { effective: item.effective_bit_depth, container: item.song.bitdepth },
      "{effective}-in-{container} bit",
    );
  }
  if (item.issue_code === "empty_file") {
    return item.song.filesize
      ? formatFileSize(item.song.filesize)
      : i18n.t("curation.detailZeroBytes", {}, "0 bytes");
  }
  if (item.error_detail?.trim()) {
    return item.error_detail.trim();
  }
  return "—";
}

/** Formats a song cell value for optional technical/metadata columns. */
export function formatAudioIssueCell(item: AudioIssueItem, key: AudioIssueColumnKey): string {
  const s = item.song;
  switch (key) {
    case "title":
      return s.title || i18n.t("collection.unknownTitle");
    case "artist":
      return s.artist || i18n.t("collection.unknownArtist");
    case "album":
      return s.album || i18n.t("collection.unknownAlbum");
    case "format":
      return (s.filetype || "").toUpperCase() || "—";
    case "detail":
      return formatAudioIssueDetail(item);
    case "severity":
      return severityLabel(item.severity);
    case "issue":
      return describeAudioIssueGroup(item).label;
    case "category":
      return categoryLabel(item.category);
    case "samplerate":
      return formatSampleRate(s.samplerate);
    case "bitdepth":
      return formatBitDepth(s.bitdepth);
    case "bitrate":
      return s.bitrate ? `${s.bitrate} kbps` : "—";
    case "filesize":
      return formatFileSize(s.filesize);
    case "duration":
      return formatDuration(s.length_nanosec);
    case "path":
      return s.path || "—";
    case "added":
      return formatDateAdded(s.added);
    case "checked":
      return formatDateAdded(item.checked_at);
    case "actions":
      return "";
  }
}

function compareItems(
  a: AudioIssueItem,
  b: AudioIssueItem,
  field: AudioIssueSortField,
  asc: boolean,
): number {
  const dir = asc ? 1 : -1;
  const cmpStr = (x: string | null | undefined, y: string | null | undefined) =>
    (x ?? "").localeCompare(y ?? "", undefined, { sensitivity: "base" }) * dir;
  const cmpNum = (x: number | null | undefined, y: number | null | undefined) =>
    ((x ?? 0) - (y ?? 0)) * dir;

  switch (field) {
    case "title":
      return cmpStr(a.song.title, b.song.title);
    case "artist":
      return cmpStr(a.song.artist, b.song.artist) || cmpStr(a.song.title, b.song.title);
    case "album":
      return cmpStr(a.song.album, b.song.album) || cmpStr(a.song.title, b.song.title);
    case "format":
      return cmpStr(a.song.filetype, b.song.filetype) || cmpStr(a.song.title, b.song.title);
    case "detail":
      return cmpStr(formatAudioIssueDetail(a), formatAudioIssueDetail(b));
    case "severity":
      return (SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity]) * dir;
    case "issue":
      return cmpStr(describeAudioIssueGroup(a).label, describeAudioIssueGroup(b).label);
    case "category":
      return cmpStr(a.category, b.category);
    case "samplerate":
      return cmpNum(a.song.samplerate, b.song.samplerate);
    case "bitdepth":
      return cmpNum(a.song.bitdepth, b.song.bitdepth);
    case "bitrate":
      return cmpNum(a.song.bitrate, b.song.bitrate);
    case "filesize":
      return cmpNum(a.song.filesize, b.song.filesize);
    case "duration":
      return cmpNum(a.song.length_nanosec, b.song.length_nanosec);
    case "path":
      return cmpStr(a.song.path, b.song.path);
    case "added":
      return cmpNum(a.song.added, b.song.added);
    case "checked":
      return cmpNum(a.checked_at, b.checked_at);
  }
}

/**
 * Filters, groups by `issue_code`, orders groups (`high` → `medium` → `low`,
 * then item count descending, then localized label), sorts items within each
 * group, and emits a flat virtualizable row list of group headers and items.
 */
export function buildAudioIssueRows(
  items: readonly AudioIssueItem[],
  filter: AudioIssueFilter,
  sortField: AudioIssueSortField,
  sortAsc: boolean,
  isCollapsed: (issueCode: string, severity: AudioIssueSeverity) => boolean,
): { rows: AudioIssueRow[]; groups: AudioIssueGroup[]; filteredCount: number } {
  const q = filter.query.trim().toLowerCase();
  const filtered = items.filter((item) => {
    if (filter.severity !== "all" && item.severity !== filter.severity) return false;
    if (filter.category !== "all" && item.category !== filter.category) return false;
    if (!q) return true;
    const s = item.song;
    return (
      (s.title ?? "").toLowerCase().includes(q) ||
      (s.artist ?? "").toLowerCase().includes(q) ||
      (s.album ?? "").toLowerCase().includes(q) ||
      (s.path ?? "").toLowerCase().includes(q) ||
      describeAudioIssueGroup(item).label.toLowerCase().includes(q)
    );
  });

  const byCode = new Map<string, AudioIssueItem[]>();
  for (const item of filtered) {
    let bucket = byCode.get(item.issue_code);
    if (!bucket) {
      bucket = [];
      byCode.set(item.issue_code, bucket);
    }
    bucket.push(item);
  }

  const groups: AudioIssueGroup[] = [];
  for (const [issueCode, bucket] of byCode) {
    const first = bucket[0];
    const copy = describeAudioIssueGroup(first);
    const sortedItems = [...bucket].sort((a, b) => compareItems(a, b, sortField, sortAsc));
    groups.push({
      issueCode,
      category: first.category,
      severity: first.severity,
      label: copy.label,
      description: copy.description,
      hint: copy.hint,
      items: sortedItems,
      collapsed: isCollapsed(issueCode, first.severity),
    });
  }

  groups.sort((a, b) => {
    const sevDiff = SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity];
    if (sevDiff !== 0) return sevDiff;
    const countDiff = b.items.length - a.items.length;
    if (countDiff !== 0) return countDiff;
    return a.label.localeCompare(b.label, undefined, { sensitivity: "base" });
  });

  const rows: AudioIssueRow[] = [];
  for (const group of groups) {
    rows.push({
      kind: "group",
      key: `group:${group.issueCode}`,
      group,
    });
    if (!group.collapsed) {
      group.items.forEach((item, groupIndex) => {
        rows.push({
          kind: "item",
          key: audioIssueRowKey(item),
          item,
          groupIndex,
        });
      });
    }
  }

  return { rows, groups, filteredCount: filtered.length };
}
