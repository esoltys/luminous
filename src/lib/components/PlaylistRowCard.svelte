<!--
  @component
  The compact (row) form of PlaylistCard, used when a view's card appearance is set to rows. `countLabel` replaces the song count, e.g. "12 stations" for a radio station list.
-->
<script lang="ts">
  import type { Playlist } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { formatRelativeDate } from "../utils/date";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import CardShell from "./CardShell.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import {
    formatPlaylistItemCount,
    getPlaylistDisplayName,
    getPlaylistKindAndSubtitle,
  } from "../utils/playlist";
  import { rowClasses, useCardAppearance } from "../utils/cardAppearance";

  const appearance = useCardAppearance();

  let {
    playlist,
    onClick,
    oncontextmenu,
    countLabel,
  }: {
    playlist: Playlist;
    onClick: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    /** Replaces the song/item count, e.g. "43 stations" for a radio station list. */
    countLabel?: string;
  } = $props();

  let cardTitle = $derived(getPlaylistDisplayName(playlist));

  let presentation = $derived(getPlaylistKindAndSubtitle(playlist));
  let themeKind = $derived(presentation.kind);
  let subtitleLabel = $derived(presentation.subtitle);

  let updatedLabel = $derived(formatRelativeDate(playlist.updated));
</script>

<CardShell
  label={[cardTitle, subtitleLabel].filter(Boolean).join(", ")}
  onclick={() => onClick()}
  {oncontextmenu}
  class={rowClasses(appearance)}
>
  <div
    class="relative shrink-0 w-11 h-11 flex items-center justify-center overflow-hidden border {getPlaylistCardTheme(
      themeKind,
    ).tintClass}"
  >
    <PlaylistKindIcon kind={themeKind} sizeClass="w-5 h-5" />
  </div>

  <div class="min-w-0 flex-1">
    <p class="truncate text-sm font-semibold text-brand-text-primary" title={cardTitle}>
      {cardTitle}
    </p>
    {#if subtitleLabel}
      <p class="truncate text-xs text-brand-text-secondary font-medium">{subtitleLabel}</p>
    {/if}
  </div>

  <div class="shrink-0 max-w-40 text-end">
    <p class="text-xs text-brand-text-secondary font-medium tabular-nums truncate">
      {countLabel ?? formatPlaylistItemCount(playlist, playlist.track_count)}
    </p>
    <p class="text-xs text-brand-text-secondary truncate">{updatedLabel}</p>
  </div>
</CardShell>
