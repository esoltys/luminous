<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { rememberScroll } from "../utils/scrollMemory";
  import { organizeStore } from "../stores/organizer.svelte";
  import OrganizeFiles from "./OrganizeFiles.svelte";
  import CurationShelf from "./CurationShelf.svelte";
  import CollectionHeader from "./CollectionHeader.svelte";
  import Button from "./Button.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import MoreIcon from "./MoreIcon.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import Toggle from "./Toggle.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import TagCleanupDialog from "./TagCleanupDialog.svelte";
  import { CONTEXT_MENU_WIDTH_PX } from "../constants";
  import { toastStore } from "../stores/toast.svelte";
  import { tagCleanupStore } from "../stores/tagCleanup.svelte";
  import { onDestroy } from "svelte";
  import {
    EraserIcon as Eraser,
    ArrowsClockwiseIcon as RefreshCw,
    BroomIcon as Broom,
  } from "phosphor-svelte";

  const PRUNE_MESSAGE_DURATION_MS = 8000;

  let organizeRefreshKey = $state(0);
  /** Null until the preview has first reported; likewise the shelf's song ids below. */
  let organizeReadyCount = $state<number | null>(null);
  let organizePendingSongIds = $state<number[]>([]);
  let curationSongIds = $state<number[] | null>(null);
  /** Songs waiting on tags or review, each counted once though the preview and shelf can both list it. */
  let waitingSongCount = $derived(
    new Set([...organizePendingSongIds, ...(curationSongIds ?? [])]).size,
  );
  let organizeCanApply = $state(false);
  let organizeIsApplying = $state(false);
  let organizeApplyRequestKey = $state(0);
  let showConfirmAutoOrganize = $state(false);
  let showOverflowMenu = $state(false);
  let overflowMenuPos = $state<{ x: number; y: number } | null>(null);
  let overflowButtonEl = $state<HTMLButtonElement | undefined>(undefined);

  function toggleOverflowMenu() {
    if (showOverflowMenu) {
      showOverflowMenu = false;
      return;
    }
    if (!overflowButtonEl) return;
    const rect = overflowButtonEl.getBoundingClientRect();
    overflowMenuPos = { x: rect.left, y: rect.bottom + 8 };
    showOverflowMenu = true;
  }

  let headerSubtitle = $derived.by(() => {
    if (organizeReadyCount) return i18n.plural("organizer.summaryReady", organizeReadyCount);
    if (organizeReadyCount === null || curationSongIds === null) return i18n.t("common.loading");
    return waitingSongCount === 0
      ? i18n.t("organizer.nothingToOrganize")
      : i18n.plural("organizer.summaryWaitingOnCuration", waitingSongCount);
  });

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
    const nothingCleaned = deletedSongs === 0 && removedFolders === 0 && mergedDuplicates === 0;
    let msg: string;
    if (nothingCleaned) {
      msg = i18n.t("settings.pruneNothingFoundMsg");
    } else if (removedFolders > 0 && mergedDuplicates > 0) {
      msg = i18n.t("settings.pruneCompleteMsgWithFoldersAndDuplicates", {
        count: deletedSongs,
        folders: removedFolders,
        duplicates: mergedDuplicates,
      });
    } else if (mergedDuplicates > 0) {
      msg = i18n.t("settings.pruneCompleteMsgWithDuplicates", {
        count: deletedSongs,
        duplicates: mergedDuplicates,
      });
    } else if (removedFolders > 0) {
      msg = i18n.t("settings.pruneCompleteMsgWithFolders", {
        count: deletedSongs,
        folders: removedFolders,
      });
    } else {
      msg = i18n.t("settings.pruneCompleteMsg", { count: deletedSongs });
    }
    toastStore.show(msg, nothingCleaned ? "info" : "success", PRUNE_MESSAGE_DURATION_MS);
    organizeRefreshKey++;
  }
</script>

<div
  class="@container flex-1 flex flex-col h-full bg-brand-main text-brand-text-primary select-none overflow-hidden relative"
>
  <div class="flex-1 overflow-y-auto scroll-layer pb-dock" {@attach rememberScroll("organize")}>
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

        <IconActionButton
          bind:buttonEl={overflowButtonEl}
          onclick={toggleOverflowMenu}
          title={i18n.t("playlists.moreActionsTooltip", {}, "More actions")}
          class="shrink-0"
        >
          {#snippet icon()}<MoreIcon class="w-4 h-4" />{/snippet}
        </IconActionButton>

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
    </div>
  </div>
</div>

{#if showOverflowMenu && overflowMenuPos}
  <ContextMenu
    x={Math.max(12, Math.min(overflowMenuPos.x, window.innerWidth - CONTEXT_MENU_WIDTH_PX - 12))}
    y={overflowMenuPos.y}
    onClose={() => {
      showOverflowMenu = false;
    }}
  >
    <ContextMenuItem
      icon={Eraser}
      label={i18n.t("settings.pruneMissingBtn")}
      disabled={collectionStore.isScanning}
      onclick={() => {
        showOverflowMenu = false;
        void handlePruneMissing();
      }}
    />
    <ContextMenuItem
      icon={Broom}
      label={i18n.t("tagCleanup.action")}
      disabled={collectionStore.isScanning || tagCleanupStore.removing}
      onclick={() => {
        showOverflowMenu = false;
        tagCleanupStore.open();
      }}
    />
  </ContextMenu>
{/if}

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
