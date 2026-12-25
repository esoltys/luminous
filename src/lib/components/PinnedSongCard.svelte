<!--
  @component
  Grid card for a pinned song on Home, displaying square cover art, track title, and artist
  with plain/framed card appearance support.
-->
<script lang="ts">
  import { songCoverSeed } from "../utils/covers";
  import { songDisplayTitle } from "../utils/songTitle";
  import type { Song } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import CoverArt from "./CoverArt.svelte";
  import CardShell from "./CardShell.svelte";
  import { PLAIN_TILE_COVER, useCardAppearance } from "../utils/cardAppearance";

  const plain = useCardAppearance() === "plain";

  interface Props {
    song: Song;
    widthClass?: string;
    /** Renders a denser tile showing only the song title below the cover. */
    compact?: boolean;
    onclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }

  let { song, widthClass = "w-full", compact = false, onclick, oncontextmenu }: Props = $props();
</script>

<CardShell
  label={[songDisplayTitle(song), song.artist || i18n.t("collection.unknownArtist")].join(", ")}
  {onclick}
  {oncontextmenu}
  class="{widthClass} flex flex-col select-none {plain
    ? ''
    : 'bg-brand-sidebar border border-brand-border/60 rounded-b-xl overflow-hidden'}"
>
  <div
    class="aspect-square bg-brand-main flex items-center justify-center text-brand-accent-text relative overflow-hidden w-full {plain
      ? PLAIN_TILE_COVER
      : ''}"
  >
    <CoverArt
      songId={song.id}
      seed={songCoverSeed(song)}
      artEmbedded={song.art_embedded}
      artAutomatic={song.art_automatic}
      artManual={song.art_manual}
      format={song.filetype}
      sizeClass="w-full h-full"
    />
  </div>
  <div
    class="flex flex-col flex-1 {plain ? (compact ? 'pt-2' : 'pt-3') : compact ? 'p-2.5' : 'p-3.5'}"
  >
    <p
      dir="auto"
      class="font-semibold {compact
        ? 'text-xs'
        : 'text-sm'} text-brand-text-primary group-hover:text-brand-accent-text group-hover:underline transition-colors duration-150 truncate w-full"
    >
      {songDisplayTitle(song)}
    </p>
    {#if !compact}
      <p dir="auto" class="text-xs text-brand-text-secondary truncate mt-0.5 font-medium">
        {song.artist || i18n.t("collection.unknownArtist")}
      </p>
    {/if}
  </div>
  {#if !plain}
    <div
      class="absolute inset-0 rounded-b-xl ring-2 ring-inset ring-transparent group-hover:ring-brand-accent transition-[box-shadow] duration-200 pointer-events-none"
    ></div>
  {/if}
</CardShell>
