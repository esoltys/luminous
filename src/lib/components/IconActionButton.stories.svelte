<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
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

{#snippet template(args: { onclick: () => void; title: string; disabled?: boolean })}
  <IconActionButton {...args}>
    {#snippet icon()}<PencilSimpleIcon class="w-4 h-4" />{/snippet}
  </IconActionButton>
{/snippet}

<Story name="Default" />
<Story name="Disabled" args={{ disabled: true }} />
