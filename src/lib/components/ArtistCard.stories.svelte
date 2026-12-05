<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ArtistCard from "./ArtistCard.svelte";
  import { sampleArtist as artist, sampleArtistAlbums as artistAlbums } from "../testing/storyData";
  import type { AlbumItem, ArtistItem } from "../types";

  // No portrait or album art is reachable without a backend, so the card shows
  // its artist placeholder; the album list still drives the card's counts.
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
  name="Long name"
  args={{ artist: { ...artist, name: "Godspeed You! Black Emperor" }, artistAlbums: [] }}
/>
