<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PlaylistCard from "./PlaylistCard.svelte";
  import { samplePlaylist as playlist } from "../testing/storyData";
  import type { Playlist } from "../types";

  // The card loads the playlist's tracks for its cover stack
  // (get_playlist_tracks); the shared fixtures reply with no tracks, so every
  // story shows the playlist's kind placeholder instead of album covers.
  const { Story } = defineMeta({
    title: "Cards/PlaylistCard",
    component: PlaylistCard,
    args: { playlist, widthClass: "w-48", onclick: fn() },
  });
</script>

<Story name="Custom" />
<Story name="Compact" args={{ compact: true, widthClass: "w-32" }} />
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
<Story
  name="Radio playlist"
  args={{ playlist: { ...playlist, name: "Kootenay Radio", kind: "station_list" } }}
/>
<Story
  name="Smart radio playlist"
  args={{
    playlist: {
      ...playlist,
      name: "Country Music Canada",
      kind: "station_list",
      dynamic_enabled: true,
    },
  }}
/>
<Story name="Empty" args={{ playlist: { ...playlist, name: "New playlist", track_count: 0 } }} />
