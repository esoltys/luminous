<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy } from "svelte";
  import type {
    AlbumItem,
    AudioIssueCategory,
    AudioIssueItem,
    AudioIssueKey,
    AudioIssueSeverity,
    CurationAlbumItem,
    CurationOverview,
    FixAudioIssuesReport,
    Song,
    TrashAudioIssuesResult,
  } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { audioHealthStore } from "../stores/audioHealth.svelte";
  import { ffmpegStore } from "../stores/ffmpeg.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { isAudioIssueFixableNow } from "../utils/audioIssueColumns";
  import { createEventScope } from "../utils/eventScope";
  import AlbumRowCard from "./AlbumRowCard.svelte";
  import AlbumProfileEditor from "./AlbumProfileEditor.svelte";
  import AudioIssueTable from "./AudioIssueTable.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import DuplicateReviewModal from "./DuplicateReviewModal.svelte";
  import Button from "./Button.svelte";
  import {
    CheckCircleIcon as CheckCircle,
    ClipboardTextIcon as ClipboardText,
  } from "phosphor-svelte";

  /**
   * Props for Collection Curation Shelf.
   *
   * Renders actionable curation categories (albums without cover art, albums with
   * incomplete tracklists, tracks missing core tags, duplicate recordings) only
   * when they have items needing attention, plus the Audio Health & Provenance
   * section which shows either active/ignored issues or a healthy checklist.
   */
  interface Props {
    /** Parent refresh trigger key; re-fetches overview when incremented. */
    refreshKey?: number;
    /**
     * Bound ids of the songs the shelf lists, each once. A duplicate group contributes only
     * its extra copies: one song with one copy is one song to deal with, not two.
     */
    attentionSongIds?: number[];
    /** Callback fired when an inline editor or modal resolves or modifies data. */
    onChanged?: () => void;
  }

  let { refreshKey = 0, attentionSongIds = $bindable([]), onChanged }: Props = $props();

  let overview = $state<CurationOverview | null>(null);
  let isLoading = $state(false);

  // Modal and editor states
  let editingAlbum = $state<CurationAlbumItem | null>(null);
  let showDuplicateModal = $state(false);

  // Section list expansion toggles
  let showAllUnillustrated = $state(false);
  let showAllIncomplete = $state(false);

  // Audio Health & Provenance filter and triage state
  let selectedAudioIssueKeys = $state<Set<string>>(new Set());
  let pendingTrashSongs = $state<Song[] | null>(null);
  let pendingFixSongs = $state<Song[] | null>(null);
  let isReverifying = $state(false);
  let isFixing = $state(false);
  let isTrashing = $state(false);

  const INITIAL_VISIBLE_COUNT = 6;

  const events = createEventScope();

  onDestroy(() => {
    events.dispose();
  });

  async function fetchOverview() {
    isLoading = true;
    try {
      const data = await invoke<CurationOverview>("get_curation_overview");
      overview = data ?? null;
    } catch (err) {
      console.error("Failed to load curation overview:", err);
      overview = null;
    } finally {
      isLoading = false;
    }
  }

  // Reactive fetch on parent refreshKey changes
  $effect(() => {
    // Read refreshKey to trigger re-fetch when parent bumps it
    const _key = refreshKey;
    fetchOverview();
  });

  // Listen for backend library updates (file scan, retagging, pruning, integrity, provenance)
  $effect(() => {
    events.listen("library-changed", () => {
      fetchOverview();
    });
    events.listen("song-integrity-changed", () => {
      fetchOverview();
    });
    events.listen("song-provenance-changed", () => {
      fetchOverview();
    });
  });

  let audioIssues = $derived(overview?.audio_issues ?? []);
  let dismissedAudioIssues = $derived(overview?.dismissed_audio_issues ?? []);
  let displayedAudioIssues = $derived(
    audioHealthStore.showIgnored ? dismissedAudioIssues : audioIssues,
  );
  let showAudioIssueTable = $derived(
    audioIssues.length > 0 || (audioHealthStore.showIgnored && dismissedAudioIssues.length > 0),
  );

  function formatLastScan(timestampSec: number): string {
    return new Intl.DateTimeFormat(i18n.currentLocale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(timestampSec * 1000));
  }

  $effect(() => {
    if (overview && audioHealthStore.showIgnored && dismissedAudioIssues.length === 0) {
      audioHealthStore.setShowIgnored(false);
    }
  });

  // Unique song ids across all curation categories for the Organize summary.
  $effect(() => {
    if (!overview) {
      attentionSongIds = [];
      return;
    }
    const ids = new Set<number>([
      ...overview.unillustrated_albums.flatMap((a) => a.song_ids),
      ...overview.incomplete_albums.flatMap((a) => a.song_ids),
      ...overview.missing_core_tags_song_ids,
      ...overview.duplicate_groups.flatMap((g) => g.candidates.slice(1).map((c) => c.song.id)),
      ...audioIssues.map((issue) => issue.song.id),
    ]);
    attentionSongIds = [...ids];
  });

  let displayedUnillustrated = $derived(
    overview?.unillustrated_albums
      ? showAllUnillustrated
        ? overview.unillustrated_albums
        : overview.unillustrated_albums.slice(0, INITIAL_VISIBLE_COUNT)
      : [],
  );

  let displayedIncomplete = $derived(
    overview?.incomplete_albums
      ? showAllIncomplete
        ? overview.incomplete_albums
        : overview.incomplete_albums.slice(0, INITIAL_VISIBLE_COUNT)
      : [],
  );

  let severityCounts = $derived.by(() => {
    const counts = { all: displayedAudioIssues.length, high: 0, medium: 0, low: 0 };
    for (const issue of displayedAudioIssues) {
      counts[issue.severity]++;
    }
    return counts;
  });

  async function runTriageAction(
    errorLog: string,
    errorKey: string,
    errorFallback: string,
    action: () => Promise<void>,
  ) {
    try {
      await action();
      await fetchOverview();
      onChanged?.();
    } catch (err) {
      console.error(errorLog, err);
      toastStore.show(i18n.t(errorKey, {}, errorFallback), "error");
    }
  }

  const AUDIO_REVERIFY_TASK_ID = "audio-health-reverify";
  const AUDIO_REPAIR_TASK_ID = "audio-health-repair";

  async function runAudioTask(opts: {
    id: string;
    label: string;
    total: number;
    progressEvent: string;
    errorFallback: string;
    run: () => Promise<string | { failMessage: string }>;
  }) {
    tasksStore.startTask({
      id: opts.id,
      label: opts.label,
      taskName: i18n.t("curation.shelfAudioHealthTitle", {}, "Audio Health & Provenance"),
      total: opts.total,
    });
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await listen<{ done: number; total: number }>(opts.progressEvent, (event) => {
        tasksStore.updateTask(opts.id, {
          current: event.payload.done,
          total: event.payload.total,
        });
      });
      const outcome = await opts.run();
      if (typeof outcome === "string") {
        tasksStore.completeTask(opts.id, outcome);
      } else {
        tasksStore.failTask(opts.id, outcome.failMessage);
      }
      await fetchOverview();
      onChanged?.();
    } catch (err) {
      console.error(`${opts.errorFallback}:`, err);
      tasksStore.failTask(opts.id, opts.errorFallback);
    } finally {
      unlisten?.();
    }
  }

  async function handleReverifyAudioIssues(songIds: number[]) {
    const uniqueIds = [...new Set(songIds)];
    if (uniqueIds.length === 0 || isReverifying) return;
    isReverifying = true;
    try {
      await runAudioTask({
        id: AUDIO_REVERIFY_TASK_ID,
        label: i18n.t("curation.reverifyingProgress", {}, "Re-verifying audio files"),
        total: uniqueIds.length,
        progressEvent: "audio-reverify-progress",
        errorFallback: i18n.t("curation.reverifyError", {}, "Failed to re-verify selected tracks"),
        run: async () => {
          const count = await invoke<number>("reverify_audio_issues", { songIds: uniqueIds });
          return i18n.plural("curation.reverifiedCount", count, { count });
        },
      });
    } finally {
      isReverifying = false;
    }
  }

  async function updateAudioIssueDismissal(keys: AudioIssueKey[], dismiss: boolean) {
    if (keys.length === 0) return;
    const cmd = dismiss ? "dismiss_audio_issues" : "undismiss_audio_issues";
    const toastKey = dismiss ? "curation.ignoredCount" : "curation.restoredCount";
    const errorKey = dismiss ? "curation.ignoreError" : "curation.restoreError";
    const errorFallback = dismiss ? "Failed to ignore warning" : "Failed to restore warning";
    await runTriageAction(`Failed to ${cmd}:`, errorKey, errorFallback, async () => {
      const count = await invoke<number>(cmd, { items: keys });
      selectedAudioIssueKeys = new Set();
      toastStore.show(i18n.plural(toastKey, count, { count }), "success");
    });
  }

  const issueCaveatFallback = (code: string): string => {
    switch (code) {
      case "checksum_mismatch":
        return "Verifies every audio frame and updates the FLAC STREAMINFO MD5 header without re-encoding.";
      case "minor_truncation":
      case "incomplete_file":
        return "Updates container headers to match playable audio and strips trailing bytes; any cut-off ending cannot be recovered.";
      case "damaged_audio_data":
      case "unreadable_stream":
        return "Lossy repair — decodes with error resilience and skips or silences corrupted frames to make the file playable.";
      case "padded_bit_depth":
        return "Losslessly re-encodes to the detected native bit depth to remove zero-padding and save space; bit-depth metadata will change.";
      case "suspected_upsampled":
        return "Downsamples to the detected effective sample rate to match actual audio detail and save space; cannot restore detail that was never present.";
      default:
        return "";
    }
  };

  let pendingFixItems = $derived.by(() => {
    if (!pendingFixSongs || pendingFixSongs.length === 0) return [] as AudioIssueItem[];
    const ids = new Set(pendingFixSongs.map((s) => s.id));
    const allItems = [
      ...(overview?.audio_issues ?? []),
      ...(overview?.dismissed_audio_issues ?? []),
    ];
    return allItems.filter(
      (entry) => ids.has(entry.song.id) && isAudioIssueFixableNow(entry, ffmpegStore.available),
    );
  });

  let pendingFixMessage = $derived.by(() => {
    const songs = pendingFixSongs ?? [];
    if (songs.length === 0) return "";
    const intro =
      songs.length === 1
        ? i18n.t(
            "curation.confirmFixAudioSingleMessage",
            { title: songs[0].title || songs[0].path },
            `Repair "${songs[0].title || songs[0].path}"?`,
          )
        : i18n.plural("curation.confirmFixMultipleMessage", songs.length, {
            count: songs.length,
          });
    const uniqueCodes = [...new Set(pendingFixItems.map((entry) => entry.issue_code))];
    const caveats = uniqueCodes
      .map((code) => i18n.t(`curation.caveat_${code}`, {}, issueCaveatFallback(code)))
      .filter((text) => text.length > 0);
    const hasFfmpegRepair = pendingFixItems.some((entry) => entry.repair_kind === "ffmpeg");
    const lines = [intro, ...caveats.map((c) => `• ${c}`)];
    if (hasFfmpegRepair) {
      lines.push(
        i18n.t("curation.confirmFixTrashNote", {}, "Original files are moved to the Trash."),
      );
    }
    return lines.join("\n\n");
  });

  function requestFixAudioIssues(songs: Song[]) {
    if (isFixing) return;
    const byId = new Map<number, Song>();
    for (const song of songs) {
      if (!byId.has(song.id)) {
        byId.set(song.id, song);
      }
    }
    const uniqueSongs = [...byId.values()];
    if (uniqueSongs.length === 0) return;
    pendingFixSongs = uniqueSongs;
  }

  async function handleConfirmFix() {
    const songs = pendingFixSongs;
    if (!songs || songs.length === 0 || isFixing) return;
    pendingFixSongs = null;
    isFixing = true;
    try {
      await runAudioTask({
        id: AUDIO_REPAIR_TASK_ID,
        label: i18n.t("curation.repairingProgress", {}, "Repairing audio files"),
        total: songs.length,
        progressEvent: "audio-repair-progress",
        errorFallback: i18n.t("curation.fixError", {}, "Failed to repair selected files"),
        run: async () => {
          const report = await invoke<FixAudioIssuesReport>("fix_audio_issues", {
            songIds: songs.map((s) => s.id),
          });
          selectedAudioIssueKeys = new Set();
          if (report.reclassified_count > 0) {
            toastStore.show(
              i18n.plural("curation.fixRefusedCorrupt", report.reclassified_count, {
                count: report.reclassified_count,
              }),
              "info",
            );
          }
          if (report.errors.length > 0) {
            return {
              failMessage:
                report.fixed_ids.length > 0
                  ? i18n.t(
                      "curation.fixPartialError",
                      { fixed: report.fixed_ids.length, failed: report.errors.length },
                      `Repaired ${report.fixed_ids.length} file(s); ${report.errors.length} could not be repaired`,
                    )
                  : i18n.t("curation.fixError", {}, "Failed to repair selected files"),
            };
          }
          if (report.fixed_ids.length > 0) {
            return i18n.plural("curation.fixedCount", report.fixed_ids.length, {
              count: report.fixed_ids.length,
            });
          }
          return i18n.t("curation.fixNothingToFix", {}, "No fixable files needed repair");
        },
      });
    } finally {
      isFixing = false;
    }
  }

  async function handleConfirmTrash() {
    const songs = pendingTrashSongs;
    if (!songs || songs.length === 0 || isTrashing) return;
    pendingTrashSongs = null;
    isTrashing = true;
    try {
      await runTriageAction(
        "Failed to move audio files to Trash:",
        "curation.trashError",
        "Failed to move files to Trash",
        async () => {
          const result = await invoke<TrashAudioIssuesResult>("trash_audio_issue_files", {
            songIds: songs.map((s) => s.id),
          });
          selectedAudioIssueKeys = new Set();
          if (result.failed.length > 0) {
            toastStore.show(
              i18n.t(
                "curation.trashPartialError",
                { trashed: result.trashed_count, failed: result.failed.length },
                `Moved ${result.trashed_count} file(s) to Trash; ${result.failed.length} could not be moved`,
              ),
              "error",
            );
          } else {
            toastStore.show(
              i18n.plural("curation.trashedCount", result.trashed_count, {
                count: result.trashed_count,
              }),
              "success",
            );
          }
        },
      );
    } finally {
      isTrashing = false;
    }
  }

  function toAlbumItem(album: CurationAlbumItem): AlbumItem {
    return {
      album_key: album.album_key,
      album: album.album,
      artist: album.artist ?? null,
      year: album.year ?? null,
      originalyear: album.originalyear ?? null,
      track_count: album.track_count,
      disc_count: album.disc_count,
      art_embedded: album.art_embedded,
      art_automatic: album.art_automatic ?? null,
      art_manual: album.art_manual ?? null,
      genre: album.genre ?? null,
      sample_song_id: album.sample_song_id ?? null,
      rating: album.rating,
      total_duration_nanosec: 0,
    };
  }

  function openAlbumEditor(album: CurationAlbumItem) {
    editingAlbum = album;
  }
