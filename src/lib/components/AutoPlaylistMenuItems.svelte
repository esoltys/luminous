<!--
  @component
  Shared auto-playlist menu items rendered inside `<ContextMenu>` by both
  `AutoPlaylistContextMenu.svelte` (`mode="context"`) and `AutoPlaylistDetailView.svelte`'s
  overflow menu (`mode="overflow"`).

  Owns the canonical item order, divider grouping, i18n labels, backing-row guards
  (`hasBackingRow(kind) && playlistId !== undefined`), and default auto-playlist action
  dispatchers. Callbacks that own closing or replacing the menu (`onSaveAsCustom`,
  `onOpenSizeLimit`, and `onClearHistory`) do not call `onClose()` so a card context menu
  can hide `<ContextMenu>` while keeping a sibling modal mounted.
-->
<script lang="ts">
  import {
    PlayIcon as Play,
    StackIcon as Layers,
    PushPinIcon as Pin,
    PushPinSlashIcon as PinOff,
    ArrowCounterClockwiseIcon as RotateCcw,
    ArrowClockwiseIcon as RotateCw,
    ArrowsClockwiseIcon as RefreshCw,
    UsbIcon as Usb,
    ArrowSquareOutIcon as OpenInPicard,
    EraserIcon as Eraser,
  } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { withFailureToast } from "../utils/actionError";
  import type { AutoPlaylistRef } from "../stores/navigation.svelte";
  import { picardStore } from "../stores/picard.svelte";
  import { pinnedStore } from "../stores/pinned.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import type { AutoPlaylistItem, Playlist, Song } from "../types";
  import { autoPlaylistRefKeyFor } from "../types";
  import { formatStorageSize } from "../utils/formatters";
  import {
    addAutoPlaylistToQueue,
    fetchAutoPlaylistSongs,
    hasBackingRow,
    queueAutoPlaylistAsPlaylist,
  } from "../utils/playlist";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import { isRemoteSource } from "../utils/remoteSource";
  import AddToDeviceMenuItem from "./AddToDeviceMenuItem.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import CoverArtMenuItems from "./CoverArtMenuItems.svelte";
  import Plus from "./PlusIcon.svelte";

  interface AutoPlaylistMenuItemsProps {
    autoPlaylist: Pick<AutoPlaylistRef, "kind" | "selector" | "playlistId">;
    label: string;
    /** Menu surface: "context" includes Play and Pin; "overflow" includes view-level actions. */
    mode: "context" | "overflow";
    /** Preloaded songs from AutoPlaylistDetailView; when omitted, fetched lazily on action. */
    songs?: Song[];
    loading?: boolean;
    isRefreshing?: boolean;
    /** Resolved backing playlist ID (overrides `autoPlaylist.playlistId` when supplied). */
    playlistId?: number;
    listedPlaylist?: Playlist;
    selectedKeys?: Set<string>;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onRefresh?: () => void;
    onOpenSizeLimit?: () => void;
    onAddAllToPlaylist?: () => void;
    onSaveAsCustom?: () => void;
    onOpenAllInPicard?: () => void;
    onClearHistory?: () => void;
    onClose: () => void;
  }

  let {
    autoPlaylist,
    label,
    mode,
    songs,
    loading = false,
    isRefreshing = false,
    playlistId,
    listedPlaylist,
    selectedKeys,
    onPlay,
    onAddToQueue,
    onRefresh,
    onOpenSizeLimit,
    onAddAllToPlaylist,
    onSaveAsCustom,
    onOpenAllInPicard,
    onClearHistory,
    onClose,
  }: AutoPlaylistMenuItemsProps = $props();

  const CustomPlaylistIcon = getPlaylistCardTheme("manual").icon;

  let kind = $derived(autoPlaylist.kind);
  let effectivePlaylistId = $derived(
    playlistId !== undefined ? playlistId : autoPlaylist.playlistId,
  );
  let refKey = $derived(autoPlaylistRefKeyFor(autoPlaylist));
  let fullAutoPlaylist = $derived<AutoPlaylistItem | null>(
    autoPlaylist.kind === "no_genre"
      ? null
      : {
          kind: autoPlaylist.kind,
          selector: autoPlaylist.selector,
          playlistId: effectivePlaylistId,
          trackCount: songs?.length ?? 0,
        },
  );
  let isRowBacked = $derived(hasBackingRow(kind) && effectivePlaylistId !== undefined);
  let songsDisabled = $derived(loading || (songs !== undefined && songs.length === 0));
  let showUndoRedo = $derived(mode === "overflow" && effectivePlaylistId !== undefined);
  let showSizeLimit = $derived(
    mode === "overflow" && listedPlaylist !== undefined && onOpenSizeLimit !== undefined,
  );
  let showPicard = $derived(
    mode === "overflow" &&
      (kind === "missing_metadata" || kind === "missing_musicbrainz") &&
      onOpenAllInPicard !== undefined,
  );
  let picardTargets = $derived.by(() => {
    const list = songs ?? [];
    if (selectedKeys && selectedKeys.size > 0) {
      return list.filter((s) => selectedKeys.has(String(s.id)));
    }
    return list;
  });

  async function handleDefaultAddAllToPlaylist() {
    await withFailureToast("loadSongs", label || "Playlist", async () => {
      const list =
        songs ?? (fullAutoPlaylist ? await fetchAutoPlaylistSongs(fullAutoPlaylist) : []);
      if (list.length === 0) return;
      await playlistsStore.addSongsToActiveTarget(
        list.map((s) => s.id),
        label || "Playlist",
      );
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
      } else if (fullAutoPlaylist) {
        await queueAutoPlaylistAsPlaylist(fullAutoPlaylist, label);
      }
      onClose();
    }}
  />
{/if}

