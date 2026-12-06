<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import DiscoverArtistCard from "./DiscoverArtistCard.svelte";
  import type { DiscoverRecommendation } from "../types";

  // An artist recommended in Discover: why it was suggested (artists in the
  // user's library and shared tags) and feedback buttons to tune what comes
  // next. `mode` switches between the card and its compact row form.
  const item: DiscoverRecommendation = {
    artist_key: "tycho",
    artist_name: "Tycho",
    musicbrainz_artist_id: "00000000-0000-4000-8000-0000000000a1",
    score: 0.82,
    reasons: [
      { artist_name: "Boards of Canada", weight: 0.6 },
      { artist_name: "Bonobo", weight: 0.3 },
    ],
    matched_tags: ["ambient", "downtempo", "electronic"],
    feedback: null,
    first_seen_at: 1_767_225_600,
  };

  const { Story } = defineMeta({
    title: "Cards/DiscoverArtistCard",
    component: DiscoverArtistCard,
    parameters: { ...a11yWaivers({ "target-size": { issue: 2646 } }) },
    render: template,
    args: { item, mode: "cards", onFeedback: fn() },
  });
</script>

{#snippet template(args: ComponentProps<typeof DiscoverArtistCard>)}
  <div class={args.mode === "rows" ? "w-[32rem]" : "w-56"}>
    <DiscoverArtistCard {...args} />
  </div>
{/snippet}

<Story name="Card" />
<Story name="Liked" args={{ item: { ...item, feedback: "more_like_this" } }} />
<Story name="Row" args={{ mode: "rows" }} />
