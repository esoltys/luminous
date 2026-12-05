<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PopulationModeTabs from "./PopulationModeTabs.svelte";
  import type { ComponentProps } from "svelte";
  import { updateArgs } from "../testing/storyArgs";

  // The fill-mode switcher on auto playlists: which songs the playlist is
  // filled from. The parent owns the mode, so a click writes it back to the
  // story's args (and the sliding indicator follows).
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

{#snippet template(args: ComponentProps<typeof PopulationModeTabs>, context: { id: string })}
  <PopulationModeTabs
    {...args}
    onChange={(mode) => {
      updateArgs(context, { mode });
      args.onChange(mode);
    }}
  />
{/snippet}

<Story name="All" {template} />
<Story name="Discover" args={{ mode: "discover" }} {template} />
<Story name="Disabled" args={{ disabled: true }} {template} />
