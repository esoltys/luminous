<!--
  @component
  Settings → Sources → Scanning: library stats, rescan buttons, live scan progress and the six
  scan-related toggles, in one card under a section header. Owns the state behind them (the
  folder-suggestions flag, the artwork sweep) and the confirm dialogs for auto-organize and
  save-artwork, so the page that hosts it holds none of it.
-->
<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { organizeStore } from "../stores/organizer.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { formatFileSize, formatNumber } from "../utils/formatters";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, type Snippet } from "svelte";
  import Toggle from "./Toggle.svelte";
  import HelpTip from "./HelpTip.svelte";
  import Button from "./Button.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import {
    ArrowsClockwiseIcon as RefreshCw,
    ArrowCounterClockwiseIcon as RotateCcw,
    ClockIcon as Clock,
  } from "phosphor-svelte";

  let showSidecarConfirmModal = $state(false);
  let isSweepingArtwork = $state(false);
  let showAutoOrganizeConfirmModal = $state(false);

  function handleToggleAutoOrganize(v: boolean) {
    if (v) {
      showAutoOrganizeConfirmModal = true;
    } else {
      organizeStore.setAutoOrganize(false);
    }
  }

  function handleToggleSaveArtwork(v: boolean) {
    if (v) {
      showSidecarConfirmModal = true;
    } else {
      prefs.setSaveArtworkToFolders(false);
    }
  }

  async function handleConfirmSaveArtwork() {
    showSidecarConfirmModal = false;
    await prefs.setSaveArtworkToFolders(true);
    isSweepingArtwork = true;
    const taskId = "artwork-sweep";
    tasksStore.startTask({
      id: taskId,
      label: i18n.t("tasks.exportingArtwork", {}, "Exporting artwork…"),
    });
    try {
      const res = await invoke<{
        album_covers_exported: number;
        artist_portraits_exported: number;
        band_logos_exported: number;
        banners_exported: number;
      }>("sweep_artwork_to_folders");
      const total =
        (res?.album_covers_exported ?? 0) +
        (res?.artist_portraits_exported ?? 0) +
        (res?.band_logos_exported ?? 0) +
        (res?.banners_exported ?? 0);
      if (total > 0) {
        tasksStore.completeTask(taskId, i18n.plural("settings.artworkSweepSuccess", total));
      } else {
        tasksStore.completeTask(taskId, i18n.t("settings.artworkSweepNone"));
      }
    } catch (e: any) {
      console.error("Failed to sweep artwork:", e);
      const errMsg = String(e?.message || e);
      tasksStore.failTask(taskId, errMsg);
    } finally {
      isSweepingArtwork = false;
    }
  }

  const formatDiskSize = (bytes: number) =>
    bytes >= 1073741824
      ? `${formatNumber(bytes / 1073741824, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} GB`
      : formatFileSize(bytes);
  const diskSizeLabel = $derived.by(() => {
    const { total_filesize_bytes, album_art_bytes, artist_art_bytes, thumbnail_bytes } =
      collectionStore.stats;
    const total =
      total_filesize_bytes +
      (album_art_bytes ?? 0) +
      (artist_art_bytes ?? 0) +
      (thumbnail_bytes ?? 0);
    return `${formatNumber(total / 1073741824, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} GB`;
  });
  const diskSizeBreakdown = $derived(
    [
      i18n.t("settings.statsSizeMusic", {
        size: formatDiskSize(collectionStore.stats.total_filesize_bytes),
      }),
      i18n.t("settings.statsSizeAlbumArt", {
        size: formatDiskSize(collectionStore.stats.album_art_bytes),
      }),
      i18n.t("settings.statsSizeArtistArt", {
        size: formatDiskSize(collectionStore.stats.artist_art_bytes),
      }),
      i18n.t("settings.statsSizeThumbnails", {
        size: formatDiskSize(collectionStore.stats.thumbnail_bytes),
      }),
    ].join("\n"),
  );

  // The backend owns this flag; the row mirrors it and refetches on the event
  // rather than assuming the write landed (the Home card's "Hide suggestions"
  // link changes it too).
  // `null` until the first read lands, so the toggle never flashes a wrong state.
  let suggestFolders = $state<boolean | null>(null);

  async function refreshSuggestFolders() {
    try {
      suggestFolders = !(await invoke<boolean>("get_library_folder_suggestions_hidden"));
    } catch (err) {
      console.error("Failed to load the folder suggestions setting:", err);
    }
  }

  function handleToggleSuggestFolders(v: boolean) {
    invoke("set_library_folder_suggestions_hidden", { hidden: !v }).catch((err) =>
      console.error("Failed to change the folder suggestions setting:", err),
    );
  }

  function handleResetIgnoredFolders() {
    invoke("reset_library_folder_suggestion_dismissals")
      .then(() => toastStore.show(i18n.t("settings.suggestFoldersResetDone"), "success"))
      .catch((err) => console.error("Failed to reset ignored folders:", err));
  }

  onMount(() => {
    refreshSuggestFolders();
    const unlistenSuggestions = listen("library-folder-suggestions-changed", refreshSuggestFolders);
    return () => {
      unlistenSuggestions.then((fn) => fn());
    };
  });

  function getPhaseDisplayName(phase: string | undefined): string {
    if (!phase) return i18n.t("sidebar.scanning");
    switch (phase) {
      case "discovering":
        return i18n.t("settings.phaseDiscovering");
      case "reading_tags":
        return i18n.t("settings.phaseReadingTags");
      case "checking_missing":
        return i18n.t("settings.phaseCheckingMissing");
      case "resolving_artwork":
        return i18n.t("settings.phaseResolvingArtwork");
      case "updating":
        return i18n.t("settings.phaseUpdating");
      case "done":
        return i18n.t("settings.phaseDone");
      default:
        return phase;
    }
  }
