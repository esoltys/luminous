<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import AppLogo from "./AppLogo.svelte";

  const { Story } = defineMeta({
    title: "Navigation/AppLogo",
    component: AppLogo,
  });
</script>

<Story name="Default" />
<Story name="With marker" args={{ marker: true }} />
