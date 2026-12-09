<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ToggleChip from "./ToggleChip.svelte";
  import ToggleChipGroup from "./ToggleChipGroup.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  const groupOptions = [
    { value: "all", label: "All (12)" },
    { value: "high", label: "High (4)" },
    { value: "medium", label: "Medium (5)" },
    { value: "low", label: "Low (3)" },
  ] as const;

  type Severity = (typeof groupOptions)[number]["value"];

  const { Story } = defineMeta({
    title: "Primitives/ToggleChip",
    component: ToggleChip,
    render: template,
    args: { pressed: false, size: "md", disabled: false, onclick: fn() },
    argTypes: {
      size: { control: "inline-radio", options: ["md", "sm"] },
    },
  });
</script>

<script lang="ts">
  let groupValue = $state<Severity>("all");
</script>

{#snippet template(args: Record<string, unknown>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <ToggleChip
        pressed={Boolean(props.pressed)}
        size={(props.size as "sm" | "md") ?? "md"}
        disabled={Boolean(props.disabled)}
        onclick={(e) => {
          set({ pressed: !props.pressed });
          (props.onclick as ((e: MouseEvent) => void) | undefined)?.(e);
        }}
      >
        Ignored (4)
      </ToggleChip>
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="Unpressed" args={{ pressed: false }} />
<Story name="Pressed" args={{ pressed: true }} />
<Story name="Small" args={{ size: "sm", pressed: true }} />
<Story name="Disabled" args={{ disabled: true }} />
<Story name="Disabled pressed" args={{ disabled: true, pressed: true }} />

<Story name="Single-choice group">
  {#snippet template()}
    <ToggleChipGroup
      options={groupOptions}
      value={groupValue}
      onchange={(v) => (groupValue = v)}
      ariaLabel="Filter by severity"
      size="sm"
    />
  {/snippet}
</Story>
