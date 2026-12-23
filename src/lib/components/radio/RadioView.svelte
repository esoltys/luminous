<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    ArrowClockwiseIcon as RefreshCw,
    WarningCircleIcon as AlertCircle,
    SparkleIcon as Sparkles,
    FolderOpenIcon as FolderInput,
  } from "phosphor-svelte";
  import { fade } from "../../utils/motion";
  import { CONTEXT_MENU_WIDTH_PX } from "../../constants";
  import { formatUpdatedAgo, radioStore } from "../../stores/radio.svelte";
  import { playlistsStore } from "../../stores/playlists.svelte";
  import { navigationStore } from "../../stores/navigation.svelte";
  import { toastStore } from "../../stores/toast.svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { showError } from "../../utils/actionError";
  import CollectionHeader from "../CollectionHeader.svelte";
  import MoreIcon from "../MoreIcon.svelte";
  import Plus from "../PlusIcon.svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";
  import ContextMenuDivider from "../ContextMenuDivider.svelte";
  import RadioOptInCard from "./RadioOptInCard.svelte";
  import RadioDiscoverView from "./RadioDiscoverView.svelte";
  import RadioMyStationsView from "./RadioMyStationsView.svelte";
  import AddStationModal from "./AddStationModal.svelte";
  import StationListModal from "./StationListModal.svelte";
  import Button from "../Button.svelte";
  import ErrorWithDetails from "../ErrorWithDetails.svelte";
  import IconActionButton from "../IconActionButton.svelte";

  let overflowButtonEl: HTMLButtonElement | null = $state(null);
  let showOverflowMenu = $state(false);
  let overflowMenuPos = $state({ x: 0, y: 0 });
  let showAddStationModal = $state(false);
  let showStationListModal = $state(false);

  function toggleOverflowMenu() {
    if (showOverflowMenu) {
      showOverflowMenu = false;
      return;
    }
    if (!overflowButtonEl) return;
    const rect = overflowButtonEl.getBoundingClientRect();
    overflowMenuPos = { x: Math.max(8, rect.left), y: rect.bottom + 8 };
    showOverflowMenu = true;
  }

  onMount(() => {
    void radioStore.init();
    return () => {
      radioStore.dispose();
    };
  });

  async function handleCreateManualStationList() {
    try {
      const playlist = await radioStore.createManualStationList(
        i18n.t("radio.untitledStationListName"),
      );
      if (playlist) {
        navigationStore.viewPlaylist(playlist.id);
      }
    } catch (err) {
      showError(i18n.t("actionErrors.createStationList"), err);
    }
  }

  async function handleImportStationList() {
    try {
      const selected = await open({
        multiple: false,
        title: i18n.t("radio.importStationListBtn"),
        filters: [
          {
            name: "Playlists (*.m3u, *.m3u8, *.pls, *.xspf)",
            extensions: ["m3u", "m3u8", "pls", "xspf"],
          },
        ],
      });
      if (selected && typeof selected === "string") {
        await playlistsStore.importPlaylist(selected);
        if (playlistsStore.activePlaylistId !== null) {
          navigationStore.viewPlaylist(playlistsStore.activePlaylistId);
        }
      }
    } catch (err) {
      showError(i18n.t("actionErrors.importStationList"), err);
    }
  }

  const needsOptIn = $derived(!radioStore.status?.optedIn || radioStore.status.stationCount === 0);
  const onMyStations = $derived(radioStore.subView === "my_stations");
  // The station count and index age describe the directory, so only Discover shows them.
  const headerSubtitle = $derived.by(() => {
    if (radioStore.subView !== "discover") return "";
    const count = radioStore.status?.playableStationCount ?? 0;
    const countText =
      count > 0 ? i18n.t("radio.stationCount", { count: count.toLocaleString() }) : "";
    if (radioStore.status?.optedIn && radioStore.isStale && radioStore.status.lastSyncedAt) {
      const ago = formatUpdatedAgo(radioStore.status.lastSyncedAt);
      return countText ? `${countText} · ${ago}` : ago;
    }
    return countText;
  });
</script>

