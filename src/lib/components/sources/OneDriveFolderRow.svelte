<!--
  @component
  One OneDrive music folder row (badge, path, song count, last synced, and scan / smart playlist /
  edit / remove actions) with its edit modal. Shared by Settings → Sources and the Files view header.
-->
<script lang="ts">
  import { confirm } from "@tauri-apps/plugin-dialog";
  import {
    ArrowsClockwiseIcon as RefreshCw,
    CircleNotchIcon as LoaderCircle,
    PencilSimpleIcon as Edit3,
    PlaylistIcon as ListMusic,
    TrashIcon as Trash2,
  } from "phosphor-svelte";
  import { onMount } from "svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import { onedriveMusicStore, type OneDriveMusicFolder } from "../../stores/onedriveMusic.svelte";
  import { formatDateAdded } from "../../utils/date";
  import { smartPlaylistFromFolder } from "../files/folderActions";
  import FolderEditModal from "../FolderEditModal.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import LibraryBadge from "../LibraryBadge.svelte";
  import LinkButton from "../LinkButton.svelte";

  let { folder }: { folder: OneDriveMusicFolder } = $props();

  let editing = $state(false);
  const signedOut = $derived(onedriveStore.statusKnown && !onedriveStore.signedIn);

  onMount(() => {
    if (!onedriveStore.statusKnown) void onedriveStore.init();
  });

  async function remove() {
    const message = i18n.t("settingsCards.onedriveConfirmRemove", { name: folder.name });
    if (await confirm(message)) await onedriveMusicStore.remove(folder);
  }
</script>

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
    {#if signedOut}
      <InlineMessage>
        {i18n.t("settingsCards.onedriveSignInFirst")}
        <LinkButton
          tone="accent"
          class="font-medium ms-1"
          onclick={() => onedriveStore.openPanel()}
        >
          {i18n.t("files.signIn")}
        </LinkButton>
      </InlineMessage>
    {/if}
  </div>
  <div class="flex items-center gap-1.5 shrink-0 ms-3">
    <IconActionButton
      title={i18n.t("settingsCards.onedriveScanNow")}
      disabled={onedriveMusicStore.syncing || signedOut}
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
      title={i18n.t("settings.folderCreatePlaylist", {}, "Create smart playlist from folder")}
      onclick={() =>
        smartPlaylistFromFolder(
          { kind: "onedrive", id: folder.id },
          [],
          folder.nickname?.trim() || folder.name,
        )}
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
      title={i18n.t("settingsCards.onedriveRemoveFolder")}
      onclick={remove}
      size="md"
    >
      {#snippet icon()}<Trash2 class="w-4 h-4 text-brand-accent-text" />{/snippet}
    </IconActionButton>
  </div>
</div>

{#if editing}
  <FolderEditModal
    directory={onedriveMusicStore.badgeOf(folder)}
    onClose={() => (editing = false)}
    onSave={(details) => onedriveMusicStore.updateAppearance(folder, details)}
  />
{/if}
