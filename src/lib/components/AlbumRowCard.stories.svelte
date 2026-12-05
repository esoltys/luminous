<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import AlbumRowCard from "./AlbumRowCard.svelte";
  import type { AlbumItem } from "../types";

  // The compact (row) form of AlbumCard, used when a view's card appearance is
  // set to rows. The fixtures answer the cover request with "no cover", so the
  // row shows its placeholder.
  const album: AlbumItem = {
    artist: "Boards of Canada",
    album: "Music Has the Right to Children",
    year: 1998,
    track_count: 17,
    disc_count: 1,
    art_embedded: true,
    art_automatic: null,
    art_manual: null,
    sample_song_id: 1,
    rating: -1,
    total_duration_nanosec: 0,
  };

  const { Story } = defineMeta({
    title: "Cards/AlbumRowCard",
    component: AlbumRowCard,
    render: template,
    args: { album, onclick: fn() },
  });
</script>

{#snippet template(args: { album: AlbumItem; onclick?: () => void; progressPercent?: number })}
  <div class="w-96">
    <AlbumRowCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<!-- Ranked charts (most played) draw each row's share of listening behind it. -->
<Story name="In a chart" args={{ progressPercent: 64 }} />
<Story
  name="Long title"
  args={{
    album: {
      ...album,
      artist: "Godspeed You! Black Emperor",
      album: "Lift Your Skinny Fists Like Antennas to Heaven",
      year: 2000,
    },
  }}
/>
