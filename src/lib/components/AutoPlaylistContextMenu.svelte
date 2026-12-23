<script lang="ts">
  import type { AutoPlaylistItem } from "../types";
  import { withFailureToast } from "../utils/actionError";
  import { fetchAutoPlaylistSongs } from "../utils/playlist";
  import AutoPlaylistMenuItems from "./AutoPlaylistMenuItems.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import SaveAsCustomPlaylistModal from "./SaveAsCustomPlaylistModal.svelte";

  interface Props {
    x: number;
    y: number;
    autoPlaylist: AutoPlaylistItem;
    label: string;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onClose: () => void;
  }

  let { x, y, autoPlaylist, label, onPlay, onAddToQueue, onClose }: Props = $props();

  // Hide the menu (and its outside-click listener) when a sibling modal opens
  // so clicks inside the portalled modal are not swallowed as outside clicks.
  let menuVisible = $state(true);
  let showSaveModal = $state(false);
  let saveSongIds = $state<number[]>([]);

  async function handleSaveAsCustom() {
    saveSongIds = [];
    await withFailureToast("loadSongs", label, async () => {
      const songs = await fetchAutoPlaylistSongs(autoPlaylist);
      saveSongIds = songs.map((s) => s.id);
    });
    if (saveSongIds.length === 0) {
      onClose();
      return;
    }
    menuVisible = false;
    showSaveModal = true;
  }
</script>

{#if menuVisible}
  <ContextMenu {x} {y} {onClose}>
    <div
      class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
    >
      {label}
    </div>

    <AutoPlaylistMenuItems
      {autoPlaylist}
      {label}
      mode="context"
      {onPlay}
      {onAddToQueue}
      onSaveAsCustom={() => {
        void handleSaveAsCustom();
      }}
      {onClose}
    />
  </ContextMenu>
{/if}

{#if showSaveModal}
  <SaveAsCustomPlaylistModal
    songIds={saveSongIds}
    defaultName={label}
    inputId="save-playlist-name-input"
    onClose={() => {
      showSaveModal = false;
      onClose();
    }}
  />
{/if}
