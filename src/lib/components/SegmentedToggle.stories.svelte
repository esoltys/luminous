<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import { SquaresFourIcon, RowsIcon } from "phosphor-svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";
  import { updateArgs } from "../testing/storyArgs";

  // A two-option switch, as used for the loudness mode (Track / Album) beside
  // the loudness dials. The parent owns the value, so a click writes it back to
  // the story's args. The "Three options" and "Small" stories below pass their own options.
  const options = [
    { value: "track", label: "Track" },
    { value: "album", label: "Album" },
  ] as const;
  const ranges = [
    { value: "week", label: "Past 7 Days" },
    { value: "month", label: "Past 28 Days" },
    { value: "year", label: "Past Year" },
  ] as const;
  const iconOptions = [
    { value: "cards", icon: SquaresFourIcon, ariaLabel: "Card view" },
    { value: "rows", icon: RowsIcon, ariaLabel: "Row view" },
  ] as const;
  type Range = (typeof ranges)[number]["value"];
  type Mode = (typeof options)[number]["value"];
  type IconMode = (typeof iconOptions)[number]["value"];

  const { Story } = defineMeta({
    title: "Primitives/SegmentedToggle",
    component: SegmentedToggle,
    args: { options, value: "track", ariaLabel: "Loudness mode", onchange: fn(), disabled: false },
    argTypes: { value: { control: "inline-radio", options: ["track", "album"] } },
  });
</script>

{#snippet template(
  args: {
    // Storybook types the args from the `argTypes` options, which are plain strings.
    value: string;
    ariaLabel: string;
    onchange: (value: Mode) => void;
    disabled?: boolean;
  },
  context: { id: string },
)}
  <SegmentedToggle
    {options}
    value={args.value as Mode}
    onchange={(v) => {
      updateArgs(context, { value: v });
      args.onchange(v);
    }}
    ariaLabel={args.ariaLabel}
    disabled={args.disabled}
    class="w-[200px]"
  />
{/snippet}

<Story name="First option" {template} />
<Story name="Second option" args={{ value: "album" }} {template} />
<Story name="Three options" args={{ value: "week", ariaLabel: "Range" }}>
  {#snippet template(args, context)}
    <SegmentedToggle
      options={ranges}
      value={args.value as Range}
      onchange={(v) => {
        updateArgs(context, { value: v });
        args.onchange(v);
      }}
      ariaLabel={args.ariaLabel}
    />
  {/snippet}
</Story>
<Story name="Small" args={{ value: "week", ariaLabel: "Range" }}>
  {#snippet template(args, context)}
    <SegmentedToggle
      size="sm"
      options={ranges}
      value={args.value as Range}
      onchange={(v) => {
        updateArgs(context, { value: v });
        args.onchange(v);
      }}
      ariaLabel={args.ariaLabel}
    />
  {/snippet}
</Story>
<Story name="Disabled" args={{ disabled: true }} {template} />
<Story name="Icon only" args={{ value: "cards", ariaLabel: "View mode" }}>
  {#snippet template(args, context)}
    <SegmentedToggle
      options={iconOptions}
      value={args.value as IconMode}
      onchange={(v) => {
        updateArgs(context, { value: v });
        args.onchange(v);
      }}
      ariaLabel={args.ariaLabel}
    />
  {/snippet}
</Story>
