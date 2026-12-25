<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import StationPlaylistTable from "./StationPlaylistTable.svelte";

  // A station list's rows, with directory details and the station context menu.
  const { Story } = defineMeta({
    title: "Radio/StationPlaylistTable",
    component: StationPlaylistTable,
    args: {
      playlist: { id: 1, name: "Jazz stations", kind: "station_list" } as never,
      items: [],
      reorderable: true,
      onPlayRow: fn(),
      onRemove: fn(),
      onReorder: fn(),
    },
  });
</script>

{#snippet emptyState()}
  <p class="py-12 text-center text-brand-text-secondary">No stations yet.</p>
{/snippet}

<Story name="Empty" args={{ emptyState }} />
