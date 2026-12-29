<!--
  @component
  Compact row card for an add-on item: icon on the left, title/version and description
  beside it, and a bottom-right toggle once owned. Used standalone (with badge, top-right
  Owned label, and purchase button) and inside AddonGroup for multi-item packs.
-->
<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { addonErrorKey, addonsStore } from "../stores/addons.svelte";
  import { themeStore, type ThemeColors } from "../stores/theme.svelte";
  import { formatAddonName, SWATCH_KEYS } from "../addons/catalog";
  import AddonActionButton from "./AddonActionButton.svelte";
  import Toggle from "./Toggle.svelte";

  let {
    id,
    name,
    description,
    art,
    pixelated = false,
    standalone = false,
    colors,
    adaptToTheme = true,
  }: {
    id: string;
    name: string;
    description: string;
    art: string;
    /** Keep pixel-art sprites crisp when scaled. */
    pixelated?: boolean;
    /** True when rendered outside an AddonGroup; owns badge, Owned label, and action button. */
    standalone?: boolean;
    /** Catalog palette used only by fixed-palette (non-adaptive) theme add-ons. */
    colors?: ThemeColors;
    adaptToTheme?: boolean;
  } = $props();

  let displayName = $derived(formatAddonName(name, addonsStore.themes[id]?.version));
  let isAdaptive = $derived(addonsStore.themes[id]?.adaptToTheme ?? adaptToTheme);
  let state = $derived(addonsStore.stateOf(id));
  let errorCode = $derived(addonsStore.errorOf(id));
  // Standalone cards toggle as soon as the backend reports ownership; grouped bundle items
  // share one entitlement state, so each item also checks that its manifest is registered.
  let usable = $derived(standalone ? state === "owned" : addonsStore.isUsable(id));
  let isActive = $derived(
    usable &&
      (isAdaptive ? themeStore.activeOverlayAddonId === id : themeStore.activeThemeId === id),
  );
  let errorMessage = $derived(
    standalone && state === "error" ? i18n.t(addonErrorKey(errorCode)) : null,
  );

  // Fixed-palette add-ons show their own registered swatches (falling back to catalog colours).
  let swatches = $derived.by(() => {
    if (isAdaptive) return [];
    const palette = addonsStore.themes[id]?.colors ?? colors ?? {};
    return SWATCH_KEYS.map((k) => palette[k] ?? "transparent");
  });

  let cardClass = $derived.by(() => {
    const surface = standalone
      ? isActive
        ? "rounded-xl border-2 border-brand-accent bg-brand-main/50 shadow-md shadow-brand-accent/5"
        : "rounded-xl border-2 border-brand-border/60 bg-brand-main/50"
      : usable
        ? isActive
          ? "rounded-lg border-2 border-brand-accent bg-brand-accent/10 shadow-sm shadow-brand-accent/10"
          : "rounded-lg border-2 border-brand-border/50 bg-brand-sidebar/40"
        : "rounded-lg border border-brand-border/40 bg-brand-sidebar/30";
    const hover = usable ? "hover:border-brand-accent/40 transition-colors duration-200" : "";
    return `flex flex-col w-full text-start overflow-hidden ${surface} ${hover}`;
  });

  function apply() {
    if (isAdaptive) {
      void themeStore.setOverlayAddon(isActive ? null : id);
    } else {
      void themeStore.setTheme(id);
    }
  }
</script>

{#snippet content()}
  <div class="p-3 flex flex-col gap-2.5 flex-1 w-full">
    <div class="flex items-center gap-3 flex-1">
      <img
        src={art}
        alt=""
        width="44"
        height="44"
        class="w-11 h-11 shrink-0 object-contain pointer-events-none {pixelated ? 'pixelated' : ''}"
      />
      <div class="min-w-0 grow flex flex-col gap-0.5">
        <div class="flex items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2 min-w-0">
            <span class="text-xs font-semibold text-brand-text-primary truncate">
              {displayName}
            </span>
            {#if standalone}
              <span
                class="text-[11px] font-semibold px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text shrink-0"
              >
                {i18n.t("settings.addonBadge")}
              </span>
            {/if}
          </div>
          {#if standalone && state === "owned"}
            <span class="text-xs text-brand-text-secondary shrink-0">
              {i18n.t("settings.addonOwned")}
            </span>
          {/if}
        </div>
        <div
          class="text-xs leading-snug {standalone ? '' : 'line-clamp-2'} {errorMessage
            ? 'text-brand-gold'
            : 'text-brand-text-secondary'}"
          role={errorMessage ? "alert" : undefined}
        >
          {errorMessage ?? description}
        </div>
      </div>
    </div>

    {#if !isAdaptive && swatches.length > 0}
      <div
        class="flex gap-0.5 w-full h-8 rounded-lg overflow-hidden border border-brand-border/40 bg-black/10"
      >
        {#each swatches as color}
          <div class="flex-1" style="background-color: {color}"></div>
        {/each}
      </div>
    {/if}

    {#if usable && isAdaptive}
      <div class="mt-auto flex justify-end">
        <Toggle checked={isActive} />
      </div>
    {:else if standalone}
      <AddonActionButton addonId={id} {state} />
    {/if}
  </div>
{/snippet}

{#if usable}
  <button onclick={apply} aria-pressed={isActive} class={cardClass} data-addon-card={id}>
    {@render content()}
  </button>
{:else}
  <div class={cardClass} data-addon-card={id}>
    {@render content()}
  </div>
{/if}

<style>
  .pixelated {
    image-rendering: pixelated;
  }
</style>
