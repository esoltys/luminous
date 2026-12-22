<!--
  @component
  Three-step setup walkthrough shown after enabling OneDrive library sync on a PC
  when the app folder already holds another PC's data (#2971):
  1. What was found and applied straight away (playlists, stations, pins, settings).
  2. Local folder suggestions and remote servers needing passwords.
  3. Explanation of background matching, live hashing progress, and waiting song count.
-->
<script lang="ts">
  import { displayPath } from "../../stores/displayPath.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, untrack } from "svelte";
  import {
    CheckCircleIcon as CheckCircle,
    CircleNotchIcon as LoaderCircle,
    FolderIcon as Folder,
    KeyIcon as Key,
    PlaylistIcon as ListMusic,
    PushPinIcon as Pin,
    RadioIcon as Radio,
  } from "phosphor-svelte";
  import { collectionStore } from "../../stores/collection.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import {
    onedriveStore,
    type ServerNeedingPassword,
    type SyncSetupSummary,
  } from "../../stores/onedrive.svelte";
  import { syncKeyHashStore } from "../../stores/syncKeyHash.svelte";
  import type { SubsonicServer, WebDavServer } from "../../types";
  import { formatNumber } from "../../utils/formatters";
  import Button from "../Button.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Modal from "../Modal.svelte";
  import SubsonicModal from "../SubsonicModal.svelte";
  import WebDavModal from "../WebDavModal.svelte";

  const TOTAL_STEPS = 3;

  let {
    onClose,
    summaryOverride = undefined,
    initialStep = 0,
  }: {
    onClose: () => void;
    summaryOverride?: SyncSetupSummary | null;
    initialStep?: 0 | 1 | 2;
  } = $props();

  let step = $state<0 | 1 | 2>(untrack(() => initialStep));

  let editingWebdav = $state<WebDavServer | null>(null);
  let editingSubsonic = $state<SubsonicServer | null>(null);

  const summary = $derived(
    summaryOverride !== undefined ? summaryOverride : onedriveStore.syncSetupSummary,
  );
  const suggestedFolders = $derived(summary?.suggestedFolders ?? []);
  const serversNeedingPassword = $derived(summary?.serversNeedingPassword ?? []);
  const waitingSongsCount = $derived(summary?.waitingSongsCount ?? 0);

  const hashTotal = $derived(Math.max(syncKeyHashStore.total, syncKeyHashStore.remaining));
  const hashCompleted = $derived(hashTotal - syncKeyHashStore.remaining);
  const hashPercent = $derived(hashTotal > 0 ? Math.floor((hashCompleted / hashTotal) * 100) : 0);

  const stepTitle = $derived.by(() => {
    if (step === 0) return i18n.t("onedrive.walkthroughStep1Title");
    if (step === 1) return i18n.t("onedrive.walkthroughStep2Title");
    return i18n.t("onedrive.walkthroughStep3Title");
  });

  async function refreshSummary() {
    if (summaryOverride !== undefined) return;
    await onedriveStore.refreshSyncSetupSummary();
  }

  async function dismissFolder(sourceKey: string) {
    try {
      await invoke("sync_dismiss_suggested_folder", { sourceKey });
      await refreshSummary();
    } catch (err) {
      console.error("Failed to dismiss suggested folder:", err);
    }
  }

  async function chooseFolderForSuggestion(sourceKey: string) {
    const added = await collectionStore.addDirectoryDialog();
    if (added) {
      await dismissFolder(sourceKey);
    }
  }

  async function addFolderManually() {
    const added = await collectionStore.addDirectoryDialog();
    if (added) {
      await refreshSummary();
    }
  }

  async function openServerPassword(server: ServerNeedingPassword) {
    try {
      if (server.kind === "webdav") {
        const list = await invoke<WebDavServer[]>("list_webdav_servers");
        const found = list.find((s) => s.id === server.id) ?? null;
        if (found) editingWebdav = found;
      } else {
        const list = await invoke<SubsonicServer[]>("list_subsonic_servers");
        const found = list.find((s) => s.id === server.id) ?? null;
        if (found) editingSubsonic = found;
      }
    } catch (err) {
      console.error("Failed to load remote server:", err);
    }
  }

  function handleServerSaved() {
    editingWebdav = null;
    editingSubsonic = null;
    void refreshSummary();
  }

  function nextStep() {
    if (step === 0) step = 1;
    else if (step === 1) step = 2;
    else onClose();
  }

  function prevStep() {
    if (step === 2) step = 1;
    else if (step === 1) step = 0;
  }

  onMount(() => {
    void syncKeyHashStore.init();
    if (summaryOverride === undefined) {
      void onedriveStore.refreshSyncSetupSummary();
    }
    let unlisten: (() => void) | undefined;
    listen("music-sources-changed", () => {
      void refreshSummary();
    }).then((fn) => (unlisten = fn));
    return () => unlisten?.();
  });
</script>

