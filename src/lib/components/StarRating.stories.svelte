<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import StarRating from "./StarRating.svelte";

  // Half-star ratings. With `onRate` the stars are interactive; the parent owns
  // the rating, so the template keeps it in local state to make clicks stick.
  const { Story } = defineMeta({
    title: "Primitives/StarRating",
    component: StarRating,
    args: { rating: 3.5, size: "sm", revealOnInteract: false, onRate: fn() },
    argTypes: { rating: { control: { type: "range", min: -1, max: 5, step: 0.5 } } },
  });
</script>

<script lang="ts">
  let picked = $state<number | null>(null);
</script>

{#snippet interactive(args: {
  rating: number;
  size?: "sm" | "md";
  revealOnInteract?: boolean;
  onRate: (rating: number) => void;
})}
  <StarRating
    {...args}
    rating={picked ?? args.rating}
    onRate={(rating) => {
      picked = rating;
      args.onRate(rating);
    }}
  />
{/snippet}

<Story name="Rated" template={interactive} />
<Story name="Unrated" args={{ rating: -1 }} template={interactive} />
<Story name="Medium" args={{ size: "md" }} template={interactive} />
<!-- Without onRate the stars only display the rating. -->
<Story name="Read-only" args={{ rating: 4, onRate: undefined }} />
