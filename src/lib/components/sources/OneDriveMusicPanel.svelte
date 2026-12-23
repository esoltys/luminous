<!--
  @component
  The body of the OneDrive detail modal: the read-only note, one row per picked folder (path, song
  count, scan and stop-using actions), the scan progress line and the empty or signed-out states.
  The Add folder action sits in the modal header, owned by the page.
-->
<script lang="ts">
  import { confirm } from "@tauri-apps/plugin-dialog";
  import {
    ArrowsClockwiseIcon as RefreshCw,
    CircleNotchIcon as LoaderCircle,
    CloudIcon as Cloud,
    PencilSimpleIcon as Edit3,
    PlaylistIcon as ListMusic,
    TrashIcon as Trash2,
  } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import { navigationStore } from "../../stores/navigation.svelte";
  import { playlistsStore } from "../../stores/playlists.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import { onedriveMusicStore, type OneDriveMusicFolder } from "../../stores/onedriveMusic.svelte";
  import { formatDateAdded } from "../../utils/date";
  import Button from "../Button.svelte";
  import FolderEditModal from "../FolderEditModal.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import LibraryBadge from "../LibraryBadge.svelte";
  import OneDriveFolderPicker from "./OneDriveFolderPicker.svelte";

  const progress = $derived(onedriveMusicStore.progress);
  let editing = $state<OneDriveMusicFolder | null>(null);

  async function createPlaylist(folder: OneDriveMusicFolder) {
    try {
      const playlist = await playlistsStore.createPlaylist(folder.nickname?.trim() || folder.name);
      await playlistsStore.updatePlaylistSpec(
        playlist.id,
        `onedrive:=${onedriveMusicStore.folderKey(folder)}`,
      );
      navigationStore.viewPlaylist(playlist.id);
    } catch (err) {
      console.error("Failed to create smart playlist from OneDrive folder:", err);
    }
  }

  async function remove(folder: OneDriveMusicFolder) {
    const message = i18n.t("settingsCards.onedriveConfirmRemove", { name: folder.name });
    if (await confirm(message)) await onedriveMusicStore.remove(folder);
  }
</script>

<div class="flex flex-col gap-3">
  <p class="text-xs text-brand-text-secondary text-pretty">
    {i18n.t("settingsCards.onedriveReadOnlyNote")}
  </p>

  {#if onedriveMusicStore.error}
    <InlineMessage role="alert">
      <ErrorWithDetails failed={i18n.t("onedrive.musicFailed")} error={onedriveMusicStore.error} />
    </InlineMessage>
  {/if}

  {#if !onedriveStore.signedIn}
    <div
      class="border border-dashed border-brand-border rounded-xl px-6 py-8 text-center text-brand-text-secondary"
    >
      <Cloud class="w-10 h-10 mx-auto mb-2 text-brand-text-secondary" />
      <p class="text-xs text-brand-text-secondary text-pretty mb-3">
        {i18n.t("settingsCards.onedriveSignedOutText")}
      </p>
      <Button onclick={() => navigationStore.openSettings("integrations")} size="sm">
        {i18n.t("settingsCards.onedriveOpenIntegrations")}
      </Button>
    </div>
  {:else}
    <div class="space-y-2">
      {#each onedriveMusicStore.folders as folder (folder.id)}
        <div
          class="flex items-center justify-between bg-brand-main border border-brand-border/60 rounded-xl p-4 hover:border-brand-border transition-colors"
          data-testid="onedrive-folder-row"
        >
          <div class="min-w-0 flex-1 space-y-1">
            <div class="flex items-center gap-2.5 min-w-0">
              <LibraryBadge directory={onedriveMusicStore.badgeOf(folder)} size="sm" />
              <p class="text-xs text-brand-text-secondary truncate" dir="auto" title={folder.path}>
                {folder.path}
              </p>
            </div>
            <p class="text-xs text-brand-text-secondary">
              {i18n.plural("settingsCards.onedriveSongCount", folder.songCount)}
              {#if folder.lastSyncedAt}
                · {i18n.t("devices.lastSynced", { when: formatDateAdded(folder.lastSyncedAt) })}
              {/if}
            </p>
          </div>
          <div class="flex items-center gap-1.5 shrink-0 ms-3">
            <IconActionButton
              title={i18n.t("settingsCards.onedriveScanNow")}
              disabled={onedriveMusicStore.syncing}
              onclick={() => onedriveMusicStore.syncNow()}
              size="md"
            >
              {#snippet icon()}
                {#if onedriveMusicStore.syncing}
                  <LoaderCircle class="w-4 h-4 animate-spin text-brand-accent-text" />
                {:else}
                  <RefreshCw class="w-4 h-4 text-brand-accent-text" />
                {/if}
              {/snippet}
            </IconActionButton>
            <IconActionButton
              title={i18n.t(
                "settings.folderCreatePlaylist",
                {},
                "Create smart playlist from folder",
              )}
              onclick={() => createPlaylist(folder)}
              size="md"
            >
              {#snippet icon()}<ListMusic class="w-4 h-4 text-brand-accent-text" />{/snippet}
            </IconActionButton>
            <IconActionButton
              title={i18n.t("settings.folderItemEdit", {}, "Edit folder details")}
              onclick={() => (editing = folder)}
              size="md"
            >
              {#snippet icon()}<Edit3 class="w-4 h-4" />{/snippet}
            </IconActionButton>
            <IconActionButton
              title={i18n.t("settingsCards.onedriveRemoveFolder")}
              onclick={() => remove(folder)}
              size="md"
            >
              {#snippet icon()}<Trash2 class="w-4 h-4 text-brand-accent-text" />{/snippet}
            </IconActionButton>
          </div>
        </div>
      {/each}

      {#if onedriveMusicStore.syncing}
        <p class="text-xs text-brand-text-secondary" role="status">
          {#if progress && progress.toRead > 0}
            {i18n.t("settingsCards.onedriveScanProgress", {
              read: String(progress.read),
              total: String(progress.toRead),
            })}
          {:else}
            {i18n.t("settingsCards.onedriveListingFolders")}
          {/if}
        </p>
      {/if}

      {#if !onedriveMusicStore.syncing && onedriveMusicStore.unreadableFiles > 0}
        <InlineMessage size="compact">
          {i18n.plural("settingsCards.onedriveReadErrors", onedriveMusicStore.unreadableFiles)}
        </InlineMessage>
      {/if}

      {#if onedriveMusicStore.folders.length === 0}
        <div
          class="border border-dashed border-brand-border rounded-xl px-6 py-8 text-center text-brand-text-secondary"
        >
          <Cloud class="w-10 h-10 mx-auto mb-2 text-brand-text-secondary" />
          <h4 class="font-semibold text-brand-text-primary mb-1 text-xs">
            {i18n.t("settingsCards.onedriveEmptyTitle")}
          </h4>
          <p class="text-xs text-brand-text-secondary text-pretty">
            {i18n.t("settingsCards.onedriveEmptyText")}
          </p>
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if editing}
  <FolderEditModal
    directory={onedriveMusicStore.badgeOf(editing)}
    onClose={() => (editing = null)}
    onSave={(details) => onedriveMusicStore.updateAppearance(editing!, details)}
  />
{/if}

{#if onedriveMusicStore.pickerOpen}
  <OneDriveFolderPicker onClose={() => onedriveMusicStore.closePicker()} />
{/if}
