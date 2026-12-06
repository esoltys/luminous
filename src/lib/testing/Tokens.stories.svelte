<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import TokensPanel from "./TokensPanel.svelte";

  // Every design token with its role, its value in the token file and its live
  // value on the page. Use the Theme and Artwork toolbar controls to watch the
  // runtime colours follow the theme while their contracts hold.
  const { Story } = defineMeta({
    title: "Foundations/Tokens",
    component: TokensPanel,
    parameters: { layout: "padded" },
  });
</script>

<Story name="All tokens" />
