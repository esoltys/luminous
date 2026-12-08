<!--
  @component
  Compact status pill with an optional leading icon, optional label, customisable
  border colour, and muted/dashed disconnected styling.
-->
<script lang="ts" module>
  export type StatusPillSize = "xs" | "sm";
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label?: string;
    size?: StatusPillSize;
    muted?: boolean;
    borderColor?: string | null;
    title?: string;
    icon?: Snippet<[string]>;
    class?: string;
  }

  let {
    label,
    size = "sm",
    muted = false,
    borderColor = null,
    title,
    icon,
    class: className = "",
  }: Props = $props();

  let badgeStyle = $derived(
    borderColor?.trim()
      ? `border-color: ${borderColor.trim()};`
      : "border-color: color-mix(in srgb, var(--color-brand-accent) 25%, var(--color-brand-sidebar));",
  );

  let iconSizeClass = $derived(size === "xs" ? "w-2.5 h-2.5 shrink-0" : "w-3 h-3 shrink-0");
</script>

<span
  class="inline-flex items-center font-medium border-2 rounded-full transition-colors select-none max-w-full truncate bg-brand-accent/15 text-brand-text-primary
    {size === 'xs' ? 'text-[10px] px-2 py-0.5 gap-1' : 'text-xs px-2.5 py-0.5 gap-1.5'}
    {muted ? 'opacity-70 border-dashed border-brand-border' : ''}
    {className}"
  style={badgeStyle}
  {title}
>
  {#if icon}
    {@render icon(iconSizeClass)}
  {/if}
  {#if label}
    <span class="truncate">{label}</span>
  {/if}
</span>
