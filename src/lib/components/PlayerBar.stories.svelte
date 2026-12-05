<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import PlayerBar from "./PlayerBar.svelte";
  import { playerStore } from "../stores/player.svelte";
  import type { Song } from "../types";

  // The play controls (transport, seek bar, volume, shuffle and repeat) are part
  // of PlayerBar rather than components of their own, so they are shown here in
  // the bar. PlayerBar reads everything from playerStore, which the backend
  // fills from playback events; with no backend, each story sets the store's
  // state directly, the way PlayerBar.test.ts does.
  const song: Song = {
    id: 42,
    source: "local_file",
    filetype: "FLAC",
    path: "/music/boards-of-canada/roygbiv.flac",
    title: "Roygbiv",
    artist: "Boards of Canada",
    album: "Music Has the Right to Children",
    album_artist: "Boards of Canada",
    composer: "",
    genre: "Electronic",
    track: 9,
    disc: 1,
    year: 1998,
    compilation: false,
    length_nanosec: 151_000_000_000,
    beginning_nanosec: 0,
    end_nanosec: 151_000_000_000,
    rating: 4,
    playcount: 12,
    skipcount: 0,
    art_embedded: false,
    art_unset: false,
    unavailable: false,
    loved: 0,
    is_instrumental: true,
    not_included: false,
    isLive: false,
  };

  function setPlayer(
    state: typeof playerStore.state,
    options: { shuffle?: boolean; repeat?: boolean } = {},
  ) {
    playerStore.currentSong = state === "stopped" ? undefined : song;
    playerStore.state = state;
    playerStore.positionNanosec = state === "stopped" ? 0 : 58_000_000_000;
    playerStore.volume = 0.8;
    playerStore.shuffleMode = options.shuffle ? "all" : "off";
    playerStore.repeatMode = options.repeat ? "playlist" : "off";
  }

  // A fixed, song-like loudness envelope for the waveform seek bar (quiet
  // intro, louder middle, fade out), so every render draws the same shape.
  // Peaks are 0-255, the scale get_waveform_data returns.
  const waveform = Array.from({ length: 200 }, (_, i) => {
    const t = i / 199;
    const envelope = Math.min(1, t * 6) * Math.min(1, (1 - t) * 4);
    return Math.round(255 * (0.25 + 0.7 * envelope * (0.6 + 0.4 * Math.abs(Math.sin(i * 0.9)))));
  });

  const { Story } = defineMeta({
    title: "Navigation/PlayerBar",
    component: PlayerBar,
    render: template,
    parameters: {
      layout: "fullscreen",
      ipc: { get_waveform_data: waveform },
      // On the Docs page each story gets its own frame, tall enough for the
      // floating bar (a frame under 160px tall would switch to playbar-only).
      docs: { story: { inline: false, height: "200px" } },
    },
  });
</script>

<!-- The bar floats inset from the bottom of the window, as the app layout
     places it (routes/+layout.svelte). -->
{#snippet template()}
  <div class="relative h-screen">
    <div class="absolute inset-x-4 bottom-4">
      <PlayerBar />
    </div>
  </div>
{/snippet}

<!-- A window too short for anything else shows only the bar, edge to edge,
     as the app layout does in playbar-only mode. -->
{#snippet fillWindow()}
  <div class="flex h-screen w-full flex-col">
    <PlayerBar />
  </div>
{/snippet}

<!-- The bar's layout follows the window width (src/lib/constants.ts): from
     1100px it shows the live spectrum, below 768px it drops Shuffle and Repeat,
     and below 640px it goes compact. Below 160px tall the window shows only
     the bar. Each size story pins the preview to one of those tiers; the
     viewport toolbar switches between them on any story. -->
<Story
  name="Playing"
  beforeEach={() => setPlayer("playing")}
  globals={{ viewport: { value: "wide", isRotated: false } }}
/>
<Story
  name="Paused"
  beforeEach={() => setPlayer("paused")}
  globals={{ viewport: { value: "wide", isRotated: false } }}
/>
<Story
  name="Shuffle and repeat on"
  beforeEach={() => setPlayer("playing", { shuffle: true, repeat: true })}
  globals={{ viewport: { value: "wide", isRotated: false } }}
/>
<Story
  name="Nothing playing"
  beforeEach={() => setPlayer("stopped")}
  globals={{ viewport: { value: "wide", isRotated: false } }}
/>
<Story
  name="Medium window"
  beforeEach={() => setPlayer("playing", { shuffle: true, repeat: true })}
  globals={{ viewport: { value: "medium", isRotated: false } }}
/>
<Story
  name="Narrow window"
  beforeEach={() => setPlayer("playing")}
  globals={{ viewport: { value: "narrow", isRotated: false } }}
/>
<Story
  name="Short window"
  template={fillWindow}
  beforeEach={() => setPlayer("playing", { shuffle: true, repeat: true })}
  globals={{ viewport: { value: "short", isRotated: false } }}
/>
