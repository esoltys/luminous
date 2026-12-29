<!--
  @component
  One Remote WebDAV or Media server row (badge, address, status, next sync, and sync / edit /
  remove actions). Shared by Settings → Sources (`RemoteServersPanel`) and the Files view header
  (`SourceSettingsCard`).
-->
<script lang="ts">
  import {
    ArrowsClockwiseIcon as RefreshCw,
    CircleNotchIcon as LoaderCircle,
    PencilSimpleIcon as Edit3,
    TrashIcon as Trash2,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import LibraryBadge from "../LibraryBadge.svelte";
  import LinkButton from "../LinkButton.svelte";
  import type { RemoteServer, RemoteSourceList } from "./remoteSources.svelte";

  let { list, server }: { list: RemoteSourceList; server: RemoteServer } = $props();

  const isWebdav = $derived(list.kind === "webdav");
  const reachable = $derived(list.isReachable(server));
  const syncing = $derived(list.isSyncing(server));
  const nextSync = $derived(list.nextSyncText(server));
  const labels = $derived({
    sync: i18n.t("settings.webdavSyncBtn"),
    edit: i18n.t(isWebdav ? "settings.webdavItemEdit" : "settings.subsonicItemEdit"),
    remove: i18n.t(isWebdav ? "settings.removeWebdavServer" : "settings.removeSubsonicServer"),
  });
</script>

<div
  class="flex items-center justify-between bg-brand-main border border-brand-border/60 rounded-xl p-4 hover:border-brand-border transition-colors"
  data-testid="{list.kind}-server-row"
>
  <div class="min-w-0 flex-1 space-y-1">
    <div class="flex items-center gap-2.5 min-w-0">
      <LibraryBadge directory={list.badge(server)} size="sm" />
      <p class="text-xs text-brand-text-secondary truncate" title={list.label(server)}>
        {list.label(server)}
      </p>
    </div>
    <p
      class="text-xs {reachable && !server.needsPassword
        ? 'text-brand-text-secondary'
        : 'text-brand-text-primary'}"
    >
      {#if server.needsPassword}
        <span class="flex items-center gap-1">
          <AlertTriangle class="w-3 h-3" />
          {i18n.t("settings.remoteNeedsPassword")}
          <LinkButton
            tone="accent"
            onclick={() => list.openEdit(server)}
            class="ms-1.5 font-medium"
          >
            {i18n.t("settings.remoteEnterPassword")}
          </LinkButton>
        </span>
      {:else if !reachable}
        <span class="flex items-center gap-1">
          <AlertTriangle class="w-3 h-3" />
          {i18n.t("settings.webdavStatusDisconnected")}
        </span>
      {:else}
        <span class="flex items-center gap-1">
          {#if syncing}
            <LoaderCircle class="w-3 h-3 animate-spin text-brand-accent-text" />
          {/if}
          {list.statusText(server)}
        </span>
      {/if}
    </p>
    {#if nextSync}
      <p class="text-xs text-brand-text-secondary">{nextSync}</p>
    {/if}
  </div>

  <div class="flex items-center gap-1.5 shrink-0 ms-3">
    <IconActionButton
      title={labels.sync}
      disabled={syncing || Boolean(server.needsPassword)}
      onclick={() => list.sync(server)}
      size="md"
    >
      {#snippet icon()}
        {#if syncing}
          <LoaderCircle class="w-4 h-4 animate-spin text-brand-accent-text" />
        {:else}
          <RefreshCw class="w-4 h-4 text-brand-accent-text" />
        {/if}
      {/snippet}
    </IconActionButton>
    <IconActionButton title={labels.edit} onclick={() => list.openEdit(server)} size="md">
      {#snippet icon()}<Edit3 class="w-4 h-4" />{/snippet}
    </IconActionButton>
    <IconActionButton title={labels.remove} onclick={() => list.remove(server)} size="md">
      {#snippet icon()}<Trash2 class="w-4 h-4 text-brand-accent-text" />{/snippet}
    </IconActionButton>
  </div>
</div>
