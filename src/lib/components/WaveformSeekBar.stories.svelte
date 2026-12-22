<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import WaveformSeekBar from "./WaveformSeekBar.svelte";
  import { playerStore } from "../stores/player.svelte";
  import { sampleSong as song } from "../testing/storyData";

  // The seek bar reads the playing song and position from playerStore, which the backend fills
  // with playback events. With no backend, each story sets the store directly and puts it back
  // when the story is left. It is a keyboard-operable slider: Arrow keys seek 5 s, Page Up /
  // Page Down 10 s, Home / End jump to the ends.
  function setPlayer(live: boolean) {
    const { currentSong, state, positionNanosec } = playerStore;
    const previous = { currentSong, state, positionNanosec, canSeek: playerStore.canSeek };
    playerStore.currentSong = live ? { ...song, isLive: true, length_nanosec: null } : song;
    playerStore.state = live ? "playing" : "paused";
    playerStore.positionNanosec = 58_000_000_000;
    playerStore.canSeek = !live;
    return () => {
      Object.assign(playerStore, previous);
    };
  }

  // A song-like loudness envelope (0-255, the scale get_waveform_data returns).
  const waveform = Array.from({ length: 200 }, (_, i) => {
    const t = i / 199;
    const envelope = Math.min(1, t * 6) * Math.min(1, (1 - t) * 4);
    return Math.round(255 * (0.25 + 0.7 * envelope * (0.6 + 0.4 * Math.abs(Math.sin(i * 0.9)))));
  });

  const { Story } = defineMeta({
    title: "Navigation/WaveformSeekBar",
    component: WaveformSeekBar,
    render: template,
    // Stories mutate the shared reactive playerStore and set parameters.ipc, so
    // each Docs story needs its own iframe.
    parameters: {
      ipc: { get_waveform_data: waveform },
      docs: { story: { inline: false, height: "100px" } },
    },
  });
</script>

{#snippet template()}
  <div class="flex w-96">
    <WaveformSeekBar />
  </div>
{/snippet}

<Story name="Seekable" beforeEach={() => setPlayer(false)} />
<!-- A live radio stream the backend can't seek: shows the live-stream bar,
     announces "Live, 0:58 elapsed" with no total, and stays out of the tab order. -->
<Story name="Live stream (not seekable)" beforeEach={() => setPlayer(true)} />
