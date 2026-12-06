<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { a11yWaivers } from "../testing/a11yWaivers";
  import { fn } from "storybook/test";
  import Knob from "./Knob.svelte";

  // The dials in Settings > Loudness. Ranges and defaults match the backend's
  // (TARGET_LUFS_RANGE and FALLBACK_GAIN_DB_RANGE in luminous-analysis), which
  // clamps whatever the dial sends.
  const { Story } = defineMeta({
    title: "Primitives/Knob",
    component: Knob,
    args: {
      min: -23,
      max: -9,
      step: 0.25,
      value: -16,
      label: "Target level",
      suffix: "LUFS",
      size: 80,
      showValue: true,
      disabled: false,
      oninput: fn(),
    },
  });
</script>

<Story name="Target level" />
<Story
  name="Fallback gain"
  args={{ min: -12, max: 0, value: -6, label: "Fallback gain", suffix: "dB" }}
/>
<Story name="At minimum" args={{ value: -23 }} />
<Story name="At maximum" args={{ value: -9 }} />
<Story
  name="Disabled"
  parameters={{
    ...a11yWaivers({
      "color-contrast": { reason: "inactive control; WCAG 1.4.3 exempts it" },
    }),
  }}
  args={{ disabled: true }}
/>
