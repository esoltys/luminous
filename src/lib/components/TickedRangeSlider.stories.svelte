<script lang="ts" module>
  import { defineMeta } from "@storybook/sveltekit";
  import { fn } from "storybook/test";
  import type { ComponentProps } from "svelte";
  import TickedRangeSlider from "./TickedRangeSlider.svelte";
  import ControlledStory from "../testing/ControlledStory.svelte";

  // A horizontal slider with labelled ticks, set up here as the equalizer's
  // preamp is: -24 to +12 dB, a tick every 6 dB, labelled with a sign.
  // The parent owns the value, so a drag writes it back to the story's args.
  const { Story } = defineMeta({
    title: "Primitives/TickedRangeSlider",
    component: TickedRangeSlider,
    args: {
      id: "preamp",
      min: -24,
      max: 12,
      step: 0.5,
      value: 0,
      tickCount: 6,
      formatTick: (v: number) => `${v > 0 ? "+" : ""}${v}`,
      oninput: fn(),
    },
  });
</script>

{#snippet template(args: ComponentProps<typeof TickedRangeSlider>, context: { id: string })}
  <!-- Labelled the way the equalizer labels its preamp slider. -->
  <div class="w-80 flex flex-col gap-1">
    <label for="preamp" class="text-xs font-semibold text-brand-text-secondary">Preamp</label>
    <ControlledStory {args} {context}>
      {#snippet children(props, set)}
        <TickedRangeSlider
          {...props}
          oninput={(v) => {
            set({ value: v });
            props.oninput?.(v);
          }}
        />
      {/snippet}
    </ControlledStory>
  </div>
{/snippet}

<Story name="Centred" {template} />
<Story name="Boosted" args={{ value: 6 }} {template} />
<!-- A value off the step grid (an imported preset's -3.78 dB) is kept, not
     snapped to the nearest step. -->
<Story name="Off-grid value" args={{ value: -3.78 }} {template} />