</script>

{#if overview}
  <div class="space-y-4">
    {#if overview.unillustrated_albums.length > 0 || overview.incomplete_albums.length > 0 || overview.missing_core_tags_song_ids.length > 0 || overview.duplicate_groups.length > 0}
      <div class="@container max-w-3xl space-y-4">
        <!-- Category 1: Albums Missing Cover Art -->
        {#if overview.unillustrated_albums.length > 0}
          <div
            class="bg-brand-sidebar border border-brand-border rounded-xl p-4 space-y-3"
            data-testid="curation-unillustrated-section"
          >
            <div class="flex items-center justify-between gap-3">
              <div>
                <div class="flex items-center gap-2">
                  <h3 class="text-sm font-bold text-brand-text-primary">
                    {i18n.t("curation.shelfUnillustratedTitle")}
                  </h3>
                  <span
                    class="text-xs px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text font-semibold"
                  >
                    {overview.unillustrated_albums.length}
                  </span>
                </div>
                <p class="text-xs text-brand-text-secondary mt-0.5">
                  {i18n.t("curation.shelfUnillustratedHint")}
                </p>
              </div>
            </div>

            <div class="grid grid-cols-1 @3xl:grid-cols-2 gap-3">
              {#each displayedUnillustrated as album (album.album_key)}
                <AlbumRowCard album={toAlbumItem(album)} onclick={() => openAlbumEditor(album)}>
                  {#snippet suffix()}
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={(e) => {
                        e.stopPropagation();
                        openAlbumEditor(album);
                      }}
                    >
                      {i18n.t("curation.addArtworkBtn")}
                    </Button>
                  {/snippet}
                </AlbumRowCard>
              {/each}
            </div>

            {#if overview.unillustrated_albums.length > INITIAL_VISIBLE_COUNT}
              <div class="flex justify-center pt-1">
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => {
                    showAllUnillustrated = !showAllUnillustrated;
                  }}
                >
                  {showAllUnillustrated
                    ? i18n.t("curation.showLess")
                    : i18n.t("curation.showAllWithCount", {
                        count: overview.unillustrated_albums.length,
                      })}
                </Button>
              </div>
            {/if}
          </div>
        {/if}

        <!-- Category 2: Albums with Incomplete Tracklists -->
        {#if overview.incomplete_albums.length > 0}
          <div
            class="bg-brand-sidebar border border-brand-border rounded-xl p-4 space-y-3"
            data-testid="curation-incomplete-section"
          >
            <div class="flex items-center justify-between gap-3">
              <div>
                <div class="flex items-center gap-2">
                  <h3 class="text-sm font-bold text-brand-text-primary">
                    {i18n.t("curation.shelfIncompleteTitle")}
                  </h3>
                  <span
                    class="text-xs px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text font-semibold"
                  >
                    {overview.incomplete_albums.length}
                  </span>
                </div>
                <p class="text-xs text-brand-text-secondary mt-0.5">
                  {i18n.t("curation.shelfIncompleteHint")}
                </p>
              </div>
            </div>

            <div class="flex flex-col gap-3">
              {#each displayedIncomplete as album (album.album_key)}
                <AlbumRowCard
                  album={toAlbumItem(album)}
                  onclick={() => navigationStore.viewAlbum(album.album, undefined, album.album_key)}
                >
                  {#snippet suffix()}
                    <div class="flex items-center gap-2 flex-wrap justify-end">
                      {#if album.unnumbered_count > 0}
                        <span
                          class="text-xs px-2 py-0.5 rounded-full border border-brand-border bg-brand-main text-brand-text-secondary font-medium whitespace-nowrap"
                        >
                          {i18n.plural("curation.unnumberedTracksBadge", album.unnumbered_count, {
                            count: album.unnumbered_count,
                          })}
                        </span>
                      {:else if album.duplicate_track_number_count > 0}
                        <span
                          class="text-xs px-2 py-0.5 rounded-full border border-brand-border bg-brand-main text-brand-text-secondary font-medium whitespace-nowrap"
                        >
                          {i18n.plural(
                            "curation.duplicateTrackNumbersBadge",
                            album.duplicate_track_number_count,
                            { count: album.duplicate_track_number_count },
                          )}
                        </span>
                      {/if}

                      {#if picardStore.available}
                        <Button
                          variant="secondary"
                          size="sm"
                          onclick={(e) => {
                            e.stopPropagation();
                            picardStore.openSongs(album.song_ids);
                          }}
                          title={i18n.t("curation.openInPicardBtn")}
                        >
                          {i18n.t("curation.openInPicardBtn")}
                        </Button>
                      {/if}
                    </div>
                  {/snippet}
                </AlbumRowCard>
              {/each}
            </div>

            {#if overview.incomplete_albums.length > INITIAL_VISIBLE_COUNT}
              <div class="flex justify-center pt-1">
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={() => {
                    showAllIncomplete = !showAllIncomplete;
                  }}
                >
                  {showAllIncomplete
                    ? i18n.t("curation.showLess")
                    : i18n.t("curation.showAllWithCount", {
                        count: overview.incomplete_albums.length,
                      })}
                </Button>
              </div>
            {/if}
          </div>
        {/if}

        <!-- Category 3: Tracks Missing Core Metadata -->
        {#if overview.missing_core_tags_song_ids.length > 0}
          <div
            class="flex flex-col @sm:flex-row items-start @sm:items-center justify-between gap-3 p-4 rounded-xl bg-brand-sidebar border border-brand-border"
            data-testid="curation-missing-core-section"
          >
            <div class="min-w-0 flex-1">
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.plural(
                  "curation.shelfMissingCoreTitle",
                  overview.missing_core_tags_song_ids.length,
                  {
                    count: overview.missing_core_tags_song_ids.length,
                  },
                )}
              </h3>
              <p class="text-xs text-brand-text-secondary mt-0.5">
                {i18n.t("curation.shelfMissingCoreHint")}
              </p>
            </div>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => navigationStore.viewAutoPlaylist({ kind: "missing_metadata" })}
            >
              {i18n.t("curation.reviewMissingMetadataBtn")}
            </Button>
          </div>
        {/if}

        <!-- Category 4: Duplicate Recordings -->
        {#if overview.duplicate_groups.length > 0}
          <div
            class="flex flex-col @sm:flex-row items-start @sm:items-center justify-between gap-3 p-4 rounded-xl bg-brand-sidebar border border-brand-border"
            data-testid="curation-duplicates-section"
          >
            <div class="min-w-0 flex-1">
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.plural("curation.shelfDuplicatesTitle", overview.duplicate_groups.length, {
                  count: overview.duplicate_groups.length,
                })}
              </h3>
              <p class="text-xs text-brand-text-secondary mt-0.5">
                {i18n.t("curation.shelfDuplicatesHint")}
              </p>
            </div>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => {
                showDuplicateModal = true;
              }}
            >
              {i18n.t("curation.reviewDuplicatesBtn")}
            </Button>
          </div>
        {/if}
      </div>
    {/if}

    <!-- Category 5: Unified Audio Health & Provenance -->
    {#snippet ignoredToggle()}
      {#if dismissedAudioIssues.length > 0 || audioHealthStore.showIgnored}
        <button
          type="button"
          data-testid="audio-health-ignored-toggle"
          aria-pressed={audioHealthStore.showIgnored}
          onclick={() => {
            audioHealthStore.setShowIgnored(!audioHealthStore.showIgnored);
            selectedAudioIssueKeys = new Set();
          }}
          class="px-2.5 py-1 rounded-full text-xs font-semibold border transition-colors cursor-pointer {audioHealthStore.showIgnored
            ? 'bg-brand-accent text-brand-accent-contrast border-brand-accent shadow-sm'
            : 'bg-brand-main/60 text-brand-text-secondary border-brand-border hover:text-brand-text-primary'}"
        >
          {i18n.t(
            "curation.ignoredChipLabel",
            { count: dismissedAudioIssues.length },
            `Ignored (${dismissedAudioIssues.length})`,
          )}
        </button>
      {/if}
    {/snippet}

    {#if showAudioIssueTable}
      <div
        class="bg-brand-sidebar border border-brand-border rounded-xl p-4 space-y-3"
        data-testid="curation-audio-health-section"
      >
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="text-sm font-bold text-brand-text-primary">
              {i18n.t("curation.shelfAudioHealthTitle", {}, "Audio Health & Provenance")}
            </h3>
            <p class="text-xs text-brand-text-secondary mt-0.5">
              {audioHealthStore.showIgnored
                ? i18n.t(
                    "curation.shelfAudioHealthIgnoredHint",
                    {},
                    "Ignored warnings stay hidden unless the file changes on disk. Right-click any row to restore it.",
                  )
                : i18n.t(
                    "curation.shelfAudioHealthHint",
                    {},
                    "Files flagged for integrity or lossless provenance issues, grouped by problem and ordered by severity.",
                  )}
            </p>
          </div>

          {@render ignoredToggle()}
        </div>

        <div class="flex flex-wrap items-center gap-2" data-testid="audio-health-controls">
          <input
            type="search"
            bind:value={audioHealthStore.filterQuery}
            placeholder={i18n.t(
              "curation.filterWarningsPlaceholder",
              {},
              "Filter by title, artist, album, or path...",
            )}
            aria-label={i18n.t(
              "curation.filterAudioHealthLabel",
              {},
              "Filter audio health and provenance issues",
            )}
            data-testid="audio-health-search"
            class="flex-1 min-w-[200px] px-2.5 py-1.5 text-xs rounded-lg bg-brand-main border border-brand-border text-brand-text-primary placeholder:text-brand-text-secondary focus:outline-none focus:border-brand-accent"
          />

          {#snippet filterPillGroup(
            ariaLabel: string,
            testIdPrefix: string,
            current: string,
            pills: readonly { id: string; label: string }[],
            onSelect: (id: string) => void,
          )}
            <div
              class="flex items-center gap-0.5 p-0.5 rounded-full border border-brand-border bg-brand-main/40 shrink-0 select-none"
              role="group"
              aria-label={ariaLabel}
            >
              {#each pills as pill (pill.id)}
                <button
                  type="button"
                  data-testid="{testIdPrefix}-{pill.id}"
                  aria-pressed={current === pill.id}
                  onclick={() => onSelect(pill.id)}
                  class="px-2.5 py-1 rounded-full text-[11px] font-semibold whitespace-nowrap transition-colors cursor-pointer {current ===
                  pill.id
                    ? 'bg-brand-accent text-brand-accent-contrast shadow-sm'
                    : 'text-brand-text-secondary hover:text-brand-text-primary'}"
                >
                  {pill.label}
                </button>
              {/each}
            </div>
          {/snippet}

          {@render filterPillGroup(
            i18n.t("curation.filterBySeverity", {}, "Filter by severity"),
            "audio-health-severity",
            audioHealthStore.filterSeverity,
            [
              {
                id: "all",
                label: `${i18n.t("curation.filterAll", {}, "All")} (${severityCounts.all})`,
              },
              {
                id: "high",
                label: `${i18n.t("curation.severityHigh", {}, "High")} (${severityCounts.high})`,
              },
              {
                id: "medium",
                label: `${i18n.t("curation.severityMedium", {}, "Medium")} (${severityCounts.medium})`,
              },
              {
                id: "low",
                label: `${i18n.t("curation.severityLow", {}, "Low")} (${severityCounts.low})`,
              },
            ],
            (id) => audioHealthStore.setFilterSeverity(id as "all" | AudioIssueSeverity),
          )}

          {@render filterPillGroup(
            i18n.t("curation.filterByCategory", {}, "Filter by category"),
            "audio-health-category",
            audioHealthStore.filterCategory,
            [
              { id: "all", label: i18n.t("curation.filterAll", {}, "All") },
              { id: "integrity", label: i18n.t("curation.categoryIntegrity", {}, "Integrity") },
              { id: "provenance", label: i18n.t("curation.categoryProvenance", {}, "Provenance") },
            ],
            (id) => audioHealthStore.setFilterCategory(id as "all" | AudioIssueCategory),
          )}
        </div>

        <AudioIssueTable
          items={displayedAudioIssues}
          bind:selectedKeys={selectedAudioIssueKeys}
          showingIgnored={audioHealthStore.showIgnored}
          onReverify={(songIds) => void handleReverifyAudioIssues(songIds)}
          onFixFile={(songs) => requestFixAudioIssues(songs)}
          onIgnore={(keys) => void updateAudioIssueDismissal(keys, true)}
          onRestore={(keys) => void updateAudioIssueDismissal(keys, false)}
          onTrash={(songs) => {
            pendingTrashSongs = songs;
          }}
          onTagsSaved={() => {
            void fetchOverview();
            onChanged?.();
          }}
          filter={{
            query: audioHealthStore.filterQuery,
            severity: audioHealthStore.filterSeverity,
            category: audioHealthStore.filterCategory,
          }}
        >
          {#snippet groupActions(group)}
            {@const fixableSongs = [
              ...new Map(
                group.items
                  .filter((entry) => isAudioIssueFixableNow(entry, ffmpegStore.available))
                  .map((entry) => [entry.song.id, entry.song]),
              ).values(),
            ]}
            {@const ffmpegBlockedSongs =
              fixableSongs.length === 0 && !ffmpegStore.available
                ? [
                    ...new Map(
                      group.items
                        .filter((entry) => entry.fixable && entry.repair_kind === "ffmpeg")
                        .map((entry) => [entry.song.id, entry.song]),
                    ).values(),
                  ]
                : []}
            {#if fixableSongs.length > 0}
              <Button
                variant="primary"
                size="sm"
                disabled={isFixing || isReverifying}
                onclick={() => requestFixAudioIssues(fixableSongs)}
              >
                {i18n.t(
                  "curation.fixAllAction",
                  { count: fixableSongs.length },
                  `Fix All (${fixableSongs.length})`,
                )}
              </Button>
            {:else if ffmpegBlockedSongs.length > 0}
              <Button
                variant="primary"
                size="sm"
                disabled={true}
                title={i18n.t(
                  "curation.fixRequiresFfmpegTooltip",
                  {},
                  "Install or configure FFmpeg in Settings → Integrations to repair this issue",
                )}
              >
                {i18n.t(
                  "curation.fixAllAction",
                  { count: ffmpegBlockedSongs.length },
                  `Fix All (${ffmpegBlockedSongs.length})`,
                )}
              </Button>
            {/if}
            <Button
              variant="secondary"
              size="sm"
              disabled={isReverifying || isFixing}
              onclick={() =>
                void handleReverifyAudioIssues(group.items.map((entry) => entry.song.id))}
            >
              {i18n.t("curation.reverifyAction", {}, "Re-verify")}
            </Button>
          {/snippet}
        </AudioIssueTable>
      </div>
    {:else}
      <div
        class="max-w-3xl bg-brand-sidebar border border-brand-border rounded-xl overflow-hidden"
        data-testid="curation-audio-health-section"
      >
        <div class="p-4 flex flex-wrap items-start justify-between gap-3">
          <div class="flex items-start gap-2.5">
            <ClipboardText
              class="w-5 h-5 text-brand-text-primary shrink-0 mt-0.5"
              aria-hidden="true"
            />
            <div>
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.t("curation.healthReportTitle", {}, "Health report")}
              </h3>
              <p class="text-xs text-brand-text-secondary mt-0.5">
                {#if overview.audio_health_last_scan_at}
                  {i18n.t(
                    "curation.healthReportLastScan",
                    { date: formatLastScan(overview.audio_health_last_scan_at) },
                    `Last scan: ${formatLastScan(overview.audio_health_last_scan_at)}`,
                  )}
                {:else}
                  {i18n.t("curation.healthReportNoScanYet", {}, "Background checks active")}
                {/if}
              </p>
            </div>
          </div>

          {@render ignoredToggle()}
        </div>

        <div
          class="divide-y divide-brand-border border-t border-brand-border"
          data-testid="audio-health-checklist"
        >
          {#each [{ id: "integrity", label: i18n.t("curation.healthCheckIntegrity", {}, "File integrity") }, { id: "provenance", label: i18n.t("curation.healthCheckProvenance", {}, "Lossless provenance") }] as check (check.id)}
            <div class="px-4 py-3 flex items-start gap-3">
              <CheckCircle
                weight="fill"
                class="w-4 h-4 text-brand-accent-text shrink-0 mt-0.5"
                aria-hidden="true"
              />
              <div>
                <div class="text-sm font-semibold text-brand-text-primary">{check.label}</div>
                <div class="text-xs text-brand-text-secondary">
                  {i18n.t("curation.healthCheckNoIssues", {}, "No issues")}
                </div>
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>
{/if}

<!-- Modals & Sub-Editors -->
{#if editingAlbum}
  <AlbumProfileEditor
    albumName={editingAlbum.album}
    artistName={editingAlbum.artist}
    songIds={editingAlbum.song_ids}
    hasEmbeddedArt={editingAlbum.art_embedded}
    initialArtAutomatic={editingAlbum.art_automatic}
    initialArtManual={editingAlbum.art_manual}
    onClose={() => {
      editingAlbum = null;
    }}
    onSaved={() => {
      editingAlbum = null;
      fetchOverview();
      onChanged?.();
    }}
  />
{/if}

{#if showDuplicateModal && overview?.duplicate_groups}
  <DuplicateReviewModal
    groups={overview.duplicate_groups}
    onClose={() => {
      showDuplicateModal = false;
    }}
    onResolved={() => {
      showDuplicateModal = false;
      fetchOverview();
      onChanged?.();
    }}
  />
{/if}

{#if pendingFixSongs && pendingFixSongs.length > 0}
  {@const onlyChecksum =
    pendingFixItems.length > 0 &&
    pendingFixItems.every((entry) => entry.issue_code === "checksum_mismatch")}
  <ConfirmDialog
    title={onlyChecksum
      ? i18n.t("curation.confirmFixTitle", {}, "Repair FLAC Header?")
      : i18n.t("curation.confirmFixAudioTitle", {}, "Repair Audio Files?")}
    message={pendingFixMessage}
    confirmLabel={pendingFixSongs.length === 1
      ? i18n.t("curation.confirmFixBtn", {}, "Fix File")
      : i18n.t(
          "curation.confirmFixMultipleBtn",
          { count: pendingFixSongs.length },
          `Fix ${pendingFixSongs.length} Files`,
        )}
    cancelLabel={i18n.t("organizer.cancel")}
    danger={false}
    onConfirm={() => void handleConfirmFix()}
    onCancel={() => {
      pendingFixSongs = null;
    }}
  />
{/if}

{#if pendingTrashSongs && pendingTrashSongs.length > 0}
  <ConfirmDialog
    title={i18n.t("curation.confirmTrashTitle", {}, "Move Files to Trash?")}
    message={pendingTrashSongs.length === 1
      ? i18n.t(
          "curation.confirmTrashSingleMessage",
          { title: pendingTrashSongs[0].title || pendingTrashSongs[0].path },
          `Move "${pendingTrashSongs[0].title || pendingTrashSongs[0].path}" to the Trash and remove it from your Luminous library?`,
        )
      : i18n.plural("curation.confirmTrashMultipleMessage", pendingTrashSongs.length, {
          count: pendingTrashSongs.length,
        })}
    confirmLabel={i18n.t("curation.confirmTrashBtn", {}, "Move to Trash")}
    cancelLabel={i18n.t("organizer.cancel")}
    danger={true}
    onConfirm={() => void handleConfirmTrash()}
    onCancel={() => {
      pendingTrashSongs = null;
    }}
  />
{/if}
