<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ViewModeToggle from "./ViewModeToggle.svelte";
  import type { CollectionViewMode } from "../stores/prefs.svelte";

  // Switches a collection between cards and compact rows. The parent owns the
  // mode, so the template keeps it in local state to make clicks stick.
  const { Story } = defineMeta({
    title: "Primitives/ViewModeToggle",
    component: ViewModeToggle,
    args: { mode: "cards", onChange: fn() },
    argTypes: { mode: { control: "inline-radio", options: ["cards", "rows"] } },
  });
</script>

<script lang="ts">
  let picked = $state<CollectionViewMode | null>(null);
</script>

{#snippet template(args: {
  mode: CollectionViewMode;
  onChange: (mode: CollectionViewMode) => void;
})}
  <ViewModeToggle
    mode={picked ?? args.mode}
    onChange={(mode) => {
      picked = mode;
      args.onChange(mode);
    }}
  />
{/snippet}

<Story name="Cards" {template} />
<Story name="Rows" args={{ mode: "rows" }} {template} />
