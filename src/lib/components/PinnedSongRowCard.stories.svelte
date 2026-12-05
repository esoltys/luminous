<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import PinnedSongRowCard from "./PinnedSongRowCard.svelte";
  import { sampleSong as song } from "../testing/storyData";

  // The compact (row) form of PinnedSongCard, used when a view's card
  // appearance is set to rows.
  const { Story } = defineMeta({
    title: "Cards/PinnedSongRowCard",
    component: PinnedSongRowCard,
    render: template,
    args: { song, onclick: fn() },
  });
</script>

{#snippet template(args: ComponentProps<typeof PinnedSongRowCard>)}
  <div class="w-96">
    <PinnedSongRowCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
