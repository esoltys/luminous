<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import IconsPanel from "./IconsPanel.svelte";

  // Phosphor duotone defaults (IconDefaults.svelte), single-tone utility
  // wrappers, and domain icon components.
  const { Story } = defineMeta({
    title: "Foundations/Icons",
    component: IconsPanel,
    parameters: { layout: "padded" },
  });
</script>

<Story name="Iconography" />
