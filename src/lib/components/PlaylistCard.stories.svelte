<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PlaylistCard from "./PlaylistCard.svelte";
  import type { Playlist } from "../types";

  // The card loads the playlist's tracks for its cover stack
  // (get_playlist_tracks); the shared fixtures reply with no tracks, so every
  // story shows the playlist's kind placeholder instead of album covers.
  const playlist: Playlist = {
    id: 7,
    name: "Late night drives",
    dynamic_enabled: false,
    created: 1_767_225_600,
    updated: 1_767_225_600,
    track_count: 42,
    is_queue: false,
    kind: "custom",
  };

  const { Story } = defineMeta({
    title: "Cards/PlaylistCard",
    component: PlaylistCard,
    args: { playlist, widthClass: "w-48", onClick: fn() },
  });
</script>

<Story name="Custom" />
<Story
  name="Smart"
  args={{
    playlist: { ...playlist, name: "Rated 4 stars and up", kind: "smart", dynamic_enabled: true },
  }}
/>
<Story
  name="Queue"
  args={{ playlist: { ...playlist, id: 1, name: "Queue", kind: "queue", is_queue: true } }}
/>
<Story
  name="Linked to a file"
  args={{ playlist: { ...playlist, source_path: "D:/Music/Playlists/late-night-drives.m3u8" } }}
/>
<Story
  name="File conflict"
  args={{
    playlist: {
      ...playlist,
      source_path: "D:/Music/Playlists/late-night-drives.m3u8",
      source_conflict: true,
    },
  }}
/>
<Story name="Empty" args={{ playlist: { ...playlist, name: "New playlist", track_count: 0 } }} />
