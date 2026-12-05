<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import RadioStationRowCard from "./RadioStationRowCard.svelte";
  import { sampleStation as station } from "../../testing/storyData";
  import type { RadioDirectoryStation } from "../../types";

  // The compact (row) form of RadioStationCard, used when a view's card
  // appearance is set to rows.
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
