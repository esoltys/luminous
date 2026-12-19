<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { DiscIcon, MicrophoneStageIcon, RadioIcon, WarningIcon } from "phosphor-svelte";
  import CardCornerGlyph from "./CardCornerGlyph.svelte";

  const { Story } = defineMeta({
    title: "Primitives/CardCornerGlyph",
    component: CardCornerGlyph,
    args: { icon: MicrophoneStageIcon, size: "md" },
    argTypes: { size: { control: "inline-radio", options: ["md", "sm"] } },
  });
</script>

<Story name="Artist">
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>

<Story name="Album" args={{ icon: DiscIcon }}>
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>

<Story name="Radio" args={{ icon: RadioIcon }}>
  {#snippet template(args)}
    <div class="relative w-40 h-40 rounded-lg bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>

<Story
  name="Row card, with tooltip"
  args={{ icon: WarningIcon, size: "sm", title: "Changed in Luminous" }}
>
  {#snippet template(args)}
    <div class="relative w-11 h-11 bg-brand-sidebar border border-brand-border">
      <CardCornerGlyph {...args} />
    </div>
  {/snippet}
</Story>
