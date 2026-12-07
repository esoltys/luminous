<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import LayoutPanel from "./LayoutPanel.svelte";

  // Window-tier breakpoints, container-query guidance, PlayerBar dock
  // clearance, and acrylic/glass surface materials.
  const { Story } = defineMeta({
    title: "Foundations/Layout",
    component: LayoutPanel,
    parameters: { layout: "padded" },
  });
</script>

<Story name="Breakpoints and surfaces" />
