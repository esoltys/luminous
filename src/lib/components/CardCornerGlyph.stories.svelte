<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { BroadcastIcon, FileAudioIcon, RadioIcon, WarningIcon } from "phosphor-svelte";
  import CardCornerGlyph from "./CardCornerGlyph.svelte";

  const { Story } = defineMeta({
    title: "Primitives/CardCornerGlyph",
    component: CardCornerGlyph,
    args: { icon: RadioIcon },
  });
</script>

<Story name="Radio playlist">
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>

<Story name="Smart radio playlist" args={{ icon: BroadcastIcon }}>
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>

<Story name="File, with tooltip" args={{ icon: FileAudioIcon, title: "Kept in sync with a file" }}>
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>

<Story name="File conflict" args={{ icon: WarningIcon, title: "Changed in Luminous" }}>
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>
