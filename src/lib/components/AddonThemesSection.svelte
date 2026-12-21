<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { i18n } from "../stores/i18n.svelte";
  import { addonsStore } from "../stores/addons.svelte";
  import { ADDON_BUNDLES, ADDON_CATALOG, ADDON_VISUALIZERS } from "../addons/catalog";
  import AddonBundleCard from "./AddonBundleCard.svelte";
  import AddonThemeCard from "./AddonThemeCard.svelte";
  import AddonVisualizerCard from "./AddonVisualizerCard.svelte";
  import { ArrowsClockwiseIcon as Refresh } from "phosphor-svelte";

  // Hidden entirely when the Store isn't available (no package identity,
  // other platforms) rather than showing cards nobody can act on.
  let visible = $derived(ADDON_CATALOG.filter((e) => addonsStore.stateOf(e.id) !== "unavailable"));
  let visibleVisualizers = $derived(
    ADDON_VISUALIZERS.filter((e) => addonsStore.stateOf(e.id) !== "unavailable"),
  );
  let visibleBundles = $derived(
    ADDON_BUNDLES.filter((b) =>
      b.items.some((item) => addonsStore.stateOf(item.id) !== "unavailable"),
    ),
  );
</script>

{#if visible.length > 0 || visibleVisualizers.length > 0 || visibleBundles.length > 0}
  <div>
    <div class="flex items-center justify-between mb-3">
      <h4 class="label-heading text-brand-text-secondary">
        {i18n.t("settings.addonThemes")}
      </h4>
      <button
        onclick={() => void invoke("refresh_addons")}
        class="h-7 px-3 inline-flex items-center gap-1.5 rounded-lg border border-brand-border text-xs font-semibold text-brand-text-primary hover:bg-brand-border/40 transition-colors"
      >
        <Refresh class="w-3.5 h-3.5 text-brand-accent-text" />
        {i18n.t("settings.addonCheckPurchases")}
      </button>
    </div>
    <div class="grid grid-cols-1 @xl:grid-cols-2 gap-4">
      {#each visible as entry (entry.id)}
        <AddonThemeCard {entry} />
      {/each}
      {#each visibleVisualizers as entry (entry.id)}
        <AddonVisualizerCard {entry} />
      {/each}
      {#each visibleBundles as bundle (bundle.id)}
        <AddonBundleCard {bundle} />
      {/each}
    </div>
  </div>
{/if}