{#snippet discoverToolbar()}
  <Button
    onclick={handleCreateManualStationList}
    variant="primary"
    title={i18n.t("radio.newStationList")}
  >
    <Plus class="w-4 h-4" />
    <span>{i18n.t("radio.newStationList")}</span>
  </Button>
  <Button
    onclick={() => {
      showStationListModal = true;
    }}
    variant="secondary"
    title={i18n.t("radio.newSmartStationList")}
  >
    <Sparkles class="w-4 h-4" />
    <span>{i18n.t("radio.newSmartStationListBtn")}</span>
  </Button>
  <IconActionButton
    bind:buttonEl={overflowButtonEl}
    variant="outlined"
    size="md"
    onclick={toggleOverflowMenu}
    data-testid="radio-overflow-btn"
    title={i18n.t("playlists.moreActionsTooltip")}
    haspopup="menu"
    expanded={showOverflowMenu}
  >
    {#snippet icon()}<MoreIcon class="w-4 h-4" />{/snippet}
  </IconActionButton>
{/snippet}

<div class="@container flex flex-col h-full min-h-0" data-testid="radio-view">
  <CollectionHeader
    title={radioStore.subView === "discover"
      ? i18n.t("radio.discoverTab")
      : i18n.t("radio.myStationsTab")}
    subtitle={headerSubtitle}
    toolbar={radioStore.subView === "discover" && !needsOptIn ? discoverToolbar : undefined}
  />

  <!-- My stations takes Home's spacing, so its scroll area runs edge to edge and pads
       itself; Discover keeps the collection views' inset. -->
  <div class="flex-1 min-h-0 flex flex-col gap-3 {onMyStations ? '' : 'px-6 pt-2 pb-dock'}">
    {#if radioStore.syncError && !needsOptIn}
      <div
        data-testid="radio-offline-banner"
        role="alert"
        class="flex items-center justify-between gap-3 px-3 py-2 {onMyStations
          ? 'mx-6'
          : ''} rounded-xl border border-brand-border bg-brand-sidebar text-xs text-brand-text-primary shrink-0"
      >
        <div class="flex items-center gap-2 min-w-0">
          <AlertCircle class="w-4 h-4 shrink-0 text-brand-text-secondary" />
          <ErrorWithDetails failed={i18n.t("radio.syncFailed")} error={radioStore.syncError} />
        </div>
        <Button
          variant="accent-soft"
          size="sm"
          onclick={() => void radioStore.syncDirectory()}
          class="shrink-0"
        >
          {i18n.t("radio.retryDownload")}
        </Button>
      </div>
    {/if}

    <!-- Body -->
    <div class="flex-1 min-h-0 flex flex-col">
      {#if radioStore.subView === "my_stations"}
        <div class="flex-1 min-h-0 flex flex-col" in:fade={{ duration: 120 }}>
          <RadioMyStationsView />
        </div>
      {:else if needsOptIn}
        <div class="flex-1 min-h-0 overflow-y-auto scroll-layer" in:fade={{ duration: 120 }}>
          <RadioOptInCard
            syncing={radioStore.syncing}
            progress={radioStore.syncProgress}
            error={radioStore.syncError}
            onDownload={() => void radioStore.syncDirectory()}
          />
        </div>
      {:else}
        <div class="flex-1 min-h-0 flex flex-col" in:fade={{ duration: 120 }}>
          <RadioDiscoverView />
        </div>
      {/if}
    </div>
  </div>
</div>

{#if showOverflowMenu}
  <ContextMenu
    x={overflowMenuPos.x}
    y={overflowMenuPos.y}
    onClose={() => {
      showOverflowMenu = false;
    }}
  >
    <ContextMenuItem
      icon={Plus}
      label={i18n.t("radio.addStationMenuItem")}
      onclick={() => {
        showOverflowMenu = false;
        showAddStationModal = true;
      }}
    />
    <ContextMenuItem
      icon={FolderInput}
      label={i18n.t("radio.importStationListMenuItem")}
      onclick={() => {
        showOverflowMenu = false;
        void handleImportStationList();
      }}
    />
    {#if radioStore.status?.optedIn}
      <ContextMenuDivider />
      <ContextMenuItem
        icon={RefreshCw}
        label={radioStore.syncing ? i18n.t("radio.syncingShort") : i18n.t("radio.refreshIndex")}
        disabled={radioStore.syncing}
        onclick={() => {
          showOverflowMenu = false;
          void radioStore.syncDirectory();
        }}
      />
    {/if}
  </ContextMenu>
{/if}

{#if showStationListModal}
  <StationListModal
    onClose={() => {
      showStationListModal = false;
    }}
    onSaved={() => {
      // The new playlist's card lives on My stations.
      radioStore.subView = "my_stations";
    }}
  />
{/if}

{#if showAddStationModal}
  <AddStationModal
    onClose={() => {
      showAddStationModal = false;
    }}
  />
{/if}
