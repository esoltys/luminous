<!--
  @component
  Settings → Sources → Scanning: a wide at-a-glance card under a section header. It shows library
  stats, the last-scan line, the rescan buttons and the live scan progress. The rest of the card
  opens `ScanningSettingsModal`, which holds the six scan-related toggles; the rescan buttons and
  the disk-size tooltip sit above the card's stretched button (`relative z-10`) so they keep their
  own actions.
-->
<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { formatFileSize, formatNumber } from "../utils/formatters";
  import {
    ArrowsClockwiseIcon as RefreshCw,
    ArrowCounterClockwiseIcon as RotateCcw,
    CaretRightIcon as CaretRight,
    ClockIcon as Clock,
  } from "phosphor-svelte";
  import HelpTip from "./HelpTip.svelte";
  import Button from "./Button.svelte";
  import CardShell from "./CardShell.svelte";
  import ScanningSettingsModal from "./ScanningSettingsModal.svelte";

  let showSettings = $state(false);

  // The backend owns this flag; the modal's row mirrors it and refetches on the event rather than
  // assuming a write landed (the Home card's "Hide suggestions" link changes it too). It is read
  // here, not in the modal, so it is settled before the modal opens.
  // `null` until the first read lands, so the toggle never flashes a wrong state.
  let suggestFolders = $state<boolean | null>(null);

  async function refreshSuggestFolders() {
    try {
      suggestFolders = !(await invoke<boolean>("get_library_folder_suggestions_hidden"));
    } catch (err) {
      console.error("Failed to load the folder suggestions setting:", err);
    }
  }

  onMount(() => {
    refreshSuggestFolders();
    const unlistenSuggestions = listen("library-folder-suggestions-changed", refreshSuggestFolders);
    return () => {
      unlistenSuggestions.then((fn) => fn());
    };
  });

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

<section class="space-y-3">
  <div class="space-y-1">
    <h3 class="font-bold text-sm text-brand-text-primary">
      {i18n.t("settingsCards.scanningTitle")}
    </h3>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settingsCards.scanningHint")}
    </p>
  </div>

  <CardShell
    label={i18n.t("settingsCards.openSettings", { title: i18n.t("settingsCards.scanningTitle") })}
    onclick={() => (showSettings = true)}
    class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-5 ring-inset transition-shadow duration-200 ease-[ease] hover:ring-2 hover:ring-brand-accent"
  >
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
        class="relative z-10 w-full bg-brand-main/40 border border-brand-border rounded-lg"
      >
        <div class="w-full p-3 text-start">
          <span class="label-heading text-brand-text-secondary">
            {i18n.t("settings.statsSize")}
          </span>
          <p class="text-base font-bold text-brand-text-primary mt-0.5">{diskSizeLabel}</p>
        </div>
      </HelpTip>
    </div>

    <div class="space-y-4">
      <div class="text-xs text-brand-text-secondary font-medium min-w-0">
        {#if collectionStore.lastScanTime}
          <span class="flex items-center gap-1.5">
            <Clock class="w-3.5 h-3.5 text-brand-accent-text shrink-0" />
            {i18n.t("settings.lastScanned", { time: collectionStore.lastScanTime })}
          </span>
        {/if}
      </div>
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex flex-wrap items-center gap-3">
          <Button
            onclick={() => collectionStore.startScan(false)}
            disabled={collectionStore.isScanning}
            variant="primary"
            size="sm"
            class="relative z-10"
            title={i18n.t("settings.incrementalRescanHint")}
          >
            <RefreshCw class="w-4 h-4" />
            {i18n.t("settings.incrementalRescanBtn")}
          </Button>
          <Button
            onclick={() => collectionStore.startScan(true)}
            disabled={collectionStore.isScanning}
            variant="secondary"
            size="sm"
            class="relative z-10"
            title={i18n.t("settings.forceFullScanHint")}
          >
            <RotateCcw class="w-4 h-4 text-brand-accent-text" />
            {i18n.t("settings.forceFullScanBtn")}
          </Button>
        </div>
        <Button
          onclick={() => (showSettings = true)}
          variant="secondary"
          size="sm"
          class="relative z-10"
        >
          {i18n.t("sidebar.settings")}…
          <CaretRight class="w-4 h-4 rtl:rotate-180" />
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
  </CardShell>
</section>

{#if showSettings}
  <ScanningSettingsModal {suggestFolders} onClose={() => (showSettings = false)} />
{/if}
