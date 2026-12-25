<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import DeletePlaylistDialog from "./DeletePlaylistDialog.svelte";

  // The one confirmation for deleting a playlist. A playlist backed by a file names the file.
  const { Story } = defineMeta({
    title: "Overlays/DeletePlaylistDialog",
    component: DeletePlaylistDialog,
    parameters: { layout: "fullscreen", docs: { story: { inline: false, height: "360px" } } },
    args: {
      playlist: { id: 1, name: "Late night drives", kind: "custom" } as never,
      onConfirm: fn(),
      onCancel: fn(),
    },
  });
</script>

<Story name="In the library" />
<Story
  name="Backed by a file"
  args={{
    playlist: {
      id: 2,
      name: "Road trip",
      kind: "custom",
      source_path: "D:/Music/road-trip.m3u8",
    } as never,
  }}
/>
