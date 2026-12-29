<!--
  @component
  The body of the Remote WebDAV and Media servers detail modals: the sync feedback line, one row per
  server (badge, address, status, next sync, sync / edit / remove) and the empty state. Both kinds
  share it; the `RemoteSourceList` supplies the data and picks the add/edit dialog.
-->
<script lang="ts">
  import { CloudIcon as Cloud } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import XIcon from "../XIcon.svelte";
  import RemoteServerDialog from "./RemoteServerDialog.svelte";
  import RemoteServerRow from "./RemoteServerRow.svelte";
  import type { RemoteSourceList } from "./remoteSources.svelte";

  let { list }: { list: RemoteSourceList } = $props();

  const isWebdav = $derived(list.kind === "webdav");
  const labels = $derived({
    emptyTitle: i18n.t(
      isWebdav ? "settings.webdavNoServersTitle" : "settings.subsonicNoServersTitle",
    ),
    emptyText: i18n.t(isWebdav ? "settings.webdavNoServersText" : "settings.subsonicNoServersText"),
  });
</script>

<div class="flex flex-col gap-3">
  {#if list.feedback}
    <div
      class="p-3 bg-brand-main border border-brand-border rounded-xl text-xs text-brand-text-secondary flex items-center justify-between"
    >
      <span>{list.feedback}</span>
      <IconActionButton
        variant="ghost"
        size="sm"
        onclick={() => list.dismissFeedback()}
        title={i18n.t("common.close")}
        class="ms-2"
      >
        {#snippet icon()}<XIcon class="w-3.5 h-3.5" />{/snippet}
      </IconActionButton>
    </div>
  {/if}

  <div class="space-y-2">
    {#each list.servers as server (server.id)}
      <RemoteServerRow {list} {server} />
    {/each}

    {#if list.servers.length === 0}
      <div
        class="border border-dashed border-brand-border rounded-xl px-6 py-8 text-center text-brand-text-secondary"
      >
        <Cloud class="w-10 h-10 mx-auto mb-2 text-brand-text-secondary" />
        <h4 class="font-semibold text-brand-text-primary mb-1 text-xs">{labels.emptyTitle}</h4>
        <p class="text-xs text-brand-text-secondary text-pretty">{labels.emptyText}</p>
      </div>
    {/if}
  </div>
</div>

<RemoteServerDialog {list} />
