<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import TypographyPanel from "./TypographyPanel.svelte";

  // Luminous's bundled typefaces (Expose + Fira Sans), semantic label
  // utilities, type scale with live computed metrics, and text conventions.
  const { Story } = defineMeta({
    title: "Foundations/Typography",
    component: TypographyPanel,
    parameters: { layout: "padded" },
  });
</script>

<Story name="Type system" />
