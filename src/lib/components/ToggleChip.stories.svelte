<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import ToggleChip from "./ToggleChip.svelte";
  import ToggleChipGroup from "./ToggleChipGroup.svelte";
  import { updateArgs } from "../testing/storyArgs";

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

{#snippet template(args: Record<string, unknown>, context: { id: string })}
  <ToggleChip
    pressed={Boolean(args.pressed)}
    size={(args.size as "sm" | "md") ?? "md"}
    disabled={Boolean(args.disabled)}
    onclick={(e) => {
      updateArgs(context, { pressed: !args.pressed });
      (args.onclick as ((e: MouseEvent) => void) | undefined)?.(e);
    }}
  >
    Ignored (4)
  </ToggleChip>
{/snippet}

<Story name="Unpressed" args={{ pressed: false }} />
<Story name="Pressed" args={{ pressed: true }} />
<Story name="Small" args={{ size: "sm", pressed: true }} />
<Story name="Disabled" args={{ disabled: true }} />
<Story name="Disabled pressed" args={{ disabled: true, pressed: true }} />

<Story name="Single-choice group" args={{ value: "all" } as Record<string, unknown>}>
  {#snippet template(args, context)}
    <ToggleChipGroup
      options={groupOptions}
      value={(args as unknown as { value: Severity }).value ?? "all"}
      onchange={(v) => updateArgs(context, { value: v })}
      ariaLabel="Filter by severity"
      size="sm"
    />
  {/snippet}
</Story>
