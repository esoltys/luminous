import type { AudioIssueCategory, AudioIssueSeverity } from "../types";

/** Toggleable columns in the Audio Health & Provenance table (in left-to-right display order). */
export type AudioIssueColumnKey =
  | "title"
  | "artist"
  | "album"
  | "format"
  | "detail"
  | "severity"
  | "issue"
  | "category"
  | "samplerate"
  | "bitdepth"
  | "bitrate"
  | "filesize"
  | "duration"
  | "path"
  | "added"
  | "checked";

export type AudioIssueSortField = AudioIssueColumnKey;

const DEFAULT_AUDIO_ISSUE_VISIBLE_COLUMNS: Record<AudioIssueColumnKey, boolean> = {
  title: true,
  artist: true,
  album: true,
  format: true,
  detail: true,
  severity: false,
  issue: false,
  category: false,
  samplerate: false,
  bitdepth: false,
  bitrate: false,
  filesize: false,
  duration: false,
  path: false,
  added: false,
  checked: false,
};

const STORAGE_KEY = "luminous:audioHealthTable:v1";

interface PersistedAudioHealthState {
  visibleColumns: Record<AudioIssueColumnKey, boolean>;
  columnWidths: Partial<Record<AudioIssueColumnKey, number>>;
  sortField: AudioIssueSortField;
  sortAsc: boolean;
  collapsedOverrides: Record<string, boolean>;
  filterQuery: string;
  filterSeverity: "all" | AudioIssueSeverity;
  filterCategory: "all" | AudioIssueCategory;
  showIgnored: boolean;
}

const VALID_COLUMN_KEYS = new Set<string>(Object.keys(DEFAULT_AUDIO_ISSUE_VISIBLE_COLUMNS));

function isSortField(val: unknown): val is AudioIssueSortField {
  return typeof val === "string" && VALID_COLUMN_KEYS.has(val);
}

function loadPersistedState(): PersistedAudioHealthState {
  const defaults: PersistedAudioHealthState = {
    visibleColumns: { ...DEFAULT_AUDIO_ISSUE_VISIBLE_COLUMNS },
    columnWidths: {},
    sortField: "title",
    sortAsc: true,
    collapsedOverrides: {},
    filterQuery: "",
    filterSeverity: "all",
    filterCategory: "all",
    showIgnored: false,
  };
  if (typeof localStorage === "undefined") return defaults;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (!parsed || typeof parsed !== "object") return defaults;

    if (parsed.visibleColumns && typeof parsed.visibleColumns === "object") {
      const vc = parsed.visibleColumns as Record<string, unknown>;
      for (const key of VALID_COLUMN_KEYS) {
        if (typeof vc[key] === "boolean") {
          defaults.visibleColumns[key as AudioIssueColumnKey] = vc[key] as boolean;
        }
      }
    }

    if (parsed.columnWidths && typeof parsed.columnWidths === "object") {
      const cw = parsed.columnWidths as Record<string, unknown>;
      for (const key of VALID_COLUMN_KEYS) {
        const w = cw[key];
        if (typeof w === "number" && Number.isFinite(w) && w >= 40) {
          defaults.columnWidths[key as AudioIssueColumnKey] = w;
        }
      }
    }

    if (isSortField(parsed.sortField)) {
      defaults.sortField = parsed.sortField;
    }
    if (typeof parsed.sortAsc === "boolean") {
      defaults.sortAsc = parsed.sortAsc;
    }

    if (parsed.collapsedOverrides && typeof parsed.collapsedOverrides === "object") {
      const co = parsed.collapsedOverrides as Record<string, unknown>;
      for (const [k, v] of Object.entries(co)) {
        if (typeof v === "boolean") {
          defaults.collapsedOverrides[k] = v;
        }
      }
    }
    if (typeof parsed.filterQuery === "string") {
      defaults.filterQuery = parsed.filterQuery;
    }
    if (
      parsed.filterSeverity === "all" ||
      parsed.filterSeverity === "high" ||
      parsed.filterSeverity === "medium" ||
      parsed.filterSeverity === "low"
    ) {
      defaults.filterSeverity = parsed.filterSeverity;
    }
    if (
      parsed.filterCategory === "all" ||
      parsed.filterCategory === "integrity" ||
      parsed.filterCategory === "provenance"
    ) {
      defaults.filterCategory = parsed.filterCategory;
    }
    if (typeof parsed.showIgnored === "boolean") {
      defaults.showIgnored = parsed.showIgnored;
    }
  } catch {
    // Ignore malformed localStorage payloads and fall back to defaults.
  }
  return defaults;
}

