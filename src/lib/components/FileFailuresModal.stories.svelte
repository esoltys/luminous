<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import FileFailuresModal from "./FileFailuresModal.svelte";
  import { failureListStore } from "../stores/failureList.svelte";

  const { Story } = defineMeta({
    title: "Feedback/FileFailuresModal",
    component: FileFailuresModal,
    parameters: { layout: "fullscreen", docs: { story: { inline: false, height: "480px" } } },
    beforeEach: () => {
      failureListStore.shown = {
        title: "Files not organized",
        failures: [
          {
            path: "Music/Artist/Album/01 Song.mp3",
            reasonKey: "fileFailure.accessDenied",
            message: "Access is denied.",
          },
          {
            path: "MUSIC/Playlists/Favourites.m3u8",
            label: "Artist, Song",
            reasonKey: "devices.syncReason.deviceFull",
            message: "no space left",
          },
        ],
      };
      return () => (failureListStore.shown = null);
    },
  });
</script>

<Story name="Failed files" />
