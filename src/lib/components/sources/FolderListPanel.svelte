<!--
  @component
  The body of the Watched folders detail modal: one row per folder (badge, path, status or Locate…,
  and the sync / smart playlist / edit / stop-watching actions), the Default library picker and the
  empty state. The Add folder action sits in the modal header, owned by the page.
-->
<script lang="ts">
  import { displayPath } from "../../stores/displayPath.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { confirm } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import {
    ArrowsClockwiseIcon as RefreshCw,
    CircleNotchIcon as LoaderCircle,
    FolderIcon as Folder,
    PencilSimpleIcon as Edit3,
    PlaylistIcon as ListMusic,
    TrashIcon as Trash2,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import { collectionStore } from "../../stores/collection.svelte";
  import { hierarchySidecarStore } from "../../stores/hierarchySidecar.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { navigationStore } from "../../stores/navigation.svelte";
  import { playlistsStore } from "../../stores/playlists.svelte";
  import type { MusicDirectory, SyncedFolderSuggestion } from "../../types";
  import { stripEnclosingQuotes } from "../../utils/filterParser";
  import { getDirectoryDisplayName } from "../../utils/pathUtils";
  import FolderEditModal from "../FolderEditModal.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import LibraryBadge from "../LibraryBadge.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Select from "../Select.svelte";

  let editingDirectory = $state<MusicDirectory | null>(null);
  let suggestions = $state<SyncedFolderSuggestion[]>([]);

  async function loadSuggestions() {
    try {
      const result = await invoke<SyncedFolderSuggestion[] | null>("sync_list_suggested_folders");
      suggestions = Array.isArray(result) ? result : [];
    } catch {
      suggestions = [];
    }
  }

  async function dismissSuggestion(sourceKey: string) {
    try {
      await invoke("sync_dismiss_suggested_folder", { sourceKey });
      suggestions = suggestions.filter((s) => s.sourceKey !== sourceKey);
    } catch (err) {
      console.error("Failed to dismiss suggested folder:", err);
    }
  }

  async function chooseFolderForSuggestion(sourceKey: string) {
    const added = await collectionStore.addDirectoryDialog();
    if (added) {
      await dismissSuggestion(sourceKey);
    }
  }

  onMount(() => {
    void loadSuggestions();
    let unlisten: (() => void) | undefined;
    listen("music-sources-changed", () => {
      void loadSuggestions();
    }).then((fn) => (unlisten = fn));
    return () => unlisten?.();
  });

  async function handleRemoveDirectory(path: string) {
    if (await confirm(i18n.t("settings.confirmRemoveFolder", { path: displayPath(path) }))) {
      await collectionStore.removeDirectory(path);
      // Removing the default library's folder unlinks it backend-side.
      await hierarchySidecarStore.refresh().catch(() => {});
    }
  }

  async function handleLocateDirectory(path: string) {
    if (await collectionStore.relocateDirectoryDialog(path)) {
      // The default library follows its folder to the new location.
      await hierarchySidecarStore.refresh().catch(() => {});
    }
  }

  /** A failed link says why; otherwise a linked file that can't be loaded
   * (malformed JSON) stays flagged here until it's fixed. */
  let linkError = $state<string | null>(null);
  let defaultLibraryError = $derived(linkError ?? hierarchySidecarStore.errorText);

  async function handleDefaultLibraryChange(select: HTMLSelectElement) {
    linkError = null;
    try {
      await hierarchySidecarStore.set(select.value || null);
    } catch (e) {
      linkError = String(e);
      // The link was refused — put the picker back on what's actually linked.
      select.value = hierarchySidecarStore.path ?? "";
    }
  }

  async function handleCreateFolderPlaylist(dir: MusicDirectory) {
    const cleanPath = stripEnclosingQuotes(dir.path);
    const name = getDirectoryDisplayName({ nickname: dir.nickname, path: cleanPath });
    const escapedPath = cleanPath.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    try {
      const playlist = await playlistsStore.createPlaylist(name);
      await playlistsStore.updatePlaylistSpec(playlist.id, `folder:="${escapedPath}"`);
      navigationStore.viewPlaylist(playlist.id);
    } catch (err) {
      console.error("Failed to create smart playlist from folder:", err);
    }
  }
</script>

