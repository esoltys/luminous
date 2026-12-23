<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import ErrorWithDetails from "./ErrorWithDetails.svelte";

  const { Story } = defineMeta({
    title: "Primitives/ErrorWithDetails",
    component: ErrorWithDetails,
    args: { failed: "Couldn't update the station directory. Check your connection, then retry." },
  });
</script>

<Story name="With details" args={{ error: "error sending request: connection refused" }} />
<Story name="Expected failure" args={{ error: '{"code":"offline"}' }} />
