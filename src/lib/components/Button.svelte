<!--
  @component
  The app's standard text button. `variant` sets its role (primary, secondary, ghost, accent-soft, info, warning) and `size` its scale (lg, md, sm). It owns the disabled look, so call sites only pick a variant.
-->
<script lang="ts" module>
  export type ButtonVariant =
    "primary" | "secondary" | "ghost" | "accent-soft" | "info" | "warning";
  export type ButtonSize = "lg" | "md" | "sm";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLButtonAttributes, "class" | "children" | "type"> {
    onclick?: (e: MouseEvent) => void;
    type?: "button" | "submit";
    disabled?: boolean;
    title?: string;
    variant?: ButtonVariant;
    size?: ButtonSize;
    /** Set for a toggle button; rendered as `aria-pressed` and drawn as visibly pressed. */
    pressed?: boolean;
    "aria-label"?: string;
    class?: string;
    children: Snippet;
  }

  let {
    onclick,
    type = "button",
    disabled = false,
    title,
    variant = "secondary",
    size = "md",
    pressed,
    "aria-label": ariaLabel,
    class: className = "",
    children,
    ...rest
  }: Props = $props();

  const variantClasses: Record<ButtonVariant, string> = {
    primary:
      "bg-brand-accent hover:bg-brand-accent-hover text-brand-accent-contrast shadow-md shadow-brand-accent/20",
    secondary:
      "bg-brand-sidebar hover:bg-brand-main border border-brand-border/60 text-brand-text-primary",
    ghost: "text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-main",
    "accent-soft":
      "border border-brand-accent/60 bg-brand-accent/10 hover:bg-brand-accent text-brand-accent-text hover:text-brand-accent-contrast shadow-sm",
    // Info text mixes purple toward the theme text colour so it keeps 4.5:1 on its tint in every theme (#2645).
    info: "bg-purple-500/10 hover:bg-purple-500/20 border border-purple-500/30 text-[color-mix(in_srgb,var(--color-purple-500)_35%,var(--color-brand-text-primary))] hover:text-[color-mix(in_srgb,var(--color-purple-500)_20%,var(--color-brand-text-primary))]",
    warning:
      "bg-brand-text-primary/10 hover:bg-brand-text-primary/15 border border-brand-border text-brand-text-primary hover:text-brand-text-secondary",
  };

  const sizeClasses: Record<ButtonSize, string> = {
    lg: "gap-2.5 px-5 py-2.5 sm:px-6 sm:py-3 text-sm sm:text-base",
    md: "gap-2 px-5 py-2 text-sm",
    sm: "gap-1.5 px-3 py-1.5 text-xs",
  };
</script>

<!-- The pressed cue is a shape change (a heavier ring in the text colour), never a hue change alone. -->
<button
  {...rest}
  {onclick}
  {type}
  {disabled}
  {title}
  aria-label={ariaLabel}
  aria-pressed={pressed}
  class="flex items-center justify-center rounded-full font-semibold transition-colors disabled:opacity-50 disabled:cursor-not-allowed {sizeClasses[
    size
  ]} {variantClasses[variant]} {pressed
    ? 'ring-2 ring-inset ring-brand-text-primary'
    : ''} {className}"
>
  {@render children()}
</button>
