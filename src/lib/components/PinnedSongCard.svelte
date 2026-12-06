<script lang="ts">
  import type { Song } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import CoverArt from "./CoverArt.svelte";
  import { PLAIN_TILE_COVER, useCardAppearance } from "../utils/cardAppearance";

  const plain = useCardAppearance() === "plain";

  interface Props {
    song: Song;
    widthClass?: string;
    onclick?: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  }

  let { song, widthClass = "w-full", onclick, oncontextmenu }: Props = $props();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions — fix in #2639 -->
<!-- svelte-ignore a11y_click_events_have_key_events — fix in #2639 -->
<div
  {onclick}
  oncontextmenu={(e) => oncontextmenu?.(e)}
  class="{widthClass} flex flex-col group relative select-none cursor-pointer {plain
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
      artEmbedded={song.art_embedded}
      artAutomatic={song.art_automatic}
      artManual={song.art_manual}
      sizeClass="w-full h-full"
    />
  </div>
  <div class="flex flex-col flex-1 {plain ? 'pt-3' : 'p-3.5'}">
    <p
      class="font-semibold text-sm text-brand-text-primary group-hover:text-brand-accent-text group-hover:underline transition-colors duration-150 truncate w-full"
    >
      {song.title || i18n.t("collection.unknownSong")}
    </p>
    <p class="text-xs text-brand-text-secondary truncate mt-0.5 font-medium">
      {song.artist || i18n.t("collection.unknownArtist")}
    </p>
  </div>
  {#if !plain}
    <div
      class="absolute inset-0 rounded-b-xl ring-2 ring-inset ring-transparent group-hover:ring-brand-accent transition-[box-shadow] duration-200 pointer-events-none"
    ></div>
  {/if}
</div>
