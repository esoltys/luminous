<!--
  @component
  The placeholder for a view with nothing to show: an icon, a title, an optional subtitle, and
  optional extra content (`children`). `card` puts it on a card surface, and `pulse` (on by
  default) animates the icon.
-->
<script lang="ts">
  import type { Component, Snippet } from "svelte";

  interface Props {
    icon: Component<{ class?: string }>;
    title: string;
    subtitle?: string;
    /** Whether the icon plays its pulse animation. */
    pulse?: boolean;
    /** Wraps the content in the dashed-border "card" treatment used in grid empty states. */
    card?: boolean;
    children?: Snippet;
  }

  let { icon: Icon, title, subtitle, pulse = true, card = false, children }: Props = $props();
</script>

<div
  class="flex flex-col items-center justify-center text-center select-none {card
    ? 'max-w-sm mx-auto p-6 bg-brand-sidebar/20 rounded-xl border border-dashed border-brand-border/60'
    : ''}"
>
  <Icon class="w-12 h-12 text-brand-accent-text/40 mb-3 {pulse ? 'animate-pulse' : ''}" />
  <h3
    class="{card ? 'text-base' : 'text-sm'} font-semibold text-brand-text-primary mb-1 text-balance"
  >
    {title}
  </h3>
  {#if subtitle}
    <p class="text-xs text-brand-text-secondary font-medium text-pretty">{subtitle}</p>
  {/if}
  {#if children}
    {@render children()}
  {/if}
</div>
