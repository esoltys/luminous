<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ArtistMenuItems from "./ArtistMenuItems.svelte";
  import ShareModal from "./ShareModal.svelte";

  interface Props {
    x: number;
    y: number;
    artistName: string;
    onPlay?: () => void;
    onAddToQueue?: () => void;
    onClose: () => void;
  }

  let { x, y, artistName, onPlay, onAddToQueue, onClose }: Props = $props();

  let showShareModal = $state(false);
  // Same reasoning as AlbumContextMenu: hide the menu (and its outside-click
  // listener) when Share opens, but keep this component mounted so the
  // sibling ShareModal survives.
  let menuVisible = $state(true);
</script>

{#if menuVisible}
  <ContextMenu {x} {y} {onClose}>
    <div
      class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
    >
      {artistName || i18n.t("collection.unknownArtist")}
    </div>

    <ArtistMenuItems
      {artistName}
      mode="context"
      {onPlay}
      {onAddToQueue}
      onShare={() => {
        menuVisible = false;
        showShareModal = true;
      }}
      {onClose}
    />
  </ContextMenu>
{/if}

{#if showShareModal}
  <ShareModal
    entity={{ kind: "artist", artistName }}
    onClose={() => {
      showShareModal = false;
      onClose();
    }}
  />
{/if}
