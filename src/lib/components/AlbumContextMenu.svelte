<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { rateAlbum } from "../utils/stats";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuDivider from "./ContextMenuDivider.svelte";
  import AlbumMenuItems from "./AlbumMenuItems.svelte";
  import ShareModal from "./ShareModal.svelte";
  import StarRating from "./StarRating.svelte";

  let {
    x,
    y,
    albumName,
    albumKey,
    artistName,
    rating,
    onPlay,
    onAddToQueue,
    onAddToPlaylist,
    onGoToArtist,
    onEditAlbum,
    onOpenInPicard,
    onClose,
  }: {
    x: number;
    y: number;
    albumName: string;
    albumKey?: string;
    artistName?: string;
    /**
     * The album's current rating (-1 = unrated). Omit to leave the rating row out, e.g. when
     * `albumName` is a placeholder rather than the real album name. The rating is written with
     * `rateAlbum` (utils/stats); every view showing the album follows the backend's `album-stats-changed`
     * event, so hosts need no callback.
     */
    rating?: number;
    onPlay: () => void;
    onAddToQueue?: () => void;
    onAddToPlaylist?: () => void;
    onGoToArtist?: () => void;
    onEditAlbum?: () => void;
    onOpenInPicard?: () => void;
    onClose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let currentRating = $state(rating ?? -1);

  async function handleRate(next: number) {
    const normalized = await rateAlbum(albumName, next);
    if (normalized !== null) currentRating = normalized;
  }

  let showShareModal = $state(false);
  // The Share item deliberately keeps this component mounted (no onClose())
  // so ShareModal, rendered as its sibling below, survives past the click
  // that opens it. But ContextMenu's own outside-click listener would still
  // treat every click *inside* the portalled ShareModal as "outside this
  // menu" and tear the whole component down — so hide the menu (unmounting
  // it and its listener) the instant Share is clicked, rather than leaving
  // it mounted underneath the modal.
  let menuVisible = $state(true);
</script>

{#if menuVisible}
  <ContextMenu {x} {y} {onClose}>
    <div
      class="px-3 py-1 text-[11px] font-bold text-brand-text-primary border-b border-brand-border/40 mb-1 truncate"
    >
      {albumName || i18n.t("collection.unknownAlbum")}
    </div>

    {#if albumName && rating !== undefined}
      <div
        class="px-3 py-1.5 flex items-center gap-2.5"
        role="group"
        aria-label={i18n.t("rating.label")}
      >
        <span class="text-brand-text-secondary">{i18n.t("rating.label")}</span>
        <StarRating rating={currentRating} onRate={handleRate} size="md" />
      </div>
      <ContextMenuDivider />
    {/if}

    <AlbumMenuItems
      {albumName}
      {albumKey}
      {artistName}
      mode="context"
      {onPlay}
      {onAddToQueue}
      {onAddToPlaylist}
      {onGoToArtist}
      {onEditAlbum}
      {onOpenInPicard}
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
    entity={{ kind: "album", albumName }}
    onClose={() => {
      showShareModal = false;
      onClose();
    }}
  />
{/if}
