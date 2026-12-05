<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import ViewModeToggle from "./ViewModeToggle.svelte";
  import { updateArgs } from "../testing/storyArgs";

  // Switches a collection between cards and compact rows. The parent owns the
  // mode; here a click writes it back to the story's args.
  const { Story } = defineMeta({
    title: "Primitives/ViewModeToggle",
    component: ViewModeToggle,
    args: { mode: "cards", onChange: fn() },
    argTypes: { mode: { control: "inline-radio", options: ["cards", "rows"] } },
  });
</script>

{#snippet template(args: ComponentProps<typeof ViewModeToggle>, context: { id: string })}
  <ViewModeToggle
    {...args}
    onChange={(mode) => {
      updateArgs(context, { mode });
      args.onChange(mode);
    }}
  />
{/snippet}

<Story name="Cards" {template} />
<Story name="Rows" args={{ mode: "rows" }} {template} />
