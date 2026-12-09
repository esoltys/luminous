<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import Tabs from "./Tabs.svelte";
  import type { ComponentProps } from "svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // A pill-shaped tab row with a sliding accent indicator. The parent owns the
  // selected value, so a click writes it back to the story's args (and the
  // indicator follows).
  const options = [
    { value: "all", label: "All", title: "Every song" },
    { value: "favourites", label: "Favourites", title: "Songs you have rated highly" },
    { value: "familiar", label: "Familiar", title: "Songs you play often" },
    { value: "discover", label: "Discover", title: "Songs you have not played much" },
    { value: "deep_cuts", label: "Deep Cuts", title: "Rarely played songs" },
  ];

  const { Story } = defineMeta({
    title: "Primitives/Tabs",
    component: Tabs,
    args: {
      options,
      value: "all",
      onchange: fn(),
      ariaLabel: "Fill mode",
      disabled: false,
    },
    argTypes: {
      value: { control: "select", options: options.map((o) => o.value) },
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof Tabs>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <Tabs
        {...props}
        onchange={(value) => {
          set({ value });
          props.onchange(value);
        }}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="First selected" {template} />
<Story name="Middle selected" args={{ value: "discover" }} {template} />
<Story name="Two tabs" args={{ options: options.slice(0, 2), value: "all" }} {template} />
<Story name="Disabled" args={{ disabled: true }} {template} />
