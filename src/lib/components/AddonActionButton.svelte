<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../stores/i18n.svelte";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";
  import { SpinnerGapIcon as Spinner, TagIcon as Tag } from "phosphor-svelte";

  let {
    addonId,
    state,
    busy,
  }: {
    addonId: string;
    state: AddonState;
    busy: boolean;
  } = $props();

  let price = $derived(addonsStore.prices[addonId]);

  function get() {
    if (!addonId) return;
    void invoke("acquire_addon", { id: addonId });
  }

  // refresh re-checks ownership: an owned add-on re-downloads, an unowned one goes back to Get.
  function retry() {
    void invoke("refresh_addons");
  }
</script>

{#if state === "unowned"}
  <button
    onclick={get}
    class="w-full py-2 px-3 rounded-md text-xs font-semibold bg-brand-accent hover:bg-brand-accent-hover text-brand-accent-contrast transition-colors flex items-center justify-center gap-1.5"
  >
    {#if price}
      <Tag class="w-3.5 h-3.5" />
      {price.isFree
        ? i18n.t("settings.addonBuyForFree")
        : i18n.t("settings.addonBuyFor", { price: price.formatted })}
    {:else}
      {i18n.t("settings.addonGet")}
    {/if}
  </button>
{:else if busy}
  <button
    disabled
    aria-busy="true"
    class="w-full py-2 px-3 rounded-md text-xs font-semibold bg-brand-border text-brand-text-primary flex items-center justify-center gap-2"
  >
    <Spinner class="w-3.5 h-3.5 addon-spin" />
    {state === "purchasing"
      ? i18n.t("settings.addonWaitingStore")
      : i18n.t("settings.addonDownloading")}
  </button>
{:else if state === "error"}
  <button
    onclick={retry}
    class="w-full py-2 px-3 rounded-md text-xs font-semibold border border-brand-accent text-brand-accent-text hover:bg-brand-accent/10 transition-colors"
  >
    {i18n.t("settings.addonTryAgain")}
  </button>
{/if}

<style>
  :global(.addon-spin) {
    animation: addon-spin 1s linear infinite;
  }
  @keyframes addon-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.addon-spin) {
      animation: none;
    }
  }
</style>
