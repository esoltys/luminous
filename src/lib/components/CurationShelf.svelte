<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { FolderIcon as Folder } from "phosphor-svelte";
  import { onDestroy } from "svelte";
  import type {
    AlbumItem,
    CorruptSongItem,
    CurationAlbumItem,
    IncompleteAlbumItem,
    CurationOverview,
    FileNavigationTarget,
  } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { createEventScope } from "../utils/eventScope";
  import { describeIntegrityIssue } from "../utils/integrityReason";
  import AlbumRowCard from "./AlbumRowCard.svelte";
  import AlbumProfileEditor from "./AlbumProfileEditor.svelte";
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
  let showIntegrityWarnings = $state(false);
  let showAllWarnings = $state(false);

  // Audio integrity warnings filter & sort state
  let warningQuery = $state("");
  let warningTypeFilter = $state("all");
  let warningSort = $state<"recent" | "title" | "artist" | "type">("recent");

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

  // Listen for backend library updates (file scan, retagging, pruning, integrity changes)
  $effect(() => {
    events.listen("library-changed", () => {
      fetchOverview();
    });
    events.listen("song-integrity-changed", () => {
      fetchOverview();
    });
  });

  // Derived total attention count across all curation categories
  let totalCount = $derived(
    (overview?.unillustrated_albums.length ?? 0) +
      (overview?.incomplete_albums.length ?? 0) +
      (overview?.missing_core_tags_song_ids.length ?? 0) +
      (overview?.duplicate_groups.length ?? 0) +
      (overview?.suspected_provenance_songs.length ?? 0) +
      (overview?.corrupt_songs?.length ?? 0) +
      (overview?.integrity_warnings?.length ?? 0),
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
      ...overview.suspected_provenance_songs.map((s) => s.id),
      ...(overview.corrupt_songs ?? []).map((s) => s.id),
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

  let warningTypeOptions = $derived.by(() => {
    const warnings = overview?.integrity_warnings ?? [];
    const seen = new Set<string>();
    for (const w of warnings) {
      seen.add(describeIntegrityIssue(w.error_detail, true).label);
    }
    return [...seen].sort((a, b) => a.localeCompare(b));
  });

  let effectiveWarningTypeFilter = $derived(
    warningTypeFilter === "all" || warningTypeOptions.includes(warningTypeFilter)
      ? warningTypeFilter
      : "all",
  );

  let filteredSortedWarnings = $derived.by(() => {
    const warnings = overview?.integrity_warnings ?? [];
    const q = warningQuery.trim().toLowerCase();
    const withLabels = warnings.map((song) => ({
      song,
      label: describeIntegrityIssue(song.error_detail, true).label,
    }));
    const filtered = withLabels.filter(({ song: w, label }) => {
      if (effectiveWarningTypeFilter !== "all" && label !== effectiveWarningTypeFilter) {
        return false;
      }
      if (!q) return true;
      return (
        (w.title ?? "").toLowerCase().includes(q) ||
        (w.artist ?? "").toLowerCase().includes(q) ||
        (w.album ?? "").toLowerCase().includes(q) ||
        w.path.toLowerCase().includes(q) ||
        label.toLowerCase().includes(q)
      );
    });

    if (warningSort === "recent") return filtered.map((entry) => entry.song);

    return [...filtered]
      .sort((a, b) => {
        if (warningSort === "title") {
          return (a.song.title ?? "").localeCompare(b.song.title ?? "");
        }
        if (warningSort === "artist") {
          return (
            (a.song.artist ?? "").localeCompare(b.song.artist ?? "") ||
            (a.song.title ?? "").localeCompare(b.song.title ?? "")
          );
        }
        return (
          a.label.localeCompare(b.label) || (a.song.title ?? "").localeCompare(b.song.title ?? "")
        );
      })
      .map((entry) => entry.song);
  });

  let displayedWarnings = $derived(
    showAllWarnings
      ? filteredSortedWarnings
      : filteredSortedWarnings.slice(0, INITIAL_VISIBLE_COUNT),
  );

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
                : i18n.t("curation.showAllWithCount", { count: overview.incomplete_albums.length })}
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

    <!-- Category 5: Audio Provenance Notices -->
    {#if overview.suspected_provenance_songs.length > 0}
      <div
        class="bg-brand-sidebar/40 border border-brand-border/60 rounded-xl p-4 space-y-3"
        data-testid="curation-provenance-section"
      >
        <div class="flex items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2">
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.t("curation.shelfProvenanceTitle")}
              </h3>
              <span
                class="text-xs px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text font-semibold"
              >
                {overview.suspected_provenance_songs.length}
              </span>
            </div>
            <p class="text-xs text-brand-text-secondary mt-0.5">
              {i18n.t("curation.shelfProvenanceHint")}
            </p>
          </div>
        </div>

        <div class="divide-y divide-brand-border/40">
          {#each overview.suspected_provenance_songs as song (song.id)}
            <div class="flex items-center justify-between gap-3 py-2.5 first:pt-0 last:pb-0">
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="text-sm font-medium text-brand-text-primary truncate">
                    {song.title || i18n.t("collection.unknownTitle")}
                  </span>
                  <span
                    class="text-xs px-2 py-0.5 rounded-full border border-brand-border bg-brand-main text-brand-text-secondary font-medium whitespace-nowrap"
                  >
                    {i18n.t("curation.shelfProvenanceBadge")}
                  </span>
                </div>
                <p class="text-xs text-brand-text-secondary truncate mt-0.5">
                  {song.artist || i18n.t("collection.unknownArtist")}
                </p>
              </div>
              <Button variant="secondary" size="sm" onclick={() => locateInFiles(song.id)}>
                <Folder class="w-3.5 h-3.5" />
                <span>{i18n.t("curation.viewInFiles")}</span>
              </Button>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    {#snippet integritySongRows(songs: CorruptSongItem[], isWarning: boolean)}
      <div class="divide-y divide-brand-border/40">
        {#each songs as song (song.id)}
          {@const issue = describeIntegrityIssue(song.error_detail, isWarning)}
          <div class="flex items-center justify-between gap-3 py-2.5 first:pt-0 last:pb-0">
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="text-sm font-medium text-brand-text-primary truncate">
                  {song.title || i18n.t("collection.unknownTitle")}
                </span>
                <span
                  class="text-xs px-2 py-0.5 rounded-full border border-brand-border bg-brand-text-primary/10 text-brand-text-primary font-medium whitespace-nowrap"
                >
                  {issue.label}
                </span>
              </div>
              <p class="text-xs text-brand-text-secondary truncate mt-0.5">
                {song.artist || i18n.t("collection.unknownArtist")}
              </p>
              {#if issue.description}
                <p class="text-xs text-brand-text-secondary mt-0.5">
                  {issue.description}
                </p>
              {/if}
            </div>
            <Button variant="secondary" size="sm" onclick={() => locateInFiles(song.id)}>
              <Folder class="w-3.5 h-3.5" />
              <span>{i18n.t("curation.viewInFiles")}</span>
            </Button>
          </div>
        {/each}
      </div>
    {/snippet}

    <!-- Category 6: Corrupted / Unreadable Audio (#1938) -->
    {#if overview.corrupt_songs && overview.corrupt_songs.length > 0}
      <div
        class="bg-brand-sidebar/40 border border-brand-border/60 rounded-xl p-4 space-y-3"
        data-testid="curation-corrupt-section"
      >
        <div class="flex items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2">
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.t("curation.shelfCorruptTitle")}
              </h3>
              <span
                class="text-xs px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text font-semibold"
              >
                {overview.corrupt_songs.length}
              </span>
            </div>
            <p class="text-xs text-brand-text-secondary mt-0.5">
              {i18n.t("curation.shelfCorruptHint")}
            </p>
          </div>
        </div>

        {@render integritySongRows(overview.corrupt_songs, false)}
      </div>
    {/if}

    <!-- Category 7: Playable Audio Integrity Warnings (#2197) -->
    {#if overview.integrity_warnings && overview.integrity_warnings.length > 0}
      <div
        class="bg-brand-sidebar/40 border border-brand-border/60 rounded-xl p-4 space-y-3"
        data-testid="curation-integrity-warnings-section"
      >
        <div class="flex items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2">
              <h3 class="text-sm font-bold text-brand-text-primary">
                {i18n.t("curation.shelfIntegrityWarningsTitle")}
              </h3>
              <span
                class="text-xs px-2 py-0.5 rounded-full bg-brand-text-primary/10 text-brand-text-primary font-semibold"
              >
                {overview.integrity_warnings.length}
              </span>
            </div>
            <p class="text-xs text-brand-text-secondary mt-0.5">
              {i18n.t("curation.shelfIntegrityWarningsHint")}
            </p>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => (showIntegrityWarnings = !showIntegrityWarnings)}
          >
            {showIntegrityWarnings
              ? i18n.t("curation.hideWarnings")
              : i18n.t("curation.showWarnings")}
          </Button>
        </div>

        {#if showIntegrityWarnings}
          <div class="flex flex-wrap items-center gap-2" data-testid="integrity-warnings-controls">
            <input
              type="search"
              bind:value={warningQuery}
              placeholder={i18n.t(
                "curation.filterWarningsPlaceholder",
                {},
                "Filter by title, artist, album, or path...",
              )}
              aria-label={i18n.t(
                "curation.filterWarningsLabel",
                {},
                "Filter audio integrity warnings",
              )}
              data-testid="integrity-warnings-search"
              class="flex-1 min-w-[180px] px-2.5 py-1.5 text-xs rounded-lg bg-brand-main border border-brand-border text-brand-text-primary placeholder:text-brand-text-secondary focus:outline-none focus:border-brand-accent"
            />
            {#if warningTypeOptions.length > 1}
              <select
                bind:value={warningTypeFilter}
                aria-label={i18n.t("curation.filterWarningTypeLabel", {}, "Filter by warning type")}
                data-testid="integrity-warnings-type-filter"
                class="px-2.5 py-1.5 text-xs rounded-lg bg-brand-main border border-brand-border text-brand-text-primary focus:outline-none focus:border-brand-accent"
              >
                <option value="all">
                  {i18n.t("curation.allWarningTypes", {}, "All types")}
                </option>
                {#each warningTypeOptions as option (option)}
                  <option value={option}>{option}</option>
                {/each}
              </select>
            {/if}
            <select
              bind:value={warningSort}
              aria-label={i18n.t("curation.sortWarningsLabel", {}, "Sort warnings")}
              data-testid="integrity-warnings-sort"
              class="px-2.5 py-1.5 text-xs rounded-lg bg-brand-main border border-brand-border text-brand-text-primary focus:outline-none focus:border-brand-accent"
            >
              <option value="recent">
                {i18n.t("curation.sortRecent", {}, "Sort: Recently added")}
              </option>
              <option value="title">
                {i18n.t("curation.sortTitle", {}, "Sort: Title")}
              </option>
              <option value="artist">
                {i18n.t("curation.sortArtist", {}, "Sort: Artist")}
              </option>
              <option value="type">
                {i18n.t("curation.sortType", {}, "Sort: Issue type")}
              </option>
            </select>
          </div>

          {#if displayedWarnings.length > 0}
            {@render integritySongRows(displayedWarnings, true)}
          {:else}
            <p
              class="text-xs text-brand-text-secondary py-2"
              data-testid="integrity-warnings-empty"
            >
              {i18n.t("curation.noMatchingWarnings", {}, "No warnings match the current filter.")}
            </p>
          {/if}

          {#if filteredSortedWarnings.length > INITIAL_VISIBLE_COUNT}
            <button
              type="button"
              class="text-xs font-medium text-brand-accent-text hover:underline cursor-pointer"
              onclick={() => (showAllWarnings = !showAllWarnings)}
            >
              {showAllWarnings
                ? i18n.t("curation.showLess")
                : i18n.t("curation.showAllWithCount", {
                    count: filteredSortedWarnings.length,
                  })}
            </button>
          {/if}
        {/if}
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
