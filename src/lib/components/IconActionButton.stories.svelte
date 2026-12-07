<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import { fn } from "storybook/test";
  import { PencilSimpleIcon } from "phosphor-svelte";
  import IconActionButton from "./IconActionButton.svelte";

  const { Story } = defineMeta({
    title: "Primitives/IconActionButton",
    component: IconActionButton,
    render: template,
    args: { onclick: fn(), title: "Edit album", disabled: false },
  });
</script>

{#snippet template(args: Omit<ComponentProps<typeof IconActionButton>, "icon">)}
  <IconActionButton {...args}>
    {#snippet icon()}<PencilSimpleIcon class="w-4 h-4" />{/snippet}
  </IconActionButton>
{/snippet}

<Story name="Default" />
<Story name="Disabled" args={{ disabled: true }} />
<Story name="Ghost" args={{ variant: "ghost" }} />
<Story name="Sizes">
  {#snippet template()}
    <div class="flex items-center gap-4">
      {#each ["sm", "md", "lg"] as const as size (size)}
        <IconActionButton onclick={() => {}} title="Edit album ({size})" {size}>
          {#snippet icon()}<PencilSimpleIcon class="w-4 h-4" />{/snippet}
        </IconActionButton>
        <IconActionButton onclick={() => {}} title="Edit album ({size})" {size} variant="ghost">
          {#snippet icon()}<PencilSimpleIcon class="w-4 h-4" />{/snippet}
        </IconActionButton>
      {/each}
    </div>
  {/snippet}
</Story>
<Story name="Pressed" args={{ variant: "ghost", pressed: true, title: "Pin" }} />
<Story name="Pressed outlined" args={{ pressed: true, title: "Pin" }} />
<Story
  name="Menu trigger"
  args={{ variant: "ghost", size: "sm", haspopup: "menu", expanded: false, title: "More actions" }}
/>
