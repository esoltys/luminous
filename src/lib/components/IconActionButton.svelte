<!--
  @component
  An icon-only button for toolbars and row actions. `title` is required: it is the button's accessible name and its tooltip, since there is no visible text.
  `variant` picks a bordered circle ("outlined") or a borderless "ghost"; `size` is 24 / 32 / 40px. `pressed` makes it a toggle (`aria-pressed`), and `haspopup` / `expanded` mark menu triggers (`aria-haspopup` / `aria-expanded`).
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  interface Props extends Omit<
    HTMLButtonAttributes,
    | "class"
    | "children"
    | "type"
    | "title"
    | "onclick"
    | "aria-label"
    | "aria-pressed"
    | "aria-haspopup"
    | "aria-expanded"
  > {
    onclick: (e: MouseEvent) => void;
    type?: "button" | "submit";
    disabled?: boolean;
    title: string;
    variant?: "outlined" | "ghost";
    size?: "sm" | "md" | "lg";
    /** Present for toggles: rendered as `aria-pressed`. Leave undefined for plain actions. */
    pressed?: boolean;
    /** Present for menu/popup triggers: rendered as `aria-haspopup`. */
    haspopup?: HTMLButtonAttributes["aria-haspopup"];
    /** Present for menu/popup triggers: rendered as `aria-expanded`. */
    expanded?: boolean;
    icon: Snippet;
    class?: string;
    buttonEl?: HTMLButtonElement | null;
  }

  let {
    onclick,
    type = "button",
    disabled = false,
    title,
    variant = "outlined",
    size = "lg",
    pressed,
    haspopup,
    expanded,
    icon,
    class: extraClass = "",
    buttonEl = $bindable(),
    ...rest
  }: Props = $props();

  const SIZES = { sm: "w-6 h-6", md: "w-8 h-8", lg: "w-10 h-10" } as const;
  const VARIANTS = {
    outlined:
      "bg-brand-sidebar hover:bg-brand-main border border-brand-border/60 text-brand-text-primary shadow-xs",
    // Distinct from outlined so `pressed` toggles (e.g. ShareModal theme) don't need `!` specificity overrides.
    outlinedPressed:
      "bg-brand-accent text-brand-accent-contrast border border-brand-accent shadow-xs",
    ghost: "text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10",
    // Replaces the ghost text colours rather than adding to them: two competing text-* utilities are resolved by stylesheet order, not class order.
    ghostPressed: "text-brand-accent-text hover:bg-brand-text-primary/10",
  } as const;
</script>

<button
  {...rest}
  bind:this={buttonEl}
  {type}
  {onclick}
  {disabled}
  {title}
  aria-label={title}
  aria-pressed={pressed}
  aria-haspopup={haspopup}
  aria-expanded={expanded}
  class="flex items-center justify-center shrink-0 rounded-full transition-colors disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer {SIZES[
    size
  ]} {pressed
    ? variant === 'ghost'
      ? VARIANTS.ghostPressed
      : VARIANTS.outlinedPressed
    : VARIANTS[variant]} {extraClass}"
>
  {@render icon()}
</button>
