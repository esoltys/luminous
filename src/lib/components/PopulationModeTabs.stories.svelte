<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PopulationModeTabs from "./PopulationModeTabs.svelte";
  import type { QueuePopulationMode } from "../types";

  // The fill-mode switcher on auto playlists: which songs the playlist is
  // filled from. The parent owns the mode, so the template keeps it in local
  // state to make the tabs (and their sliding indicator) clickable here.
  const { Story } = defineMeta({
    title: "Primitives/PopulationModeTabs",
    component: PopulationModeTabs,
    args: { mode: "all", onChange: fn(), disabled: false },
    argTypes: {
      mode: {
        control: "select",
        options: ["all", "favourites", "familiar", "discover", "deep_cuts"],
      },
    },
  });
</script>

<script lang="ts">
  let picked = $state<QueuePopulationMode | null>(null);
</script>

{#snippet template(args: {
  mode: QueuePopulationMode;
  onChange: (mode: QueuePopulationMode) => void;
  disabled?: boolean;
})}
  <PopulationModeTabs
    {...args}
    mode={picked ?? args.mode}
    onChange={(mode) => {
      picked = mode;
      args.onChange(mode);
    }}
  />
{/snippet}

<Story name="All" {template} />
<Story name="Discover" args={{ mode: "discover" }} {template} />
<Story name="Disabled" args={{ disabled: true }} {template} />
