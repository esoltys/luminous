<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import AlbumRowCard from "./AlbumRowCard.svelte";
  import { sampleAlbum as album } from "../testing/storyData";

  // The compact (row) form of AlbumCard, used when a view's card appearance is
  // set to rows. The fixtures answer the cover request with "no cover", so the
  // row shows its placeholder.
  const { Story } = defineMeta({
    title: "Cards/AlbumRowCard",
    component: AlbumRowCard,
    parameters: { ...a11yWaivers({ "nested-interactive": { issue: 2639 } }) },
    render: template,
    args: { album, onclick: fn() },
  });
</script>

{#snippet template(args: ComponentProps<typeof AlbumRowCard>)}
  <div class="w-96">
    <AlbumRowCard {...args} />
  </div>
{/snippet}

<Story name="Default" />
<!-- Ranked charts (most played) draw each row's share of listening behind it. -->
<Story
  name="In a chart"
  parameters={{ ...a11yWaivers({ "color-contrast": { issue: 2645 } }) }}
  args={{ progressPercent: 64 }}
/>
<Story
  name="Long title"
  args={{
    album: {
      ...album,
      artist: "Godspeed You! Black Emperor",
      album: "Lift Your Skinny Fists Like Antennas to Heaven",
      year: 2000,
    },
  }}
/>
