<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import AlbumCard from "./AlbumCard.svelte";
  import type { AlbumItem } from "../types";

  const album: AlbumItem = {
    artist: "Boards of Canada",
    album: "Music Has the Right to Children",
    year: 1998,
    track_count: 17,
    disc_count: 1,
    // An embedded cover makes CoverArt ask the backend for it (get_cover_art_uri),
    // which the shared fixtures answer with "no cover", so the card shows its
    // placeholder: this story renders entirely from the fake backend.
    art_embedded: true,
    art_automatic: null,
    art_manual: null,
    sample_song_id: 1,
    rating: -1,
    total_duration_nanosec: 0,
  };

  const { Story } = defineMeta({
    title: "Cards/AlbumCard",
    component: AlbumCard,
    args: { album, showArtist: true, widthClass: "w-48", onclick: fn() },
  });
</script>

<Story name="Default" />
<Story name="Without artist" args={{ showArtist: false }} />
<!-- A per-story backend reply: the cover request never settles, so the card
     stays in its loading state. -->
<Story name="Cover loading" parameters={{ ipc: { get_cover_art_uri: new Promise(() => {}) } }} />
<Story name="Box set" args={{ album: { ...album, album: "Complete Recordings", disc_count: 4 } }} />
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
