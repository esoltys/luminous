<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { addonErrorKey, addonsStore } from "../stores/addons.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { formatAddonName, type AddonBundleEntry } from "../addons/catalog";
  import AddonActionButton from "./AddonActionButton.svelte";

  let { bundle }: { bundle: AddonBundleEntry } = $props();

  // All items in a bundle share one Store product, so read entitlement/price
  // from the first item (or whichever item is currently owned/active).
  let primaryId = $derived(bundle.items[0]?.id ?? "");
  let state = $derived.by(() => {
    const states = bundle.items.map((item) => addonsStore.stateOf(item.id));
    if (states.includes("owned")) return "owned" as const;
    if (states.includes("purchasing")) return "purchasing" as const;
    if (states.includes("downloading")) return "downloading" as const;
    if (states.includes("error")) return "error" as const;
    if (states.includes("unowned")) return "unowned" as const;
    return "unavailable" as const;
  });
  let errorCode = $derived(
    bundle.items.map((item) => addonsStore.errorOf(item.id)).find((e) => Boolean(e)),
  );
  let busy = $derived(state === "purchasing" || state === "downloading");

  let errorMessage = $derived(state === "error" ? i18n.t(addonErrorKey(errorCode)) : null);

  function toggleItem(id: string) {
    const active = themeStore.activeOverlayAddonId === id;
    void themeStore.setOverlayAddon(active ? null : id);
  }
</script>

<div
  class="bg-brand-main/50 border-2 border-brand-border/60 rounded-xl p-4 flex flex-col gap-3 @xl:col-span-2"
  data-addon-bundle={bundle.id}
>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2">
      <span class="font-semibold text-sm text-brand-text-primary">
        {i18n.t(bundle.nameKey)}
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
    {errorMessage ?? i18n.t(bundle.descriptionKey)}
  </div>

  <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
    {#each bundle.items as item (item.id)}
      {@const itemOwned = addonsStore.isUsable(item.id)}
      {@const isActive = itemOwned && themeStore.activeOverlayAddonId === item.id}
      {#if itemOwned}
        <button
          onclick={() => toggleItem(item.id)}
          aria-pressed={isActive}
          data-addon-card={item.id}
          class="flex items-center gap-3 p-2.5 rounded-lg border-2 text-start transition-colors duration-200 {isActive
            ? 'border-brand-accent bg-brand-accent/10 shadow-sm shadow-brand-accent/10'
            : 'border-brand-border/50 hover:border-brand-accent/40 bg-brand-sidebar/40'}"
        >
          <img
            src={item.art}
            alt=""
            width="44"
            height="44"
            class="w-11 h-11 shrink-0 object-contain"
          />
          <div class="min-w-0">
            <div class="text-xs font-semibold text-brand-text-primary truncate">
              {formatAddonName(item.name, addonsStore.themes[item.id]?.version)}
            </div>
            <div class="text-[11px] text-brand-text-secondary line-clamp-2 leading-snug">
              {i18n.t(item.descriptionKey)}
            </div>
          </div>
        </button>
      {:else}
        <div
          data-addon-card={item.id}
          class="flex items-center gap-3 p-2.5 rounded-lg border border-brand-border/40 bg-brand-sidebar/30"
        >
          <img
            src={item.art}
            alt=""
            width="44"
            height="44"
            class="w-11 h-11 shrink-0 object-contain"
          />
          <div class="min-w-0">
            <div class="text-xs font-semibold text-brand-text-primary truncate">
              {formatAddonName(item.name, addonsStore.themes[item.id]?.version)}
            </div>
            <div class="text-[11px] text-brand-text-secondary line-clamp-2 leading-snug">
              {i18n.t(item.descriptionKey)}
            </div>
          </div>
        </div>
      {/if}
    {/each}
  </div>

  <AddonActionButton addonId={primaryId} {state} {busy} />
</div>
