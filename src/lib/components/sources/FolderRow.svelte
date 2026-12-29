<!--
  @component
  One watched folder row (badge, path, status or Locate…, and the sync / smart playlist / edit /
  stop-watching actions) with its edit modal. Shared by Settings → Sources and the Files view header.
-->
<script lang="ts">
  import { confirm } from "@tauri-apps/plugin-dialog";
  import {
    ArrowsClockwiseIcon as RefreshCw,
    CircleNotchIcon as LoaderCircle,
    PencilSimpleIcon as Edit3,
    PlaylistIcon as ListMusic,
    TrashIcon as Trash2,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import { collectionStore } from "../../stores/collection.svelte";
  import { displayPath } from "../../stores/displayPath.svelte";
  import { hierarchySidecarStore } from "../../stores/hierarchySidecar.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import type { MusicDirectory } from "../../types";
  import { getDirectoryDisplayName } from "../../utils/pathUtils";
  import { smartPlaylistFromFolder } from "../files/folderActions";
  import FolderEditModal from "../FolderEditModal.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import LibraryBadge from "../LibraryBadge.svelte";
  import LinkButton from "../LinkButton.svelte";

  let { directory: dir }: { directory: MusicDirectory } = $props();

  let editing = $state(false);

  async function handleRemove() {
    if (await confirm(i18n.t("settings.confirmRemoveFolder", { path: displayPath(dir.path) }))) {
      await collectionStore.removeDirectory(dir.path);
      // Removing the default library's folder unlinks it backend-side.
      await hierarchySidecarStore.refresh().catch(() => {});
    }
  }

  async function handleLocate() {
    if (await collectionStore.relocateDirectoryDialog(dir.path)) {
      // The default library follows its folder to the new location.
      await hierarchySidecarStore.refresh().catch(() => {});
    }
  }
</script>

<div
  class="flex items-center justify-between bg-brand-main border border-brand-border/60 rounded-xl p-4 hover:border-brand-border transition-colors"
  data-testid="folder-source-row"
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
          <LinkButton tone="accent" onclick={handleLocate} class="ms-1.5 font-medium">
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
      onclick={() =>
        smartPlaylistFromFolder({ kind: "folder", id: dir.id }, [], getDirectoryDisplayName(dir))}
      size="md"
    >
      {#snippet icon()}<ListMusic class="w-4 h-4 text-brand-accent-text" />{/snippet}
    </IconActionButton>
    <IconActionButton
      title={i18n.t("settings.folderItemEdit", {}, "Edit folder details")}
      onclick={() => (editing = true)}
      size="md"
    >
      {#snippet icon()}<Edit3 class="w-4 h-4" />{/snippet}
    </IconActionButton>
    <IconActionButton
      title={i18n.t("settings.folderItemStopWatch")}
      onclick={handleRemove}
      size="md"
    >
      {#snippet icon()}<Trash2 class="w-4 h-4 text-brand-accent-text" />{/snippet}
    </IconActionButton>
  </div>
</div>

{#if editing}
  <FolderEditModal directory={dir} onClose={() => (editing = false)} />
{/if}
