<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import AddonVisualizerCard from "./AddonVisualizerCard.svelte";
  import { ADDON_VISUALIZERS } from "../addons/catalog";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";

  // A visualizer add-on in Settings: four theme-adaptive stills (dark and light), where
  // to find presets, and the action for where the user is with it (buy, downloading, open
  // the folder).
  const entry = ADDON_VISUALIZERS[0];

  function addonState(state: AddonState) {
    return () => {
      const previous = addonsStore.statuses[entry.id];
      addonsStore.statuses[entry.id] = { state };
      return () => {
        if (previous) addonsStore.statuses[entry.id] = previous;
        else delete addonsStore.statuses[entry.id];
      };
    };
  }

  const { Story } = defineMeta({
    title: "Cards/AddonVisualizerCard",
    component: AddonVisualizerCard,
    render: template,
    args: { entry },
    // Stories mutate the shared reactive addonsStore.statuses map, so each Docs
    // story needs its own iframe to avoid overwriting sibling stories on the page.
    parameters: {
      docs: { story: { inline: false, height: "430px" } },
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof AddonVisualizerCard>)}
  <div class="w-80">
    <AddonVisualizerCard {...args} />
  </div>
{/snippet}

<Story name="Not owned" beforeEach={addonState("unowned")} />
<Story name="Downloading" beforeEach={addonState("downloading")} />
<Story name="Owned" beforeEach={addonState("owned")} />
