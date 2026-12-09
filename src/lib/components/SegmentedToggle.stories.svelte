<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import { SquaresFourIcon, RowsIcon } from "phosphor-svelte";
  import type { ComponentProps } from "svelte";
  import SegmentedToggle from "./SegmentedToggle.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // A two-option switch, as used for the loudness mode (Track / Album) beside
  // the loudness dials. The "Three options", "Small", and "Icon only" stories
  // override `options` (and `size` / `class`) via their own args.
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

  const { Story } = defineMeta({
    title: "Primitives/SegmentedToggle",
    component: SegmentedToggle,
    args: {
      options,
      value: "track",
      ariaLabel: "Loudness mode",
      onchange: fn(),
      disabled: false,
      class: "w-[200px]",
    },
    argTypes: { value: { control: "inline-radio", options: ["track", "album"] } },
  });
</script>

{#snippet template(args: ComponentProps<typeof SegmentedToggle<string>>, context: { id: string })}
  <ControlledStory {args} {context}>
    {#snippet children(props, set)}
      <SegmentedToggle
        {...props}
        onchange={(v) => {
          set({ value: v });
          props.onchange(v);
        }}
      />
    {/snippet}
  </ControlledStory>
{/snippet}

<Story name="First option" {template} />
<Story name="Second option" args={{ value: "album" }} {template} />
<Story
  name="Three options"
  args={{ options: ranges, value: "week", ariaLabel: "Range", class: "" }}
  {template}
/>
<Story
  name="Small"
  args={{ size: "sm", options: ranges, value: "week", ariaLabel: "Range", class: "" }}
  {template}
/>
<Story name="Disabled" args={{ disabled: true }} {template} />
<Story
  name="Icon only"
  args={{ options: iconOptions, value: "cards", ariaLabel: "View mode", class: "" }}
  {template}
/>
