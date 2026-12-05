<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import ArtistRowCard from "./ArtistRowCard.svelte";
  import { sampleArtist as artist, sampleArtistAlbums as artistAlbums } from "../testing/storyData";

  // The compact (row) form of ArtistCard, used when a view's card appearance
  // is set to rows. No portrait is reachable without a backend, so the row
  // shows its artist placeholder.
  const { Story } = defineMeta({
    title: "Cards/ArtistRowCard",
    component: ArtistRowCard,
    render: template,
    args: { artist, artistAlbums, onclick: fn() },
  });
</script>

{#snippet template(args: ComponentProps<typeof ArtistRowCard>)}
  <div class="w-96">
    <ArtistRowCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<!-- Ranked charts (most played) draw each row's share of listening behind it. -->
<Story name="In a chart" args={{ progressPercent: 64 }} />
<Story
  name="Long name"
  args={{ artist: { ...artist, name: "Godspeed You! Black Emperor" }, artistAlbums: [] }}
/>
