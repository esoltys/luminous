<!--
  @component
  Free-standing pill toggle chip.
  Renders `aria-pressed` by default, or `role="radio"` with `aria-checked` when used inside `ToggleChipGroup`.
  Selected state pairs a filled accent background with an inset ring in the primary text colour so selection is never colour-only.
-->
<script lang="ts" module>
  export type ToggleChipSize = "sm" | "md";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    pressed: boolean;
    onclick?: (e: MouseEvent) => void;
    size?: ToggleChipSize;
    disabled?: boolean;
    title?: string;
    /** Set to `"radio"` inside a `ToggleChipGroup` so `aria-checked` is emitted instead of `aria-pressed`. */
    role?: "radio";
    tabindex?: number;
    onkeydown?: (e: KeyboardEvent & { currentTarget: HTMLButtonElement }) => void;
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
    role,
    tabindex,
    onkeydown,
    "aria-label": ariaLabel,
    "data-testid": testId,
    class: className = "",
    children,
  }: Props = $props();

  let buttonEl = $state<HTMLButtonElement>();

  export function focus() {
    buttonEl?.focus();
  }

  const sizeClasses: Record<ToggleChipSize, string> = {
    sm: "gap-1 px-2.5 py-1 text-[11px]",
    md: "gap-1.5 px-3 py-1.5 text-xs",
  };
</script>

<!-- The pressed cue pairs filled accent with a heavier inset ring so state is never colour-only. -->
<button
  bind:this={buttonEl}
  type="button"
  {role}
  aria-pressed={role === "radio" ? undefined : pressed}
  aria-checked={role === "radio" ? pressed : undefined}
  {disabled}
  {title}
  {tabindex}
  {onclick}
  {onkeydown}
  aria-label={ariaLabel}
  data-testid={testId}
  class="inline-flex items-center justify-center rounded-full border font-semibold whitespace-nowrap transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-accent {sizeClasses[
    size
  ]} {pressed
    ? 'bg-brand-accent text-brand-accent-contrast border-brand-accent ring-2 ring-inset ring-brand-text-primary shadow-sm'
    : 'bg-brand-main/60 text-brand-text-secondary border-brand-border hover:bg-brand-main hover:text-brand-text-primary'} {className}"
>
  {@render children()}
</button>
