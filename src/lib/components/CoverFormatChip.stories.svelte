<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import CoverFormatChip from "./CoverFormatChip.svelte";
  import GeneratedCover from "./GeneratedCover.svelte";

  // The format of a song with no cover art, over its generated cover (#3298).
  const { Story } = defineMeta({
    title: "Labels/CoverFormatChip",
    component: CoverFormatChip,
    render: template,
    args: { format: "WAV" },
  });

  // The narrowest cover that shows the chip, the player bar, a card and the immersive view.
  const SIZES = [44, 64, 160, 380];
  const SEEDS = ["original-sin", "mirror-of-truth", "guardians-of-light"];
</script>

{#snippet template(args: { format: import("../types").FileType })}
  <div class="flex flex-col gap-4">
    {#each SIZES as size (size)}
      <div class="flex gap-4">
        {#each SEEDS as seed (seed)}
          <div class="relative overflow-hidden" style="width: {size}px; height: {size}px;">
            <GeneratedCover {seed} />
            <CoverFormatChip {...args} />
          </div>
        {/each}
      </div>
    {/each}
  </div>
{/snippet}

<Story name="WAV" />
<Story name="Longest label" args={{ format: "OGG_OPUS" }} />
