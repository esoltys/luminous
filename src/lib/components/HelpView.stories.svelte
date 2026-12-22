<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import HelpView from "./HelpView.svelte";

  const { Story } = defineMeta({
    title: "Navigation/HelpView",
    component: HelpView,
    parameters: { layout: "fullscreen" },
  });

  /** Stands the browser's connection down for one story. */
  function goOffline() {
    Object.defineProperty(navigator, "onLine", { configurable: true, get: () => false });
    // Deleting the override uncovers the browser's own property again.
    return () => void delete (navigator as { onLine?: boolean }).onLine;
  }
</script>

<Story name="Default" />

<Story name="Offline" beforeEach={goOffline} />
