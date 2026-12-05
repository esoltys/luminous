<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import AutoPlaylistRowCard from "./AutoPlaylistRowCard.svelte";

  // The compact (row) form of AutoPlaylistCard, used when a view's card
  // appearance is set to rows.
  const { Story } = defineMeta({
    title: "Cards/AutoPlaylistRowCard",
    component: AutoPlaylistRowCard,
    render: template,
    args: { label: "Favourites", kind: "favourites", trackCount: 128, onClick: fn() },
  });
</script>

{#snippet template(args: {
  label: string;
  kind: "favourites" | "genre" | "decade" | "most_played";
  selector?: string;
  trackCount: number;
  onClick: () => void;
})}
  <div class="w-96">
    <AutoPlaylistRowCard {...args} />
  </div>
{/snippet}

<Story name="Favourites" />
<Story name="Genre" args={{ label: "Folk Metal", kind: "genre", selector: "Folk Metal" }} />
<Story name="Decade" args={{ label: "1990s", kind: "decade", selector: "1990" }} />