/**
 * Persisted UI preferences for the Audio Health & Provenance table:
 * column visibility, custom column widths, within-group sort order,
 * and per-issue-group collapse overrides.
 */
class AudioHealthStore {
  private state = $state<PersistedAudioHealthState>(loadPersistedState());

  get visibleColumns(): Readonly<Record<AudioIssueColumnKey, boolean>> {
    return this.state.visibleColumns;
  }

  get columnWidths(): Readonly<Partial<Record<AudioIssueColumnKey, number>>> {
    return this.state.columnWidths;
  }

  get sortField(): AudioIssueSortField {
    return this.state.sortField;
  }

  get sortAsc(): boolean {
    return this.state.sortAsc;
  }

  get filterQuery(): string {
    return this.state.filterQuery;
  }

  set filterQuery(value: string) {
    this.state.filterQuery = value;
    this.persist();
  }

  get filterSeverity(): "all" | AudioIssueSeverity {
    return this.state.filterSeverity;
  }

  setFilterSeverity(value: "all" | AudioIssueSeverity): void {
    this.state.filterSeverity = value;
    this.persist();
  }

  get filterCategory(): "all" | AudioIssueCategory {
    return this.state.filterCategory;
  }

  setFilterCategory(value: "all" | AudioIssueCategory): void {
    this.state.filterCategory = value;
    this.persist();
  }

  get showIgnored(): boolean {
    return this.state.showIgnored;
  }

  setShowIgnored(value: boolean): void {
    this.state.showIgnored = value;
    this.persist();
  }

  private persist() {
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.state));
    } catch {
      // Best-effort persistence; ignore quota or private-mode errors.
    }
  }

  toggleColumn(key: AudioIssueColumnKey): void {
    this.state.visibleColumns = {
      ...this.state.visibleColumns,
      [key]: !this.state.visibleColumns[key],
    };
    this.persist();
  }

  setColumnWidth(key: AudioIssueColumnKey, widthPx: number): void {
    const clamped = Math.max(40, Math.round(widthPx));
    this.state.columnWidths = {
      ...this.state.columnWidths,
      [key]: clamped,
    };
    this.persist();
  }

  resetColumnWidth(key: AudioIssueColumnKey): void {
    if (!(key in this.state.columnWidths)) return;
    const next = { ...this.state.columnWidths };
    delete next[key];
    this.state.columnWidths = next;
    this.persist();
  }

  toggleSort(field: AudioIssueSortField): void {
    if (this.state.sortField === field) {
      this.state.sortAsc = !this.state.sortAsc;
    } else {
      this.state.sortField = field;
      this.state.sortAsc = field !== "added" && field !== "checked" && field !== "filesize";
    }
    this.persist();
  }

  /**
   * Returns whether a group should render collapsed. High-severity groups default
   * expanded; medium and low default collapsed until the user toggles them.
   */
  isGroupCollapsed(issueCode: string, severity: AudioIssueSeverity): boolean {
    const override = this.state.collapsedOverrides[issueCode];
    if (override !== undefined) return override;
    return severity !== "high";
  }

  toggleGroup(issueCode: string, severity: AudioIssueSeverity): void {
    const currentlyCollapsed = this.isGroupCollapsed(issueCode, severity);
    this.state.collapsedOverrides = {
      ...this.state.collapsedOverrides,
      [issueCode]: !currentlyCollapsed,
    };
    this.persist();
  }

  /** Resets in-memory and persisted state to defaults (intended for tests). */
  reset(): void {
    if (typeof localStorage !== "undefined") {
      try {
        localStorage.removeItem(STORAGE_KEY);
      } catch {
        // ignore
      }
    }
    this.state = loadPersistedState();
  }
}

export const audioHealthStore = new AudioHealthStore();
