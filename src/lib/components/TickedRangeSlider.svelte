<!-- Horizontal range slider with accent active fill and aligned numeric ticks.
     Uses one-way `value` so off-grid backend values (e.g. an imported -3.78 dB preamp) are not
     snapped on mount by the browser's `step` attribute, and fixes `dir="ltr"` so the gradient
     fill, thumb position, and percentage tick marks always agree in RTL locales. -->
<script lang="ts">
  interface Props {
    id?: string;
    min: number;
    max: number;
    step: number | "any";
    value: number;
    tickCount: number;
    oninput?: (value: number) => void;
    onchange?: (value: number) => void;
    formatTick?: (val: number) => string;
    tickRowClass?: string;
    tickBarClass?: string;
    tickLabelClass?: string;
    class?: string;
  }

  let {
    id,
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

  let fillStyle = $derived.by(() => {
    const pct = ((value - min) / (max - min)) * 100;
    return `background: linear-gradient(to right, var(--color-accent) 0%, var(--color-accent) ${pct}%, var(--color-border) ${pct}%, var(--color-border) 100%)`;
  });

  let ticks = $derived(
    Array.from({ length: tickCount + 1 }, (_, i) => min + ((max - min) * i) / tickCount),
  );
</script>

<div dir="ltr" class="flex flex-col {className}">
  <input
    {id}
    type="range"
    {min}
    {max}
    {step}
    {value}
    oninput={(e) => oninput?.(Number(e.currentTarget.value))}
    onchange={(e) => onchange?.(Number(e.currentTarget.value))}
    class="themed-range w-full h-1.5 rounded-lg"
    style={fillStyle}
  />
  <!-- px-[7px] aligns tick percentages with the 14px slider thumb center at min/max. -->
  <div class="px-[7px]">
    <div
      class="relative w-full {tickRowClass} text-[9px] text-brand-text-secondary font-medium mt-0.5"
      aria-hidden="true"
    >
      {#each ticks as val (val)}
        <div
          class="absolute top-0 flex flex-col items-center -translate-x-1/2"
          style="left: {((val - min) / (max - min)) * 100}%"
        >
          <div class="h-1 w-[1px] bg-brand-border {tickBarClass}"></div>
          <span class={tickLabelClass}>{formatTick(val)}</span>
        </div>
      {/each}
    </div>
  </div>
</div>
