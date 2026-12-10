<!--
  @component
  Compact row variant of `PinnedSongCard`, pairing a square cover thumbnail with the track
  title and artist.
-->
<script lang="ts">
  import type { Song } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import CoverArt from "./CoverArt.svelte";
  import RowCard from "./RowCard.svelte";

  interface Props {
    song: Song;
    onclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }

  let { song, onclick, oncontextmenu }: Props = $props();
</script>

<RowCard
  label={[
    song.title || i18n.t("collection.unknownSong"),
    song.artist || i18n.t("collection.unknownArtist"),
  ].join(", ")}
  {onclick}
  {oncontextmenu}
  bodyClass="flex flex-col gap-0.5"
>
  {#snippet leading()}
    <CoverArt
      songId={song.id}
      artEmbedded={song.art_embedded}
      artAutomatic={song.art_automatic}
      artManual={song.art_manual}
      sizeClass="w-11 h-11"
    />
  {/snippet}

  <p dir="auto" class="truncate text-sm font-semibold text-brand-text-primary">
    {song.title || i18n.t("collection.unknownSong")}
  </p>
  <p dir="auto" class="truncate text-xs text-brand-text-secondary font-medium">
    {song.artist || i18n.t("collection.unknownArtist")}
  </p>
</RowCard>
