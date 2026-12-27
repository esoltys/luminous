<!--
  @component
  An on/off switch for a setting. `label` names it for screen readers; the parent owns `checked` and updates it from `onchange`.
  Without `onchange` it only shows the state, for use inside a control that is itself the switch (a card with `aria-pressed`).
-->
<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";

  interface Props {
    checked: boolean;
    onchange?: (checked: boolean) => void;
    label?: string;
    id?: string;
    disabled?: boolean;
    showOnOffLabel?: boolean;
    /** Replace the default "On"/"Off" state text (e.g. "Online"/"Offline"). */
    onText?: string;
    offText?: string;
  }

  let {
    checked,
    onchange,
    label,
    id,
    disabled = false,
    showOnOffLabel = true,
    onText,
    offText,
  }: Props = $props();
</script>

<div class="flex items-center gap-2 shrink-0">
  {#if showOnOffLabel}
    <span
      class="text-xs font-medium text-brand-text-secondary text-end whitespace-nowrap {onchange
        ? 'min-w-[4.5rem]'
        : ''}"
    >
      {checked ? (onText ?? i18n.t("common.on")) : (offText ?? i18n.t("common.off"))}
    </span>
  {/if}
  <svelte:element
    this={onchange ? "button" : "span"}
    {id}
    type={onchange ? "button" : undefined}
    role={onchange ? "switch" : undefined}
    aria-checked={onchange ? checked : undefined}
    aria-label={onchange ? label : undefined}
    aria-hidden={onchange ? undefined : true}
    disabled={onchange ? disabled : undefined}
    onclick={onchange ? () => onchange(!checked) : undefined}
    class="relative inline-flex h-6 w-11 items-center rounded-full transition-colors disabled:opacity-50 disabled:cursor-not-allowed {checked
      ? 'bg-brand-accent'
      : 'bg-brand-text-secondary/40'}"
  >
    <span
      class="inline-block h-4 w-4 transform rounded-full bg-white shadow transition-transform {checked
        ? 'translate-x-6 rtl:-translate-x-6'
        : 'translate-x-1 rtl:-translate-x-1'}"
    ></span>
  </svelte:element>
</div>
