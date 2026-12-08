<!--
  @component
  The compact (row) form of PlaylistCard, used when a view's card appearance is set to rows. `countLabel` replaces the song count, e.g. "12 stations" for a radio station list.
-->
<script lang="ts">
  import type { Playlist } from "../types";
  import { formatRelativeDate } from "../utils/date";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import PlaylistRowShell from "./PlaylistRowShell.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import {
    formatPlaylistItemCount,
    getPlaylistDisplayName,
    getPlaylistKindAndSubtitle,
  } from "../utils/playlist";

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

<PlaylistRowShell
  {onClick}
  {oncontextmenu}
  title={cardTitle}
  {subtitleLabel}
  {updatedLabel}
  trackCount={playlist.track_count}
  countLabel={countLabel ?? formatPlaylistItemCount(playlist, playlist.track_count)}
  tintClass={getPlaylistCardTheme(themeKind).tintClass}
>
  {#snippet cover()}
    <PlaylistKindIcon kind={themeKind} sizeClass="w-5 h-5" />
  {/snippet}
</PlaylistRowShell>
