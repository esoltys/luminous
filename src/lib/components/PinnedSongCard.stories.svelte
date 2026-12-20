<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PinnedSongCard from "./PinnedSongCard.svelte";
  import { sampleSong as song } from "../testing/storyData";

  // A song the user pinned to Home, in the pinned items grid.
  const { Story } = defineMeta({
    title: "Cards/PinnedSongCard",
    component: PinnedSongCard,
    args: { song, widthClass: "w-48", onclick: fn() },
  });
</script>

<Story name="Default" />
<Story name="Compact" args={{ compact: true, widthClass: "w-32" }} />
<Story
  name="Long title"
  args={{
    song: {
      ...song,
      title: "Storm Corrosion (Single Version) — Remastered 2026",
      artist: "Godspeed You! Black Emperor",
    },
  }}
/>
