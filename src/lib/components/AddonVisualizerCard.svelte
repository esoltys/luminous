<!--
  @component
  Storefront card for a downloadable visualizer pack. Once owned it opens the preset
  folder; the visualizer itself is picked from the visualizer menu.
-->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { FolderOpenIcon as FolderOpen, ArrowSquareOutIcon as External } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { addonErrorKey, addonsStore } from "../stores/addons.svelte";
  import { formatAddonName, type AddonVisualizerEntry } from "../addons/catalog";
  import { GUIDE_SECTIONS, guideUrl } from "../utils/guideUrl";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { openGuide } from "../utils/openGuide";
  import AddonActionButton from "./AddonActionButton.svelte";
  import Button from "./Button.svelte";

  const PRESETS_URL = "https://milkdrop.org/presets/";

  let { entry }: { entry: AddonVisualizerEntry } = $props();

  let displayName = $derived(
    formatAddonName(entry.name, addonsStore.visualizers[entry.id]?.version),
  );
  let state = $derived(addonsStore.stateOf(entry.id));
  let busy = $derived(state === "purchasing" || state === "downloading");
  let errorMessage = $derived(
    state === "error" ? i18n.t(addonErrorKey(addonsStore.errorOf(entry.id))) : null,
  );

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

<div
  class="bg-brand-main/50 border-2 border-brand-border/60 rounded-xl p-4 flex flex-col gap-3 text-start"
  data-addon-card={entry.id}
>
  <div class="flex items-center gap-2">
    <span class="font-semibold text-sm text-brand-text-primary">{displayName}</span>
    <span
      class="text-[11px] font-semibold px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-accent-text"
    >
      {i18n.t("settings.addonBadge")}
    </span>
    {#if state === "owned"}
      <span class="text-xs text-brand-text-secondary">{i18n.t("settings.addonOwned")}</span>
    {/if}
  </div>

  <div class="grid grid-cols-2 gap-2">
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

  <div
    class="text-xs leading-relaxed {errorMessage ? 'text-brand-gold' : 'text-brand-text-secondary'}"
    role={errorMessage ? "alert" : undefined}
  >
    {errorMessage ?? i18n.t(entry.descriptionKey)}
  </div>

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
    <AddonActionButton addonId={entry.id} {state} {busy} />
  {/if}
</div>
