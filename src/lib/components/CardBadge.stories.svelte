<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { SparkleIcon, FileAudioIcon, ArrowsClockwiseIcon } from "phosphor-svelte";
  import CardBadge from "./CardBadge.svelte";

  // The small pill in a card's top corner (PlaylistCard's Smart and File
  // badges). It positions itself in the corner of the nearest positioned
  // ancestor, so the template gives it a card-sized box to sit in.
  const { Story } = defineMeta({
    title: "Primitives/CardBadge",
    component: CardBadge,
    render: template,
    args: { icon: SparkleIcon, label: "Smart", spin: false },
  });
</script>

{#snippet template(args: {
  icon: typeof SparkleIcon;
  label: string;
  title?: string;
  spin?: boolean;
  colorClass?: string;
})}
  <div class="relative h-48 w-48 rounded-lg border border-brand-border bg-brand-sidebar">
    <CardBadge {...args} />
  </div>
{/snippet}

<Story name="Accent" />
<Story
  name="Custom colour"
  args={{
    icon: FileAudioIcon,
    label: "File",
    colorClass: "bg-brand-main text-brand-text-primary border border-brand-border",
  }}
/>
<Story name="Spinning icon" args={{ icon: ArrowsClockwiseIcon, label: "Refreshing", spin: true }} />
