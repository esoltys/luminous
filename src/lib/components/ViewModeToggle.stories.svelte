<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import ViewModeToggle from "./ViewModeToggle.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // Switches a collection between cards and compact rows. The parent owns the
  // mode; here a click writes it back to the story's args.
  const { Story } = defineMeta({
    title: "Primitives/ViewModeToggle",
    component: ViewModeToggle,
    args: { mode: "cards", onchange: fn() },
    argTypes: { mode: { control: "inline-radio", options: ["cards", "rows"] } },
  });
</script>

{#snippet template(args: ComponentProps<typeof ViewModeToggle>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <ViewModeToggle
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
