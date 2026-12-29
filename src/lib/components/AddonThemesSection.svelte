<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import {
    ArrowsClockwiseIcon as Refresh,
    ArrowSquareOutIcon as External,
    FolderOpenIcon as FolderOpen,
  } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { addonsStore, type AddonState } from "../stores/addons.svelte";
  import {
    ADDON_BUNDLES,
    ADDON_CATALOG,
    ADDON_VISUALIZERS,
    formatAddonName,
    type AddonBundleEntry,
  } from "../addons/catalog";
  import { GUIDE_SECTIONS, guideUrl } from "../utils/guideUrl";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { openGuide } from "../utils/openGuide";
  import AddonActionButton from "./AddonActionButton.svelte";
  import AddonGroup from "./AddonGroup.svelte";
  import AddonRowCard from "./AddonRowCard.svelte";
  import Button from "./Button.svelte";
  import SocialIcon from "./SocialIcon.svelte";

  const PRESETS_URL = "https://milkdrop.org/presets/";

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

  // All items in a bundle share one Store product, so aggregate their entitlement state.
  function bundleState(bundle: AddonBundleEntry): AddonState {
    const states = bundle.items.map((item) => addonsStore.stateOf(item.id));
    if (states.includes("owned")) return "owned";
    if (states.includes("purchasing")) return "purchasing";
    if (states.includes("downloading")) return "downloading";
    if (states.includes("error")) return "error";
    if (states.includes("unowned")) return "unowned";
    return "unavailable";
  }

  function bundleErrorCode(bundle: AddonBundleEntry): string | undefined {
    return bundle.items.map((item) => addonsStore.errorOf(item.id)).find((e) => Boolean(e));
  }

  function openFolder() {
    invoke("open_shader_preset_folder").catch((e) =>
      console.error("Failed to open the preset folder:", e),
    );
  }

  function openPresets(event: MouseEvent) {
    event.preventDefault();
    void openExternalUrl(PRESETS_URL);
  }

  function openUserGuide(event: MouseEvent) {
    event.preventDefault();
    void openGuide(GUIDE_SECTIONS.visualizerEngine);
  }
</script>

{#if visible.length > 0 || visibleVisualizers.length > 0 || visibleBundles.length > 0}
  <div>
    <div class="flex items-center justify-between mb-3">
      <h2 class="label-heading text-brand-text-secondary flex items-center gap-2">
        <SocialIcon platform="microsoft_store" size={14} class="shrink-0" />
        <span>{i18n.t("settings.addonThemes")}</span>
      </h2>
      <button
        onclick={() => void invoke("refresh_addons")}
        class="h-7 px-3 inline-flex items-center gap-1.5 rounded-lg border border-brand-border text-xs font-semibold text-brand-text-primary hover:bg-brand-border/40 transition-colors"
      >
        <Refresh class="w-3.5 h-3.5 text-brand-accent-text" />
        {i18n.t("settings.addonCheckPurchases")}
      </button>
    </div>
    <div class="grid grid-cols-1 @xl:grid-cols-2 items-start gap-4">
      {#each visibleVisualizers as entry (entry.id)}
        {const state = $derived(addonsStore.stateOf(entry.id))}
        <AddonGroup
          id={entry.id}
          title={formatAddonName(entry.name, addonsStore.visualizers[entry.id]?.version)}
          description={i18n.t(entry.descriptionKey)}
          {state}
          errorCode={addonsStore.errorOf(entry.id)}
        >
          <div class="grid grid-cols-2 @xl:grid-cols-4 gap-2">
            {#each entry.art as art (art)}
              <img
                src={art}
                alt=""
                width="320"
                height="180"
                class="w-full aspect-video object-cover rounded-lg border border-brand-border/40 bg-black"
              />
            {/each}
          </div>

          {#snippet footer()}
            <div class="flex flex-wrap items-center gap-x-4 gap-y-1.5">
              <a
                href={guideUrl(i18n.manualLanguage, GUIDE_SECTIONS.visualizerEngine)}
                onclick={openUserGuide}
                class="inline-flex items-center gap-1 text-xs font-semibold text-brand-accent-text hover:underline"
              >
                {i18n.t("help.guideTitle")}
                <External class="w-3.5 h-3.5" />
              </a>
              <a
                href={PRESETS_URL}
                onclick={openPresets}
                class="inline-flex items-center gap-1 text-xs font-semibold text-brand-accent-text hover:underline"
              >
                {i18n.t("settings.addonFindPresets")}
                <External class="w-3.5 h-3.5" />
              </a>
            </div>

            {#if state === "owned"}
              <Button variant="secondary" size="sm" onclick={openFolder} class="w-full">
                <FolderOpen class="w-3.5 h-3.5" />
                {i18n.t("settings.addonOpenPresetFolder")}
              </Button>
            {:else}
              <AddonActionButton addonId={entry.id} {state} />
            {/if}
          {/snippet}
        </AddonGroup>
      {/each}

      {#each visibleBundles as bundle (bundle.id)}
        {const state = $derived(bundleState(bundle))}
        {const primaryId = $derived(bundle.items[0]?.id ?? "")}
        <AddonGroup
          id={bundle.id}
          title={i18n.t(bundle.nameKey)}
          description={i18n.t(bundle.descriptionKey)}
          {state}
          errorCode={bundleErrorCode(bundle)}
        >
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            {#each bundle.items as item (item.id)}
              <AddonRowCard
                id={item.id}
                name={item.name}
                description={i18n.t(item.descriptionKey)}
                art={item.art}
              />
            {/each}
          </div>

          {#snippet footer()}
            <AddonActionButton addonId={primaryId} {state} />
          {/snippet}
        </AddonGroup>
      {/each}

      {#each visible as entry (entry.id)}
        <AddonRowCard
          id={entry.id}
          name={entry.name}
          description={i18n.t(entry.descriptionKey)}
          art={entry.art}
          pixelated
          standalone
          colors={entry.colors}
          adaptToTheme={entry.adaptToTheme ?? false}
        />
      {/each}
    </div>
  </div>
{/if}
