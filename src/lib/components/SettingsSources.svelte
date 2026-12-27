<!--
  @component
  Settings → Sources: an overview of the library sources (watched folders, remote WebDAV, media
  servers, OneDrive) as cards with a one-line status; each opens its list in a detail modal, one at a time.
  Below sits the scanning card (`ScanningSettingsCard`).
-->
<script lang="ts">
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { loudnessStore } from "../stores/loudness.svelte";
  import { musicalAnalysisStore } from "../stores/musicalAnalysis.svelte";
  import { onedriveStore } from "../stores/onedrive.svelte";
  import { onedriveMusicStore } from "../stores/onedriveMusic.svelte";
  import { syncKeyHashStore } from "../stores/syncKeyHash.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { navigationStore } from "../stores/navigation.svelte";
  import { onMount } from "svelte";
  import { hierarchySidecarStore } from "../stores/hierarchySidecar.svelte";
  import BackgroundTasksCard from "./BackgroundTasksCard.svelte";
  import Button from "./Button.svelte";
  import ScanningSettingsCard from "./ScanningSettingsCard.svelte";
  import SettingsOverviewCard from "./SettingsOverviewCard.svelte";
  import SettingsDetailModal from "./SettingsDetailModal.svelte";
  import FolderListPanel from "./sources/FolderListPanel.svelte";
  import OneDriveMusicPanel from "./sources/OneDriveMusicPanel.svelte";
  import RemoteServersPanel from "./sources/RemoteServersPanel.svelte";
  import { RemoteSourceList } from "./sources/remoteSources.svelte";
  import {
    folderSourcesStatus,
    onedriveSourcesStatus,
    remoteSourcesStatus,
  } from "./sources/sourceStatus";
  import type { SettingsCardStatus } from "./settingsCards";
  import {
    FolderIcon as Folder,
    CloudIcon as Cloud,
    CloudArrowDownIcon as CloudArrowDown,
    HardDrivesIcon as HardDrives,
  } from "phosphor-svelte";
  import Plus from "./PlusIcon.svelte";

  type SourceId = "folders" | "webdav" | "subsonic" | "onedrive";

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
  const onedriveStatus = $derived(
    onedriveSourcesStatus(t, plural, {
      signedIn: onedriveStore.signedIn,
      total: onedriveMusicStore.folders.length,
      syncing: onedriveMusicStore.syncing,
      openSignIn: () => onedriveStore.openPanel(),
    }),
  );

  const cards = $derived([
    {
      id: "folders" as const,
      title: i18n.t("settings.watchedFoldersTitle"),
      blurb: i18n.t("settingsCards.blurbFolders"),
      status: folderStatus,
      badge: i18n.t("settingsCards.accessReadWrite"),
      addLabel: i18n.t("settings.addFolder"),
    },
    {
      id: "webdav" as const,
      title: i18n.t("settings.webdavTitle"),
      blurb: i18n.t("settingsCards.blurbWebdav"),
      status: webdavStatus,
      badge: i18n.t("settingsCards.accessReadOnly"),
      addLabel: i18n.t("settings.addWebdavServerBtn"),
    },
    {
      id: "subsonic" as const,
      title: i18n.t("settings.subsonicTitle"),
      blurb: i18n.t("settingsCards.blurbSubsonic"),
      status: subsonicStatus,
      badge: i18n.t("settingsCards.accessReadOnly"),
      addLabel: i18n.t("settings.addSubsonicServerBtn"),
    },
    {
      id: "onedrive" as const,
      title: i18n.t("settingsCards.onedriveMusicTitle"),
      blurb: i18n.t("settingsCards.blurbOnedriveMusic"),
      status: onedriveStatus,
      badge: i18n.t("settingsCards.accessReadOnly"),
      addLabel: i18n.t("settingsCards.onedriveAddFolder"),
    },
  ]);
  const openCard = $derived(cards.find((card) => card.id === openId) ?? null);

  function addSource(id: SourceId) {
    if (id === "folders") collectionStore.addDirectoryDialog();
    else if (id === "onedrive") onedriveMusicStore.openPicker();
    else (id === "webdav" ? webdav : subsonic).openAdd();
  }

  const SOURCE_TARGETS = {
    folders: "source-folder",
    webdav: "source-webdav",
    subsonic: "source-subsonic",
    onedrive: "source-onedrive",
  } as const;

  /** Loads the servers, then opens whatever a link from elsewhere in the app asked for. */
  function openLinkedSource() {
    for (const [id, target] of Object.entries(SOURCE_TARGETS)) {
      if (navigationStore.consumeSettingsTarget(target)) openId = id as SourceId;
    }
    for (const list of [webdav, subsonic]) {
      void list.load().then(() => {
        const server = list.servers.find((s) =>
          navigationStore.consumeSettingsTarget(`password-${list.kind}-${s.id}`),
        );
        if (!server) return;
        openId = list.kind;
        list.openEdit(server);
      });
    }
  }

  onMount(() => {
    loudnessStore.init();
    musicalAnalysisStore.init();
    syncKeyHashStore.init();
    void onedriveStore.init();
    void onedriveMusicStore.init();
    openLinkedSource();
    hierarchySidecarStore
      .refresh()
      .catch((e) => console.error("Failed to load the default library:", e));
    let unlistenSources: (() => void) | undefined;
    listen("music-sources-changed", () => {
      webdav.load();
      subsonic.load();
      void onedriveMusicStore.init();
    }).then((fn) => (unlistenSources = fn));
    return () => unlistenSources?.();
  });
</script>

<BackgroundTasksCard />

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
        badge={card.badge}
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
  {:else if id === "onedrive"}
    <CloudArrowDown class={cls} />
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
      <Button
        onclick={() => addSource(openCard.id)}
        variant="accent-soft"
        size="sm"
        disabled={openCard.id === "onedrive" && !onedriveStore.signedIn}
      >
        <Plus class="w-4 h-4" />
        {openCard.addLabel}
      </Button>
    {/snippet}
    {#if openCard.id === "folders"}
      <FolderListPanel />
    {:else if openCard.id === "onedrive"}
      <OneDriveMusicPanel />
    {:else}
      <RemoteServersPanel list={openCard.id === "webdav" ? webdav : subsonic} />
    {/if}
  </SettingsDetailModal>
{/if}

<ScanningSettingsCard />
