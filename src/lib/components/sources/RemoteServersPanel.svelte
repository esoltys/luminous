<!--
  @component
  The body of the Remote WebDAV and Media servers detail modals: the sync feedback line, one row per
  server (badge, address, status, next sync, sync / edit / remove) and the empty state. Both kinds
  share it; the `RemoteSourceList` supplies the data and picks the add/edit dialog.
-->
<script lang="ts">
  import {
    ArrowsClockwiseIcon as RefreshCw,
    CircleNotchIcon as LoaderCircle,
    CloudIcon as Cloud,
    PencilSimpleIcon as Edit3,
    TrashIcon as Trash2,
    WarningIcon as AlertTriangle,
  } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import LibraryBadge from "../LibraryBadge.svelte";
  import LinkButton from "../LinkButton.svelte";
  import SubsonicModal from "../SubsonicModal.svelte";
  import WebDavModal from "../WebDavModal.svelte";
  import XIcon from "../XIcon.svelte";
  import type { RemoteSourceList } from "./remoteSources.svelte";
  import type { SubsonicServer, WebDavServer } from "../../types";

  let { list }: { list: RemoteSourceList } = $props();

  const isWebdav = $derived(list.kind === "webdav");
  const labels = $derived({
    sync: i18n.t("settings.webdavSyncBtn"),
    edit: i18n.t(isWebdav ? "settings.webdavItemEdit" : "settings.subsonicItemEdit"),
    remove: i18n.t(isWebdav ? "settings.removeWebdavServer" : "settings.removeSubsonicServer"),
    emptyTitle: i18n.t(
      isWebdav ? "settings.webdavNoServersTitle" : "settings.subsonicNoServersTitle",
    ),
    emptyText: i18n.t(isWebdav ? "settings.webdavNoServersText" : "settings.subsonicNoServersText"),
  });

  function saved() {
    list.closeDialog();
    list.load();
  }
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
      {@const reachable = list.isReachable(server)}
      {@const syncing = list.isSyncing(server)}
      {@const nextSync = list.nextSyncText(server)}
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
                {i18n.t("settings.remoteNeedsPassword", {}, "Needs password to sync on this PC.")}
                <LinkButton
                  tone="accent"
                  onclick={() => list.openEdit(server)}
                  class="ms-1.5 font-medium"
                >
                  {i18n.t("settings.remoteEnterPassword", {}, "Enter password")}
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

{#if list.dialog}
  {#if isWebdav}
    <WebDavModal
      server={list.dialog.server as WebDavServer | null}
      onClose={() => list.closeDialog()}
      onSaved={saved}
    />
  {:else}
    <SubsonicModal
      server={list.dialog.server as SubsonicServer | null}
      onClose={() => list.closeDialog()}
      onSaved={saved}
    />
  {/if}
{/if}
