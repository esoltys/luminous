<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import QualityBadge from "./QualityBadge.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { sampleSong } from "../testing/storyData";
  import type { Song } from "../types";

  // The playing song's quality tier, shown beside the seek bar. It reads the
  // song from playerStore (with no backend, there's no output pipeline to ask),
  // so each story plays a song in a different format.
  function playing(song: Partial<Song>) {
    return () => {
      const previous = playerStore.currentSong;
      playerStore.currentSong = { ...sampleSong, ...song };
      return () => {
        playerStore.currentSong = previous;
      };
    };
  }

  const { Story } = defineMeta({
    title: "Primitives/QualityBadge",
    component: QualityBadge,
    args: { interactive: true },
    // Stories mutate the shared reactive playerStore.currentSong, so each Docs
    // story needs its own iframe to avoid overwriting sibling stories on the page.
    parameters: {
      docs: { story: { inline: false, height: "80px" } },
    },
  });
</script>

<Story name="Hi-Res" beforeEach={playing({ filetype: "FLAC", samplerate: 96000, bitdepth: 24 })} />
<Story name="HQ" beforeEach={playing({ filetype: "FLAC", samplerate: 44100, bitdepth: 16 })} />
<Story name="SQ" beforeEach={playing({ filetype: "MP3", bitrate: 320 })} />
<Story name="LQ" beforeEach={playing({ filetype: "MP3", bitrate: 128 })} />
<Story
  name="Static (non-interactive)"
  args={{ interactive: false }}
  beforeEach={playing({ filetype: "FLAC", samplerate: 96000, bitdepth: 24 })}
/>
