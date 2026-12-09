<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import StarRating from "./StarRating.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // Half-star ratings. With `onRate` the stars are interactive; the parent owns
  // the rating, so a click writes it back to the story's args.
  const { Story } = defineMeta({
    title: "Primitives/StarRating",
    component: StarRating,
    args: { rating: 3.5, size: "sm", revealOnInteract: false, onRate: fn() },
    argTypes: { rating: { control: { type: "range", min: -1, max: 5, step: 0.5 } } },
  });
</script>

{#snippet interactive(args: ComponentProps<typeof StarRating>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <StarRating
        {...props}
        onRate={(rating) => {
          set({ rating });
          props.onRate?.(rating);
        }}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="Rated" template={interactive} />
<Story name="Unrated" args={{ rating: -1 }} template={interactive} />
<Story name="Medium" args={{ size: "md" }} template={interactive} />
<!-- Without onRate the stars only display the rating. -->
<Story name="Read-only" args={{ rating: 4, onRate: undefined }} />
