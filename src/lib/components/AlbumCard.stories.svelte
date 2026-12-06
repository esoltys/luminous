<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import { fn } from "storybook/test";
  import AlbumCard from "./AlbumCard.svelte";
  import { sampleAlbum as album } from "../testing/storyData";
  import type { AlbumItem } from "../types";

  const { Story } = defineMeta({
    title: "Cards/AlbumCard",
    component: AlbumCard,
    parameters: { ...a11yWaivers({ "target-size": { issue: 2646 } }) },
    args: { album, showArtist: true, widthClass: "w-48", onclick: fn() },
  });
</script>

<Story name="Default" />
<Story name="Without artist" args={{ showArtist: false }} />
<!-- A per-story backend reply: the cover request never settles, so the card
     stays in its loading state. A story with its own replies gets its own
     frame on the Docs page, where inline stories share one backend. -->
<Story
  name="Cover loading"
  parameters={{
    ipc: { get_cover_art_uri: new Promise(() => {}) },
    docs: { story: { inline: false, height: "320px" } },
  }}
/>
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
