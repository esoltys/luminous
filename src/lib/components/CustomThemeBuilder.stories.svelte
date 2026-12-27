<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import { LUMINOUS_DARK_COLORS } from "../stores/theme.svelte";
  import CustomThemeBuilder from "./CustomThemeBuilder.svelte";

  const { Story } = defineMeta({
    title: "Settings/CustomThemeBuilder",
    component: CustomThemeBuilder,
    args: { onclose: fn() },
  });
</script>

<Story name="New theme" />
<Story
  name="Editing"
  args={{
    theme: {
      id: "custom-emerald",
      name: "Emerald Coast",
      colors: LUMINOUS_DARK_COLORS,
      isCustom: true,
    },
  }}
/>
