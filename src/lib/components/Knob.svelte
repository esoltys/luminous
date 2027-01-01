<!--
  @component
  A rotary dial for a value in a range, as used for the loudness settings. Drag around the dial to set it; `step` snaps the value, and `format` with `suffix` sets how it reads below the dial. The dial turns clockwise to raise the value in every locale, as a physical dial does; only its Left/Right keys follow the reading direction.

  Keyboard, as on a native slider: Arrow Up raises and Arrow Down lowers by one `step`; Arrow Right and Left do the same by reading direction (reversed in right-to-left layouts); Page Up/Down move a tenth of the range, at least one step; Home and End jump to `min` and `max`. Each key press reports `oninput` and `onchange`, and a disabled dial leaves the tab order.

  Name: the visible `label` names the dial when `showValue` is on; otherwise `label` becomes its `aria-label`. `aria-valuetext` reads the formatted value with `suffix`.
-->
<script lang="ts">
  import { formatNumber } from "../stores/i18n.svelte";
  import { isElementRtl, sliderArrowDirection } from "../utils/rtl";

  interface Props {
    min?: number;
    max?: number;
    step?: number;
    value?: number;
    label?: string;
    format?: (v: number) => string;
    suffix?: string;
    size?: number;
    showValue?: boolean;
    disabled?: boolean;
    class?: string;
    onchange?: (value: number) => void;
    oninput?: (value: number) => void;
    [key: string]: any;
  }

  let {
    min = 0,
    max = 100,
    step = 1,
    value = $bindable(0),
    label = "",
    format = (v: number) => formatNumber(v, { minimumFractionDigits: 1, maximumFractionDigits: 1 }),
    suffix = "",
    size = 60,
    showValue = true,
    disabled = false,
    class: className = "",
    onchange,
    oninput,
    ...rest
  }: Props = $props();

  const labelId = $props.id();
  let isDragging = $state(false);
  let knobElement: HTMLElement;
  let cx = 0;
  let cy = 0;

  function updateValueFromPointer(e: PointerEvent) {
    if (disabled) return;
    let a = (Math.atan2(e.clientY - cy, e.clientX - cx) * 180) / Math.PI;

    if (a < 0) a += 360;

    // Our track goes from 135 to 405 (which wraps to 45).
    // Let's shift the angle to make it continuous from 135 to 405
    if (a >= 0 && a <= 90) a += 360;

    // Dead zone handling (between 90 and 135 degrees)
    if (a > 90 && a < 135) {
      if (a < 112.5) a = 405;
      else a = 135;
    }

    let normalized = (a - 135) / 270;
    setValue(min + normalized * (max - min));
  }

  /** Snap `raw` to `step`, clamp it to the range, and report it if it changed. */
  function setValue(raw: number): boolean {
    let newValue = step ? Math.round(raw / step) * step : raw;
    newValue = Math.max(min, Math.min(max, newValue));
    if (value === newValue) return false;
    value = newValue;
    oninput?.(value);
    return true;
  }

  // The keys of a native slider: arrows step (Left/Right by reading direction), Page
  // Up/Down move a tenth of the range (at least one step), Home/End jump to the ends.
  // Each press is a finished change, so it reports `onchange` as a pointer release does.
  function handleKeyDown(e: KeyboardEvent) {
    if (disabled) return;
    const unit = step || (max - min) / 100;
    const page = Math.max(unit, (max - min) / 10);
    const arrow = sliderArrowDirection(e.key, isElementRtl(e.currentTarget as HTMLElement));
    let target: number;
    if (arrow !== 0) target = value + arrow * unit;
    else if (e.key === "PageUp") target = value + page;
    else if (e.key === "PageDown") target = value - page;
    else if (e.key === "Home") target = min;
    else if (e.key === "End") target = max;
    else return;
    e.preventDefault();
    if (setValue(target)) onchange?.(value);
  }

  function handlePointerDown(e: PointerEvent) {
    if (disabled || e.button !== 0) return; // Only left click
    e.preventDefault();
    isDragging = true;

    if (knobElement) {
      const rect = knobElement.getBoundingClientRect();
      cx = rect.left + rect.width / 2;
      cy = rect.top + rect.height / 2;
    }

    updateValueFromPointer(e);
  }

  function handlePointerMove(e: PointerEvent) {
    if (!isDragging || disabled) return;
    e.preventDefault();
    updateValueFromPointer(e);
  }

  function handlePointerUp(e: PointerEvent) {
    if (isDragging) {
      isDragging = false;
      onchange?.(value);
    }
  }

  // A shown label names the dial, so the name can't drift from what is on screen.
  let labelShown = $derived(showValue && !!label);
  let valueText = $derived(`${value > 0 ? "+" : ""}${format(value)}${suffix ? ` ${suffix}` : ""}`);
  let normalizedValue = $derived((value - min) / (max - min));
  let dashArray = $derived(2 * Math.PI * 40); // 40 is track radius
  let activeDash = $derived(normalizedValue * dashArray * 0.75);
