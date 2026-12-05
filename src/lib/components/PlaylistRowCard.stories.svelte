<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import PlaylistRowCard from "./PlaylistRowCard.svelte";
  import type { Playlist } from "../types";

  // The compact (row) form of PlaylistCard, used when a view's card appearance
  // is set to rows.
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
    title: "Cards/PlaylistRowCard",
    component: PlaylistRowCard,
    render: template,
    args: { playlist, onClick: fn() },
  });
</script>

{#snippet template(args: { playlist: Playlist; onClick: () => void; countLabel?: string })}
  <div class="w-96">
    <PlaylistRowCard {...args} />
  </div>
{/snippet}

<Story name="Custom" />
<Story
  name="Smart"
  args={{
    playlist: { ...playlist, name: "Rated 4 stars and up", kind: "smart", dynamic_enabled: true },
  }}
/>
<!-- Radio's My Stations shows saved station lists as playlists, counted in
     stations rather than songs. -->
<Story
  name="Station list"
  args={{ playlist: { ...playlist, name: "Morning stations" }, countLabel: "12 stations" }}
/>
