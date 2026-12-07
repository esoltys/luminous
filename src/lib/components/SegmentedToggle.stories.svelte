<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import SegmentedToggle from "./SegmentedToggle.svelte";
  import { updateArgs } from "../testing/storyArgs";

  // A two-option switch, as used for the loudness mode (Track / Album) beside
  // the loudness dials. The parent owns the value, so a click writes it back to
  // the story's args.
  const options = [
    { value: "track", label: "Track" },
    { value: "album", label: "Album" },
  ] as const;
  type Mode = (typeof options)[number]["value"];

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
<Story name="Disabled" args={{ disabled: true }} {template} />
