<!--
  @component
  Settings → Sources: an overview of the library sources (watched folders, remote WebDAV, media
  servers) as cards with a one-line status; each opens its list in a detail modal, one at a time.
  Below sit the scanning controls and the blocked online metadata row.
-->
<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { loudnessStore } from "../stores/loudness.svelte";
  import { musicalAnalysisStore } from "../stores/musicalAnalysis.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { onMount } from "svelte";
  import { hierarchySidecarStore } from "../stores/hierarchySidecar.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { organizeStore } from "../stores/organizer.svelte";
  import Toggle from "./Toggle.svelte";
  import HelpTip from "./HelpTip.svelte";
  import Button from "./Button.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import BlockedMetadataModal from "./BlockedMetadataModal.svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import FolderListPanel from "./sources/FolderListPanel.svelte";
  import RemoteServersPanel from "./sources/RemoteServersPanel.svelte";
  import { RemoteSourceList } from "./sources/remoteSources.svelte";
  import { folderSourcesStatus, remoteSourcesStatus } from "./sources/sourceStatus";
  import type { SettingsCardStatus } from "./settingsCards";
  import { toastStore } from "../stores/toast.svelte";
  import { formatFileSize, formatNumber } from "../utils/formatters";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import {
    FolderIcon as Folder,
    ArrowsClockwiseIcon as RefreshCw,
    ArrowCounterClockwiseIcon as RotateCcw,
    ClockIcon as Clock,
    PulseIcon as Activity,
    CloudIcon as Cloud,
    HardDrivesIcon as HardDrives,
    ProhibitIcon as Prohibit,
  } from "phosphor-svelte";
  import Plus from "./PlusIcon.svelte";

  type SourceId = "folders" | "webdav" | "subsonic";

  /** One open detail modal at a time; child dialogs open on top of it. */
  let openId = $state<SourceId | null>(null);

  const webdav = new RemoteSourceList("webdav");
  const subsonic = new RemoteSourceList("subsonic");

  const t = (key: string, params?: Record<string, string>) => i18n.t(key, params ?? {});
  const plural = (key: string, count: number) => i18n.plural(key, count);

  const folderStatus = $derived(
    folderSourcesStatus(t, plural, {
      total: collectionStore.directories.length,
      unavailable: collectionStore.directories.filter((d) => d.is_available === false).length,
      scanning: collectionStore.isScanning,
    }),
  );
  const remoteStatus = (list: RemoteSourceList): SettingsCardStatus =>
    remoteSourcesStatus(t, plural, {
      total: list.servers.length,
      unavailable: list.unreachableCount,
      syncing: list.anySyncing,
    });
  const webdavStatus = $derived(remoteStatus(webdav));
  const subsonicStatus = $derived(remoteStatus(subsonic));

  const cards = $derived([
    {
      id: "folders" as const,
      title: i18n.t("settings.watchedFoldersTitle"),
      blurb: i18n.t("settingsCards.blurbFolders"),
      status: folderStatus,
      addLabel: i18n.t("settings.addFolder"),
    },
    {
      id: "webdav" as const,
      title: i18n.t("settings.webdavTitle"),
      blurb: i18n.t("settingsCards.blurbWebdav"),
      status: webdavStatus,
      addLabel: i18n.t("settings.addWebdavServerBtn"),
    },
    {
      id: "subsonic" as const,
      title: i18n.t("settings.subsonicTitle"),
      blurb: i18n.t("settingsCards.blurbSubsonic"),
      status: subsonicStatus,
      addLabel: i18n.t("settings.addSubsonicServerBtn"),
    },
  ]);
  const openCard = $derived(cards.find((card) => card.id === openId) ?? null);

  function addSource(id: SourceId) {
    if (id === "folders") collectionStore.addDirectoryDialog();
    else (id === "webdav" ? webdav : subsonic).openAdd();
  }

  let showBlockedMetadataModal = $state(false);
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

  function handleCancelSaveArtwork() {
    showSidecarConfirmModal = false;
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
    loudnessStore.init();
    musicalAnalysisStore.init();
    webdav.load();
    subsonic.load();
    hierarchySidecarStore
      .refresh()
      .catch((e) => console.error("Failed to load the default library:", e));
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

{#if (loudnessStore.enabled && loudnessStore.analysisRemaining > 0) || (prefs.detectTempoAndKey && musicalAnalysisStore.remaining > 0)}
  <div class="space-y-3">
    {#if loudnessStore.enabled && loudnessStore.analysisRemaining > 0}
      <div
        class="flex items-center gap-2.5 bg-brand-accent/10 border border-brand-accent/30 rounded-xl px-4 py-2.5 text-xs text-brand-text-secondary"
      >
        <Activity class="w-4 h-4 text-brand-accent-text shrink-0" />
        <span>
          {i18n.plural("settings.loudnessAnalysisActive", loudnessStore.analysisRemaining)}
        </span>
      </div>
    {/if}

    {#if prefs.detectTempoAndKey && musicalAnalysisStore.remaining > 0}
      <div
        class="flex items-center gap-2.5 bg-brand-accent/10 border border-brand-accent/30 rounded-xl px-4 py-2.5 text-xs text-brand-text-secondary"
      >
        <Activity class="w-4 h-4 text-brand-accent-text shrink-0" />
        <span>{i18n.plural("settings.musicalAnalysisActive", musicalAnalysisStore.remaining)}</span>
      </div>
    {/if}
  </div>
{/if}

<section class="space-y-3">
  <div class="space-y-1">
    <h3 class="font-bold text-sm text-brand-text-primary">
      {i18n.t("settingsCards.librarySourcesTitle")}
    </h3>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settingsCards.librarySourcesHint")}
    </p>
  </div>
  <div class="settings-card-grid">
    {#each cards as card (card.id)}
      <SettingsOverviewCard
        title={card.title}
        blurb={card.blurb}
        status={card.status}
        onclick={() => (openId = card.id)}
      >
        {#snippet icon()}
          {@render sourceIcon(card.id, "w-5 h-5 text-brand-accent-text")}
        {/snippet}
      </SettingsOverviewCard>
    {/each}
  </div>
</section>

{#snippet sourceIcon(id: SourceId, cls: string)}
  {#if id === "folders"}
    <Folder class={cls} />
  {:else if id === "webdav"}
    <Cloud class={cls} />
  {:else}
    <HardDrives class={cls} />
  {/if}
{/snippet}

{#if openCard}
  <SettingsDetailModal
    title={openCard.title}
    status={openCard.status}
    size="xl"
    onClose={() => (openId = null)}
  >
    {#snippet icon()}
      {@render sourceIcon(openCard.id, "w-5 h-5 text-brand-accent-text")}
    {/snippet}
    {#snippet headerActions()}
      <Button onclick={() => addSource(openCard.id)} variant="accent-soft" size="sm">
        <Plus class="w-4 h-4" />
        {openCard.addLabel}
      </Button>
    {/snippet}
    {#if openCard.id === "folders"}
      <FolderListPanel />
    {:else}
      <RemoteServersPanel list={openCard.id === "webdav" ? webdav : subsonic} />
    {/if}
  </SettingsDetailModal>
{/if}

<div class="bg-brand-sidebar border border-brand-border rounded-xl p-6 space-y-5">
  <div class="pb-3 flex items-center justify-between gap-4">
    <div class="flex items-center gap-3">
      <div class="p-2 rounded-xl bg-brand-accent/15 text-brand-accent-text shrink-0">
        <RefreshCw class="w-5 h-5" />
      </div>
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">{i18n.t("settings.rescanTitle")}</h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed text-pretty">
          {i18n.t("settings.rescanSubtitle")}
        </p>
      </div>
    </div>
  </div>

  {#if collectionStore.isScanning}
    <div class="bg-brand-main/60 border border-brand-accent/30 rounded-xl p-4 space-y-2">
      <div class="flex justify-between items-center text-xs font-semibold text-brand-text-primary">
        <span class="flex items-center gap-2">
          <RefreshCw class="w-4 h-4 animate-spin text-brand-accent-text" />
          {i18n.t("settings.scanningPhase", {
            phase: getPhaseDisplayName(collectionStore.scanProgress?.phase),
          })}
        </span>
        <span>
          {collectionStore.scanProgress?.scanned || 0} / {collectionStore.scanProgress?.total || 0}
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

  <div class="flex flex-wrap items-center gap-3">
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
  </div>

  <div class="pt-3 space-y-4">
    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.watchRealtimeLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t("settings.watchRealtimeHint")}
        </p>
      </div>
      <Toggle
        checked={collectionStore.watchFoldersRealtime}
        onchange={(v) => collectionStore.setWatchFoldersRealtime(v)}
        label={i18n.t("settings.watchRealtimeLabel")}
      />
    </div>

    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.scanOnStartupLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t("settings.scanOnStartupHint")}
        </p>
      </div>
      <Toggle
        checked={collectionStore.scanOnStartup}
        onchange={(v) => collectionStore.setScanOnStartup(v)}
        label={i18n.t("settings.scanOnStartupLabel")}
      />
    </div>

    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.autoOrganizeLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t("settings.autoOrganizeHint")}
        </p>
      </div>
      <Toggle
        checked={organizeStore.autoOrganize}
        onchange={handleToggleAutoOrganize}
        label={i18n.t("settings.autoOrganizeLabel")}
      />
    </div>

    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.saveArtworkToFoldersLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t("settings.saveArtworkToFoldersHint")}
        </p>
      </div>
      <Toggle
        checked={prefs.saveArtworkToFolders}
        onchange={handleToggleSaveArtwork}
        disabled={isSweepingArtwork}
        label={i18n.t("settings.saveArtworkToFoldersLabel")}
      />
    </div>

    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.verifyAudioBackgroundLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t("settings.verifyAudioBackgroundHint")}
        </p>
      </div>
      <Toggle
        checked={prefs.verifyAudioIntegrityAndProvenance}
        onchange={(v) => prefs.setVerifyAudioIntegrityAndProvenance(v)}
        label={i18n.t("settings.verifyAudioBackgroundLabel")}
      />
    </div>

    <div class="flex items-center justify-between gap-4">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.suggestFoldersLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary text-pretty">
          {i18n.t("settings.suggestFoldersHint")}
        </p>
      </div>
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
    </div>
  </div>

  <div class="pt-3 border-t border-brand-border/50 space-y-3">
    {#if collectionStore.lastScanTime}
      <div class="text-xs text-brand-text-secondary flex items-center justify-between font-medium">
        <span class="flex items-center gap-1.5">
          <Clock class="w-3.5 h-3.5 text-brand-accent-text shrink-0" />
          {i18n.t("settings.lastScanned", { time: collectionStore.lastScanTime })}
        </span>
      </div>
    {/if}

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
  </div>
</div>

<div class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 space-y-4">
  <div class="flex items-center justify-between gap-4">
    <div class="flex items-center gap-3 min-w-0">
      <div
        class="w-9 h-9 rounded-xl bg-brand-main border border-brand-border flex items-center justify-center shrink-0"
      >
        <Prohibit class="w-4 h-4 text-brand-accent-text" />
      </div>
      <div class="flex flex-col gap-0.5 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("settings.blockedMetadataTitle", {}, "Blocked online metadata")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed text-pretty">
          {i18n.t(
            "settings.blockedMetadataSubtitle",
            {},
            "Online matches you previously rejected. Unblocking allows the engine to associate them again.",
          )}
        </p>
      </div>
    </div>
    <Button
      onclick={() => {
        showBlockedMetadataModal = true;
      }}
      variant="secondary"
      size="sm"
    >
      {i18n.t("settings.manageBlockedMetadataBtn", {}, "Manage blocklist…")}
    </Button>
  </div>
</div>

{#if showBlockedMetadataModal}
  <BlockedMetadataModal
    onClose={() => {
      showBlockedMetadataModal = false;
    }}
  />
{/if}

{#if showSidecarConfirmModal}
  <ConfirmDialog
    title={i18n.t("settings.saveArtworkToFoldersModalTitle")}
    message={i18n.t("settings.saveArtworkToFoldersModalMessage")}
    confirmLabel={i18n.t("settings.saveArtworkToFoldersModalConfirm")}
    cancelLabel={i18n.t("settings.saveArtworkToFoldersModalCancel")}
    danger={false}
    onConfirm={handleConfirmSaveArtwork}
    onCancel={handleCancelSaveArtwork}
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
    onCancel={() => {
      showAutoOrganizeConfirmModal = false;
    }}
  />
{/if}
