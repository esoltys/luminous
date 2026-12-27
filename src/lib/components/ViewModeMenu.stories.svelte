<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import ViewModeMenu from "./ViewModeMenu.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // One button for a section's layout; the menu names Cards, Compact and Rows.
  const { Story } = defineMeta({
    title: "Inputs/ViewModeMenu",
    component: ViewModeMenu,
    args: { mode: "cards", onchange: fn() },
    argTypes: { mode: { control: "inline-radio", options: ["cards", "compact", "rows"] } },
  });
</script>

{#snippet template(args: ComponentProps<typeof ViewModeMenu>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <ViewModeMenu
        {...props}
        onchange={(mode) => {
          set({ mode });
          props.onchange(mode);
        }}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="Cards" {template} />
<Story name="Rows" args={{ mode: "rows" }} {template} />
