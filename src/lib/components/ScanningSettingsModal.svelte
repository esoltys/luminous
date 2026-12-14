<!--
  @component
  Detail modal behind the Scanning card on Settings → Sources: the seven scan-related toggles.
  Owns the confirm dialogs for auto-organize and save-artwork, which open on top of the modal,
  and starts the artwork sweep. The folder-suggestions toggle reads `folderSuggestionsStore`,
  which the card has already loaded.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { folderSuggestionsStore } from "../stores/folderSuggestions.svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { organizeStore } from "../stores/organizer.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import Button from "./Button.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import SettingsToggleRow from "./SettingsToggleRow.svelte";

  let { onClose, focusTarget = null }: { onClose: () => void; focusTarget?: string | null } =
    $props();

  onMount(() => {
    if (!focusTarget) return;
    tick().then(() => {
      requestAnimationFrame(() => {
        const row = document.querySelector<HTMLElement>(`[data-setting-target="${focusTarget}"]`);
        row?.scrollIntoView({ block: "center" });
        row?.querySelector<HTMLButtonElement>("button[role='switch']")?.focus();
      });
    });
  });

  const ARTWORK_SWEEP_TASK_ID = "artwork-sweep";

  let showSaveArtworkConfirm = $state(false);
  // Derived from the task, not kept locally, so it survives closing and reopening the modal.
  const isSweepingArtwork = $derived(
    tasksStore.activeTasks.some((task) => task.id === ARTWORK_SWEEP_TASK_ID),
  );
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
      showSaveArtworkConfirm = true;
    } else {
      prefs.setSaveArtworkToFolders(false);
    }
  }

  async function handleConfirmSaveArtwork() {
    showSaveArtworkConfirm = false;
    await prefs.setSaveArtworkToFolders(true);
    tasksStore.startTask({
      id: ARTWORK_SWEEP_TASK_ID,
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
        tasksStore.completeTask(
          ARTWORK_SWEEP_TASK_ID,
          i18n.plural("settings.artworkSweepSuccess", total),
        );
      } else {
        tasksStore.completeTask(ARTWORK_SWEEP_TASK_ID, i18n.t("settings.artworkSweepNone"));
      }
    } catch (e: any) {
      console.error("Failed to sweep artwork:", e);
      const errMsg = String(e?.message || e);
      tasksStore.failTask(ARTWORK_SWEEP_TASK_ID, errMsg);
    }
  }

  function handleResetIgnoredFolders() {
    folderSuggestionsStore
      .resetDismissals()
      .then(() => toastStore.show(i18n.t("settings.suggestFoldersResetDone"), "success"))
      .catch((err) => console.error("Failed to reset ignored folders:", err));
  }
</script>

<SettingsDetailModal
  title={i18n.t("settingsCards.scanningTitle")}
  status={{
    kind: collectionStore.lastScanTime ? "ok" : "off",
    text: collectionStore.lastScanTime
      ? i18n.t("settings.lastScanned", { time: collectionStore.lastScanTime })
      : "",
  }}
  {onClose}
>
  {#snippet icon()}
    <RefreshCw class="w-5 h-5 text-brand-accent-text" />
  {/snippet}
  <div class="flex flex-col gap-5">
    <SettingsToggleRow
      label={i18n.t("settings.watchRealtimeLabel")}
      hint={i18n.t("settings.watchRealtimeHint")}
      checked={collectionStore.watchFoldersRealtime}
      onchange={(v) => collectionStore.setWatchFoldersRealtime(v)}
    />
    <SettingsToggleRow
      label={i18n.t("settings.scanOnStartupLabel")}
      hint={i18n.t("settings.scanOnStartupHint")}
      checked={collectionStore.scanOnStartup}
      onchange={(v) => collectionStore.setScanOnStartup(v)}
    />
    <SettingsToggleRow
      label={i18n.t("settings.autoOrganizeLabel")}
      hint={i18n.t("settings.autoOrganizeHint")}
      checked={organizeStore.autoOrganize}
      onchange={handleToggleAutoOrganize}
    />
    <SettingsToggleRow
      label={i18n.t("settings.saveArtworkToFoldersLabel")}
      hint={i18n.t("settings.saveArtworkToFoldersHint")}
      checked={prefs.saveArtworkToFolders}
      onchange={handleToggleSaveArtwork}
      disabled={isSweepingArtwork}
    />
    <SettingsToggleRow
      label={i18n.t("settings.verifyAudioBackgroundLabel")}
      hint={i18n.t("settings.verifyAudioBackgroundHint")}
      checked={prefs.verifyAudioIntegrityAndProvenance}
      onchange={(v) => prefs.setVerifyAudioIntegrityAndProvenance(v)}
    />
    <SettingsToggleRow
      id="background-sync-key"
      label={i18n.t("settings.backgroundSyncKeyLabel")}
      hint={i18n.t("settings.backgroundSyncKeyHint")}
      checked={prefs.backgroundSyncKeyHashing}
      onchange={(v) => prefs.setBackgroundSyncKeyHashing(v)}
    />
    <SettingsToggleRow
      label={i18n.t("settings.suggestFoldersLabel")}
      hint={i18n.t("settings.suggestFoldersHint")}
      checked={folderSuggestionsStore.enabled === true}
      disabled={folderSuggestionsStore.enabled === null}
      onchange={(v) => folderSuggestionsStore.setEnabled(v)}
    >
      {#snippet before()}
        <Button
          onclick={handleResetIgnoredFolders}
          size="sm"
          title={i18n.t("settings.suggestFoldersResetTitle")}
          aria-label={i18n.t("settings.suggestFoldersResetTitle")}
        >
          {i18n.t("settings.suggestFoldersReset")}
        </Button>
      {/snippet}
    </SettingsToggleRow>
  </div>
</SettingsDetailModal>

{#if showSaveArtworkConfirm}
  <ConfirmDialog
    title={i18n.t("settings.saveArtworkToFoldersModalTitle")}
    message={i18n.t("settings.saveArtworkToFoldersModalMessage")}
    confirmLabel={i18n.t("settings.saveArtworkToFoldersModalConfirm")}
    cancelLabel={i18n.t("settings.saveArtworkToFoldersModalCancel")}
    danger={false}
    onConfirm={handleConfirmSaveArtwork}
    onCancel={() => (showSaveArtworkConfirm = false)}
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
