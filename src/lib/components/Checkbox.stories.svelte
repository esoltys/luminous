<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import Checkbox from "./Checkbox.svelte";
  import { updateArgs } from "../testing/storyArgs";

  const { Story } = defineMeta({
    title: "Primitives/Checkbox",
    component: Checkbox,
    args: {
      checked: false,
      onchange: fn(),
      label: "Include lyrics when cleaning tags",
      disabled: false,
      indeterminate: false,
    },
  });
</script>

{#snippet template(
  args: {
    checked: boolean;
    onchange: (checked: boolean) => void;
    label?: string;
    description?: string;
    disabled?: boolean;
    indeterminate?: boolean;
  },
  context: { id: string },
)}
  <Checkbox
    checked={args.checked}
    onchange={(v) => {
      updateArgs(context, { checked: v });
      args.onchange(v);
    }}
    label={args.label}
    description={args.description}
    disabled={args.disabled}
    indeterminate={args.indeterminate}
  />
{/snippet}

<Story name="Unchecked" {template} />
<Story name="Checked" args={{ checked: true }} {template} />
<Story name="Indeterminate" args={{ indeterminate: true }} {template} />
<Story
  name="With description"
  args={{
    checked: true,
    description: "Also remove synced LRC sidecar files from the album folder.",
  }}
  {template}
/>
<Story name="Disabled" args={{ disabled: true, checked: true }} {template} />
