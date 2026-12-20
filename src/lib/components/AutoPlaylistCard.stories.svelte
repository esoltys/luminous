<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import AutoPlaylistCard from "./AutoPlaylistCard.svelte";

  // A playlist Luminous builds for the user (favourites, a genre, a decade and
  // so on), in the auto playlists grid. With the shared fixtures' empty library
  // it shows its kind's placeholder instead of album covers.
  const { Story } = defineMeta({
    title: "Cards/AutoPlaylistCard",
    component: AutoPlaylistCard,
    args: {
      label: "Favourites",
      kind: "favourites",
      trackCount: 128,
      widthClass: "w-48",
      onclick: fn(),
    },
  });
</script>

<Story name="Favourites" />
<Story name="Compact" args={{ compact: true, widthClass: "w-32" }} />
<Story name="Genre" args={{ label: "Folk Metal", kind: "genre", selector: "Folk Metal" }} />
<Story name="Decade" args={{ label: "1990s", kind: "decade", selector: "1990" }} />
<Story name="Most played" args={{ label: "Most Played", kind: "most_played", trackCount: 50 }} />
