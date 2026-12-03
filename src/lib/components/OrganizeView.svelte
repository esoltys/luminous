<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { rememberScroll } from "../utils/scrollMemory";
  import { organizeStore } from "../stores/organizer.svelte";
  import OrganizeFiles from "./OrganizeFiles.svelte";
  import CurationShelf from "./CurationShelf.svelte";
  import CollectionHeader from "./CollectionHeader.svelte";
  import Button from "./Button.svelte";
  import Toggle from "./Toggle.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import TagCleanupDialog from "./TagCleanupDialog.svelte";
  import { tagCleanupStore } from "../stores/tagCleanup.svelte";
  import { onDestroy } from "svelte";
  import {
    EraserIcon as Eraser,
    ArrowsClockwiseIcon as RefreshCw,
    BroomIcon as Broom,
  } from "phosphor-svelte";

  const PRUNE_MESSAGE_DURATION_MS = 8000;

  let pruneMsg = $state<string | null>(null);
  let organizeRefreshKey = $state(0);
  let organizeReadyCount = $state(0);
  let organizePendingSongIds = $state<number[]>([]);
  let curationSongIds = $state<number[]>([]);
  /** Songs waiting on tags or review, each counted once though the preview and shelf can both list it. */
  let waitingSongCount = $derived(new Set([...organizePendingSongIds, ...curationSongIds]).size);
  let organizeCanApply = $state(false);
  let organizeIsApplying = $state(false);
  let organizeApplyRequestKey = $state(0);
  let showConfirmAutoOrganize = $state(false);

  let headerSubtitle = $derived(
    organizeReadyCount === 0 && waitingSongCount === 0
      ? i18n.t("organizer.nothingToOrganize")
      : organizeReadyCount === 0
        ? i18n.plural("organizer.summaryWaitingOnCuration", waitingSongCount)
        : i18n.plural("organizer.summaryReady", organizeReadyCount),
  );

  // Leaving Organize with the tag review open sends its check to the background.
  onDestroy(() => {
    if (tagCleanupStore.reviewOpen) tagCleanupStore.close();
  });

  function handleToggleAutoOrganize(enabled: boolean) {
    if (enabled) {
      showConfirmAutoOrganize = true;
    } else {
      organizeStore.setAutoOrganize(false);
    }
  }

  async function handlePruneMissing() {
    const result = await collectionStore.pruneMissing();
    if (result.blockedIncident) {
      collectionStore.activeMassRemovalIncident = result.blockedIncident;
      return;
    }
    const { deletedSongs, removedFolders, mergedDuplicates } = result;
    if (removedFolders > 0 && mergedDuplicates > 0) {
      pruneMsg = i18n.t("settings.pruneCompleteMsgWithFoldersAndDuplicates", {
        count: deletedSongs,
        folders: removedFolders,
        duplicates: mergedDuplicates,
      });
    } else if (mergedDuplicates > 0) {
      pruneMsg = i18n.t("settings.pruneCompleteMsgWithDuplicates", {
        count: deletedSongs,
        duplicates: mergedDuplicates,
      });
    } else if (removedFolders > 0) {
      pruneMsg = i18n.t("settings.pruneCompleteMsgWithFolders", {
        count: deletedSongs,
        folders: removedFolders,
      });
    } else {
      pruneMsg = i18n.t("settings.pruneCompleteMsg", { count: deletedSongs });
    }
    organizeRefreshKey++;
    setTimeout(() => {
      pruneMsg = null;
    }, PRUNE_MESSAGE_DURATION_MS);
  }
</script>

<div
  class="@container flex-1 flex flex-col h-full bg-brand-main text-brand-text-primary select-none overflow-hidden relative"
>
  <div class="flex-1 overflow-y-auto pb-dock" use:rememberScroll={"organize"}>
    <CollectionHeader title={i18n.t("sidebar.organize")} subtitle={headerSubtitle}>
      {#snippet toolbar()}
        <Button
          variant="primary"
          onclick={() => {
            organizeApplyRequestKey++;
          }}
          disabled={!organizeCanApply || organizeIsApplying}
        >
          {#if organizeIsApplying}
            <RefreshCw class="w-4 h-4 animate-spin" />
            <span>{i18n.t("organizer.applying")}</span>
          {:else}
            <span>{i18n.t("organizer.applyButton")}</span>
          {/if}
        </Button>

        <div class="flex items-center gap-2 ms-2">
          <Toggle
            checked={organizeStore.autoOrganize}
            onchange={handleToggleAutoOrganize}
            label={i18n.t("organizer.autoOrganizeToggle")}
            showOnOffLabel={false}
          />
          <span
            class="text-xs font-semibold text-brand-text-secondary select-none"
            title={i18n.t("organizer.autoOrganizeToggleTooltip")}
          >
            {i18n.t("organizer.autoOrganizeToggle")}
          </span>
        </div>
      {/snippet}
    </CollectionHeader>

    <div class="px-6 space-y-4">
      <OrganizeFiles
        embedded
        songIds={[]}
        initialScope="library"
        refreshKey={organizeRefreshKey}
        bind:summaryReadyCount={organizeReadyCount}
        bind:summaryPendingSongIds={organizePendingSongIds}
        bind:summaryCanApply={organizeCanApply}
        bind:summaryIsApplying={organizeIsApplying}
        applyRequestKey={organizeApplyRequestKey}
      />

      <CurationShelf
        refreshKey={organizeRefreshKey}
        bind:attentionSongIds={curationSongIds}
        onChanged={() => {
          organizeRefreshKey++;
        }}
      />

      <!-- Lightweight inline maintenance actions — deliberately not their own bordered card. -->
      <div class="max-w-3xl mx-auto flex flex-wrap items-center gap-3 px-1">
        <Button
          onclick={handlePruneMissing}
          disabled={collectionStore.isScanning}
          variant="secondary"
          size="sm"
        >
          <Eraser class="w-4 h-4" />
          {i18n.t("settings.pruneMissingBtn")}
        </Button>
        <span class="text-xs text-brand-text-secondary">{i18n.t("settings.pruneMissingHint")}</span>

        {#if pruneMsg}
          <span class="text-xs text-brand-accent-text font-medium transition-all">{pruneMsg}</span>
        {/if}
      </div>
      <div class="max-w-3xl mx-auto flex flex-wrap items-center gap-3 px-1">
        <Button
          onclick={() => tagCleanupStore.start()}
          disabled={collectionStore.isScanning || tagCleanupStore.removing}
          variant="secondary"
          size="sm"
        >
          <Broom class="w-4 h-4" />
          {i18n.t("tagCleanup.action")}
        </Button>
        <span class="text-xs text-brand-text-secondary">{i18n.t("tagCleanup.hint")}</span>
      </div>
    </div>
  </div>
</div>

{#if tagCleanupStore.reviewOpen}
  <TagCleanupDialog songIds={[]} onClose={() => tagCleanupStore.close()} />
{/if}

{#if showConfirmAutoOrganize}
  <ConfirmDialog
    title={i18n.t("organizer.confirmAutoOrganizeTitle")}
    message={i18n.t("organizer.confirmAutoOrganizeMessage")}
    confirmLabel={i18n.t("organizer.confirmAutoOrganizeBtn")}
    cancelLabel={i18n.t("organizer.cancel")}
    danger={false}
    onConfirm={() => {
      showConfirmAutoOrganize = false;
      organizeStore.setAutoOrganize(true);
    }}
    onCancel={() => {
      showConfirmAutoOrganize = false;
    }}
  />
{/if}
