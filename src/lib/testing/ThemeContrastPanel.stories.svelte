<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import ThemeContrastPanel from "./ThemeContrastPanel.svelte";

  // The live theme, as the toolbar sets it: text contrast against bg-main,
  // the cover ✨ Luminous is reading, and effects that change under reduced
  // motion. Use the Theme, Artwork and Motion toolbar controls.
  const { Story } = defineMeta({
    title: "Foundations/Theme",
    component: ThemeContrastPanel,
  });
</script>

<Story name="Contrast and motion" />
