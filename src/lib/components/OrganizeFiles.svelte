<script lang="ts">
  import { displayPath, storedPath } from "../stores/displayPath.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { createEventScope } from "../utils/eventScope";
  import { i18n } from "../stores/i18n.svelte";
  import { inlineResizeDelta } from "../utils/rtl";
  import { fileName } from "../utils/pathUtils";
  import { toastStore } from "../stores/toast.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { openInPicard } from "../utils/picard";
  import {
    organizeStore,
    computeOrganizeConsequences,
    type OrganizeConsequences,
    organizeFailureList,
  } from "../stores/organizer.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import LinkButton from "./LinkButton.svelte";
  import ErrorWithDetails from "./ErrorWithDetails.svelte";
  import { formatCommandError } from "../utils/frontendError";
  import { failureListStore } from "../stores/failureList.svelte";
  import type { FileFailure } from "../types";
  import { TOAST_DURATION_MS } from "../constants";
  import {
    FolderIcon as Folder,
    SparkleIcon as Sparkles,
    CheckIcon as Check,
    WarningIcon as AlertTriangle,
    ArrowsClockwiseIcon as RefreshCw,
    StackIcon as Layers,
    CopySimpleIcon as Duplicate,
    XCircleIcon as ErrorIcon,
    PencilSimpleIcon as Edit3,
    ArrowSquareOutIcon as OpenInPicard,
  } from "phosphor-svelte";
  import { VirtualList } from "svelte-virtual-list-ts";
  import Toggle from "./Toggle.svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";
  import Button from "./Button.svelte";
  import HelpTip from "./HelpTip.svelte";
  import Input from "./Input.svelte";
  import FolderTemplateEditor, { type TemplatePresetId } from "./FolderTemplateEditor.svelte";
  import PresetOutline from "./PresetOutline.svelte";
  import { DEFAULT_ORGANIZE_TEMPLATE, ORGANIZE_PRESETS } from "../utils/organizePresets";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import { tagEditorStore } from "../stores/tagEditor.svelte";
  import ViewInFilesItem from "./ViewInFilesItem.svelte";
  import DuplicateReviewModal from "./DuplicateReviewModal.svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import SettingsDetailSection from "./SettingsDetailSection.svelte";
  import SettingsToggleRow from "./SettingsToggleRow.svelte";
  import type { SettingsCardStatus } from "./settingsCards";

  const PREVIEW_DEBOUNCE_MS = 300;
  const COL_MIN_WIDTH_PX = 150;
  const COL_MAX_WIDTH_PX = 1000;
  const AUTO_FIT_MIN_FROM_WIDTH_PX = 250;
  const AUTO_FIT_MIN_TO_WIDTH_PX = 300;
  const PX_PER_CHAR_ESTIMATE = 7.5;

  export interface OrganizePreviewItem {
    song_id: number;
    from_path: string;
    to_path: string;
    status: "ok" | "unchanged" | "collision" | "missing_tag" | "error";
    error_message: string | null;
    title?: string | null;
    artist?: string | null;
    album?: string | null;
    missing_fields?: string[];
  }

  let {
    songIds = [],
    initialScope = "selection",
    refreshKey = 0,
    summaryReadyCount = $bindable(null),
    summaryPendingSongIds = $bindable([]),
    summaryCanApply = $bindable(false),
    summaryIsApplying = $bindable(false),
    applyRequestKey = 0,
    onSuccess,
  }: {
    songIds?: number[];
    initialScope?: "selection" | "library";
    /** Bump this to force the preview to refetch (e.g. after an external prune). */
    refreshKey?: number;
    /** Mirrors readyCount/canApply/isApplying so the host page can render its own Apply control. */
    summaryReadyCount?: number | null;
    /** Ids of songs held back for attention that only this preview reports (see pendingSongIds). */
    summaryPendingSongIds?: number[];
    summaryCanApply?: boolean;
    summaryIsApplying?: boolean;
    /** Bump this from the host page to trigger handleApply. */
    applyRequestKey?: number;
    onSuccess?: () => void;
  } = $props();

  function highlightPathHtml(path: string): string {
    if (!path) return "";
    const escaped = path.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

    return escaped.replace(
      /([/\\])/g,
      '<span class="text-brand-text-secondary font-bold px-0.5">$1</span>',
    );
  }

  // Preset cards plus a "Custom" card that reveals a free-text field. Preset
  // cards describe their result as an outline in words, never the raw pattern
  // (#2048); the pattern is only shown, editable, under Custom.
  let templatePreset = $state<TemplatePresetId>("default");
  let customTemplate = $state(DEFAULT_ORGANIZE_TEMPLATE);
  /** The selected built-in preset; undefined while Custom is selected. */
  let activePreset = $derived(ORGANIZE_PRESETS.find((p) => p.id === templatePreset));
  let template = $derived(
    templatePreset === "custom"
      ? customTemplate
      : (activePreset?.template ?? DEFAULT_ORGANIZE_TEMPLATE),
  );

  function selectPreset(id: TemplatePresetId) {
    if (id === "custom" && templatePreset !== "custom") {
      // Seed the free-text field with whatever pattern was active so
      // switching to Custom starts from something rather than blank.
      customTemplate = template;
    }
    templatePreset = id;
  }

  let scope = $state<"selection" | "library">("library");
  let replaceSpaces = $state(false);
  let asciiOnly = $state(false);
  let cleanEmptyDirs = $state(true);
  let moveExtraFiles = $state(true);

  // Destination is a two-way toggle: reorganize files in place under their
  // original library folder(s), or consolidate everything under one custom
  // folder. customDestinationDir is kept separate from the derived
  // destinationDir so switching back to "original" and back to "custom"
  // doesn't lose whatever path the user had typed/browsed to.
  let destinationMode = $state<"original" | "custom">("original");
  let customDestinationDir = $state<string>("");
  let destinationDir = $derived(destinationMode === "custom" ? customDestinationDir : "");

  let initializedFromStore = $state(false);
  $effect(() => {
    if (organizeStore.isLoaded && !initializedFromStore) {
      initializedFromStore = true;
      templatePreset = (organizeStore.preset as TemplatePresetId) || "default";
      if (organizeStore.preset === "custom") {
        customTemplate = organizeStore.template || DEFAULT_ORGANIZE_TEMPLATE;
      }
      replaceSpaces = organizeStore.replaceSpaces;
      asciiOnly = organizeStore.asciiOnly;
      cleanEmptyDirs = organizeStore.cleanEmptyDirs;
      moveExtraFiles = organizeStore.moveExtraFiles;
      destinationMode = organizeStore.destinationMode;
      customDestinationDir = organizeStore.customDestinationDir;
    }
  });

  let isDraftModified = $derived(
    initializedFromStore &&
      organizeStore.isLoaded &&
      (template !== organizeStore.template ||
        templatePreset !== organizeStore.preset ||
        destinationMode !== organizeStore.destinationMode ||
        customDestinationDir !== organizeStore.customDestinationDir ||
        replaceSpaces !== organizeStore.replaceSpaces ||
        asciiOnly !== organizeStore.asciiOnly ||
        cleanEmptyDirs !== organizeStore.cleanEmptyDirs ||
        moveExtraFiles !== organizeStore.moveExtraFiles),
  );

  $effect(() => {
    organizeStore.setDraftActive(isDraftModified);
  });

  function revertDraft() {
    templatePreset = (organizeStore.preset as TemplatePresetId) || "default";
    if (organizeStore.preset === "custom") {
      customTemplate = organizeStore.template || DEFAULT_ORGANIZE_TEMPLATE;
    }
    replaceSpaces = organizeStore.replaceSpaces;
    asciiOnly = organizeStore.asciiOnly;
    cleanEmptyDirs = organizeStore.cleanEmptyDirs;
    moveExtraFiles = organizeStore.moveExtraFiles;
    destinationMode = organizeStore.destinationMode;
    customDestinationDir = organizeStore.customDestinationDir;
  }

  $effect(() => {
    scope = songIds.length > 0 ? initialScope : "library";
  });

  let items = $state<OrganizePreviewItem[]>([]);
  let isLoading = $state(false);
  /** False until the first preview settles: before that there is no count to report. */
  let hasPreviewed = $state(false);
  let isApplying = $state(false);
  /** A preview or apply that failed outright. */
  let requestError = $state<{ failed: string; reason: string } | null>(null);
  /** The files the last apply couldn't organize. */
  let failedFiles = $state<FileFailure[]>([]);

  function showFailedFiles() {
    failureListStore.shown = organizeFailureList(failedFiles);
  }
  let successMessage = $state<string | null>(null);

  let activeSongIds = $derived(scope === "library" ? [] : songIds);

  function getItemObj(raw: any): OrganizePreviewItem {
    if (raw && typeof raw === "object" && "item" in raw && raw.item) {
      return raw.item as OrganizePreviewItem;
    }
    return raw as OrganizePreviewItem;
  }

  // The backend no longer skips colliding files — it auto-reroutes them into a
  // "Duplicates" subfolder and reports them as "ok" with an explanatory
  // error_message (see organizer.rs's "Routed to Duplicates" messages). The
  // legacy "collision" status is kept here for forward compatibility but is
  // no longer actually emitted.
  function getItemStatus(
    item: OrganizePreviewItem,
  ): "ok" | "unchanged" | "duplicate" | "missing_tag" | "error" {
    const target = getItemObj(item);
    const s = String(target?.status || "").toLowerCase();
    if (s === "collision") return "duplicate";
    if (s === "ok") return target?.error_message ? "duplicate" : "ok";
    if (s === "unchanged") return "unchanged";
    if (s === "missing_tag" || s === "missingtag") return "missing_tag";
    return "error";
  }

  // Only changing files are ever worth reviewing here — there's no real use
  // case for scrolling through thousands of unchanged rows just to confirm
  // they're unchanged, so this filtering is permanent rather than a toggle.
  let displayedItems = $derived(items.filter((i) => getItemStatus(i) !== "unchanged"));

  let commonPrefix = $derived.by(() => {
    const allPaths: string[] = [];
    for (const raw of displayedItems) {
      const i = getItemObj(raw);
      if (i.from_path) allPaths.push(displayPath(i.from_path));
      if (i.to_path) allPaths.push(displayPath(i.to_path));
    }
    if (allPaths.length < 2) return "";
    let prefix = allPaths[0];
    const lastSep = Math.max(prefix.lastIndexOf("/"), prefix.lastIndexOf("\\"));
    if (lastSep > 0) prefix = prefix.slice(0, lastSep + 1);

    for (const p of allPaths) {
      while (prefix.length > 0 && !p.startsWith(prefix)) {
        const sep = Math.max(
          prefix.slice(0, -1).lastIndexOf("/"),
          prefix.slice(0, -1).lastIndexOf("\\"),
        );
        if (sep >= 0) {
          prefix = prefix.slice(0, sep + 1);
        } else {
          prefix = "";
          break;
        }
      }
    }
    return prefix;
  });

  function withoutPrefix(fullPath: string, prefix: string): string {
    if (!fullPath) return "";
    if (prefix && prefix.length > 3 && fullPath.startsWith(prefix)) {
      return "…" + fullPath.slice(prefix.length - 1);
    }
    return fullPath;
  }

  /** Shortens the backend's "Routed to Duplicates (collision with <full path>)"
   * message down to just the colliding file's name — the full path is still
   * available in the cell's title attribute on hover. */
  function shortenDuplicateMessage(message: string | null): string {
    if (!message) return "";
    return message.replace(/\(collision with (.+)\)$/, (_match, collidingPath) => {
      const name = fileName(collidingPath) || collidingPath;
      return `(collision with ${name})`;
    });
  }

  let fromColWidth = $state(340);
  let toColWidth = $state(380);
  let isResizing = $state<"from" | "to" | null>(null);
  let resizeStartX = 0;
  let resizeStartWidth = 0;
  let resizeRtl = false;

  function startResize(col: "from" | "to", e: MouseEvent) {
    e.preventDefault();
    isResizing = col;
    resizeStartX = e.clientX;
    resizeStartWidth = col === "from" ? fromColWidth : toColWidth;
    resizeRtl = i18n.isRtl;
    window.addEventListener("mousemove", handleResizeMove);
    window.addEventListener("mouseup", handleResizeUp);
  }

  function handleResizeMove(e: MouseEvent) {
    if (!isResizing) return;
    const diff = inlineResizeDelta(e.clientX - resizeStartX, "start", resizeRtl);
    if (isResizing === "from") {
      fromColWidth = Math.max(COL_MIN_WIDTH_PX, resizeStartWidth + diff);
    } else {
      toColWidth = Math.max(COL_MIN_WIDTH_PX, resizeStartWidth + diff);
    }
  }

  function handleResizeUp() {
    isResizing = null;
    window.removeEventListener("mousemove", handleResizeMove);
    window.removeEventListener("mouseup", handleResizeUp);
  }

  function autoFitColumns() {
    let maxFrom = AUTO_FIT_MIN_FROM_WIDTH_PX;
    let maxTo = AUTO_FIT_MIN_TO_WIDTH_PX;
    for (const raw of items) {
      const i = getItemObj(raw);
      if (i.from_path)
        maxFrom = Math.max(maxFrom, displayPath(i.from_path).length * PX_PER_CHAR_ESTIMATE);
      if (i.to_path) maxTo = Math.max(maxTo, displayPath(i.to_path).length * PX_PER_CHAR_ESTIMATE);
    }
    fromColWidth = Math.min(COL_MAX_WIDTH_PX, Math.max(AUTO_FIT_MIN_FROM_WIDTH_PX, maxFrom));
    toColWidth = Math.min(COL_MAX_WIDTH_PX, Math.max(AUTO_FIT_MIN_TO_WIDTH_PX, maxTo));
  }

  let collisionCount = $derived(items.filter((i) => getItemStatus(i) === "duplicate").length);
  let errorCount = $derived(items.filter((i) => getItemStatus(i) === "error").length);
  let missingTagCount = $derived(items.filter((i) => getItemStatus(i) === "missing_tag").length);
  let readyCount = $derived(items.filter((i) => getItemStatus(i) === "ok").length);
  /**
   * Songs held back for the user's attention that only this preview reports. A duplicate
   * row is left out when its song is in a duplicate group, because the page's Compare
   * Duplicates card already lists it; other duplicate rows (two files whose new names
   * clash) appear nowhere else, so they stay.
   */
  let pendingSongIds = $derived(
    items
      .filter((i) => {
        const status = getItemStatus(i);
        if (status === "duplicate") return !duplicateSongIds.has(i.song_id);
        return status === "missing_tag" || status === "error";
      })
      .map((i) => i.song_id),
  );
  /** Whether the Organize page's preview card has anything of its own to show. */
  let previewHasOwnRows = $derived(readyCount > 0 || pendingSongIds.length > 0);

  // Untagged tracks (missing_tag) are held back by default; users can opt in via a toggle
  let includeMissingTags = $state(false);
  let eligibleCount = $derived(
    readyCount + collisionCount + (includeMissingTags ? missingTagCount : 0),
  );
  let canApply = $derived(eligibleCount > 0 && !isLoading && !isApplying);

  $effect(() => {
    summaryReadyCount = hasPreviewed ? readyCount : null;
    summaryPendingSongIds = pendingSongIds;
    summaryCanApply = canApply;
    summaryIsApplying = isApplying;
  });

  type FilterKey = "all" | "ok" | "missing_tag" | "duplicate" | "error";
  let activeFilter = $state<FilterKey>("all");

  $effect(() => {
    if (activeFilter === "missing_tag" && missingTagCount === 0) activeFilter = "all";
    if (activeFilter === "duplicate" && collisionCount === 0) activeFilter = "all";
    if (activeFilter === "error" && errorCount === 0) activeFilter = "all";
  });

  let filterOptions = $derived<{ value: FilterKey; label: string }[]>([
    { value: "all", label: i18n.t("organizer.filterAll", { count: displayedItems.length }) },
    { value: "ok", label: i18n.t("organizer.filterReady", { count: readyCount }) },
    ...(missingTagCount > 0
      ? [
          {
            value: "missing_tag" as const,
            label: i18n.t("organizer.filterNeedsTags", { count: missingTagCount }),
          },
        ]
      : []),
    ...(collisionCount > 0
      ? [
          {
            value: "duplicate" as const,
            label: i18n.t("organizer.filterDuplicates", { count: collisionCount }),
          },
        ]
      : []),
    ...(errorCount > 0
      ? [
          {
            value: "error" as const,
            label: i18n.t("organizer.filterErrors", { count: errorCount }),
          },
        ]
      : []),
  ]);

  let filteredItems = $derived.by(() => {
    if (activeFilter === "all") return displayedItems;
    return displayedItems.filter((i) => getItemStatus(i) === activeFilter);
  });

  let isConfigOpen = $state(false);
  let configStatus = $derived.by<SettingsCardStatus>(() => {
    const templateLabel = activePreset ? i18n.t(activePreset.labelKey) : template;
    if (destinationMode === "custom" && !customDestinationDir.trim()) {
      return {
        kind: "attention",
        text: i18n.t("organizer.configStatusMissingDestination", { template: templateLabel }),
      };
    }
    const destinationLabel =
      destinationMode === "custom"
        ? customDestinationDir.trim()
        : i18n.t("organizer.destinationDefault");
    return {
      kind: "ok",
      text: i18n.t("organizer.configStatus", {
        template: templateLabel,
        destination: destinationLabel,
      }),
    };
  });
  let reviewDuplicateSongId = $state<number | null>(null);
  let duplicateSongIds = $state<Set<number>>(new Set());
  let contextMenu = $state<{ x: number; y: number; item: OrganizePreviewItem } | null>(null);

  async function loadDuplicateSongIds() {
    try {
      const groups = await invoke<import("../types").DuplicateTrackGroup[]>(
        "get_duplicate_track_groups",
      );
      duplicateSongIds = new Set(groups.flatMap((g) => g.candidates.map((c) => c.song.id)));
    } catch {
      duplicateSongIds = new Set();
    }
  }

  async function handleReviewDuplicate(songId: number) {
    try {
      const groups = await invoke<import("../types").DuplicateTrackGroup[]>(
        "get_duplicate_track_groups",
      );
      const hasGroup = groups.some((g) => g.candidates.some((c) => c.song.id === songId));
      if (hasGroup) {
        reviewDuplicateSongId = songId;
      } else {
        toastStore.show(i18n.t("organizer.collisionDiskNotice"), "info", TOAST_DURATION_MS);
      }
    } catch {
      reviewDuplicateSongId = songId;
    }
  }

  async function handleOpenInPicard(songId: number) {
    await openInPicard([songId]);
  }

  function handleRowDblClick(item: OrganizePreviewItem) {
    if (getItemStatus(item) === "missing_tag") {
      tagEditorStore.open(item.song_id);
    }
  }

  function handleRowContextMenu(item: OrganizePreviewItem, e: MouseEvent) {
    e.preventDefault();
    contextMenu = { x: e.clientX, y: e.clientY, item };
  }

  function getTrackTitle(item: OrganizePreviewItem): string {
    if (item.title && item.title.trim().length > 0) return item.title.trim();
    if (item.from_path) {
      const parts = item.from_path.split(/[/\\]/);
      const fileName = parts[parts.length - 1];
      const stem = fileName.replace(/\.[^/.]+$/, "");
      if (stem.trim().length > 0) return stem;
    }
    return i18n.t("organizer.unknownTrack");
  }

  function getTrackSubtitle(item: OrganizePreviewItem): string {
    const artist = item.artist?.trim() || "";
    const album = item.album?.trim() || "";
    if (artist && album) return `${artist} • ${album}`;
    if (artist) return artist;
    if (album) return album;
    return "";
  }

  function formatMissingTagTooltip(item: OrganizePreviewItem): string {
    const fields = item.missing_fields;
    if (fields && fields.length > 0) {
      const fieldNames = fields.map((f) => {
        switch (f) {
          case "title":
            return i18n.t("organizer.chipTitle");
          case "artist":
            return i18n.t("organizer.chipArtist");
          case "album":
            return i18n.t("organizer.chipAlbum");
          case "year":
            return i18n.t("organizer.chipYear");
          case "genre":
            return i18n.t("organizer.chipGenre");
          case "track":
            return i18n.t("tagEditor.fieldTrack");
          case "disc":
            return i18n.t("tagEditor.fieldDisc");
          default:
            return f;
        }
      });
      return `${i18n.t("organizer.statusMissingTag")}: ${fieldNames.join(", ")}`;
    }
    return item.error_message || i18n.t("organizer.statusMissingTag");
  }

  // -1 sentinel: skip the initial effect run so mounting doesn't fire an apply.
  let lastAppliedRequestKey = $state(-1);
  $effect(() => {
    const key = applyRequestKey;
    if (lastAppliedRequestKey === -1) {
      lastAppliedRequestKey = key;
    } else if (key !== lastAppliedRequestKey) {
      lastAppliedRequestKey = key;
      requestApply();
    }
  });

  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  function schedulePreview() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      debounceTimer = null;
      if (!isApplying) fetchPreview();
    }, PREVIEW_DEBOUNCE_MS);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      const target = e.target as HTMLElement;
      if (
        target.tagName === "BUTTON" ||
        target.tagName === "TEXTAREA" ||
        target.tagName === "INPUT"
      )
        return;
      if (!canApply || showConfirmApply) return;
      e.preventDefault();
      requestApply();
    }
  }

  async function selectDestinationDir() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: i18n.t("organizer.destinationDirLabel"),
      });
      if (selected && typeof selected === "string") {
        customDestinationDir = selected;
      }
    } catch (e) {
      console.error("Failed to select destination folder:", e);
    }
  }

  async function fetchPreview() {
    isLoading = true;
    requestError = null;

    try {
      const res = await invoke<OrganizePreviewItem[]>("preview_organize", {
        songIds: activeSongIds,
        template,
        options: {
          destination_dir: destinationDir.trim() !== "" ? destinationDir : null,
          replace_spaces_with_underscores: replaceSpaces,
          ascii_only: asciiOnly,
          clean_empty_dirs: cleanEmptyDirs,
          move_extra_files: moveExtraFiles,
        },
      });
      // Load duplicate groups before publishing the rows, so previewHasOwnRows never
      // briefly counts shelf-covered duplicates and flashes the card.
      await loadDuplicateSongIds();
      items = res;
    } catch (err: any) {
      console.error("Preview failed:", err);
      requestError = { failed: i18n.t("organizer.previewFailed"), reason: formatCommandError(err) };
      items = [];
    } finally {
      isLoading = false;
      hasPreviewed = true;
    }
  }

  $effect(() => {
    // Read reactive variables synchronously so Svelte 5 tracks dependencies
    const _t = template;
    const _d = destinationDir;
    const _r = replaceSpaces;
    const _a = asciiOnly;
    const _c = cleanEmptyDirs;
    const _m = moveExtraFiles;
    const _s = scope;
    const _ids = activeSongIds;
    const _refresh = refreshKey;

    schedulePreview();
    return () => {
      if (debounceTimer) clearTimeout(debounceTimer);
    };
  });

  let showConfirmApply = $state(false);
  let pendingConsequences = $state<OrganizeConsequences | null>(null);

  function requestApply() {
    if (!canApply || isApplying) return;
    const consequences = computeOrganizeConsequences(items, {
      cleanEmptyDirs,
      moveExtraFiles,
      includeMissingTags,
    });
    if (consequences.fileCount === 0) return;
    pendingConsequences = consequences;
    showConfirmApply = true;
  }

  let confirmApplyMessage = $derived.by(() => {
    if (!pendingConsequences) return "";
    let msg = i18n.t("organizer.confirmApplyMessage", {
      files: i18n.plural("organizer.filesCount", pendingConsequences.fileCount),
      folders: i18n.plural("organizer.foldersCount", pendingConsequences.folderCount),
    });
    const bullets: string[] = [];
    if (pendingConsequences.cleanEmptyDirs) {
      bullets.push(i18n.t("organizer.confirmApplyCleanDirs"));
    }
    if (pendingConsequences.moveExtraFiles) {
      bullets.push(i18n.t("organizer.confirmApplyMoveExtra"));
    }
    if (organizeStore.autoOrganize) {
      bullets.push(i18n.t("organizer.confirmApplyAutoOrganize"));
    }
    if (destinationMode === "custom" && customDestinationDir) {
      bullets.push(
        i18n.t("organizer.confirmApplyCustomDest", { path: displayPath(customDestinationDir) }),
      );
    }
    if (bullets.length > 0) {
      msg += "\n\n" + bullets.map((b) => `• ${b}`).join("\n");
    }
    return msg;
  });

  async function executeApply() {
    if (!canApply) return;
    isApplying = true;
    requestError = null;
    failedFiles = [];

    const itemsToApply = items
      .filter(
        (i) =>
          i.status === "ok" ||
          (includeMissingTags &&
            (i.status === "missing_tag" || (i.status as any) === "missingtag")),
      )
      .map((i) => ({
        song_id: i.song_id,
        from_path: i.from_path,
        to_path: i.to_path,
      }));

    try {
      const result = await invoke<{
        moved_count: number;
        skipped_count: number;
        errors: FileFailure[];
      }>("apply_organize", {
        items: itemsToApply,
        cleanEmptyDirs: cleanEmptyDirs,
        moveExtraFiles: moveExtraFiles,
      });

      // Persist confirmed template and options so future operations and Auto-Organize use them
      await organizeStore.updateConfig({
        template,
        preset: templatePreset,
        destination_mode: destinationMode,
        custom_destination_dir: customDestinationDir,
        replace_spaces: replaceSpaces,
        ascii_only: asciiOnly,
        clean_empty_dirs: cleanEmptyDirs,
        move_extra_files: moveExtraFiles,
      });

      failedFiles = result.errors ?? [];
      if (failedFiles.length > 0) {
        toastStore.show(
          i18n.t("organizer.toastErrors", { count: failedFiles.length }),
          "warning",
          undefined,
          undefined,
          failureListStore.action(organizeFailureList(failedFiles)),
        );
      } else {
        successMessage = i18n.plural("organizer.applySuccess", result.moved_count);
        toastStore.show(
          i18n.plural("organizer.applySuccess", result.moved_count),
          "success",
          TOAST_DURATION_MS,
        );
      }
      // Some files may have moved even when others failed. The modal stays open
      // so the user can see the result, on a refreshed preview.
      if (failedFiles.length === 0 || result.moved_count > 0) {
        onSuccess?.();
        await fetchPreview();
      }
    } catch (err: any) {
      console.error("Failed to apply organize:", err);
      requestError = {
        failed: i18n.t("organizer.organizeFailed"),
        reason: formatCommandError(err),
      };
    } finally {
      isApplying = false;
    }
  }

  const events = createEventScope();

  onMount(() => {
    window.addEventListener("keydown", handleKeydown);
    events.listen("library-changed", () => {
      if (isApplying) return;
      schedulePreview();
    });
    return () => {
      window.removeEventListener("keydown", handleKeydown);
      if (debounceTimer) clearTimeout(debounceTimer);
      events.dispose();
    };
  });
