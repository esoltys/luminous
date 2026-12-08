<!--
  @component
  Free-standing pill toggle chip with `aria-pressed`.
  Selected state pairs a filled accent background with an inset ring in the primary text colour so selection is never colour-only.
  Exports `toggleChipClasses` so `ToggleChipGroup` (composed on `RadioGroup`) shares identical chip styling.
-->
<script lang="ts" module>
  export type ToggleChipSize = "sm" | "md";

  const sizeClasses: Record<ToggleChipSize, string> = {
    sm: "gap-1 px-2.5 py-1 text-[11px]",
    md: "gap-1.5 px-3 py-1.5 text-xs",
  };

  /**
   * Shared Tailwind classes for pill toggle chips (`ToggleChip` and `ToggleChipGroup`).
   * Selected state pairs a filled accent background with an inset ring in the primary text colour
   * so selection is never colour-only.
   */
  export function toggleChipClasses({
    size = "md",
    pressed,
    className = "",
  }: {
    size?: ToggleChipSize;
    pressed: boolean;
    className?: string;
  }): string {
    return `inline-flex items-center justify-center rounded-full border font-semibold whitespace-nowrap transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-accent ${sizeClasses[size]} ${
      pressed
        ? "bg-brand-accent text-brand-accent-contrast border-brand-accent ring-2 ring-inset ring-brand-text-primary shadow-sm"
        : "bg-brand-main/60 text-brand-text-secondary border-brand-border hover:bg-brand-main hover:text-brand-text-primary"
    } ${className}`.trim();
  }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    pressed: boolean;
    onclick?: (e: MouseEvent) => void;
    size?: ToggleChipSize;
    disabled?: boolean;
    title?: string;
    "aria-label"?: string;
    "data-testid"?: string;
    class?: string;
    children: Snippet;
  }

  let {
    pressed,
    onclick,
    size = "md",
    disabled = false,
    title,
    "aria-label": ariaLabel,
    "data-testid": testId,
    class: className = "",
    children,
  }: Props = $props();
</script>

<!-- The pressed cue pairs filled accent with a heavier inset ring so state is never colour-only. -->
<button
  type="button"
  aria-pressed={pressed}
  {disabled}
  {title}
  {onclick}
  aria-label={ariaLabel}
  data-testid={testId}
  class={toggleChipClasses({ size, pressed, className })}
>
  {@render children()}
</button>
