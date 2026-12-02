<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onDestroy } from "svelte";
  import type {
    AlbumItem,
    AudioIssueCategory,
    AudioIssueSeverity,
    CurationAlbumItem,
    CurationOverview,
    FileNavigationTarget,
  } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { createEventScope } from "../utils/eventScope";
  import AlbumRowCard from "./AlbumRowCard.svelte";
  import AlbumProfileEditor from "./AlbumProfileEditor.svelte";
  import AudioIssueTable from "./AudioIssueTable.svelte";
  import DuplicateReviewModal from "./DuplicateReviewModal.svelte";
  import Button from "./Button.svelte";

  /**
   * Props for Collection Curation Shelf.
   *
   * Designed as a zero-noise component that renders only actionable curation
   * categories (albums without cover art, albums with incomplete tracklists,
   * tracks missing core tags, duplicate recordings, and suspected provenance warnings).
   *
   * When no category needs attention, nothing is rendered.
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

  // Audio Health & Provenance filter state
  let audioIssueQuery = $state("");
  let audioIssueSeverity = $state<"all" | AudioIssueSeverity>("all");
  let audioIssueCategory = $state<"all" | AudioIssueCategory>("all");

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

  // Derived total attention count across all curation categories
  let totalCount = $derived(
    (overview?.unillustrated_albums.length ?? 0) +
      (overview?.incomplete_albums.length ?? 0) +
      (overview?.missing_core_tags_song_ids.length ?? 0) +
      (overview?.duplicate_groups.length ?? 0) +
      audioIssues.length,
  );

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
    const counts = { all: audioIssues.length, high: 0, medium: 0, low: 0 };
    for (const issue of audioIssues) {
      counts[issue.severity]++;
    }
    return counts;
  });

  let categoryCounts = $derived.by(() => {
    const counts = { all: audioIssues.length, integrity: 0, provenance: 0 };
    for (const issue of audioIssues) {
      counts[issue.category]++;
    }
    return counts;
  });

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

  async function locateInFiles(songId: number) {
    try {
      const target = await invoke<FileNavigationTarget | null>("locate_song_in_files", { songId });
      if (target) {
        navigationStore.openInFiles(target);
      }
    } catch (err) {
      console.error("Failed to locate song in files:", err);
    }
  }
</script>

{#if totalCount > 0 && overview}
  <div class="space-y-4">
    {#if overview.unillustrated_albums.length > 0 || overview.incomplete_albums.length > 0 || overview.missing_core_tags_song_ids.length > 0 || overview.duplicate_groups.length > 0}
      <div class="@container max-w-3xl mx-auto space-y-4">
        <!-- Category 1: Albums Missing Cover Art -->
        {#if overview.unillustrated_albums.length > 0}
          <div
            class="bg-brand-sidebar/40 border border-brand-border/60 rounded-xl p-4 space-y-3"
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
            class="bg-brand-sidebar/40 border border-brand-border/60 rounded-xl p-4 space-y-3"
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
            class="flex flex-col @sm:flex-row items-start @sm:items-center justify-between gap-3 p-4 rounded-xl bg-brand-sidebar/40 border border-brand-border/60"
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
            class="flex flex-col @sm:flex-row items-start @sm:items-center justify-between gap-3 p-4 rounded-xl bg-brand-sidebar/40 border border-brand-border/60"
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

    <!-- Category 5: Unified Audio Health & Provenance (full-width) -->
    {#if audioIssues.length > 0}
      <div
        class="bg-brand-sidebar/40 border border-brand-border/60 rounded-xl p-4 space-y-3"
        data-testid="curation-audio-health-section"
      >
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2">
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.t("curation.shelfAudioHealthTitle", {}, "Audio Health & Provenance")}
              </h3>
              <span
                class="text-xs px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text font-semibold"
              >
                {audioIssues.length}
              </span>
            </div>
            <p class="text-xs text-brand-text-secondary mt-0.5">
              {i18n.t(
                "curation.shelfAudioHealthHint",
                {},
                "Files flagged for integrity or lossless provenance issues, grouped by problem and ordered by severity.",
              )}
            </p>
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2" data-testid="audio-health-controls">
          <input
            type="search"
            bind:value={audioIssueQuery}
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

          <div
            class="flex items-center gap-1"
            role="group"
            aria-label={i18n.t("curation.filterBySeverity", {}, "Filter by severity")}
          >
            {#each [{ id: "all", label: i18n.t("curation.filterAll", {}, "All"), count: severityCounts.all }, { id: "high", label: i18n.t("curation.severityHigh", {}, "High"), count: severityCounts.high }, { id: "medium", label: i18n.t("curation.severityMedium", {}, "Medium"), count: severityCounts.medium }, { id: "low", label: i18n.t("curation.severityLow", {}, "Low"), count: severityCounts.low }] as pill (pill.id)}
              <button
                type="button"
                data-testid="audio-health-severity-{pill.id}"
                aria-pressed={audioIssueSeverity === pill.id}
                onclick={() => (audioIssueSeverity = pill.id as "all" | AudioIssueSeverity)}
                class="px-2.5 py-1 text-xs rounded-full border transition-colors cursor-pointer {audioIssueSeverity ===
                pill.id
                  ? 'bg-brand-accent/20 border-brand-accent text-brand-accent-text font-semibold'
                  : 'bg-brand-main border-brand-border text-brand-text-secondary hover:text-brand-text-primary'}"
              >
                {pill.label} ({pill.count})
              </button>
            {/each}
          </div>

          <div
            class="flex items-center gap-1"
            role="group"
            aria-label={i18n.t("curation.filterByCategory", {}, "Filter by category")}
          >
            {#each [{ id: "all", label: i18n.t("curation.filterAll", {}, "All"), count: categoryCounts.all }, { id: "integrity", label: i18n.t("curation.categoryIntegrity", {}, "Integrity"), count: categoryCounts.integrity }, { id: "provenance", label: i18n.t("curation.categoryProvenance", {}, "Provenance"), count: categoryCounts.provenance }] as pill (pill.id)}
              <button
                type="button"
                data-testid="audio-health-category-{pill.id}"
                aria-pressed={audioIssueCategory === pill.id}
                onclick={() => (audioIssueCategory = pill.id as "all" | AudioIssueCategory)}
                class="px-2.5 py-1 text-xs rounded-full border transition-colors cursor-pointer {audioIssueCategory ===
                pill.id
                  ? 'bg-brand-accent/20 border-brand-accent text-brand-accent-text font-semibold'
                  : 'bg-brand-main border-brand-border text-brand-text-secondary hover:text-brand-text-primary'}"
              >
                {pill.label}
              </button>
            {/each}
          </div>
        </div>

        <AudioIssueTable
          items={audioIssues}
          filter={{
            query: audioIssueQuery,
            severity: audioIssueSeverity,
            category: audioIssueCategory,
          }}
          onLocateInFiles={locateInFiles}
        />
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