<div class="space-y-2">
  {#each collectionStore.directories as dir}
    <div
      class="flex items-center justify-between bg-brand-main border border-brand-border/60 rounded-xl p-4 hover:border-brand-border transition-colors"
    >
      <div class="min-w-0 flex-1 space-y-1">
        <div class="flex items-center gap-2.5 min-w-0">
          <LibraryBadge directory={dir} size="sm" />
          <p class="text-xs text-brand-text-secondary truncate" title={displayPath(dir.path)}>
            {displayPath(dir.path)}
          </p>
        </div>
        <p
          class="text-xs {dir.is_available === false
            ? 'text-brand-text-primary'
            : 'text-brand-text-secondary'}"
        >
          {#if dir.is_available === false}
            <span class="flex items-center gap-1">
              <AlertTriangle class="w-3 h-3" />
              {i18n.t("settings.folderItemUnavailable", {}, "Unavailable (drive disconnected?)")}
              <LinkButton
                tone="accent"
                onclick={() => handleLocateDirectory(dir.path)}
                class="ms-1.5 font-medium"
              >
                {i18n.t("settings.folderLocate")}
              </LinkButton>
            </span>
          {:else}
            {collectionStore.watchFoldersRealtime
              ? i18n.t("settings.folderItemRecursive")
              : i18n.t("settings.folderItemRecursiveWatchOff")}
          {/if}
        </p>
      </div>
      <div class="flex items-center gap-1.5 shrink-0 ms-3">
        <IconActionButton
          title={i18n.t("settings.folderSyncNowHint")}
          disabled={collectionStore.isScanning}
          onclick={() => collectionStore.startScan(false)}
          size="md"
        >
          {#snippet icon()}
            {#if collectionStore.isScanning}
              <LoaderCircle class="w-4 h-4 animate-spin text-brand-accent-text" />
            {:else}
              <RefreshCw class="w-4 h-4 text-brand-accent-text" />
            {/if}
          {/snippet}
        </IconActionButton>
        <IconActionButton
          title={i18n.t("settings.folderCreatePlaylist", {}, "Create smart playlist from folder")}
          onclick={() => handleCreateFolderPlaylist(dir)}
          size="md"
        >
          {#snippet icon()}<ListMusic class="w-4 h-4 text-brand-accent-text" />{/snippet}
        </IconActionButton>
        <IconActionButton
          title={i18n.t("settings.folderItemEdit", {}, "Edit folder details")}
          onclick={() => (editingDirectory = dir)}
          size="md"
        >
          {#snippet icon()}<Edit3 class="w-4 h-4" />{/snippet}
        </IconActionButton>
        <IconActionButton
          title={i18n.t("settings.folderItemStopWatch")}
          onclick={() => handleRemoveDirectory(dir.path)}
          size="md"
        >
          {#snippet icon()}<Trash2 class="w-4 h-4 text-brand-accent-text" />{/snippet}
        </IconActionButton>
      </div>
    </div>
  {/each}

  {#if collectionStore.directories.length > 0}
    <div class="flex items-center justify-between gap-4 pt-2">
      <div class="flex flex-col gap-0.5 min-w-0">
        <label for="default-library-select" class="text-sm font-medium text-brand-text-primary">
          {i18n.t("settings.defaultLibraryLabel")}
        </label>
        <p class="text-xs text-brand-text-secondary">{i18n.t("settings.defaultLibraryHint")}</p>
        {#if defaultLibraryError}
          <InlineMessage role="alert">{defaultLibraryError}</InlineMessage>
        {/if}
      </div>
      <Select
        id="default-library-select"
        value={hierarchySidecarStore.path ?? ""}
        onchange={(e) => handleDefaultLibraryChange(e.currentTarget)}
        class="shrink-0 max-w-[45%] truncate bg-brand-main border border-brand-border hover:border-brand-accent/60 text-brand-text-primary text-xs rounded-full ps-3.5 pe-8 py-1.5 focus:outline-none focus:border-brand-accent transition-all font-medium"
      >
        <option value="">{i18n.t("settings.defaultLibraryNone")}</option>
        {#each collectionStore.directories as dir (dir.path)}
          <option value={dir.path}>{getDirectoryDisplayName(dir)}</option>
        {/each}
      </Select>
    </div>
  {:else}
    <div
      class="border border-dashed border-brand-border rounded-xl px-6 py-12 text-center text-brand-text-secondary"
    >
      <Folder class="w-12 h-12 mx-auto mb-2 text-brand-text-secondary" />
      <h4 class="font-semibold text-brand-text-primary mb-1">
        {i18n.t("settings.noFoldersTitle")}
      </h4>
      <p class="text-xs text-brand-text-secondary mb-4 text-pretty">
        {i18n.t("settings.noFoldersText")}
      </p>
    </div>
  {/if}

  {#if suggestions.length > 0}
    <div class="pt-3 space-y-2 border-t border-brand-border/60">
      <div class="space-y-0.5">
        <h4 class="text-xs font-semibold text-brand-text-primary">
          {i18n.t("settings.suggestedFoldersTitle")}
        </h4>
        <p class="text-xs text-brand-text-secondary">
          {i18n.t("settings.suggestedFoldersHint")}
        </p>
      </div>
      {#each suggestions as suggestion (suggestion.sourceKey)}
        <div
          class="flex items-center justify-between gap-3 bg-brand-main border border-dashed border-brand-border rounded-xl p-3"
          data-testid="synced-folder-suggestion"
        >
          <div class="min-w-0 flex-1 space-y-0.5">
            <p
              class="text-xs text-brand-text-primary truncate"
              title={displayPath(suggestion.path)}
            >
              {suggestion.nickname || displayPath(suggestion.path)}
            </p>
            <p
              class="text-xs text-brand-text-secondary truncate"
              title={displayPath(suggestion.path)}
            >
              {displayPath(suggestion.path)}{#if suggestion.originDeviceName}
                · {suggestion.originDeviceName}{/if}
            </p>
          </div>
          <div class="flex items-center gap-2 shrink-0">
            <LinkButton
              tone="accent"
              onclick={() => chooseFolderForSuggestion(suggestion.sourceKey)}
              class="text-xs font-medium"
            >
              {i18n.t("settings.suggestedFolderChoose")}
            </LinkButton>
            <LinkButton
              onclick={() => dismissSuggestion(suggestion.sourceKey)}
              class="text-xs text-brand-text-secondary"
            >
              {i18n.t("common.dismiss")}
            </LinkButton>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

{#if editingDirectory}
  <FolderEditModal directory={editingDirectory} onClose={() => (editingDirectory = null)} />
{/if}
