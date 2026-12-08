<!--
  @component
  Circular determinate SVG progress ring filled to `fraction` (clamped to 0–1).
  Set `backdropClass` when overlaying an icon so the ring masks what is behind it.
-->
<script lang="ts">
  interface Props {
    fraction: number;
    class?: string;
    backdropClass?: string;
    trackClass?: string;
    fillClass?: string;
    strokeWidth?: number;
    "data-testid"?: string;
  }

  let {
    fraction,
    class: className = "",
    backdropClass,
    trackClass = "stroke-brand-border",
    fillClass = "stroke-brand-accent-text transition-all duration-300 ease-out",
    strokeWidth = 2.5,
    "data-testid": testId,
  }: Props = $props();

  const RADIUS = 6;
  const CIRCUMFERENCE = 2 * Math.PI * RADIUS;
  let clamped = $derived(Math.min(1, Math.max(0, fraction)));
</script>

<svg viewBox="0 0 16 16" class={className} role="presentation" data-testid={testId}>
  {#if backdropClass}
    <circle cx="8" cy="8" r={RADIUS + 1.5} class={backdropClass} />
  {/if}
  <circle cx="8" cy="8" r={RADIUS} fill="none" stroke-width={strokeWidth} class={trackClass} />
  <circle
    cx="8"
    cy="8"
    r={RADIUS}
    fill="none"
    stroke-width={strokeWidth}
    stroke-linecap="round"
    class={fillClass}
    stroke-dasharray={CIRCUMFERENCE}
    stroke-dashoffset={CIRCUMFERENCE * (1 - clamped)}
    transform="rotate(-90 8 8)"
  />
</svg>
