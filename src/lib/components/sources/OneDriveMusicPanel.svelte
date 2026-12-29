<!--
  @component
  The body of the OneDrive detail modal: the read-only note, one row per picked folder (path, song
  count, scan and stop-using actions), the scan progress line and the empty or signed-out states.
  The Add folder action sits in the modal header, owned by the page.
-->
<script lang="ts">
  import { CloudIcon as Cloud } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import { navigationStore } from "../../stores/navigation.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import { onedriveMusicStore } from "../../stores/onedriveMusic.svelte";
  import Button from "../Button.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import OneDriveFolderPicker from "./OneDriveFolderPicker.svelte";
  import OneDriveFolderRow from "./OneDriveFolderRow.svelte";

  const progress = $derived(onedriveMusicStore.progress);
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
        <OneDriveFolderRow {folder} />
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

{#if onedriveMusicStore.pickerOpen}
  <OneDriveFolderPicker onClose={() => onedriveMusicStore.closePicker()} />
{/if}
