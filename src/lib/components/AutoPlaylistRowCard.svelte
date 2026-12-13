<!--
  @component
  Compact row variant of `AutoPlaylistCard`, showing the kind icon, localized title/subtitle,
  track count, and optional last-updated date for materialized playlists.
-->
<script lang="ts">
  import PlaylistKindIcon from "./PlaylistKindIcon.svelte";
  import PlaylistRowShell from "./PlaylistRowShell.svelte";
  import { getPlaylistCardTheme } from "../utils/playlistCardTheme";
  import { i18n } from "../stores/i18n.svelte";
  import { formatRelativeDate } from "../utils/date";
  import { playlistsStore } from "../stores/playlists.svelte";
  import {
    getAutoPlaylistSubtitle,
    getDecadeDisplayLabel,
    getPlaylistDisplayName,
    hasBackingRow,
  } from "../utils/playlist";
  import { countryDisplayName } from "../utils/country";
  import { getLanguageDisplayName } from "../utils/language";
  import { toTitleCase } from "../utils/formatters";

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

  let displayLabel = $derived.by(() => {
    if (hasBackingRow(kind) && playlistId !== undefined) {
      const pl = playlistsStore.playlists.find((p) => p.id === playlistId);
      if (pl) return getPlaylistDisplayName(pl);
    }
    if (kind === "language") return getLanguageDisplayName(selector || label);
    if (kind === "country") return countryDisplayName(selector, i18n.currentLocale) || label;
    if (kind === "decade") return getDecadeDisplayLabel(selector || label);
    return kind === "artist_tag" ? toTitleCase(label) : label;
  });

  let subtitleLabel = $derived(getAutoPlaylistSubtitle({ kind, selector }));

  let updatedLabel = $derived.by(() => {
    if (!hasBackingRow(kind) || updated === undefined) return null;
    return formatRelativeDate(updated);
  });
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
    <PlaylistKindIcon {kind} sizeClass="w-5 h-5" />
  {/snippet}
</PlaylistRowShell>
