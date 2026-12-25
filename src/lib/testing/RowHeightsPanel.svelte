<!--
  @component
  Every kind of compact list row side by side, so a layout check can compare their heights (#3309).
  `ListRows.stories.svelte` renders it and measures the rows.
-->
<script lang="ts">
  import { onDestroy } from "svelte";
  import HomeRowList from "../components/HomeRowList.svelte";
  import TopTenList from "../components/TopTenList.svelte";
  import { prefs, type RatingStyle } from "../stores/prefs.svelte";
  import { provideCardAppearance, type CardAppearance } from "../utils/cardAppearance";
  import type { HomeItem, StatsTopItem } from "../types";
  import { sampleAlbum, samplePlaylist, sampleSong, sampleStation } from "./storyData";

  interface Props {
    appearance: CardAppearance;
    /** Which control a song row draws: each has its own height. */
    ratingStyle?: RatingStyle;
  }

  let { appearance, ratingStyle = "heart" }: Props = $props();

  // Context is read once, when the rows below are created.
  // svelte-ignore state_referenced_locally
  provideCardAppearance(appearance);
  // The store is shared with every other story, so put it back afterwards.
  const previousRatingStyle = prefs.ratingStyle;
  // svelte-ignore state_referenced_locally
  prefs.ratingStyle = ratingStyle;
  onDestroy(() => (prefs.ratingStyle = previousRatingStyle));

  const added: HomeItem[] = [
    { type: "song", song: sampleSong },
    { type: "song", song: { ...sampleSong, id: sampleSong.id + 1, loved: 1 } },
    { type: "album", album: sampleAlbum },
    { type: "playlist", playlist: samplePlaylist },
  ];

  function topItem(label: string, extra: Partial<StatsTopItem> = {}): StatsTopItem {
    return {
      key: label,
      label,
      secondary: "Secondary line",
      play_count: 3,
      minutes: 12,
      excluded: false,
      album: null,
      ...extra,
    };
  }
</script>

<div class="grid grid-cols-2 gap-8">
  <HomeRowList title="Recently added" items={added} variant="added" />
  <TopTenList
    title="Albums"
    kind="album"
    items={[topItem("An album", { movement: "new", year: 2025 })]}
    showDuration={false}
  />
  <TopTenList title="Songs" kind="song" items={[topItem("A song", { song_id: sampleSong.id })]} />
  <TopTenList title="Artists" kind="artist" items={[topItem("An artist")]} />
  <TopTenList title="Genres" kind="genre" items={[topItem("A genre", { secondary: null })]} />
  <TopTenList
    title="Stations"
    kind="station"
    items={[topItem(sampleStation.name, { station: sampleStation })]}
  />
</div>
