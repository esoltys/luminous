<!--
  @component
  Compact accent pill for announcements or highlighted items, with an optional leading icon,
  badge label, clickable primary label + metadata, external-link indicator, and dismiss button.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { ArrowSquareOutIcon as ExternalLink } from "phosphor-svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import CloseIcon from "./XIcon.svelte";

  interface Props {
    label: string;
    badge?: string;
    meta?: string;
    icon?: Snippet;
    onclick?: () => void;
    actionTitle?: string;
    external?: boolean;
    onDismiss?: () => void;
    dismissTitle?: string;
    class?: string;
  }

  let {
    label,
    badge,
    meta,
    icon,
    onclick,
    actionTitle,
    external = false,
    onDismiss,
    dismissTitle = "Dismiss",
    class: className = "",
  }: Props = $props();
</script>

{#snippet labelContent()}
  <span class="truncate max-w-52">{label}</span>
  {#if meta}
    <span class="text-brand-text-primary font-normal shrink-0">· {meta}</span>
  {/if}
  {#if external}
    <ExternalLink class="w-3 h-3 text-brand-text-secondary shrink-0" />
  {/if}
{/snippet}

<div
  class="inline-flex items-center gap-1.5 ps-2.5 {onDismiss
    ? 'pe-1.5'
    : 'pe-2.5'} py-1 rounded-full border border-brand-accent/35 bg-brand-accent/10 text-xs text-brand-text-primary max-w-full {className}"
>
  {#if icon}
    {@render icon()}
  {/if}
  {#if badge}
    <span class="font-medium text-brand-accent-text shrink-0">{badge}</span>
  {/if}
  {#if onclick}
    <button
      type="button"
      {onclick}
      class="inline-flex items-center gap-1 min-w-0 font-semibold text-brand-text-primary hover:text-brand-accent-text transition-colors cursor-pointer"
      title={actionTitle}
    >
      {@render labelContent()}
    </button>
  {:else}
    <span class="inline-flex items-center gap-1 min-w-0 font-semibold text-brand-text-primary">
      {@render labelContent()}
    </span>
  {/if}
  {#if onDismiss}
    <IconActionButton variant="ghost" size="sm" onclick={onDismiss} title={dismissTitle}>
      {#snippet icon()}<CloseIcon class="w-3 h-3" />{/snippet}
    </IconActionButton>
  {/if}
</div>