<Modal
  {onClose}
  size="lg"
  title={i18n.t("onedrive.walkthroughTitle")}
  subtitle={i18n.t("onedrive.walkthroughStepCounter", {
    current: String(step + 1),
    total: String(TOTAL_STEPS),
  })}
>
  <div class="p-6 flex flex-col gap-5 overflow-y-auto min-h-0 flex-1">
    <div class="flex items-center gap-1.5" role="presentation">
      {#each [0, 1, 2] as idx (idx)}
        <span
          class="h-1.5 flex-1 rounded-full transition-colors {idx <= step
            ? 'bg-brand-accent'
            : 'bg-brand-border/60'}"
        ></span>
      {/each}
    </div>

    <div class="space-y-1">
      <h3 class="text-sm font-semibold text-brand-text-primary">{stepTitle}</h3>
      {#if step === 0}
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("onedrive.walkthroughStep1Body")}
        </p>
      {:else if step === 1}
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("onedrive.walkthroughStep2Body")}
        </p>
      {:else}
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("onedrive.walkthroughStep3Body")}
        </p>
      {/if}
    </div>

    {#if step === 0}
      {#if onedriveStore.syncing}
        <div
          class="flex items-center gap-2 text-xs text-brand-text-secondary bg-brand-main border border-brand-border/60 rounded-xl p-4"
          role="status"
          aria-live="polite"
        >
          <LoaderCircle class="w-4 h-4 animate-spin text-brand-accent-text shrink-0" />
          <span>{i18n.t("onedrive.walkthroughChecking")}</span>
        </div>
      {:else if summary}
        <div class="grid grid-cols-3 gap-3" data-testid="walkthrough-summary-counts">
          <div
            class="flex flex-col gap-1 bg-brand-main border border-brand-border/60 rounded-xl p-3.5"
          >
            <ListMusic class="w-4 h-4 text-brand-accent-text" aria-hidden="true" />
            <span class="text-lg font-semibold text-brand-text-primary tabular-nums">
              {formatNumber(summary.playlistsCount)}
            </span>
            <span class="text-xs text-brand-text-secondary">
              {i18n.t("onedrive.walkthroughPlaylistsLabel")}
            </span>
          </div>
          <div
            class="flex flex-col gap-1 bg-brand-main border border-brand-border/60 rounded-xl p-3.5"
          >
            <Radio class="w-4 h-4 text-brand-accent-text" aria-hidden="true" />
            <span class="text-lg font-semibold text-brand-text-primary tabular-nums">
              {formatNumber(summary.stationsCount)}
            </span>
            <span class="text-xs text-brand-text-secondary">
              {i18n.t("onedrive.walkthroughStationsLabel")}
            </span>
          </div>
          <div
            class="flex flex-col gap-1 bg-brand-main border border-brand-border/60 rounded-xl p-3.5"
          >
            <Pin class="w-4 h-4 text-brand-accent-text" aria-hidden="true" />
            <span class="text-lg font-semibold text-brand-text-primary tabular-nums">
              {formatNumber(summary.pinsCount)}
            </span>
            <span class="text-xs text-brand-text-secondary">
              {i18n.t("onedrive.walkthroughPinsLabel")}
            </span>
          </div>
        </div>
        <div class="flex items-start gap-2 text-xs text-brand-text-secondary leading-relaxed">
          <CheckCircle class="w-4 h-4 text-brand-accent-text shrink-0 mt-0.5" aria-hidden="true" />
          <span>{i18n.t("onedrive.walkthroughAppliedImmediately")}</span>
        </div>
      {/if}
    {:else if step === 1}
      <div class="flex flex-col gap-4">
        <div class="space-y-2">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-medium text-brand-text-primary">
              {i18n.t("onedrive.walkthroughFoldersHeading")}
            </span>
            <LinkButton tone="accent" onclick={addFolderManually} class="text-xs font-medium">
              {i18n.t("onedrive.walkthroughAddFolder")}
            </LinkButton>
          </div>
          {#if suggestedFolders.length > 0}
            <div class="space-y-2">
              {#each suggestedFolders as folder (folder.sourceKey)}
                <div
                  class="flex items-center justify-between gap-3 bg-brand-main border border-dashed border-brand-border rounded-xl p-3"
                  data-testid="walkthrough-suggested-folder"
                >
                  <div class="flex items-start gap-2.5 min-w-0 flex-1">
                    <Folder
                      class="w-4 h-4 text-brand-accent-text shrink-0 mt-0.5"
                      aria-hidden="true"
                    />
                    <div class="min-w-0 space-y-0.5">
                      <p class="text-xs font-medium text-brand-text-primary truncate">
                        {folder.nickname || displayPath(folder.path)}
                      </p>
                      <p
                        class="text-[11px] text-brand-text-secondary truncate"
                        title={displayPath(folder.path)}
                      >
                        {displayPath(
                          folder.path,
                        )}{#if folder.originDeviceName}{" · "}{folder.originDeviceName}{/if}
                      </p>
                    </div>
                  </div>
                  <div class="flex items-center gap-2 shrink-0">
                    <Button
                      variant="secondary"
                      size="sm"
                      onclick={() => chooseFolderForSuggestion(folder.sourceKey)}
                    >
                      {i18n.t("onedrive.walkthroughChooseFolder")}
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() => dismissFolder(folder.sourceKey)}
                    >
                      {i18n.t("onedrive.walkthroughSkipItem")}
                    </Button>
                  </div>
                </div>
              {/each}
            </div>
          {:else}
            <p
              class="text-xs text-brand-text-secondary bg-brand-main border border-brand-border/60 rounded-xl p-3"
            >
              {i18n.t("onedrive.walkthroughNoSuggestedFolders")}
            </p>
          {/if}
        </div>

        {#if serversNeedingPassword.length > 0}
          <div class="space-y-2">
            <span class="text-xs font-medium text-brand-text-primary">
              {i18n.t("onedrive.walkthroughServersHeading")}
            </span>
            <div class="space-y-2">
              {#each serversNeedingPassword as server (`${server.kind}-${server.id}`)}
                <div
                  class="flex items-center justify-between gap-3 bg-brand-main border border-brand-border/60 rounded-xl p-3"
                  data-testid="walkthrough-server-password"
                >
                  <div class="flex items-start gap-2.5 min-w-0 flex-1">
                    <Key
                      class="w-4 h-4 text-brand-accent-text shrink-0 mt-0.5"
                      aria-hidden="true"
                    />
                    <div class="min-w-0 space-y-0.5">
                      <p class="text-xs font-medium text-brand-text-primary truncate">
                        {server.name}
                      </p>
                      <p class="text-[11px] text-brand-text-secondary truncate" title={server.url}>
                        {server.url}
                      </p>
                    </div>
                  </div>
                  <Button
                    variant="secondary"
                    size="sm"
                    onclick={() => openServerPassword(server)}
                    class="shrink-0"
                  >
                    {i18n.t("settings.remoteEnterPassword")}
                  </Button>
                </div>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <div class="flex flex-col gap-3">
        {#if hashTotal > 0}
          <div
            class="bg-brand-main border border-brand-border/60 rounded-xl p-4 space-y-2"
            data-testid="walkthrough-match-progress"
          >
            <div
              role="progressbar"
              aria-label={i18n.t("onedrive.walkthroughMatchProgressLabel")}
              aria-valuenow={hashCompleted}
              aria-valuemin={0}
              aria-valuemax={hashTotal}
              class="w-full bg-brand-sidebar rounded-full h-2 overflow-hidden border border-brand-border/40"
            >
              <div
                class="bg-brand-accent h-2 rounded-full transition-[width] duration-300"
                style="width: {hashPercent}%"
              ></div>
            </div>
            <div class="flex flex-wrap justify-between gap-2 text-xs text-brand-text-secondary">
              <span>
                {i18n.t("settings.backgroundTaskProgress", {
                  completed: formatNumber(hashCompleted),
                  total: formatNumber(hashTotal),
                  percent: String(hashPercent),
                })}
              </span>
              {#if syncKeyHashStore.remaining > 0}
                <span>
                  {i18n.plural("settings.backgroundTaskRemaining", syncKeyHashStore.remaining, {
                    count: formatNumber(syncKeyHashStore.remaining),
                  })}
                </span>
              {/if}
            </div>
          </div>
        {:else}
          <p
            class="text-xs text-brand-text-secondary bg-brand-main border border-brand-border/60 rounded-xl p-4"
          >
            {i18n.t("onedrive.walkthroughNoMatchingYet")}
          </p>
        {/if}

        {#if waitingSongsCount > 0}
          <p class="text-xs text-brand-text-secondary leading-relaxed">
            {i18n.plural("onedrive.walkthroughWaitingSongs", waitingSongsCount, {
              count: formatNumber(waitingSongsCount),
            })}
          </p>
        {/if}
      </div>
    {/if}
  </div>

  <div
    class="flex items-center justify-between gap-3 px-6 py-4 border-t border-brand-border/60 shrink-0"
  >
    <div>
      {#if step < 2}
        <Button variant="ghost" size="sm" onclick={onClose}>
          {i18n.t("onedrive.walkthroughSkip")}
        </Button>
      {/if}
    </div>
    <div class="flex items-center gap-2">
      {#if step > 0}
        <Button variant="secondary" size="sm" onclick={prevStep}>
          {i18n.t("onedrive.walkthroughBack")}
        </Button>
      {/if}
      <Button variant="primary" size="sm" onclick={nextStep}>
        {step === 2 ? i18n.t("onedrive.walkthroughDone") : i18n.t("onedrive.walkthroughNext")}
      </Button>
    </div>
  </div>
</Modal>

{#if editingWebdav}
  <WebDavModal
    server={editingWebdav}
    onClose={() => (editingWebdav = null)}
    onSaved={handleServerSaved}
  />
{/if}

{#if editingSubsonic}
  <SubsonicModal
    server={editingSubsonic}
    onClose={() => (editingSubsonic = null)}
    onSaved={handleServerSaved}
  />
{/if}
