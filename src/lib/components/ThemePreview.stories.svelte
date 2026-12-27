<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import ThemePreview from "./ThemePreview.svelte";
  import { LUMINOUS_DARK_COLORS } from "../stores/theme.svelte";
  import { sampleSong } from "../testing/storyData";

  const { Story } = defineMeta({
    title: "Settings/ThemePreview",
    component: ThemePreview,
    args: {
      colors: LUMINOUS_DARK_COLORS,
      caption: "Colours shift to match whatever album art is playing now",
    },
  });
</script>

<Story name="Swatches" />

<Story name="With cover" args={{ song: sampleSong }} />
