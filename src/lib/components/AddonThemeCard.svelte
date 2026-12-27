<!--
  @component
  Storefront and selector card for a downloadable add-on theme. Adaptive overlays preview the
  user's active theme palette; fixed themes preview their own palette. Once owned, clicking
  anywhere on the card selects or toggles the theme.
-->
<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { addonErrorKey, addonsStore } from "../stores/addons.svelte";
  import { themeStore } from "../stores/theme.svelte";
  import { formatAddonName, SWATCH_KEYS, type AddonCatalogEntry } from "../addons/catalog";
  import AddonActionButton from "./AddonActionButton.svelte";
  import Toggle from "./Toggle.svelte";

  let { entry }: { entry: AddonCatalogEntry } = $props();

  let displayName = $derived(formatAddonName(entry.name, addonsStore.themes[entry.id]?.version));
  let isAdaptive = $derived(
    addonsStore.themes[entry.id]?.adaptToTheme ?? entry.adaptToTheme ?? false,
  );
  let state = $derived(addonsStore.stateOf(entry.id));
  let errorCode = $derived(addonsStore.errorOf(entry.id));
  let isActive = $derived(
    isAdaptive
      ? themeStore.activeOverlayAddonId === entry.id
      : themeStore.activeThemeId === entry.id,
  );
  let busy = $derived(state === "purchasing" || state === "downloading");
  // Once owned the whole card selects the theme, like every other theme card.
  let selectable = $derived(state === "owned");

  // Adaptive add-ons preview the user's current theme palette; fixed add-ons
  // show their own registered palette (falling back to catalog colours).
  let swatches = $derived.by(() => {
    const colors = isAdaptive
      ? themeStore.resolvedColors
      : (addonsStore.themes[entry.id]?.colors ?? entry.colors);
    return SWATCH_KEYS.map((k) => colors[k] ?? "transparent");
  });
  let accent = $derived(swatches[3]);

  let errorMessage = $derived(state === "error" ? i18n.t(addonErrorKey(errorCode)) : null);

  let cardClass = $derived(
    `bg-brand-main/50 border-2 rounded-xl flex flex-col overflow-hidden text-start w-full transition-colors duration-200 ${
      isActive ? "border-brand-accent shadow-md shadow-brand-accent/5" : "border-brand-border/60"
    } ${selectable ? "hover:border-brand-accent/40" : ""}`,
  );

  function apply() {
    if (isAdaptive) {
      void themeStore.setOverlayAddon(isActive ? null : entry.id);
    } else {
      void themeStore.setTheme(entry.id);
    }
  }
</script>

{#snippet content()}
  <div class="p-4 flex flex-col gap-3">
    <!-- The moth stands on top of the palette strip; the title sits beside it. -->
    <div>
      <div class="relative h-24 flex flex-col items-start justify-end gap-1 pb-2">
        <div class="flex items-center gap-2">
          <span
            class="font-semibold text-sm text-brand-text-primary"
            style="text-shadow: 0 0 12px {accent}a6, 0 0 3px {accent}b3"
          >
            {displayName}
          </span>
          <span
            class="text-[11px] font-semibold px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text"
          >
            {i18n.t("settings.addonBadge")}
          </span>
        </div>
        {#if state === "owned"}
          {#if isAdaptive}
            <Toggle checked={isActive} />
          {:else}
            <span class="text-xs text-brand-text-secondary">{i18n.t("settings.addonOwned")}</span>
          {/if}
        {/if}
        <!-- Same silhouette glow as the live overlay (overlay.css), in the add-on's accent. -->
        <img
          src={entry.art}
          alt=""
          width="104"
          height="102"
          class="art absolute end-4 {isAdaptive
            ? 'bottom-0'
            : '-bottom-[7px]'} z-10 pointer-events-none"
          style="filter: drop-shadow(0 0 6px {accent}8c) drop-shadow(0 0 16px {accent}59)"
        />
      </div>

      {#if !isAdaptive}
        <div
          class="flex gap-0.5 w-full h-8 rounded-lg overflow-hidden border border-brand-border/40 bg-black/10"
        >
          {#each swatches as color}
            <div class="flex-1" style="background-color: {color}"></div>
          {/each}
        </div>
      {/if}
    </div>

    <div
      class="text-xs leading-relaxed min-h-9 {errorMessage
        ? 'text-brand-gold'
        : 'text-brand-text-secondary'}"
      role={errorMessage ? "alert" : undefined}
    >
      {errorMessage ?? i18n.t(entry.descriptionKey)}
    </div>

    <AddonActionButton addonId={entry.id} {state} {busy} />
  </div>
{/snippet}

{#if selectable}
  <button onclick={apply} aria-pressed={isActive} class={cardClass} data-addon-card={entry.id}>
    {@render content()}
  </button>
{:else}
  <div class={cardClass} data-addon-card={entry.id}>
    {@render content()}
  </div>
{/if}

<style>
  .art {
    width: 104px;
    height: 102px;
    image-rendering: pixelated;
  }
</style>
