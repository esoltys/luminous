<!--
  @component
  The compact (row) form of PlaylistCard, used when a view's card appearance is set to rows. `countLabel` replaces the song count, e.g. "12 stations" for a radio station list.
-->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import type { Playlist, PlaylistItem } from "../types";
  import { formatRelativeDate } from "../utils/date";
  import CoverStack from "./CoverStack.svelte";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import PlaylistRowShell from "./PlaylistRowShell.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import { songsToCoverStack } from "../utils/covers";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import {
    formatPlaylistItemCount,
    getPlaylistDisplayName,
    getPlaylistKindAndSubtitle,
    isStationList,
  } from "../utils/playlist";

  let {
    playlist,
    onclick,
    oncontextmenu,
    countLabel,
  }: {
    playlist: Playlist;
    onclick: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    /** Replaces the song/item count, e.g. "43 stations" for a radio station list. */
    countLabel?: string;
  } = $props();

  let cardTitle = $derived(getPlaylistDisplayName(playlist));

  let presentation = $derived(getPlaylistKindAndSubtitle(playlist));
  let themeKind = $derived(presentation.kind);
  let subtitleLabel = $derived(presentation.subtitle);

  let isRadio = $derived(isStationList(playlist));
  let customCoverUrl = $derived(
    isRadio ? customCoversStore.urlFor(playlistCoverTarget(playlist.id, cardTitle).target) : null,
  );

  let tracks = $state<PlaylistItem[]>([]);

  $effect(() => {
    if (!isRadio || customCoverUrl) {
      tracks = [];
      return;
    }
    const id = playlist.id;
    let cancelled = false;
    invoke<PlaylistItem[]>("get_playlist_tracks", { playlistId: id })
      .then((res) => {
        if (!cancelled && playlist.id === id) {
          tracks = res ?? [];
        }
      })
      .catch((err) => {
        console.error("Failed to load radio playlist tracks for row cover:", err);
      });
    return () => {
      cancelled = true;
    };
  });

  let covers = $derived(
    isRadio
      ? songsToCoverStack(
          tracks.filter((t) => !!t.song).map((t) => t.song!),
          18,
        )
      : [],
  );

  let updatedLabel = $derived(formatRelativeDate(playlist.updated));
</script>

<PlaylistRowShell
  {onclick}
  {oncontextmenu}
  title={cardTitle}
  {subtitleLabel}
  {updatedLabel}
  trackCount={playlist.track_count}
  countLabel={countLabel ?? formatPlaylistItemCount(playlist, playlist.track_count)}
  tintClass={getPlaylistCardTheme(themeKind).tintClass}
>
  {#snippet cover()}
    {#if customCoverUrl}
      <img src={customCoverUrl} alt="" loading="lazy" class="w-full h-full object-cover" />
    {:else if covers.length > 0}
      <CoverStack {covers} sizeClass="w-full h-full" />
    {:else}
      <PlaylistKindIcon kind={themeKind} sizeClass="w-5 h-5" />
    {/if}
  {/snippet}
</PlaylistRowShell>
