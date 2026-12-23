<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import DeviceSyncFailuresModal from "./DeviceSyncFailuresModal.svelte";
  import { devicesStore } from "../../stores/devices.svelte";

  const { Story } = defineMeta({
    title: "Devices/DeviceSyncFailuresModal",
    component: DeviceSyncFailuresModal,
    parameters: { layout: "fullscreen", docs: { story: { inline: false, height: "480px" } } },
    beforeEach: () => {
      devicesStore.shownFailures = {
        device: "Walkman",
        failures: [
          {
            path: "MUSIC/Artist/Album/01 Song.mp3",
            song: { artist: "Artist", album: "Album", title: "Song" },
            reason: "conversionFailed" as const,
            message: "decoder error",
          },
          {
            path: "MUSIC/Playlists/Favourites.m3u8",
            song: { artist: null, album: null, title: null },
            reason: "deviceFull" as const,
            message: "no space left",
          },
        ],
      };
      return () => (devicesStore.shownFailures = null);
    },
  });
</script>

<Story name="Failed songs" />