</script>

{#snippet toggleRow(label: string, hint: string, control: Snippet)}
  <div class="flex items-center justify-between gap-4 py-3 first:pt-0 last:pb-0">
    <div class="flex flex-col gap-0.5 min-w-0">
      <span class="text-sm font-medium text-brand-text-primary">{label}</span>
      <p class="text-xs text-brand-text-secondary text-pretty">{hint}</p>
    </div>
    {@render control()}
  </div>
{/snippet}

<section class="space-y-3">
  <div class="space-y-1">
    <h3 class="font-bold text-sm text-brand-text-primary">
      {i18n.t("settingsCards.scanningTitle")}
    </h3>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settingsCards.scanningHint")}
    </p>
  </div>

  <div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-5">
    <div class="grid grid-cols-2 @3xl:grid-cols-4 gap-4 text-xs">
      <div class="bg-brand-main/40 border border-brand-border rounded-lg p-3">
        <span class="label-heading text-brand-text-secondary">{i18n.t("settings.statsSongs")}</span>
        <p class="text-base font-bold text-brand-text-primary mt-0.5">
          {formatNumber(collectionStore.stats.total_songs)}
        </p>
      </div>
      <div class="bg-brand-main/40 border border-brand-border rounded-lg p-3">
        <span class="label-heading text-brand-text-secondary">
          {i18n.t("settings.statsAlbums")}
        </span>
        <p class="text-base font-bold text-brand-text-primary mt-0.5">
          {formatNumber(collectionStore.stats.total_albums)}
        </p>
      </div>
      <div class="bg-brand-main/40 border border-brand-border rounded-lg p-3">
        <span class="label-heading text-brand-text-secondary">
          {i18n.t("settings.statsArtists")}
        </span>
        <p class="text-base font-bold text-brand-text-primary mt-0.5">
          {formatNumber(collectionStore.stats.total_artists)}
        </p>
      </div>
      <HelpTip
        text={diskSizeBreakdown}
        label={`${i18n.t("settings.statsSize")}: ${diskSizeLabel}`}
        class="w-full bg-brand-main/40 border border-brand-border rounded-lg"
      >
        <div class="w-full p-3 text-start">
          <span class="label-heading text-brand-text-secondary">
            {i18n.t("settings.statsSize")}
          </span>
          <p class="text-base font-bold text-brand-text-primary mt-0.5">{diskSizeLabel}</p>
        </div>
      </HelpTip>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="text-xs text-brand-text-secondary font-medium min-w-0">
        {#if collectionStore.lastScanTime}
          <span class="flex items-center gap-1.5">
            <Clock class="w-3.5 h-3.5 text-brand-accent-text shrink-0" />
            {i18n.t("settings.lastScanned", { time: collectionStore.lastScanTime })}
          </span>
        {/if}
      </div>
      <div class="flex flex-wrap items-center gap-3">
        <Button
          onclick={() => collectionStore.startScan(true)}
          disabled={collectionStore.isScanning}
          variant="secondary"
          size="sm"
          title={i18n.t("settings.forceFullScanHint")}
        >
          <RotateCcw class="w-4 h-4 text-brand-accent-text" />
          {i18n.t("settings.forceFullScanBtn")}
        </Button>
        <Button
          onclick={() => collectionStore.startScan(false)}
          disabled={collectionStore.isScanning}
          variant="primary"
          size="sm"
          title={i18n.t("settings.incrementalRescanHint")}
        >
          <RefreshCw class="w-4 h-4" />
          {i18n.t("settings.incrementalRescanBtn")}
        </Button>
      </div>
    </div>

    {#if collectionStore.isScanning}
      <div class="bg-brand-main/60 border border-brand-accent/30 rounded-xl p-4 space-y-2">
        <div
          class="flex justify-between items-center text-xs font-semibold text-brand-text-primary"
        >
          <span class="flex items-center gap-2">
            <RefreshCw class="w-4 h-4 animate-spin text-brand-accent-text" />
            {i18n.t("settings.scanningPhase", {
              phase: getPhaseDisplayName(collectionStore.scanProgress?.phase),
            })}
          </span>
          <span>
            {collectionStore.scanProgress?.scanned || 0} / {collectionStore.scanProgress?.total ||
              0}
          </span>
        </div>
        <div
          class="w-full bg-brand-sidebar rounded-full h-2 overflow-hidden border border-brand-border/40"
        >
          <div
            class="bg-brand-accent h-2 rounded-full transition-all duration-300"
            style="width: {collectionStore.scanProgress?.total
              ? (collectionStore.scanProgress.scanned / collectionStore.scanProgress.total) * 100
              : 0}%"
          ></div>
        </div>
        <p class="text-xs text-brand-text-secondary truncate">
          {collectionStore.scanProgress?.current_path || ""}
        </p>
      </div>
    {/if}

    <div class="divide-y divide-brand-border/40 border-t border-brand-border/40 pt-4">
      {#snippet watchControl()}
        <Toggle
          checked={collectionStore.watchFoldersRealtime}
          onchange={(v) => collectionStore.setWatchFoldersRealtime(v)}
          label={i18n.t("settings.watchRealtimeLabel")}
        />
      {/snippet}
      {@render toggleRow(
        i18n.t("settings.watchRealtimeLabel"),
        i18n.t("settings.watchRealtimeHint"),
        watchControl,
      )}

      {#snippet startupControl()}
        <Toggle
          checked={collectionStore.scanOnStartup}
          onchange={(v) => collectionStore.setScanOnStartup(v)}
          label={i18n.t("settings.scanOnStartupLabel")}
        />
      {/snippet}
      {@render toggleRow(
        i18n.t("settings.scanOnStartupLabel"),
        i18n.t("settings.scanOnStartupHint"),
        startupControl,
      )}

      {#snippet organizeControl()}
        <Toggle
          checked={organizeStore.autoOrganize}
          onchange={handleToggleAutoOrganize}
          label={i18n.t("settings.autoOrganizeLabel")}
        />
      {/snippet}
      {@render toggleRow(
        i18n.t("settings.autoOrganizeLabel"),
        i18n.t("settings.autoOrganizeHint"),
        organizeControl,
      )}

      {#snippet artworkControl()}
        <Toggle
          checked={prefs.saveArtworkToFolders}
          onchange={handleToggleSaveArtwork}
          disabled={isSweepingArtwork}
          label={i18n.t("settings.saveArtworkToFoldersLabel")}
        />
      {/snippet}
      {@render toggleRow(
        i18n.t("settings.saveArtworkToFoldersLabel"),
        i18n.t("settings.saveArtworkToFoldersHint"),
        artworkControl,
      )}

      {#snippet verifyControl()}
        <Toggle
          checked={prefs.verifyAudioIntegrityAndProvenance}
          onchange={(v) => prefs.setVerifyAudioIntegrityAndProvenance(v)}
          label={i18n.t("settings.verifyAudioBackgroundLabel")}
        />
      {/snippet}
      {@render toggleRow(
        i18n.t("settings.verifyAudioBackgroundLabel"),
        i18n.t("settings.verifyAudioBackgroundHint"),
        verifyControl,
      )}

      {#snippet suggestControl()}
        <div class="flex items-center gap-3 shrink-0">
          <Button
            onclick={handleResetIgnoredFolders}
            size="sm"
            title={i18n.t("settings.suggestFoldersResetTitle")}
            aria-label={i18n.t("settings.suggestFoldersResetTitle")}
          >
            {i18n.t("settings.suggestFoldersReset")}
          </Button>
          <Toggle
            checked={suggestFolders === true}
            disabled={suggestFolders === null}
            onchange={handleToggleSuggestFolders}
            label={i18n.t("settings.suggestFoldersLabel")}
          />
        </div>
      {/snippet}
      {@render toggleRow(
        i18n.t("settings.suggestFoldersLabel"),
        i18n.t("settings.suggestFoldersHint"),
        suggestControl,
      )}
    </div>
  </div>
</section>

{#if showSidecarConfirmModal}
  <ConfirmDialog
    title={i18n.t("settings.saveArtworkToFoldersModalTitle")}
    message={i18n.t("settings.saveArtworkToFoldersModalMessage")}
    confirmLabel={i18n.t("settings.saveArtworkToFoldersModalConfirm")}
    cancelLabel={i18n.t("settings.saveArtworkToFoldersModalCancel")}
    danger={false}
    onConfirm={handleConfirmSaveArtwork}
    onCancel={() => (showSidecarConfirmModal = false)}
  />
{/if}

{#if showAutoOrganizeConfirmModal}
  <ConfirmDialog
    title={i18n.t("organizer.confirmAutoOrganizeTitle")}
    message={i18n.t("organizer.confirmAutoOrganizeMessage")}
    confirmLabel={i18n.t("organizer.confirmAutoOrganizeBtn")}
    cancelLabel={i18n.t("organizer.cancel")}
    danger={false}
    onConfirm={() => {
      showAutoOrganizeConfirmModal = false;
      organizeStore.setAutoOrganize(true);
    }}
    onCancel={() => (showAutoOrganizeConfirmModal = false)}
  />
{/if}
