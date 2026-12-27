<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { updaterStore } from "../stores/updater.svelte";
  import AddonsMovedNotice from "./AddonsMovedNotice.svelte";

  // The notice only shows in the Store build.
  function storeBuild() {
    const previous = updaterStore.installFormat;
    updaterStore.installFormat = { format: "msix", human_name: "", supports_self_update: false };
    return () => {
      updaterStore.installFormat = previous;
    };
  }

  const { Story } = defineMeta({
    title: "Settings/AddonsMovedNotice",
    component: AddonsMovedNotice,
    render: template,
    beforeEach: storeBuild,
  });
</script>

{#snippet template()}
  <div class="w-full max-w-[44rem]">
    <AddonsMovedNotice />
  </div>
{/snippet}

<Story name="Default" />
