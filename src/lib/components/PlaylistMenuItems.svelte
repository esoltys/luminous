<!--
  @component
  Shared playlist menu items rendered inside `<ContextMenu>` by both
  `PlaylistCardContextMenu.svelte` (`mode="context"`) and `PlaylistView.svelte`'s
  overflow menu (`mode="overflow"`).

  Owns the canonical item order, divider grouping, i18n labels, capability gating via
  `getPlaylistCapabilities(playlist)`, and default playlist action dispatchers.
  Callbacks that may open a sibling modal in a card context menu (`onShare`, `onExport`,
  `onDelete`, and `onEditDefinition` for station lists) do not call `onClose()` so the
  host can hide `<ContextMenu>` while keeping the modal mounted.
-->
<script lang="ts">
  import {
    PlayIcon as Play,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    ShareNetworkIcon as Share,
    ArrowCounterClockwiseIcon as RotateCcw,
    ArrowClockwiseIcon as RotateCw,
    ArrowsClockwiseIcon as RefreshCw,
    PencilSimpleIcon as Pencil,
    UsbIcon as Usb,
    BroadcastIcon as Radio,
    FolderOpenIcon as FolderInput,
    ExportIcon as FileOutput,
    CopyIcon as CopyPlus,
    LinkIcon as Link,
    WarningIcon as AlertTriangle,
    EraserIcon as Eraser,
    TrashIcon as Trash2,
  } from "phosphor-svelte";
  import { collectionStore } from "../stores/collection.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import type { Playlist } from "../types";
  import { parseSearchRules } from "../utils/filterParser";
  import { formatStorageSize } from "../utils/formatters";
  import {
    addPlaylistToQueue,
    getPlaylistCapabilities,
    getPlaylistDisplayName,
    queuePlaylistAsPlaylist,
  } from "../utils/playlist";
  import AddToDeviceMenuItem from "./AddToDeviceMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import CoverArtMenuItems from "./CoverArtMenuItems.svelte";

  interface PlaylistMenuItemsProps {
    playlist: Playlist;
    /** Menu surface: "context" includes Play, Pin, Share; "overflow" includes view-level editing/cleanup actions. */
    mode: "context" | "overflow";
    isActive?: boolean;
    isRefreshing?: boolean;
    duplicateCount?: number;
    missingFromLibraryCount?: number;
    unavailableCount?: number;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onRefresh?: () => void;
    onEditDefinition?: () => void;
    onOpenSizeLimit?: () => void;
    onImport?: () => void;
    onExport?: () => void;
    onRemoveDuplicates?: () => void;
    onRelinkMissing?: () => void;
    onRemoveUnavailable?: () => void;
    onDelete?: () => void;
    onShare?: () => void;
    onClose: () => void;
  }

  let {
    playlist,
    mode,
    isActive,
    isRefreshing = false,
    duplicateCount = 0,
    missingFromLibraryCount = 0,
    unavailableCount = 0,
    onPlay,
    onAddToQueue,
    onRefresh,
    onEditDefinition,
    onOpenSizeLimit,
    onImport,
    onExport,
    onRemoveDuplicates,
    onRelinkMissing,
    onRemoveUnavailable,
    onDelete,
    onShare,
    onClose,
  }: PlaylistMenuItemsProps = $props();

  let capabilities = $derived(getPlaylistCapabilities(playlist));
  let title = $derived(
    getPlaylistDisplayName(playlist) || i18n.t("playlists.untitledPlaylistName"),
  );
  let effectiveIsActive = $derived(
    isActive !== undefined ? isActive : playlistsStore.effectivePinnedPlaylistId === playlist.id,
  );
  let showSizeLimit = $derived(
    mode === "overflow" && capabilities.syncsToDevices && onOpenSizeLimit !== undefined,
  );
  let showMakeActive = $derived(!effectiveIsActive && capabilities.canMakeActive);
  let showCleanup = $derived(
    mode === "overflow" &&
      (duplicateCount > 0 || missingFromLibraryCount > 0 || unavailableCount > 0),
  );
  let showEditDefinition = $derived(capabilities.editableDefinition !== null);
  let showRefreshSection = $derived(capabilities.refreshable || showEditDefinition);
  let showDeviceSection = $derived(showSizeLimit || showMakeActive);
  let showImportExportSection = $derived(
    (mode === "overflow" && onImport !== undefined) || onExport !== undefined,
  );

  function handleDefaultEditSmartPlaylist() {
    const rules = parseSearchRules((playlist.dynamic_spec ?? "").replace(/;/g, " "));
    collectionStore.openSmartBuilder(rules, {
      id: playlist.id,
      name: playlist.name,
      populationMode: playlist.population_mode ?? "all",
    });
  }
</script>

