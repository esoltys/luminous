<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { emit } from "@tauri-apps/api/event";
  import { SPECTROGRAM_PRESET } from "../visualizers/spectrogram";
  import VisualizerCanvas from "./VisualizerCanvas.svelte";

  const { Story } = defineMeta({
    title: "Visualizers/Spectrogram",
    component: VisualizerCanvas,
    args: { preset: SPECTROGRAM_PRESET, size: "full" },
    parameters: { ipc: { set_visualizer_feed: null } },
  });

  /** A synthetic detail feed: a wandering tone over a steady bass, ~30 frames a second. */
  function playDetail() {
    let t = 0;
    const timer = setInterval(() => {
      t++;
      const tone = 70 + 30 * Math.sin(t / 25);
      const rows = Array.from({ length: 128 }, (_, row) =>
        Math.max(0.9 - Math.abs(row - 24) / 12, 0.8 - Math.abs(row - tone) / 8, 0),
      );
      void emit("detail-data", { rows });
    }, 33);
    return () => clearInterval(timer);
  }
</script>

<Story name="Immersive">
  {#snippet template(args)}
    <div {@attach playDetail} class="h-[30rem] w-full bg-brand-main">
      <VisualizerCanvas {...args} class="block h-full w-full" />
    </div>
  {/snippet}
</Story>

<Story name="Player bar" args={{ size: "mini" }}>
  {#snippet template(args)}
    <div {@attach playDetail} class="h-7 w-24 bg-brand-playerbar">
      <VisualizerCanvas {...args} class="block h-full w-full" />
    </div>
  {/snippet}
</Story>

<Story name="Preview" args={{ size: "mini", preview: true }}>
  {#snippet template(args)}
    <div class="h-7 w-24 bg-brand-playerbar">
      <VisualizerCanvas {...args} class="block h-full w-full" />
    </div>
  {/snippet}
</Story>