<ContextMenuItem
  icon={Layers}
  label={i18n.t("playlists.contextMenuAddQueue", {}, "Add to queue")}
  disabled={songsDisabled}
  onclick={async () => {
    if (onAddToQueue) {
      onAddToQueue();
    } else if (fullAutoPlaylist) {
      await addAutoPlaylistToQueue(fullAutoPlaylist, label);
    }
    onClose();
  }}
/>

{#if kind !== "no_genre"}
  <AddToDeviceMenuItem
    source={{ kind: "autoPlaylist", autoType: kind, name: label }}
    sourceName={label}
    {onClose}
  />
{/if}

{#if showUndoRedo && effectivePlaylistId !== undefined}
  {const historyId = $derived(effectivePlaylistId)}
  <ContextMenuDivider />
  <ContextMenuItem
    icon={RotateCcw}
    label={i18n.t("playlists.undoBtn")}
    onclick={() => {
      playlistsStore.undo(historyId);
      onClose();
    }}
  />
  <ContextMenuItem
    icon={RotateCw}
    label={i18n.t("playlists.redoBtn")}
    onclick={() => {
      playlistsStore.redo(historyId);
      onClose();
    }}
  />
{/if}

{#if isRowBacked || showSizeLimit}
  <ContextMenuDivider />
  {#if isRowBacked && effectivePlaylistId !== undefined}
    {const backingId = $derived(effectivePlaylistId)}
    <ContextMenuItem
      icon={RefreshCw}
      label={i18n.t("playlists.refreshPlaylistBtn", {}, "Refresh playlist")}
      disabled={loading || isRefreshing}
      onclick={() => {
        if (onRefresh) {
          onRefresh();
        } else {
          void playlistsStore.refreshAutoPlaylist(backingId);
        }
        onClose();
      }}
    />
  {/if}
  {#if showSizeLimit && listedPlaylist && onOpenSizeLimit}
    <ContextMenuItem
      icon={Usb}
      label={i18n.t("playlists.sizeLimitMenuItem", {
        value: listedPlaylist.size_limit_bytes
          ? formatStorageSize(listedPlaylist.size_limit_bytes)
          : i18n.t("playlists.sizeLimitNotSet"),
      })}
      onclick={() => {
        onOpenSizeLimit();
      }}
    />
  {/if}
{/if}

<ContextMenuDivider />
<ContextMenuItem
  icon={Plus}
  label={playlistsStore.activeCustomPlaylist
    ? i18n.t("albumDetail.addAllToPlaylistTooltip", {
        name: playlistsStore.activeCustomPlaylist.name,
      })
    : i18n.t("albumDetail.addAllToPlaylistTooltipDefault")}
  disabled={songsDisabled}
  onclick={() => {
    if (onAddAllToPlaylist) {
      onAddAllToPlaylist();
    } else {
      void handleDefaultAddAllToPlaylist();
    }
    onClose();
  }}
/>
{#if onSaveAsCustom}
  <ContextMenuItem
    icon={CustomPlaylistIcon}
    label={i18n.t("playlists.saveAsCustomTooltip")}
    disabled={songsDisabled}
    onclick={() => {
      onSaveAsCustom();
    }}
  />
{/if}

{#if showPicard && onOpenAllInPicard}
  <ContextMenuDivider />
  <ContextMenuItem
    icon={OpenInPicard}
    label={selectedKeys && selectedKeys.size > 0
      ? i18n.t("picard.openSelectedInPicard", { count: selectedKeys.size })
      : i18n.t("picard.openAllInPicard")}
    onclick={() => {
      onOpenAllInPicard();
      onClose();
    }}
    disabled={loading ||
      (songs !== undefined && songs.length === 0) ||
      !picardStore.available ||
      picardTargets.every(isRemoteSource)}
    title={!picardStore.available
      ? i18n.t("picard.notFoundTooltip")
      : picardTargets.length > 0 && picardTargets.every(isRemoteSource)
        ? i18n.t("picard.remoteNotSupportedTooltip")
        : undefined}
  />
{/if}

{#if mode === "context" && kind !== "daypart"}
  <ContextMenuDivider />
  <ContextMenuItem
    icon={pinnedStore.isPinned("auto_playlist", refKey) ? PinOff : Pin}
    label={pinnedStore.isPinned("auto_playlist", refKey)
      ? i18n.t("playlists.contextMenuUnpinHome")
      : i18n.t("playlists.contextMenuPinHome")}
    onclick={() => {
      pinnedStore.toggle("auto_playlist", refKey);
      onClose();
    }}
  />
{/if}

{#if isRowBacked && effectivePlaylistId !== undefined}
  <ContextMenuDivider />
  <CoverArtMenuItems target={{ kind: "playlist", id: effectivePlaylistId }} {onClose} />
{/if}

{#if mode === "overflow" && kind === "history" && onClearHistory}
  <ContextMenuDivider />
  <ContextMenuItem
    icon={Eraser}
    destructive
    label={i18n.t("playerBar.clearHistory")}
    onclick={onClearHistory}
    disabled={songsDisabled}
  />
{/if}
