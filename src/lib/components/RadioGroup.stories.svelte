<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import RadioGroup from "./RadioGroup.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  const pathOptions = [
    { value: "relative", label: "Use relative paths", trailing: "Recommended" },
    { value: "absolute", label: "Use absolute paths" },
  ] as const;

  const storageOptions = [
    { value: "internal", label: "Internal Storage, 64 GB" },
    { value: "sd", label: "SD Card, 256 GB" },
  ] as const;

  const { Story } = defineMeta({
    title: "Primitives/RadioGroup",
    component: RadioGroup,
    args: {
      options: pathOptions,
      value: "relative",
      onchange: fn(),
      ariaLabel: "Export path type",
      variant: "list",
      disabled: false,
    },
  });
</script>

{#snippet template(
  args: {
    options: readonly { value: string; label: string; trailing?: string; disabled?: boolean }[];
    value: string;
    onchange: (value: string) => void;
    ariaLabel?: string;
    variant?: "list" | "segmented";
    disabled?: boolean;
  },
  context: { id: string },
)}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <RadioGroup
        options={props.options}
        value={props.value}
        onchange={(v) => {
          set({ value: v });
          props.onchange(v);
        }}
        ariaLabel={props.ariaLabel}
        variant={props.variant}
        disabled={props.disabled}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="List" {template} />
<Story
  name="Segmented"
  args={{
    options: storageOptions,
    value: "internal",
    variant: "segmented",
    ariaLabel: "Device storage",
  }}
  {template}
/>
<Story name="Disabled" args={{ disabled: true }} {template} />
