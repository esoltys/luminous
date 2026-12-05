<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import HeartToggle from "./HeartToggle.svelte";

  // A song's loved state: loved (1), neutral (0) or hated (-1). The parent owns
  // the state, so the template keeps it in local state to make clicks stick.
  const { Story } = defineMeta({
    title: "Primitives/HeartToggle",
    component: HeartToggle,
    args: { loved: 0, sizeClass: "w-6 h-6", onSetLoved: fn() },
    argTypes: { loved: { control: "inline-radio", options: [1, 0, -1] } },
  });
</script>

<script lang="ts">
  let picked = $state<number | null>(null);
</script>

{#snippet template(args: {
  loved: number;
  sizeClass?: string;
  onSetLoved: (loved: number) => void;
})}
  <HeartToggle
    {...args}
    loved={picked ?? args.loved}
    onSetLoved={(loved) => {
      picked = loved;
      args.onSetLoved(loved);
    }}
  />
{/snippet}

<Story name="Neutral" {template} />
<Story name="Loved" args={{ loved: 1 }} {template} />
<Story name="Hated" args={{ loved: -1 }} {template} />
