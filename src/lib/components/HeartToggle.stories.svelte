<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import HeartToggle from "./HeartToggle.svelte";
  import { updateArgs } from "../testing/storyArgs";

  // A song's loved state: loved (1), neutral (0) or hated (-1). The parent owns
  // the state, so a click writes it back to the story's args.
  const { Story } = defineMeta({
    title: "Primitives/HeartToggle",
    component: HeartToggle,
    args: { loved: 0, sizeClass: "w-6 h-6", onSetLoved: fn() },
    argTypes: { loved: { control: "inline-radio", options: [1, 0, -1] } },
  });
</script>

{#snippet template(args: ComponentProps<typeof HeartToggle>, context: { id: string })}
  <HeartToggle
    {...args}
    onSetLoved={(loved) => {
      updateArgs(context, { loved });
      args.onSetLoved?.(loved);
    }}
  />
{/snippet}

<Story name="Neutral" {template} />
<Story name="Loved" args={{ loved: 1 }} {template} />
<Story name="Hated" args={{ loved: -1 }} {template} />
<!-- With reduced motion, loving a song still answers the click, but gently:
     the heart fades up over 150ms instead of pulsing, and the burst ring is
     left out. Fewer and gentler, never zero (docs/UI_CONVENTIONS.md). -->
<Story name="Reduced motion" globals={{ reducedMotion: "reduce" }} {template} />
