<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
  import type { Playlist, PlaylistItem, Song } from "../types";
  import { getPlaylistCapabilities, getPlaylistDisplayName } from "../utils/playlist";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ExportPlaylistModal from "./ExportPlaylistModal.svelte";
  import PlaylistMenuItems from "./PlaylistMenuItems.svelte";
  import StationListModal from "./radio/StationListModal.svelte";
  import ShareModal from "./ShareModal.svelte";

  interface Props {
    x: number;
    y: number;
    playlist: Playlist;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onClose: () => void;
  }

  let { x, y, playlist, onPlay, onAddToQueue, onClose }: Props = $props();

  let title = $derived(
    getPlaylistDisplayName(playlist) || i18n.t("playlists.untitledPlaylistName"),
  );
  let capabilities = $derived(getPlaylistCapabilities(playlist));

  let showShareModal = $state(false);
  let showExportModal = $state(false);
  let showDeleteConfirm = $state(false);
  let showStationListEditModal = $state(false);
  let shareSongs = $state<Song[]>([]);
  // See AlbumContextMenu.svelte for why the menu must be hidden (not left
  // mounted) the instant a modal opens: ContextMenu's outside-click listener
  // would otherwise treat any click inside a portalled modal as "outside this
  // menu" and tear the whole thing down.
  let menuVisible = $state(true);

  async function handleShareCard() {
    try {
      const tracks = await invoke<PlaylistItem[]>("get_playlist_tracks", {
        playlistId: playlist.id,
      });
      shareSongs = tracks.filter((t) => !!t.song).map((t) => t.song!);
    } catch (err) {
      console.error("Failed to load playlist tracks for share card:", err);
      shareSongs = [];
    }
    menuVisible = false;
    showShareModal = true;
  }

  async function handleDeletePlaylist() {
    if (!capabilities.deletable) return;
    showDeleteConfirm = false;
    await playlistsStore.deletePlaylist(playlist.id);
    if (navigationStore.selectedPlaylistId === playlist.id) {
      navigationStore.selectedPlaylistId = null;
    }
    onClose();
  }
</script>

{#if menuVisible}
  <ContextMenu {x} {y} {onClose}>
    <div
      class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
    >
      {title}
    </div>

    <PlaylistMenuItems
      {playlist}
      mode="context"
      {onPlay}
      {onAddToQueue}
      onEditDefinition={capabilities.editableDefinition === "station_list"
        ? () => {
            menuVisible = false;
            showStationListEditModal = true;
          }
        : undefined}
      onExport={() => {
        menuVisible = false;
        showExportModal = true;
      }}
      onDelete={() => {
        menuVisible = false;
        showDeleteConfirm = true;
      }}
      onShare={() => {
        void handleShareCard();
      }}
      {onClose}
    />
  </ContextMenu>
{/if}

{#if showShareModal}
  <ShareModal
    entity={{ kind: "playlist", title, songs: shareSongs, playlistKind: playlist.kind }}
    onClose={() => {
      showShareModal = false;
      onClose();
    }}
  />
{/if}

{#if showExportModal}
  <ExportPlaylistModal
    {playlist}
    onClose={() => {
      showExportModal = false;
      onClose();
    }}
  />
{/if}

{#if showDeleteConfirm}
  <ConfirmDialog
    title={i18n.t("playlists.confirmDeletePlaylistTitle")}
    message={playlist.source_path
      ? i18n.t("playlists.confirmDeleteFilePlaylist", {
          name: playlist.name,
          path: playlist.source_path,
        })
      : i18n.t("playlists.confirmDeletePlaylist", { name: playlist.name })}
    confirmLabel={i18n.t("playlists.deletePlaylistBtn")}
    cancelLabel={i18n.t("playlists.cancel")}
    onConfirm={handleDeletePlaylist}
    onCancel={() => {
      showDeleteConfirm = false;
      onClose();
    }}
  />
{/if}

{#if showStationListEditModal && playlist.station_list_spec}
  <StationListModal
    editing={{
      id: playlist.id,
      name: playlist.name,
      spec: playlist.station_list_spec,
    }}
    onClose={() => {
      showStationListEditModal = false;
      onClose();
    }}
  />
{/if}
