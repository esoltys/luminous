<!--
  @component
  One setting in a settings list or detail modal: a label with an optional one-line hint on the
  left and its control (a dropdown, field or buttons) on the right. When the two don't fit side by
  side the control wraps under the label and stays at the inline end. `for` names the control the
  label belongs to. A `warn` hint reads as a warning: icon and primary text, never colour alone.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { WarningIcon } from "phosphor-svelte";

  let {
    label,
    for: controlId,
    hint,
    warn = false,
    children,
  }: {
    label: string;
    /** Id of the control the label names. */
    for: string;
    hint?: string | null;
    warn?: boolean;
    /** The control, or controls, shown on the right. */
    children: Snippet;
  } = $props();
</script>

<div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
  <div class="flex flex-col gap-0.5 min-w-0 flex-1 basis-56">
    <label for={controlId} class="text-sm font-medium text-brand-text-primary">{label}</label>
    {#if hint}
      <p
        class="text-xs flex gap-1.5 {warn
          ? 'text-brand-text-primary'
          : 'text-brand-text-secondary'}"
      >
        {#if warn}<WarningIcon class="w-3.5 h-3.5 shrink-0 mt-px" aria-hidden="true" />{/if}
        <span>{hint}</span>
      </p>
    {/if}
  </div>
  <div class="flex items-center gap-2 ms-auto">
    {@render children()}
  </div>
</div>
