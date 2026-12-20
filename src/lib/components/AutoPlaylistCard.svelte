<!--
  @component
  Grid card for a system-generated auto playlist (favourites, recently added, genre, decade,
  BPM, daypart, etc.), displaying a cover stack, kind icon, localized subtitle, and track count.
-->
<script lang="ts">
  import type { Song } from "../types";
  import { songsToCoverStack } from "../utils/covers";
  import { i18n } from "../stores/i18n.svelte";
  import { formatRelativeDate } from "../utils/date";
  import PlaylistTemplateCover from "./PlaylistTemplateCover.svelte";
  import { customCoversStore } from "../stores/customCovers.svelte";
  import { playlistCoverTarget } from "../utils/coverTargets";
  import PlaylistCardShell from "./PlaylistCardShell.svelte";
  import { playlistsStore } from "../stores/playlists.svelte";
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
    /** For materialized kinds: the backing playlist row id (refreshed at most every 24h). */
    playlistId?: number;
    /** For materialized kinds: when this playlist's songs were last (re)generated. */
    updated?: number;
    trackCount: number;
    onclick: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    widthClass?: string;
    /** Renders a denser tile with no corner glyph overlay and only the playlist title. */
    compact?: boolean;
  }

  let {
    label,
    kind,
    selector,
    playlistId,
    updated,
    trackCount,
    onclick,
    oncontextmenu,
    widthClass = "w-full",
    compact = false,
  }: Props = $props();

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

  let songs = $state<Song[]>([]);

  $effect(() => {
    const k = kind;
    const s = selector;
    const pid = playlistId;
    const currentTrackCount = trackCount;

    fetchAutoPlaylistCoverSongs({ kind: k, selector: s, playlistId: pid })
      .then((res) => {
        if (
          kind === k &&
          selector === s &&
          playlistId === pid &&
          trackCount === currentTrackCount
        ) {
          songs = res;
        }
      })
      .catch((err) => {
        console.error("Failed to load auto-playlist songs for card:", err);
      });
  });

  // Missing Metadata keeps its fixed icon cover — it's a to-do list rather
  // than a set of songs whose covers say anything about the playlist.
  let topCovers = $derived(kind === "missing_metadata" ? [] : songsToCoverStack(songs));

  let coverTarget = $derived(
    hasBackingRow(kind) && playlistId !== undefined
      ? playlistCoverTarget(playlistId, displayLabel)
      : undefined,
  );
  let customCoverUrl = $derived(coverTarget ? customCoversStore.urlFor(coverTarget.target) : null);

  let updatedLabel = $derived.by(() => {
    if (!hasBackingRow(kind) || updated === undefined) return null;
    return formatRelativeDate(updated);
  });
</script>

{#snippet cover()}
  <PlaylistTemplateCover
    {kind}
    seed={playlistId !== undefined ? String(playlistId) : selector || displayLabel}
    covers={topCovers}
    {customCoverUrl}
    countryCode={kind === "country" ? selector : undefined}
    hoverEffect
    showGlyph={!compact}
  />
{/snippet}

<PlaylistCardShell
  {widthClass}
  {onclick}
  {oncontextmenu}
  {coverTarget}
  title={displayLabel}
  {subtitleLabel}
  updatedLabel={updatedLabel ?? ""}
  {trackCount}
  {cover}
  {compact}
/>