{#if mode === "context"}
  <ContextMenuItem
    icon={Play}
    accent
    label={i18n.t("playlists.contextMenuPlayPlaylist", {}, "Play playlist")}
    onclick={async () => {
      if (onPlay) {
        onPlay();
      } else {
        await queuePlaylistAsPlaylist(playlist);
      }
      onClose();
    }}
  />
{/if}

{#if !playlist.is_queue}
  <ContextMenuItem
    icon={Layers}
    label={i18n.t("playlists.contextMenuAddQueue", {}, "Add to queue")}
    onclick={async () => {
      if (onAddToQueue) {
        onAddToQueue();
      } else {
        await addPlaylistToQueue(playlist);
      }
      onClose();
    }}
  />
{/if}

{#if !playlist.is_queue && capabilities.syncsToDevices}
  <AddToDeviceMenuItem
    source={{ kind: "playlist", id: playlist.id }}
    sourceName={title}
    {onClose}
  />
{/if}

{#if mode === "overflow"}
  {#if !playlist.is_queue || capabilities.syncsToDevices}
    <ContextMenuDivider />
  {/if}
  <ContextMenuItem
    icon={RotateCcw}
    label={i18n.t("playlists.undoBtn")}
    onclick={() => {
      playlistsStore.undo(playlist.id);
      onClose();
    }}
  />
  <ContextMenuItem
    icon={RotateCw}
    label={i18n.t("playlists.redoBtn")}
    onclick={() => {
      playlistsStore.redo(playlist.id);
      onClose();
    }}
  />
{/if}

{#if showRefreshSection}
  <ContextMenuDivider />
  {#if capabilities.refreshable}
    <ContextMenuItem
      icon={RefreshCw}
      label={i18n.t("playlists.refreshPlaylistBtn")}
      disabled={isRefreshing}
      onclick={() => {
        if (onRefresh) {
          onRefresh();
        } else {
          void playlistsStore.refreshAutoPlaylist(playlist.id);
        }
        onClose();
      }}
    />
  {/if}
  {#if capabilities.editableDefinition === "smart"}
    <ContextMenuItem
      icon={Pencil}
      label={i18n.t("playlists.editSmartPlaylistBtn")}
      onclick={() => {
        if (onEditDefinition) {
          onEditDefinition();
        } else {
          handleDefaultEditSmartPlaylist();
        }
        onClose();
      }}
    />
  {:else if capabilities.editableDefinition === "station_list" && onEditDefinition}
    <ContextMenuItem
      icon={Pencil}
      label={i18n.t("radio.editStationListMenuItem")}
      onclick={() => {
        onEditDefinition();
      }}
    />
  {/if}
{/if}

{#if showDeviceSection}
  {#if !showRefreshSection}<ContextMenuDivider />{/if}
  {#if showSizeLimit && onOpenSizeLimit}
    <ContextMenuItem
      icon={Usb}
      label={i18n.t("playlists.sizeLimitMenuItem", {
        value: playlist.size_limit_bytes
          ? formatStorageSize(playlist.size_limit_bytes)
          : i18n.t("playlists.sizeLimitNotSet"),
      })}
      onclick={() => {
        onOpenSizeLimit();
      }}
    />
  {/if}
  {#if showMakeActive}
    <ContextMenuItem
      icon={Radio}
      label={i18n.t("playlists.makeActiveBtn")}
      onclick={() => {
        playlistsStore.pinPlaylist(playlist.id);
        onClose();
      }}
    />
  {/if}
{/if}

{#if showImportExportSection}
  <ContextMenuDivider />
  {#if mode === "overflow" && onImport}
    <ContextMenuItem
      icon={FolderInput}
      label={i18n.t("playlists.importPlaylistBtn")}
      onclick={() => {
        onImport();
        onClose();
      }}
    />
  {/if}
  {#if onExport}
    <ContextMenuItem
      icon={FileOutput}
      label={i18n.t("playlists.exportPlaylistBtn")}
      onclick={() => {
        onExport();
      }}
    />
  {/if}
{/if}

{#if showCleanup}
  <ContextMenuDivider />
  {#if duplicateCount > 0 && onRemoveDuplicates}
    <ContextMenuItem
      icon={CopyPlus}
      label={i18n.plural("playlists.removeDuplicatesBtn", duplicateCount)}
      onclick={() => {
        onRemoveDuplicates();
        onClose();
      }}
    />
  {/if}
  {#if missingFromLibraryCount > 0 && onRelinkMissing}
    <ContextMenuItem
      icon={Link}
      label={i18n.t("playlists.relinkMissingBtn", { count: missingFromLibraryCount })}
      onclick={() => {
        onRelinkMissing();
        onClose();
      }}
    />
  {/if}
  {#if unavailableCount > 0 && onRemoveUnavailable}
    <ContextMenuItem
      icon={AlertTriangle}
      label={i18n.t("playlists.removeUnavailableBtn", { count: unavailableCount })}
      onclick={() => {
        onRemoveUnavailable();
        onClose();
      }}
    />
  {/if}
{/if}

{#if mode === "context" && !playlist.is_queue && ((capabilities.shareable && onShare) || capabilities.pinnableToHome)}
  <ContextMenuDivider />
  {#if capabilities.shareable && onShare}
    <ContextMenuItem
      icon={Share}
      label={i18n.t("shareModal.menuItem")}
      onclick={() => {
        onShare();
      }}
    />
  {/if}
  {#if capabilities.pinnableToHome}
    <ContextMenuItem
      icon={pinnedStore.isPinned("playlist", String(playlist.id)) ? PinOff : Pin}
      label={pinnedStore.isPinned("playlist", String(playlist.id))
        ? i18n.t("playlists.contextMenuUnpinHome")
        : i18n.t("playlists.contextMenuPinHome")}
      onclick={() => {
        pinnedStore.toggle("playlist", String(playlist.id));
        onClose();
      }}
    />
  {/if}
{/if}

{#if capabilities.artworkStyle !== "queue"}
  <ContextMenuDivider />
  <CoverArtMenuItems target={{ kind: "playlist", id: playlist.id }} {onClose} />
{/if}

{#if mode === "overflow" || (capabilities.deletable && onDelete)}
  <ContextMenuDivider />
  {#if mode === "overflow"}
    <ContextMenuItem
      icon={Eraser}
      label={i18n.t("playlists.clearPlaylistBtn")}
      onclick={() => {
        playlistsStore.clearPlaylist(playlist.id);
        onClose();
      }}
    />
  {/if}
  {#if capabilities.deletable && onDelete}
    <ContextMenuItem
      icon={Trash2}
      destructive
      label={i18n.t("playlists.deletePlaylistMenuItem")}
      onclick={() => {
        onDelete();
      }}
    />
  {/if}
{/if}
