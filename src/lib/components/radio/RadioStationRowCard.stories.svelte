<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import RadioStationRowCard from "./RadioStationRowCard.svelte";
  import type { RadioDirectoryStation } from "../../types";

  // The compact (row) form of RadioStationCard, used when a view's card
  // appearance is set to rows.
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
    title: "Cards/RadioStationRowCard",
    component: RadioStationRowCard,
    render: template,
    args: { station, playing: false, onPlay: fn() },
  });
</script>

{#snippet template(args: {
  station: RadioDirectoryStation;
  playing?: boolean;
  onPlay: (station: RadioDirectoryStation) => void;
})}
  <div class="w-96">
    <RadioStationRowCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<Story name="Playing" args={{ playing: true }} />
<Story
  name="With bitrate"
  args={{ station: { ...station, name: "SomaFM Groove Salad", codec: "MP3", bitrate: 128 } }}
/>