</script>

<svelte:window
  onpointermove={handlePointerMove}
  onpointerup={handlePointerUp}
  onpointercancel={handlePointerUp}
/>

<div
  class="relative inline-flex flex-col items-center select-none {disabled
    ? 'pointer-events-none'
    : ''} {className}"
  {...rest}
>
  <div
    bind:this={knobElement}
    class={[
      "relative rounded-full cursor-grab active:cursor-grabbing group focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent",
      { "cursor-grabbing": isDragging },
      // Only the dial fades: dimmed text would fail the contrast check.
      { "opacity-50": disabled },
    ]}
    onpointerdown={handlePointerDown}
    onkeydown={handleKeyDown}
    role="slider"
    aria-labelledby={labelShown ? labelId : undefined}
    aria-label={!labelShown && label ? label : undefined}
    aria-valuemin={min}
    aria-valuemax={max}
    aria-valuenow={value}
    aria-valuetext={valueText}
    aria-disabled={disabled || undefined}
    tabindex={disabled ? -1 : 0}
    style="width: {size}px; height: {size}px;"
  >
    <!-- We use SVG viewBox to easily draw a 100x100 circle regardless of actual size -->
    <svg width="100%" height="100%" viewBox="0 0 100 100" class="overflow-visible drop-shadow-sm">
      <!-- Background track -->
      <circle
        cx="50"
        cy="50"
        r="40"
        fill="none"
        class="stroke-brand-text-primary/15"
        stroke-width="8"
        stroke-linecap="round"
        stroke-dasharray="{dashArray * 0.75} {dashArray * 0.25}"
        stroke-dashoffset={0}
        transform="rotate(135 50 50)"
      />
      <!-- Active track (omitted at min so round linecap doesn't paint a cap dot at zero) -->
      {#if activeDash > 0}
        <circle
          cx="50"
          cy="50"
          r="40"
          fill="none"
          class="stroke-brand-accent transition-colors group-hover:stroke-brand-accent-hover"
          stroke-width="8"
          stroke-linecap="round"
          stroke-dasharray="{activeDash} {dashArray}"
          stroke-dashoffset={0}
          transform="rotate(135 50 50)"
        />
      {/if}
      <!-- Inner dial base -->
      <circle
        cx="50"
        cy="50"
        r="30"
        class="fill-brand-sidebar stroke-brand-border"
        stroke-width="2"
      />

      <!-- Indicator dot -->
      <g style="transform: rotate({135 + normalizedValue * 270}deg); transform-origin: 50px 50px;">
        <circle
          cx="75"
          cy="50"
          r="4"
          class="fill-brand-accent transition-colors group-hover:fill-brand-accent-hover"
        />
      </g>
    </svg>
  </div>

  {#if showValue}
    <div class="flex flex-col items-center mt-3 gap-0.5 pointer-events-none">
      {#if label}
        <span id={labelId} class="label-small text-brand-text-secondary">{label}</span>
      {/if}
      <span
        class="text-xs font-mono font-medium {disabled
          ? 'text-brand-text-secondary'
          : 'text-brand-text-primary'}"
      >
        {valueText}
      </span>
    </div>
  {/if}
</div>
