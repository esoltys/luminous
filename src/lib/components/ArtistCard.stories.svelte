<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ArtistCard from "./ArtistCard.svelte";
  import type { AlbumItem, ArtistItem } from "../types";

  // No portrait or album art is reachable without a backend, so the card shows
  // its artist placeholder; the album list still drives the card's counts.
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
    title: "Cards/ArtistCard",
    component: ArtistCard,
    render: template,
    args: { artist, artistAlbums, onclick: fn() },
  });
</script>

<!-- The card fills its grid cell, so give it one of the grid's widths. -->
{#snippet template(args: { artist: ArtistItem; artistAlbums: AlbumItem[]; onclick?: () => void })}
  <div class="w-48">
    <ArtistCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<Story
  name="Single album"
  args={{
    artist: { ...artist, album_count: 1, song_count: 17 },
    artistAlbums: artistAlbums.slice(0, 1),
  }}
/>
<Story
  name="Long name"
  args={{ artist: { ...artist, name: "Godspeed You! Black Emperor" }, artistAlbums: [] }}
/>
