<!--
  @component
  An icon-only button for toolbars and row actions. `title` is required: it is the button's accessible name and its tooltip, since there is no visible text.
  `variant` picks a bordered circle ("outlined") or a borderless "ghost"; `size` is 24 / 32 / 40px. `pressed` makes it a toggle (`aria-pressed`).
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    onclick: (e: MouseEvent) => void;
    disabled?: boolean;
    title: string;
    variant?: "outlined" | "ghost";
    size?: "sm" | "md" | "lg";
    /** Present for toggles: rendered as `aria-pressed`. Leave undefined for plain actions. */
    pressed?: boolean;
    icon: Snippet;
    class?: string;
    buttonEl?: HTMLButtonElement;
  }

  let {
    onclick,
    disabled = false,
    title,
    variant = "outlined",
    size = "lg",
    pressed,
    icon,
    class: extraClass = "",
    buttonEl = $bindable(),
  }: Props = $props();

  const SIZES = { sm: "w-6 h-6", md: "w-8 h-8", lg: "w-10 h-10" } as const;
  const VARIANTS = {
    outlined:
      "bg-brand-sidebar hover:bg-brand-main border border-brand-border/60 text-brand-text-primary shadow-xs",
    ghost: "text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10",
    // Replaces the ghost text colours rather than adding to them: two competing text-* utilities are resolved by stylesheet order, not class order.
    ghostPressed: "text-brand-accent-text hover:bg-brand-text-primary/10",
  } as const;
</script>

<button
  bind:this={buttonEl}
  {onclick}
  {disabled}
  {title}
  aria-label={title}
  aria-pressed={pressed}
  class="flex items-center justify-center shrink-0 rounded-full transition-colors disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer {SIZES[
    size
  ]} {variant === 'ghost' && pressed ? VARIANTS.ghostPressed : VARIANTS[variant]} {extraClass}"
>
  {@render icon()}
</button>
