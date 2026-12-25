<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PlaylistHeader from "./PlaylistHeader.svelte";
  import { getPlaylistCapabilities } from "../utils/playlist";

  // The title, counts, actions and artwork above a playlist's songs.
  const { Story } = defineMeta({
    title: "Playlists/PlaylistHeader",
    component: PlaylistHeader,
    args: {
      playlist: { id: 1, name: "Late night drives", kind: "custom" } as never,
      capabilities: getPlaylistCapabilities("custom"),
      displayTitle: "Late night drives",
      sizeStatus: null,
      onPlayAll: fn(),
      onSaveQueue: fn(),
      onShare: fn(),
      onToggleOverflow: fn(),
    },
  });
</script>

<Story name="Custom playlist" />
<Story
  name="Queue"
  args={{
    playlist: { id: 2, name: "Queue", kind: "queue", is_queue: true } as never,
    capabilities: getPlaylistCapabilities("queue"),
    displayTitle: "Queue",
  }}
/>
