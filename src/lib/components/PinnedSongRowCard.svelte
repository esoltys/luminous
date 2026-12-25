<!--
  @component
  Compact row variant of `PinnedSongCard`, pairing a square cover thumbnail with the track
  title and artist.
-->
<script lang="ts">
  import { songCoverSeed } from "../utils/covers";
  import { songDisplayTitle } from "../utils/songTitle";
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
  label={[songDisplayTitle(song), song.artist || i18n.t("collection.unknownArtist")].join(", ")}
  {onclick}
  {oncontextmenu}
  bodyClass="flex flex-col gap-0.5"
>
  {#snippet leading()}
    <CoverArt
      songId={song.id}
      seed={songCoverSeed(song)}
      artEmbedded={song.art_embedded}
      artAutomatic={song.art_automatic}
      artManual={song.art_manual}
      format={song.filetype}
      sizeClass="w-11 h-11"
    />
  {/snippet}

  <p dir="auto" class="truncate text-sm font-semibold text-brand-text-primary">
    {songDisplayTitle(song)}
  </p>
  <p dir="auto" class="truncate text-xs text-brand-text-secondary font-medium">
    {song.artist || i18n.t("collection.unknownArtist")}
  </p>
</RowCard>
