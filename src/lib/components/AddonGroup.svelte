<!--
  @component
  Full-width container card for an add-on group or media showcase. Keeps the header
  layout consistent: title and Add-on badge on the left, Owned on the top-right.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { addonErrorKey, type AddonState } from "../stores/addons.svelte";

  let {
    id,
    title,
    description,
    state,
    errorCode,
    children,
    footer,
  }: {
    id?: string;
    title: string;
    description: string;
    state: AddonState;
    errorCode?: string;
    children?: Snippet;
    footer?: Snippet;
  } = $props();

  let errorMessage = $derived(state === "error" ? i18n.t(addonErrorKey(errorCode)) : null);
</script>

<div
  class="bg-brand-main/50 border-2 border-brand-border/60 rounded-xl p-4 flex flex-col gap-3 text-start @xl:col-span-2"
  data-addon-card={id}
>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2">
      <span class="font-semibold text-sm text-brand-text-primary">
        {title}
      </span>
      <span
        class="text-[11px] font-semibold px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text"
      >
        {i18n.t("settings.addonBadge")}
      </span>
    </div>
    {#if state === "owned"}
      <span class="text-xs text-brand-text-secondary">{i18n.t("settings.addonOwned")}</span>
    {/if}
  </div>

  <div
    class="text-xs leading-relaxed {errorMessage ? 'text-brand-gold' : 'text-brand-text-secondary'}"
    role={errorMessage ? "alert" : undefined}
  >
    {errorMessage ?? description}
  </div>

  {@render children?.()}
  {@render footer?.()}
</div>
