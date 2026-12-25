<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { displayPath } from "../stores/displayPath.svelte";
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

  let shareSongs = $state<Song[]>([]);

  // The menu gives way to the modal a row opens: left up, a click in the modal would count as
  // outside the menu and close both.
  let openModal = $state<"share" | "export" | "delete" | "stationList" | null>(null);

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
    openModal = "share";
  }

  async function handleDeletePlaylist() {
    if (!capabilities.deletable) return;
    openModal = null;
    await navigationStore.deletePlaylist(playlist);
    onClose();
  }
</script>

{#if openModal === null}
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
            openModal = "stationList";
          }
        : undefined}
      onExport={() => {
        openModal = "export";
      }}
      onDelete={() => {
        openModal = "delete";
      }}
      onShare={() => {
        void handleShareCard();
      }}
      {onClose}
    />
  </ContextMenu>
{/if}

{#if openModal === "share"}
  <ShareModal
    entity={{ kind: "playlist", title, songs: shareSongs, playlistKind: playlist.kind }}
    onClose={() => {
      openModal = null;
      onClose();
    }}
  />
{/if}

{#if openModal === "export"}
  <ExportPlaylistModal
    {playlist}
    onClose={() => {
      openModal = null;
      onClose();
    }}
  />
{/if}

{#if openModal === "delete"}
  <ConfirmDialog
    title={i18n.t("playlists.confirmDeletePlaylistTitle")}
    message={playlist.source_path
      ? i18n.t("playlists.confirmDeleteFilePlaylist", {
          name: playlist.name,
          path: displayPath(playlist.source_path),
        })
      : i18n.t("playlists.confirmDeletePlaylist", { name: playlist.name })}
    confirmLabel={i18n.t("playlists.deletePlaylistBtn")}
    cancelLabel={i18n.t("playlists.cancel")}
    onConfirm={handleDeletePlaylist}
    onCancel={() => {
      openModal = null;
      onClose();
    }}
  />
{/if}

{#if openModal === "stationList" && playlist.station_list_spec}
  <StationListModal
    editing={{
      id: playlist.id,
      name: playlist.name,
      spec: playlist.station_list_spec,
    }}
    onClose={() => {
      openModal = null;
      onClose();
    }}
  />
{/if}
