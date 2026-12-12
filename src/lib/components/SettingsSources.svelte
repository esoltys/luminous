<!--
  @component
  Settings → Sources: an overview of the library sources (watched folders, remote WebDAV, media
  servers) as cards with a one-line status; each opens its list in a detail modal, one at a time.
  Below sit the scanning card (`ScanningSettingsCard`) and the blocked online metadata row.
-->
<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { loudnessStore } from "../stores/loudness.svelte";
  import { musicalAnalysisStore } from "../stores/musicalAnalysis.svelte";
  import { onMount } from "svelte";
  import { hierarchySidecarStore } from "../stores/hierarchySidecar.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import Button from "./Button.svelte";
  import ScanningSettingsCard from "./ScanningSettingsCard.svelte";
  import BlockedMetadataModal from "./BlockedMetadataModal.svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import FolderListPanel from "./sources/FolderListPanel.svelte";
  import RemoteServersPanel from "./sources/RemoteServersPanel.svelte";
  import { RemoteSourceList } from "./sources/remoteSources.svelte";
  import { folderSourcesStatus, remoteSourcesStatus } from "./sources/sourceStatus";
  import type { SettingsCardStatus } from "./settingsCards";
  import {
    FolderIcon as Folder,
    PulseIcon as Activity,
    CloudIcon as Cloud,
    HardDrivesIcon as HardDrives,
    ProhibitIcon as Prohibit,
  } from "phosphor-svelte";
  import Plus from "./PlusIcon.svelte";

  type SourceId = "folders" | "webdav" | "subsonic";

  /** One open detail modal at a time; child dialogs open on top of it. */
  let openId = $state<SourceId | null>(null);

  const webdav = new RemoteSourceList("webdav");
  const subsonic = new RemoteSourceList("subsonic");

  const t = (key: string, params?: Record<string, string>) => i18n.t(key, params ?? {});
  const plural = (key: string, count: number) => i18n.plural(key, count);

  const folderStatus = $derived(
    folderSourcesStatus(t, plural, {
      total: collectionStore.directories.length,
      unavailable: collectionStore.directories.filter((d) => d.is_available === false).length,
      scanning: collectionStore.isScanning,
    }),
  );
  const remoteStatus = (list: RemoteSourceList): SettingsCardStatus =>
    remoteSourcesStatus(t, plural, {
      total: list.servers.length,
      unavailable: list.unreachableCount,
      syncing: list.anySyncing,
    });
  const webdavStatus = $derived(remoteStatus(webdav));
  const subsonicStatus = $derived(remoteStatus(subsonic));

  const cards = $derived([
    {
      id: "folders" as const,
      title: i18n.t("settings.watchedFoldersTitle"),
      blurb: i18n.t("settingsCards.blurbFolders"),
      status: folderStatus,
      addLabel: i18n.t("settings.addFolder"),
    },
    {
      id: "webdav" as const,
      title: i18n.t("settings.webdavTitle"),
      blurb: i18n.t("settingsCards.blurbWebdav"),
      status: webdavStatus,
      addLabel: i18n.t("settings.addWebdavServerBtn"),
    },
    {
      id: "subsonic" as const,
      title: i18n.t("settings.subsonicTitle"),
      blurb: i18n.t("settingsCards.blurbSubsonic"),
      status: subsonicStatus,
      addLabel: i18n.t("settings.addSubsonicServerBtn"),
    },
  ]);
  const openCard = $derived(cards.find((card) => card.id === openId) ?? null);

  function addSource(id: SourceId) {
    if (id === "folders") collectionStore.addDirectoryDialog();
    else (id === "webdav" ? webdav : subsonic).openAdd();
  }

  let showBlockedMetadataModal = $state(false);

  onMount(() => {
    loudnessStore.init();
    musicalAnalysisStore.init();
    webdav.load();
    subsonic.load();
    hierarchySidecarStore
      .refresh()
      .catch((e) => console.error("Failed to load the default library:", e));
  });
</script>

