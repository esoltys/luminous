<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import { fn } from "storybook/test";
  import SongRating from "./SongRating.svelte";
  import { prefs } from "../stores/prefs.svelte";

  // The rating control in song and album rows. Songs follow the user's rating
  // style setting (heart, stars or both); albums always show stars, since they
  // have no loved state. Each story sets the style it shows, and puts the
  // previous style back afterwards.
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
    parameters: { ...a11yWaivers({ "target-size": { issue: 2646 } }) },
    args: { rating: 4, loved: 1, size: "sm", isAlbum: false, onRate: fn(), onSetLoved: fn() },
  });
</script>

<Story name="Heart style" beforeEach={ratingStyle("heart")} />
<Story name="Stars style" beforeEach={ratingStyle("stars")} />
<Story name="Both styles" beforeEach={ratingStyle("both")} />
<Story name="Album" args={{ isAlbum: true, rating: 3.5 }} beforeEach={ratingStyle("heart")} />
