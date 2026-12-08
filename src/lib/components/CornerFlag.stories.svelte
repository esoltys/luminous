<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { HeartIcon as Heart, StarIcon as Star } from "phosphor-svelte";
  import CornerFlag from "./CornerFlag.svelte";

  const { Story } = defineMeta({
    title: "Primitives/CornerFlag",
    component: CornerFlag,
    args: { size: "md", title: "Favourite" },
    argTypes: { size: { control: "inline-radio", options: ["xs", "sm", "md", "lg"] } },
  });
</script>

<Story name="Default">
  {#snippet template(args)}
    <div class="relative w-24 h-24 rounded-lg bg-brand-sidebar border border-brand-border">
      <CornerFlag {...args}>
        {#snippet icon(iconClass)}<Heart weight="fill" class={iconClass} />{/snippet}
      </CornerFlag>
    </div>
  {/snippet}
</Story>

<Story name="Starred" args={{ size: "lg", title: "Featured" }}>
  {#snippet template(args)}
    <div class="relative w-24 h-24 rounded-lg bg-brand-sidebar border border-brand-border">
      <CornerFlag {...args}>
        {#snippet icon(iconClass)}<Star weight="fill" class={iconClass} />{/snippet}
      </CornerFlag>
    </div>
  {/snippet}
</Story>