{#if (loudnessStore.enabled && loudnessStore.analysisRemaining > 0) || (prefs.detectTempoAndKey && musicalAnalysisStore.remaining > 0)}
  <div class="space-y-3">
    {#if loudnessStore.enabled && loudnessStore.analysisRemaining > 0}
      <div
        class="flex items-center gap-2.5 bg-brand-accent/10 border border-brand-accent/30 rounded-xl px-4 py-2.5 text-xs text-brand-text-secondary"
      >
        <Activity class="w-4 h-4 text-brand-accent-text shrink-0" />
        <span>
          {i18n.plural("settings.loudnessAnalysisActive", loudnessStore.analysisRemaining)}
        </span>
      </div>
    {/if}

    {#if prefs.detectTempoAndKey && musicalAnalysisStore.remaining > 0}
      <div
        class="flex items-center gap-2.5 bg-brand-accent/10 border border-brand-accent/30 rounded-xl px-4 py-2.5 text-xs text-brand-text-secondary"
      >
        <Activity class="w-4 h-4 text-brand-accent-text shrink-0" />
        <span>{i18n.plural("settings.musicalAnalysisActive", musicalAnalysisStore.remaining)}</span>
      </div>
    {/if}
  </div>
{/if}

<section class="space-y-3">
  <div class="space-y-1">
    <h3 class="font-bold text-sm text-brand-text-primary">
      {i18n.t("settingsCards.librarySourcesTitle")}
    </h3>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settingsCards.librarySourcesHint")}
    </p>
  </div>
  <div class="settings-card-grid">
    {#each cards as card (card.id)}
      <SettingsOverviewCard
        title={card.title}
        blurb={card.blurb}
        status={card.status}
        onclick={() => (openId = card.id)}
      >
        {#snippet icon()}
          {@render sourceIcon(card.id, "w-5 h-5 text-brand-accent-text")}
        {/snippet}
      </SettingsOverviewCard>
    {/each}
  </div>
</section>

{#snippet sourceIcon(id: SourceId, cls: string)}
  {#if id === "folders"}
    <Folder class={cls} />
  {:else if id === "webdav"}
    <Cloud class={cls} />
  {:else}
    <HardDrives class={cls} />
  {/if}
{/snippet}

{#if openCard}
  <SettingsDetailModal
    title={openCard.title}
    status={openCard.status}
    size="xl"
    onClose={() => (openId = null)}
  >
    {#snippet icon()}
      {@render sourceIcon(openCard.id, "w-5 h-5 text-brand-accent-text")}
    {/snippet}
    {#snippet headerActions()}
      <Button onclick={() => addSource(openCard.id)} variant="accent-soft" size="sm">
        <Plus class="w-4 h-4" />
        {openCard.addLabel}
      </Button>
    {/snippet}
    {#if openCard.id === "folders"}
      <FolderListPanel />
    {:else}
      <RemoteServersPanel list={openCard.id === "webdav" ? webdav : subsonic} />
    {/if}
  </SettingsDetailModal>
{/if}

<ScanningSettingsCard />

<div class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 space-y-4">
  <div class="flex items-center justify-between gap-4">
    <div class="flex items-center gap-3 min-w-0">
      <div
        class="w-9 h-9 rounded-xl bg-brand-main border border-brand-border flex items-center justify-center shrink-0"
      >
        <Prohibit class="w-4 h-4 text-brand-accent-text" />
      </div>
      <div class="flex flex-col gap-0.5 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("settings.blockedMetadataTitle", {}, "Blocked online metadata")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed text-pretty">
          {i18n.t(
            "settings.blockedMetadataSubtitle",
            {},
            "Online matches you previously rejected. Unblocking allows the engine to associate them again.",
          )}
        </p>
      </div>
    </div>
    <Button
      onclick={() => {
        showBlockedMetadataModal = true;
      }}
      variant="secondary"
      size="sm"
    >
      {i18n.t("settings.manageBlockedMetadataBtn", {}, "Manage blocklist…")}
    </Button>
  </div>
</div>

{#if showBlockedMetadataModal}
  <BlockedMetadataModal
    onClose={() => {
      showBlockedMetadataModal = false;
    }}
  />
{/if}
