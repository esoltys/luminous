<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import SegmentedToggle from "./SegmentedToggle.svelte";

  // A two-option switch, as used for the loudness mode (Track / Album) beside
  // the loudness dials. The parent owns the value, so the template keeps it in
  // local state to make the pill clickable here.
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

<script lang="ts">
  let picked = $state<Mode | null>(null);
</script>

{#snippet template(args: {
  value: Mode;
  ariaLabel: string;
  onchange: (value: Mode) => void;
  disabled?: boolean;
})}
  <SegmentedToggle
    {options}
    value={picked ?? args.value}
    onchange={(v) => {
      picked = v;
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
