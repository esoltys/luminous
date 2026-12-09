<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import SongRating from "./SongRating.svelte";
  import { prefs } from "../stores/prefs.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // The rating control in song and album rows. Songs follow the user's rating
  // style setting (heart, stars or both); albums always show stars, since they
  // have no loved state. Each story sets the style it shows, and puts the
  // previous style back afterwards. The parent owns rating and loved, so clicks
  // write back to the story's args.
  function ratingStyle(style: typeof prefs.ratingStyle) {
    return () => {
      const previous = prefs.ratingStyle;
      prefs.ratingStyle = style;
      return () => {
        prefs.ratingStyle = previous;
      };
    };
  }

  const { Story } = defineMeta({
    title: "Primitives/SongRating",
    component: SongRating,
    args: { rating: 4, loved: 1, size: "sm", isAlbum: false, onRate: fn(), onSetLoved: fn() },
    argTypes: {
      rating: { control: { type: "range", min: -1, max: 5, step: 0.5 } },
      loved: { control: "inline-radio", options: [1, 0, -1] },
    },
    // Stories mutate the shared reactive prefs.ratingStyle store, so each Docs
    // story needs its own iframe to avoid overwriting sibling stories on the page.
    parameters: {
      docs: { story: { inline: false, height: "72px" } },
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof SongRating>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <SongRating
        {...props}
        onRate={(rating) => {
          set({ rating });
          props.onRate?.(rating);
        }}
        onSetLoved={(loved) => {
          set({ loved });
          props.onSetLoved?.(loved);
        }}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="Heart style" beforeEach={ratingStyle("heart")} {template} />
<Story name="Heart neutral" args={{ loved: 0 }} beforeEach={ratingStyle("heart")} {template} />
<Story name="Heart hated" args={{ loved: -1 }} beforeEach={ratingStyle("heart")} {template} />
<!-- With reduced motion, loving a song still answers the click, but gently:
     the heart fades up over 150ms instead of pulsing, and the burst ring is
     left out. Fewer and gentler, never zero (docs/UI_CONVENTIONS.md). -->
<Story
  name="Reduced motion"
  args={{ loved: 0 }}
  globals={{ reducedMotion: "reduce" }}
  beforeEach={ratingStyle("heart")}
  {template}
/>
<Story name="Stars style" beforeEach={ratingStyle("stars")} {template} />
<Story name="Both styles" beforeEach={ratingStyle("both")} {template} />
<Story
  name="Album"
  args={{ isAlbum: true, rating: 3.5 }}
  beforeEach={ratingStyle("heart")}
  {template}
/>
