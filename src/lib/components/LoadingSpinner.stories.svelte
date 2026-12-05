<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import LoadingSpinner from "./LoadingSpinner.svelte";

  const { Story } = defineMeta({
    title: "Primitives/LoadingSpinner",
    component: LoadingSpinner,
    args: { label: "Loading user guide…", size: "md" },
  });
</script>

<Story name="Medium" />
<Story name="Small" args={{ label: "Loading…", size: "sm" }} />
