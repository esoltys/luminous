<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import type { ComponentProps } from "svelte";
  import PlainChipInput from "./PlainChipInput.svelte";

  // A multi-value tag field (artists, composers) without ChipInput's
  // suggestion list. Values are stored as one `; `-separated string, the
  // format the library's multi-value tags use.
  const { Story } = defineMeta({
    title: "Primitives/PlainChipInput",
    component: PlainChipInput,
    render: template,
    args: { value: "Boards of Canada; Bonobo", placeholder: "Add an artist", disabled: false },
  });
</script>

{#snippet template(args: ComponentProps<typeof PlainChipInput>)}
  <div class="w-96">
    <PlainChipInput {...args} />
  </div>
{/snippet}

<Story name="With values" />
<Story name="Empty" args={{ value: "" }} />
<Story name="Disabled" args={{ disabled: true }} />
