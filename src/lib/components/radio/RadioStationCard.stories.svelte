<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import RadioStationCard from "./RadioStationCard.svelte";
  import type { RadioDirectoryStation } from "../../types";

  // No favicon, so the card shows its broadcast placeholder: station art is
  // fetched from the station's own site, which a story can't reach.
  const station: RadioDirectoryStation = {
    stationuuid: "9617a958-0601-11e8-ae97-52543be04c81",
    name: "Radio Paradise Main Mix",
    urlResolved: "https://stream.radioparadise.com/flac",
    homepage: "https://radioparadise.com/",
    favicon: "",
    tags: "eclectic,rock,world",
    country: "United States",
    countrycode: "US",
    language: "english",
    codec: "FLAC",
    bitrate: 0,
    hls: false,
    votes: 12000,
    clickcount: 900,
    lastcheckok: true,
    changeuuid: "",
    updatedAt: 1_767_225_600,
    playable: true,
    reducedQuality: false,
  };

  const { Story } = defineMeta({
    title: "Cards/RadioStationCard",
    component: RadioStationCard,
    render: template,
    args: { station, playing: false, onPlay: fn() },
  });
</script>

<!-- The card fills its grid cell, so give it one of the grid's widths. -->
{#snippet template(args: {
  station: RadioDirectoryStation;
  playing?: boolean;
  onPlay: (station: RadioDirectoryStation) => void;
})}
  <div class="w-48">
    <RadioStationCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<Story name="Playing" args={{ playing: true }} />
<Story
  name="With bitrate"
  args={{ station: { ...station, name: "SomaFM Groove Salad", codec: "MP3", bitrate: 128 } }}
/>
<Story
  name="Long name"
  args={{ station: { ...station, name: "BBC Radio 6 Music — The Best of Alternative Music" } }}
/>
