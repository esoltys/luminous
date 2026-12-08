<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { VinylRecordIcon } from "phosphor-svelte";
  import Button from "./Button.svelte";
  import EmptyState from "./EmptyState.svelte";

  const { Story } = defineMeta({
    title: "Primitives/EmptyState",
    component: EmptyState,
    args: {
      icon: VinylRecordIcon,
      title: "No albums yet",
      subtitle: "Add a music folder in Settings to fill your library.",
      pulse: false,
      card: false,
    },
  });
</script>

<Story name="Default" />
<Story name="Card" args={{ card: true }} />
<Story name="Pulsing icon" args={{ pulse: true }} />
<Story name="Title only" args={{ subtitle: "" }} />
<Story name="With actions" args={{ card: true }}>
  {#snippet template(args)}
    <EmptyState {...args}>
      <div class="mt-4">
        <Button variant="primary" size="sm">Open Settings</Button>
      </div>
    </EmptyState>
  {/snippet}
</Story>