</script>

{#snippet scopeToggle()}
  {#if songIds.length > 0}
    <div
      class="flex items-center justify-between bg-brand-sidebar/40 p-3 rounded-xl border border-brand-border/30"
    >
      <span class="font-semibold text-brand-text-primary">{i18n.t("organizer.scopeLabel")}</span>
      <SegmentedToggle
        size="sm"
        options={[
          {
            value: "selection",
            label: i18n.t("organizer.scopeSelection", { count: songIds.length }),
          },
          { value: "library", label: i18n.t("organizer.scopeLibrary", { count: items.length }) },
        ]}
        value={scope}
        onchange={(v) => {
          scope = v;
        }}
        ariaLabel={i18n.t("organizer.scopeLabel")}
      />
    </div>
  {/if}
{/snippet}

{#snippet templateSection()}
  <!-- @container: SettingsDetailModal portals outside OrganizeView's container, so @xl:grid-cols-3 needs a local container. -->
  <div class="@container space-y-4">
    {#if isDraftModified && organizeStore.autoOrganize}
      <div
        class="flex items-center justify-between p-2.5 rounded-xl bg-brand-sidebar border border-brand-border/60 text-brand-text-primary"
      >
        <div class="flex items-center gap-2 min-w-0">
          <AlertTriangle class="w-4 h-4 shrink-0 text-brand-text-secondary" />
          <span class="text-xs font-medium truncate">
            {i18n.t("organizer.draftModifiedBadge")}
          </span>
        </div>
        <LinkButton
          tone="muted"
          onclick={revertDraft}
          class="text-xs hover:text-brand-text-primary shrink-0 ms-2 font-medium"
        >
          {i18n.t("organizer.revertDraftBtn")}
        </LinkButton>
      </div>
    {:else if isDraftModified}
      <div class="flex items-center justify-end">
        <LinkButton
          tone="muted"
          onclick={revertDraft}
          class="text-xs hover:text-brand-text-primary font-medium"
        >
          {i18n.t("organizer.revertDraftBtn")}
        </LinkButton>
      </div>
    {/if}

    <FolderTemplateEditor
      presets={ORGANIZE_PRESETS}
      value={template}
      preset={templatePreset}
      onPresetChange={selectPreset}
      onchange={(v) => (customTemplate = v)}
    />
  </div>
{/snippet}

{#snippet destinationSection()}
  <div class="space-y-4">
    <div>
      <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <div class="flex flex-col gap-0.5 min-w-0">
          <span class="text-sm font-medium text-brand-text-primary">
            {i18n.t("organizer.destinationDirLabel")}
          </span>
          <p class="text-xs text-brand-text-secondary">
            {i18n.t("organizer.destinationDirHint")}
          </p>
        </div>
        <SegmentedToggle
          options={[
            { value: "original", label: i18n.t("organizer.destinationDefault") },
            { value: "custom", label: i18n.t("organizer.destinationCustom") },
          ]}
          value={destinationMode}
          onchange={(v) => {
            destinationMode = v;
          }}
          ariaLabel={i18n.t("organizer.destinationDirLabel")}
        />
      </div>

      {#if destinationMode === "custom"}
        <div class="flex items-center gap-2 mt-2">
          <Input
            id="dest-dir-input"
            type="text"
            size="sm"
            surface="sidebar"
            bind:value={
              () => displayPath(customDestinationDir), (v) => (customDestinationDir = storedPath(v))
            }
            placeholder={i18n.t("organizer.destinationDirLabel")}
            class="flex-1 truncate"
          />
          <Button variant="secondary" size="sm" onclick={selectDestinationDir}>
            {i18n.t("organizer.browse")}
          </Button>
        </div>
      {/if}
    </div>

    <div class="flex flex-col gap-4">
      <SettingsToggleRow
        label={i18n.t("organizer.moveExtraFiles")}
        hint={i18n.t("organizer.moveExtraFilesHint")}
        checked={moveExtraFiles}
        onchange={(v) => {
          moveExtraFiles = v;
        }}
      />

      <SettingsToggleRow
        label={i18n.t("organizer.replaceSpaces")}
        hint={i18n.t("organizer.replaceSpacesHint")}
        checked={replaceSpaces}
        onchange={(v) => {
          replaceSpaces = v;
        }}
      />

      <SettingsToggleRow
        label={i18n.t("organizer.asciiOnly")}
        hint={i18n.t("organizer.asciiOnlyHint")}
        checked={asciiOnly}
        onchange={(v) => {
          asciiOnly = v;
        }}
      />
    </div>
  </div>
{/snippet}

{#snippet previewSection()}
  <div class="space-y-2">
    <div class="flex flex-col gap-1.5">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <SegmentedToggle
          size="sm"
          options={filterOptions}
          value={activeFilter}
          onchange={(v) => {
            activeFilter = v;
          }}
          ariaLabel={i18n.t("organizer.colStatus")}
        />

        <div class="flex items-center gap-3">
          {#if missingTagCount > 0}
            <div class="flex items-center gap-2">
              <Toggle
                checked={includeMissingTags}
                onchange={(v) => {
                  includeMissingTags = v;
                }}
                label={i18n.t("organizer.includeMissingTagsToggle")}
                showOnOffLabel={false}
              />
              <span class="text-xs text-brand-text-secondary select-none">
                {i18n.t("organizer.includeMissingTagsToggle")}
              </span>
            </div>
          {/if}

          <Button
            onclick={fetchPreview}
            variant="secondary"
            size="sm"
            disabled={isLoading}
            title={i18n.t("organizer.refreshPreviewTooltip")}
            class="gap-1.5"
          >
            <RefreshCw
              class="w-3.5 h-3.5 {isLoading ? 'animate-spin text-brand-accent-text' : ''}"
            />
            {i18n.t("organizer.refreshPreviewTooltip")}
          </Button>
        </div>
      </div>
    </div>

    <div
      class="h-64 border border-brand-border/60 rounded-xl overflow-hidden bg-brand-sidebar/40 flex flex-col"
    >
      {#if items.length === 0}
        <div class="h-full flex items-center justify-center text-brand-text-secondary">
          {#if isLoading}
            <RefreshCw class="w-5 h-5 text-brand-accent-text animate-spin" />
          {:else}
            <span>{i18n.t("organizer.noTracksToOrganize")}</span>
          {/if}
        </div>
      {:else if filteredItems.length === 0}
        <div class="h-full flex items-center justify-center text-brand-text-secondary">
          <span>{i18n.t("organizer.noChangingFilesMatch")}</span>
        </div>
      {:else}
        <div class="flex-1 min-h-0 overflow-x-auto overflow-y-hidden">
          <div
            style="min-width: {48 + 224 + fromColWidth + 24 + toColWidth + 24}px;"
            class="h-full flex flex-col"
          >
            <div
              class="label-small h-7 px-3 flex items-center bg-brand-sidebar/95 border-b border-brand-border/60 text-brand-text-secondary select-none shrink-0"
            >
              <div class="w-12 shrink-0">{i18n.t("organizer.colStatus")}</div>
              <div class="w-56 shrink-0 pe-2">{i18n.t("organizer.chipTitle")}</div>

              <div class="flex items-center shrink-0 pe-1" style="width: {fromColWidth}px;">
                <span class="truncate flex-1">{i18n.t("organizer.colSource")}</span>
                <button
                  type="button"
                  aria-label={i18n.t("organizer.resizeOriginalColumn")}
                  onmousedown={(e) => startResize("from", e)}
                  ondblclick={autoFitColumns}
                  class="w-3 h-5 hover:bg-brand-accent/30 cursor-col-resize flex items-center justify-center group shrink-0 bg-transparent border-0 p-0"
                  title={i18n.t("organizer.resizeColumnHint")}
                >
                  <div class="w-0.5 h-3 bg-brand-border group-hover:bg-brand-accent"></div>
                </button>
              </div>

              <div class="w-6 text-center shrink-0 text-brand-text-secondary rtl:rotate-180">→</div>

              <div class="flex items-center shrink-0 ps-1" style="width: {toColWidth}px;">
                <span class="truncate flex-1">{i18n.t("organizer.colDestination")}</span>
                <button
                  type="button"
                  aria-label={i18n.t("organizer.resizeTargetColumn")}
                  onmousedown={(e) => startResize("to", e)}
                  ondblclick={autoFitColumns}
                  class="w-3 h-5 hover:bg-brand-accent/30 cursor-col-resize flex items-center justify-center group shrink-0 bg-transparent border-0 p-0"
                  title={i18n.t("organizer.resizeColumnHint")}
                >
                  <div class="w-0.5 h-3 bg-brand-border group-hover:bg-brand-accent"></div>
                </button>
              </div>
            </div>

            <div class="flex-1 min-h-0">
              <VirtualList items={filteredItems} height="100%" itemHeight={46}>
                {#snippet children(rawRow: any)}
                  {const item = $derived(getItemObj(rawRow))}
                  {const st = $derived(getItemStatus(item))}
                  {const displayTitle = $derived(getTrackTitle(item))}
                  {const displaySubtitle = $derived(getTrackSubtitle(item))}
                  {const displayFrom = $derived(
                    withoutPrefix(displayPath(item.from_path), commonPrefix),
                  )}
                  {const displayTo = $derived(
                    withoutPrefix(displayPath(item.to_path), commonPrefix),
                  )}
                  <div
                    class="h-[46px] px-3 flex items-center border-b border-brand-border/20 text-[11px] hover:bg-brand-accent/10 transition-colors whitespace-nowrap group relative cursor-default"
                    ondblclick={() => handleRowDblClick(item)}
                    oncontextmenu={(e) => handleRowContextMenu(item, e)}
                    role="row"
                    tabindex="0"
                  >
                    <div class="w-12 shrink-0">
                      {#if st === "ok"}
                        <span
                          class="inline-flex items-center justify-center w-6 h-6 rounded bg-brand-accent/15 text-brand-accent-text border border-brand-accent/30"
                          title={i18n.t("organizer.statusOk")}
                        >
                          <Check class="w-3.5 h-3.5" />
                          <span class="sr-only">{i18n.t("organizer.statusOk")}</span>
                        </span>
                      {:else if st === "unchanged"}
                        <span class="px-2 py-0.5 rounded chip-neutral">
                          {i18n.t("organizer.statusUnchanged")}
                        </span>
                      {:else if st === "duplicate"}
                        <HelpTip
                          text={item.error_message || i18n.t("organizer.statusCollision")}
                          label={item.error_message
                            ? i18n.t("organizer.statusCollision")
                            : undefined}
                          class="w-6 h-6 rounded bg-brand-sidebar text-brand-text-secondary border border-brand-border/60"
                        >
                          <Duplicate class="w-3.5 h-3.5" />
                        </HelpTip>
                      {:else if st === "missing_tag"}
                        <HelpTip
                          text={formatMissingTagTooltip(item)}
                          label={i18n.t("organizer.statusMissingTag")}
                          class="w-6 h-6 rounded bg-brand-sidebar text-brand-text-secondary border border-brand-border/60"
                        >
                          <AlertTriangle class="w-3.5 h-3.5" />
                        </HelpTip>
                      {:else}
                        <HelpTip
                          text={item.error_message || i18n.t("organizer.statusError")}
                          label={item.error_message ? i18n.t("organizer.statusError") : undefined}
                          class="w-6 h-6 rounded bg-brand-sidebar text-brand-text-secondary border border-brand-border/60"
                        >
                          <ErrorIcon class="w-3.5 h-3.5" />
                        </HelpTip>
                      {/if}
                    </div>

                    <!-- Track identity -->
                    <div class="w-56 shrink-0 pe-3 min-w-0 flex flex-col justify-center">
                      <span
                        class="truncate font-medium text-brand-text-primary text-xs"
                        title={displayTitle}
                      >
                        {displayTitle}
                      </span>
                      {#if displaySubtitle}
                        <span
                          class="truncate text-[10px] text-brand-text-secondary"
                          title={displaySubtitle}
                        >
                          {displaySubtitle}
                        </span>
                      {/if}
                    </div>

                    <div
                      class="px-2 overflow-x-auto scrollbar-none shrink-0 {item.from_path
                        ? 'text-brand-text-secondary'
                        : 'text-brand-text-primary font-medium'}"
                      style="width: {fromColWidth}px;"
                      title={displayPath(item.from_path)}
                    >
                      {@html highlightPathHtml(displayFrom || i18n.t("organizer.noPathRecorded"))}
                    </div>

                    <div class="w-6 text-center text-brand-text-secondary shrink-0">→</div>

                    <div
                      class="px-2 overflow-x-auto scrollbar-none shrink-0 text-brand-text-primary font-medium"
                      style="width: {toColWidth}px;"
                      title={item.error_message
                        ? `${item.to_path ? displayPath(item.to_path) + " — " : ""}${item.error_message}`
                        : displayPath(item.to_path)}
                    >
                      {#if st === "error"}
                        <span class="text-brand-text-secondary font-medium">
                          {item.error_message
                            ? item.error_message
                            : displayTo || i18n.t("organizer.unknownError")}
                        </span>
                      {:else if st === "duplicate"}
                        <span class="text-brand-text-secondary font-medium">
                          {item.error_message
                            ? shortenDuplicateMessage(item.error_message)
                            : displayTo}
                        </span>
                      {:else}
                        {@html highlightPathHtml(displayTo)}
                      {/if}
                    </div>
                  </div>
                {/snippet}
              </VirtualList>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet actionMessages()}
  {#if requestError || failedFiles.length > 0}
    <div class="text-brand-text-secondary flex items-start gap-2 font-medium text-xs">
      <AlertTriangle class="w-4 h-4 shrink-0" />
      {#if requestError}
        <ErrorWithDetails failed={requestError.failed} error={requestError.reason} />
      {:else}
        <span>
          {i18n.t("organizer.toastErrors", { count: failedFiles.length })}
          <LinkButton onclick={showFailedFiles}>{i18n.t("common.showFailedFiles")}</LinkButton>
        </span>
      {/if}
    </div>
  {/if}
{/snippet}

<!-- Apply action lives in the host page toolbar; this renders Preview, Template Pattern, Destination & Options -->
<div class="space-y-4 text-xs">
  {#if songIds.length > 0}
    <div class="max-w-3xl">
      {@render scopeToggle()}
    </div>
  {/if}

  {#if requestError || failedFiles.length > 0}
    <div class="max-w-3xl space-y-1.5">
      {@render actionMessages()}
    </div>
  {/if}

  <!-- Unlike the sections below, this one isn't capped to max-w-3xl —
           the file list benefits from the extra width on wide windows.
           Hidden while it would be empty or list only duplicates (see previewHasOwnRows);
           the preview refetches by itself when the template, options or library change. -->
  {#if previewHasOwnRows}
    <div
      class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-4 text-brand-text-primary"
    >
      {@render previewSection()}
    </div>
  {/if}

  <!-- Template & Destination Overview Card -->
  <div class="max-w-3xl">
    <SettingsOverviewCard
      title={i18n.t("organizer.configCardTitle")}
      blurb={i18n.t("organizer.configCardBlurb")}
      status={configStatus}
      onclick={() => {
        isConfigOpen = true;
      }}
    >
      {#snippet icon()}
        <Folder class="w-5 h-5 text-brand-accent-text" aria-hidden="true" />
      {/snippet}
    </SettingsOverviewCard>
  </div>
</div>

{#if isConfigOpen}
  <SettingsDetailModal
    title={i18n.t("organizer.configCardTitle")}
    status={configStatus}
    size="xl"
    onClose={() => {
      isConfigOpen = false;
    }}
  >
    {#snippet icon()}
      <Folder class="w-5 h-5 text-brand-accent-text" aria-hidden="true" />
    {/snippet}
    <SettingsDetailSection title={i18n.t("organizer.sectionTemplatePattern")}>
      {@render templateSection()}
    </SettingsDetailSection>
    <div class="border-t border-brand-border/40 pt-5">
      {@render destinationSection()}
    </div>
  </SettingsDetailModal>
{/if}

{#if showConfirmApply}
  <ConfirmDialog
    title={i18n.t("organizer.confirmApplyTitle")}
    message={confirmApplyMessage}
    confirmLabel={i18n.t("organizer.confirmApplyBtn")}
    cancelLabel={i18n.t("organizer.cancel")}
    danger={false}
    onConfirm={() => {
      showConfirmApply = false;
      executeApply();
    }}
    onCancel={() => {
      showConfirmApply = false;
    }}
  />
{/if}

{#if contextMenu}
  <ContextMenu
    x={contextMenu.x}
    y={contextMenu.y}
    onClose={() => {
      contextMenu = null;
    }}
  >
    {#if getItemStatus(contextMenu.item) === "duplicate" && duplicateSongIds.has(contextMenu.item.song_id)}
      <ContextMenuItem
        icon={Duplicate}
        label={i18n.t("curation.compareDuplicatesBtn")}
        onclick={() => {
          const id = contextMenu!.item.song_id;
          contextMenu = null;
          handleReviewDuplicate(id);
        }}
      />
    {/if}
    <ContextMenuItem
      icon={Edit3}
      label={i18n.t("organizer.editTags")}
      onclick={() => {
        const id = contextMenu!.item.song_id;
        contextMenu = null;
        tagEditorStore.open(id);
      }}
    />
    {#if picardStore.available}
      <ContextMenuItem
        icon={OpenInPicard}
        label={i18n.t("picard.openInPicard")}
        onclick={() => {
          const id = contextMenu!.item.song_id;
          contextMenu = null;
          handleOpenInPicard(id);
        }}
      />
    {/if}
    <ViewInFilesItem
      songId={contextMenu.item.song_id}
      onClose={() => {
        contextMenu = null;
      }}
    />
  </ContextMenu>
{/if}

{#if reviewDuplicateSongId !== null}
  <DuplicateReviewModal
    initialSongId={reviewDuplicateSongId}
    onClose={() => {
      reviewDuplicateSongId = null;
    }}
    onResolved={() => {
      fetchPreview();
    }}
    onEditTags={(songId) => {
      tagEditorStore.open(songId);
    }}
  />
{/if}
