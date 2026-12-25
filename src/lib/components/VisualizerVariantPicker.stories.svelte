<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { userEvent } from "storybook/test";
  import VisualizerVariantPicker from "./VisualizerVariantPicker.svelte";
  import type { VisualizerVariants } from "../visualizers/types";

  const FILES = [
    "builtin:orbital-crescent",
    "Luminous - Lantern.milk",
    "pack/Drawing/Explosions Mirror/A preset with a name long enough to need a second line in the list.milk",
    "pack/Waveform/Wire Tangle/One that could not be played.milk",
  ];

  const variants: VisualizerVariants = {
    list: async () => FILES,
    selected: () => FILES[0],
    select: () => {},
    pinned: () => new Set([FILES[2]]),
    setPinned: () => {},
    label: (name) =>
      name === "builtin:orbital-crescent"
        ? "Luminous/Orbital Crescent"
        : name.replace(/\.milk$/, ""),
    failed: (name) => name === FILES[3],
    themed: (name) => name.startsWith("builtin:"),
  };

  const { Story } = defineMeta({
    title: "Visualizers/VisualizerVariantPicker",
    component: VisualizerVariantPicker,
    args: { variants },
  });
</script>

<Story name="Closed" />
<Story
  name="Open, with a pinned, a foldered and a failed preset"
  play={async ({ canvasElement }) => {
    const button = canvasElement.querySelector("button");
    if (button) await userEvent.click(button);
  }}
/>
