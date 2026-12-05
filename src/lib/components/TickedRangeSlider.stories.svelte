<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import TickedRangeSlider from "./TickedRangeSlider.svelte";

  // A horizontal slider with labelled ticks, set up here as the equalizer's
  // preamp is: a tick every 6 dB, labelled with a sign.
  // The parent owns the value, so the template keeps it in local state.
  const { Story } = defineMeta({
    title: "Primitives/TickedRangeSlider",
    component: TickedRangeSlider,
    args: {
      min: -12,
      max: 12,
      step: 0.5,
      value: 0,
      tickCount: 4,
      formatTick: (v: number) => `${v > 0 ? "+" : ""}${v}`,
      oninput: fn(),
    },
  });
</script>

<script lang="ts">
  let picked = $state<number | null>(null);
</script>

{#snippet template(args: {
  min: number;
  max: number;
  step: number | "any";
  value: number;
  tickCount: number;
  formatTick?: (v: number) => string;
  oninput?: (v: number) => void;
})}
  <div class="w-80">
    <TickedRangeSlider
      {...args}
      value={picked ?? args.value}
      oninput={(v) => {
        picked = v;
        args.oninput?.(v);
      }}
    />
  </div>
{/snippet}

<Story name="Centred" {template} />
<Story name="Boosted" args={{ value: 6 }} {template} />
<!-- A value off the step grid (an imported preset's -3.78 dB) is kept, not
     snapped to the nearest step. -->
<Story name="Off-grid value" args={{ value: -3.78 }} {template} />
