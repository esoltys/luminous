<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import { SparkleIcon as Sparkle } from "phosphor-svelte";
  import ActionPill from "./ActionPill.svelte";

  const { Story } = defineMeta({
    title: "Primitives/ActionPill",
    component: ActionPill,
    args: {
      badge: "New Release",
      label: "Inferno",
      meta: "Nov 14, 2026",
      external: true,
      actionTitle: "Open release on MusicBrainz",
      dismissTitle: "Dismiss",
      onclick: fn(),
      onDismiss: fn(),
    },
  });
</script>

<Story name="Default">
  {#snippet template(args)}
    <ActionPill {...args}>
      {#snippet icon()}<Sparkle
          class="w-3.5 h-3.5 text-brand-accent shrink-0"
          weight="fill"
        />{/snippet}
    </ActionPill>
  {/snippet}
</Story>

<Story
  name="Static without dismiss"
  args={{
    badge: "Tip",
    label: "Drag tracks to reorder",
    meta: undefined,
    external: false,
    onclick: undefined,
    onDismiss: undefined,
  }}
/>
