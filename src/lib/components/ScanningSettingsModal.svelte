<!--
  @component
  Detail modal behind the Scanning card on Settings → Sources: the six scan-related toggles.
  Owns the state behind them (the folder-suggestions flag, the artwork sweep) and the confirm
  dialogs for auto-organize and save-artwork, which open on top of the modal. It is mounted only
  while open, so the folder-suggestions listener runs only then.
-->
<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { tasksStore } from "../stores/tasks.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import { organizeStore } from "../stores/organizer.svelte";
  import { toastStore } from "../stores/toast.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import Button from "./Button.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import SettingsToggleRow from "./SettingsToggleRow.svelte";

  let { onClose }: { onClose: () => void } = $props();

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
</script>

<SettingsDetailModal
  title={i18n.t("settingsCards.scanningTitle")}
  status={{ kind: "ok", text: i18n.t("settingsCards.scanningHint") }}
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
      label={i18n.t("settings.suggestFoldersLabel")}
      hint={i18n.t("settings.suggestFoldersHint")}
      checked={suggestFolders === true}
      disabled={suggestFolders === null}
      onchange={handleToggleSuggestFolders}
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
