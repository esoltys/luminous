<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ArtistRowCard from "./ArtistRowCard.svelte";
  import type { AlbumItem, ArtistItem } from "../types";

  // The compact (row) form of ArtistCard, used when a view's card appearance
  // is set to rows. No portrait is reachable without a backend, so the row
  // shows its artist placeholder.
  const artist: ArtistItem = {
    name: "Boards of Canada",
    album_count: 3,
    song_count: 52,
    genre: "Electronic",
    portrait_uri: null,
    band_logo_uri: null,
    fanart_uri: null,
  };

  function album(name: string, year: number): AlbumItem {
    return {
      artist: artist.name,
      album: name,
      year,
      track_count: 17,
      disc_count: 1,
      art_embedded: false,
      art_automatic: null,
      art_manual: null,
      rating: -1,
      total_duration_nanosec: 0,
    };
  }

  const artistAlbums = [
    album("Music Has the Right to Children", 1998),
    album("Geogaddi", 2002),
    album("The Campfire Headphase", 2005),
  ];

  const { Story } = defineMeta({
    title: "Cards/ArtistRowCard",
    component: ArtistRowCard,
    render: template,
    args: { artist, artistAlbums, onclick: fn() },
  });
</script>

{#snippet template(args: {
  artist: ArtistItem;
  artistAlbums: AlbumItem[];
  onclick?: () => void;
  progressPercent?: number;
})}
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
