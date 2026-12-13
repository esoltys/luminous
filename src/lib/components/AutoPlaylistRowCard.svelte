<!--
  @component
  Compact row variant of `AutoPlaylistCard`, showing the kind icon, localized title/subtitle,
  track count, and optional last-updated date for materialized playlists.
-->
<script lang="ts">
  import type { Song } from "../types";
  import CoverStack from "./CoverStack.svelte";
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import PlaylistRowShell from "./PlaylistRowShell.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import { i18n } from "../stores/i18n.svelte";
  import { formatRelativeDate } from "../utils/date";
  import { playlistsStore } from "../stores/playlists.svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import { songsToCoverStack } from "../utils/covers";
  import {
    fetchAutoPlaylistCoverSongs,
    getAutoPlaylistSubtitle,
    hasBackingRow,
    resolveAutoPlaylistLabel,
  } from "../utils/playlist";

  interface Props {
    label: string;
    kind:
      | "favourites"
      | "recently_added"
      | "most_played"
      | "history"
      | "genre"
      | "decade"
      | "bpm"
      | "artist_tag"
      | "missing_metadata"
      | "missing_musicbrainz"
      | "daypart"
      | "language"
      | "country";
    selector?: string;
    /** For materialized kinds: the backing playlist row id. */
    playlistId?: number;
    /** For materialized kinds: unix timestamp when this playlist's songs were last (re)generated. */
    updated?: number;
    trackCount: number;
    onclick: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }

  let { label, kind, selector, playlistId, updated, trackCount, onclick, oncontextmenu }: Props =
    $props();

  let displayLabel = $derived(
    resolveAutoPlaylistLabel({
      kind,
      label,
      selector,
      playlistId,
      playlists: playlistsStore.playlists,
    }),
  );

  let subtitleLabel = $derived(getAutoPlaylistSubtitle({ kind, selector }));

  let updatedLabel = $derived.by(() => {
    if (!hasBackingRow(kind) || updated === undefined) return null;
    return formatRelativeDate(updated);
  });

  let customCoverUrl = $derived(
    hasBackingRow(kind) && playlistId !== undefined
      ? customCoversStore.urlFor(playlistCoverTarget(playlistId, displayLabel).target)
      : null,
  );

  let songs = $state<Song[]>([]);

  $effect(() => {
    const k = kind;
    const s = selector;
    const pid = playlistId;
    const currentTrackCount = trackCount;

    if (k === "missing_metadata" || customCoverUrl) {
      songs = [];
      return;
    }

    let cancelled = false;
    fetchAutoPlaylistCoverSongs({ kind: k, selector: s, playlistId: pid })
      .then((res) => {
        if (
          !cancelled &&
          kind === k &&
          selector === s &&
          playlistId === pid &&
          trackCount === currentTrackCount
        ) {
          songs = res;
        }
      })
      .catch((err) => {
        console.error("Failed to load auto-playlist songs for row cover:", err);
      });
    return () => {
      cancelled = true;
    };
  });

  let covers = $derived(kind === "missing_metadata" ? [] : songsToCoverStack(songs));
</script>

<PlaylistRowShell
  {onclick}
  {oncontextmenu}
  title={displayLabel}
  {subtitleLabel}
  {updatedLabel}
  {trackCount}
  tintClass={getPlaylistCardTheme(kind).tintClass}
>
  {#snippet cover()}
    {#if customCoverUrl}
      <img src={customCoverUrl} alt="" loading="lazy" class="w-full h-full object-cover" />
    {:else if covers.length > 0}
      <CoverStack {covers} sizeClass="w-full h-full" />
    {:else}
      <PlaylistKindIcon
        {kind}
        sizeClass="w-5 h-5"
        countryCode={kind === "country" ? selector : undefined}
      />
    {/if}
  {/snippet}
</PlaylistRowShell>
