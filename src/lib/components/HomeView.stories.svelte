<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import HomeView from "./HomeView.svelte";
  import type { MixSummary } from "../types";

  const mixes: MixSummary[] = [
    {
      key: "on_repeat",
      kind: { type: "on_repeat" },
      seedArtists: [],
      songCount: 15,
      coverSongs: [],
      updated: 1_700_000_000,
    },
  ];

  const { Story } = defineMeta({
    title: "Views/HomeView",
    component: HomeView,
    parameters: {
      layout: "fullscreen",
      docs: { story: { inline: false, height: "640px" } },
    },
  });
</script>

<Story name="Empty library" parameters={{ ipc: { get_mixes: [] } }} />
<!-- A first scan can fill a mix before any album is listed (#2939). -->
<Story name="Empty library with mixes" parameters={{ ipc: { get_mixes: mixes } }} />
