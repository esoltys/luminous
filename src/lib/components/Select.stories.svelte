<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import Select from "./Select.svelte";

  const { Story } = defineMeta({
    title: "Primitives/Select",
    component: Select,
    render: template,
    args: { value: "album", onchange: fn(), ariaLabel: "Sort albums by", disabled: false },
  });
</script>

{#snippet template(args: {
  value: string;
  onchange: () => void;
  ariaLabel: string;
  disabled?: boolean;
})}
  <Select {...args} class="w-56 rounded-lg border border-brand-border bg-brand-main py-2 ps-3 pe-8">
    <option value="album">Album</option>
    <option value="artist">Artist</option>
    <option value="year">Year</option>
    <option value="added">Date added</option>
  </Select>
{/snippet}

<Story name="Default" />
<Story name="Disabled" args={{ disabled: true }} />
