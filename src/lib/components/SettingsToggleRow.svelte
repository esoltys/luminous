<!--
  @component
  One on/off setting inside a `SettingsDetailSection`: a bold label with a one-line hint on the left and a `Toggle` on the right. The toggle's accessible name is the label. The parent owns `checked` and updates it from `onchange`.
-->
<script lang="ts">
  import Toggle from "./Toggle.svelte";

  let {
    label,
    hint,
    checked,
    onchange,
  }: {
    label: string;
    hint: string;
    checked: boolean;
    onchange: (checked: boolean) => void;
  } = $props();
</script>

<div class="flex items-center justify-between gap-4">
  <div class="flex flex-col gap-0.5 min-w-0">
    <span class="text-sm font-medium text-brand-text-primary">{label}</span>
    <p class="text-xs text-brand-text-secondary">{hint}</p>
  </div>
  <Toggle {checked} {onchange} {label} />
</div>
