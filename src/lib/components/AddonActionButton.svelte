<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../stores/i18n.svelte";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";
  import { SpinnerGapIcon as Spinner, TagIcon as Tag } from "phosphor-svelte";
  import Button from "./Button.svelte";

  let {
    addonId,
    state,
  }: {
    addonId: string;
    state: AddonState;
  } = $props();

  let busy = $derived(state === "purchasing" || state === "downloading");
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
  <Button variant="primary" size="sm" onclick={get} class="w-full">
    {#if price}
      <Tag class="w-3.5 h-3.5" />
      {price.isFree
        ? i18n.t("settings.addonBuyForFree")
        : i18n.t("settings.addonBuyFor", { price: price.formatted })}
    {:else}
      {i18n.t("settings.addonGet")}
    {/if}
  </Button>
{:else if busy}
  <Button variant="secondary" size="sm" disabled aria-busy="true" class="w-full">
    <Spinner class="w-3.5 h-3.5 addon-spin" />
    {state === "purchasing"
      ? i18n.t("settings.addonWaitingStore")
      : i18n.t("settings.addonDownloading")}
  </Button>
{:else if state === "error"}
  <Button variant="accent-soft" size="sm" onclick={retry} class="w-full">
    {i18n.t("settings.addonTryAgain")}
  </Button>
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
