<!--
  @component
  A labelled native checkbox with consistent accent colour, focus ring, disabled styling, and optional indeterminate state.
  Callers pass `label` (plus optional `description`) or custom `children` for rich row layouts.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    /** Checked state; supports `bind:checked` or controlled `checked` + `onchange`. */
    checked?: boolean;
    onchange?: (checked: boolean) => void;
    /** Plain label text when `children` is not provided. */
    label?: string;
    /** Optional secondary text rendered below `label`. */
    description?: string;
    /** Custom label content for rich rows (e.g., title + metadata + trailing badge). */
    children?: Snippet;
    indeterminate?: boolean;
    disabled?: boolean;
    id?: string;
    /** Vertical alignment of the checkbox against its label (`"start"` for multi-line rows). */
    align?: "center" | "start";
    class?: string;
  }

  let {
    checked = $bindable(false),
    onchange,
    label,
    description,
    children,
    indeterminate = false,
    disabled = false,
    id,
    align,
    class: className = "",
  }: Props = $props();

  let effectiveAlign = $derived(align ?? (description ? "start" : "center"));

  function handleChange(e: Event & { currentTarget: HTMLInputElement }) {
    checked = e.currentTarget.checked;
    onchange?.(checked);
  }
</script>

<label
  class="flex {effectiveAlign === 'start'
    ? 'items-start'
    : 'items-center'} gap-2 select-none {disabled
    ? 'opacity-50 cursor-not-allowed'
    : 'cursor-pointer'} {className}"
>
  <input
    {id}
    type="checkbox"
    {checked}
    {indeterminate}
    {disabled}
    onchange={handleChange}
    class="w-4 h-4 rounded accent-brand-accent shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent/50 focus-visible:ring-offset-1 focus-visible:ring-offset-brand-main disabled:cursor-not-allowed {effectiveAlign ===
    'start'
      ? 'mt-0.5'
      : ''}"
  />
  {#if children}
    {@render children()}
  {:else if label || description}
    <span class="flex flex-col min-w-0">
      {#if label}
        <span class="text-xs text-brand-text-primary">{label}</span>
      {/if}
      {#if description}
        <span class="text-xs text-brand-text-secondary leading-relaxed">{description}</span>
      {/if}
    </span>
  {/if}
</label>
