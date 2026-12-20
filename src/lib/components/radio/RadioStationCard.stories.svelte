<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import RadioStationCard from "./RadioStationCard.svelte";
  import { sampleStation as station } from "../../testing/storyData";
  import type { RadioDirectoryStation } from "../../types";

  // No favicon, so the card shows its broadcast placeholder: station art is
  // fetched from the station's own site, which a story can't reach.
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
  compact?: boolean;
  onPlay: (station: RadioDirectoryStation) => void;
})}
  <div class={args.compact ? "w-32" : "w-48"}>
    <RadioStationCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<Story name="Compact" args={{ compact: true }} />
<Story name="Playing" args={{ playing: true }} />
<Story
  name="With bitrate"
  args={{ station: { ...station, name: "SomaFM Groove Salad", codec: "MP3", bitrate: 128 } }}
/>
<Story
  name="Long name"
  args={{ station: { ...station, name: "BBC Radio 6 Music — The Best of Alternative Music" } }}
/>
