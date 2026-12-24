<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import SongProgressStrip from "./SongProgressStrip.svelte";
  import { sampleSong } from "$lib/testing/storyData";

  const MINUTE = 60_000_000_000;
  const song = { ...sampleSong, length_nanosec: 4 * MINUTE };

  const { Story } = defineMeta({
    title: "Playback/SongProgressStrip",
    component: SongProgressStrip,
    args: { song, positionNanosec: 1.5 * MINUTE },
  });
</script>

{#snippet frame(
  args: ComponentProps<typeof SongProgressStrip>,
  art: string,
  dir: "ltr" | "rtl" = "ltr",
)}
  <div
    {dir}
    class="@container relative h-[358px] w-[358px] overflow-hidden border border-brand-border/30"
    style="background: {art}"
  >
    <SongProgressStrip {...args} />
  </div>
{/snippet}

<Story name="Dark artwork">
  {#snippet template(args)}{@render frame(args, "#111")}{/snippet}
</Story>

<Story name="Light artwork">
  {#snippet template(args)}{@render frame(args, "#f4f1e8")}{/snippet}
</Story>

<Story name="Right to left">
  {#snippet template(args)}{@render frame(args, "#556", "rtl")}{/snippet}
</Story>

<!-- Live radio and streams have no honest fraction: nothing is drawn. -->
<Story name="Live (hidden)" args={{ song: { ...song, isLive: true } }}>
  {#snippet template(args)}{@render frame(args, "#556")}{/snippet}
</Story>

<!-- The immersive views' version: the full window width, thinner relative to it. -->
<Story name="Stage (immersive)">
  {#snippet template(args)}
    <div class="@container relative h-60 w-[960px] max-w-full overflow-hidden bg-brand-main">
      <SongProgressStrip {...args} variant="stage" />
    </div>
  {/snippet}
</Story>
