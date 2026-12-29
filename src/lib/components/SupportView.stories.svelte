<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import SupportView from "./SupportView.svelte";

  const { Story } = defineMeta({
    title: "Views/SupportView",
    component: SupportView,
    parameters: { layout: "fullscreen" },
  });
</script>

<Story name="Default" />
