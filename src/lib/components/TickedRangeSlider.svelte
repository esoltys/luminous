<!--
  @component
  Horizontal range slider with accent active fill and aligned numeric ticks.
  Uses one-way `value` so off-grid backend values (e.g. an imported -3.78 dB preamp) are not
  snapped on mount by the browser's `step` attribute. It follows the page's direction like a
  native slider: in a right-to-left locale the minimum is at the right, and the fill
  (`range-fill`) and the ticks (placed from the inline start) mirror with the thumb.
-->
<script lang="ts">
  interface Props {
    id?: string;
    /** Accessible name for the slider, for callers without a `<label for>` pointing at `id`. */
    ariaLabel?: string;
    min: number;
    max: number;
    step: number | "any";
    value: number;
    /** Number of intervals between `min` and `max` (renders `tickCount + 1` tick marks). */
    tickCount: number;
    oninput?: (value: number) => void;
    onchange?: (value: number) => void;
    /** Formats each tick value into a display label. Defaults to `String(val)`. */
    formatTick?: (val: number) => string;
    tickRowClass?: string;
    tickBarClass?: string;
    tickLabelClass?: string;
    class?: string;
  }

  let {
    id,
    ariaLabel,
    min,
    max,
    step,
    value,
    tickCount,
    oninput,
    onchange,
    formatTick = (val) => String(val),
    tickRowClass = "h-4",
    tickBarClass = "mb-0.5",
    tickLabelClass = "",
    class: className = "",
  }: Props = $props();

  let fillPercent = $derived(((value - min) / (max - min)) * 100);

  let ticks = $derived(
    Array.from({ length: tickCount + 1 }, (_, i) => min + ((max - min) * i) / tickCount),
  );
</script>

<div class="flex flex-col {className}">
  <input
    {id}
    aria-label={ariaLabel}
    type="range"
    {min}
    {max}
    {step}
    {value}
    oninput={(e) => oninput?.(Number(e.currentTarget.value))}
    onchange={(e) => onchange?.(Number(e.currentTarget.value))}
    class="themed-range range-fill w-full h-1.5 rounded-lg"
    style="--range-value: {fillPercent}%"
  />
  <!-- px-[7px] aligns tick percentages with the 14px slider thumb center at min/max. -->
  <div class="px-[7px]">
    <div
      class="relative w-full {tickRowClass} text-[9px] text-brand-text-secondary font-medium mt-0.5"
      aria-hidden="true"
    >
      {#each ticks as val (val)}
        <div
          class="absolute top-0 flex flex-col items-center -translate-x-1/2 rtl:translate-x-1/2"
          style="inset-inline-start: {((val - min) / (max - min)) * 100}%"
        >
          <div class="h-1 w-[1px] bg-brand-border {tickBarClass}"></div>
          <!-- A signed number reads left to right in every locale ("-12", not "12-"). -->
          <span dir="ltr" class={tickLabelClass}>{formatTick(val)}</span>
        </div>
      {/each}
    </div>
  </div>
</div>
