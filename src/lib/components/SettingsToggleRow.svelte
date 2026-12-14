<!--
  @component
  One on/off setting inside a `SettingsDetailSection`: a bold label with a one-line hint on the left and a `Toggle` on the right. The toggle's accessible name is the label. The parent owns `checked` and updates it from `onchange`.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import Toggle from "./Toggle.svelte";

  let {
    id,
    label,
    hint,
    checked,
    onchange,
    disabled = false,
    before,
  }: {
    id?: string;
    label: string;
    hint: string;
    checked: boolean;
    onchange: (checked: boolean) => void;
    disabled?: boolean;
    /** Optional control shown just left of the toggle, e.g. a Reset button. */
    before?: Snippet;
  } = $props();
</script>

<div class="flex items-center justify-between gap-4" data-setting-target={id}>
  <div class="flex flex-col gap-0.5 min-w-0">
    <span class="text-sm font-medium text-brand-text-primary">{label}</span>
    <p class="text-xs text-brand-text-secondary">{hint}</p>
  </div>
  <div class="flex items-center gap-3 shrink-0">
    {#if before}{@render before()}{/if}
    <Toggle {checked} {onchange} {label} {disabled} />
  </div>
</div>
