<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { picardStore } from "../../stores/picard.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import { isWindows } from "../../platform";
  import Button from "../Button.svelte";
  import IconActionButton from "../IconActionButton.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Input from "../Input.svelte";
  import Toggle from "../Toggle.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";
  import { WarningIcon as AlertTriangle } from "phosphor-svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
  import { FolderOpenIcon as FolderOpen } from "phosphor-svelte";

  let picardCustomPath = $state("");
  let isRecheckingPicard = $state(false);
  async function handlePicardCustomPathChange() {
    await invoke("set_app_setting", { key: "picard_path", value: picardCustomPath.trim() });
    await picardStore.refresh();
  }

  async function handleBrowsePicardPath() {
    const selected = await open({
      multiple: false,
      title: i18n.t("picard.browseBtn"),
      filters: isWindows
        ? [{ name: i18n.t("settings.picardExecutableFilter"), extensions: ["exe"] }]
        : undefined,
    });
    if (selected && typeof selected === "string") {
      picardCustomPath = selected;
      await handlePicardCustomPathChange();
    }
  }

  async function handleRecheckPicard() {
    isRecheckingPicard = true;
    try {
      await picardStore.refresh();
    } finally {
      isRecheckingPicard = false;
    }
  }
  onMount(async () => {
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      picardCustomPath = settings?.picard_path ?? "";
    } catch (e) {
      console.error("Failed to load Picard path on mount:", e);
    }
  });
</script>

<div class="space-y-4">
  <div class="pb-3 flex justify-between items-center">
    <div class="flex items-center gap-3">
      <img src="/picard-icon.png" alt="Picard" class="w-9 h-9 shrink-0 object-contain" />
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("picard.integrationTitle")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          <LinkButton
            tone="accent"
            onclick={() => openExternalUrl("https://picard.musicbrainz.org")}
          >
            MusicBrainz Picard
          </LinkButton>
          {i18n.t("picard.integrationDesc")}
        </p>
      </div>
    </div>
  </div>

  <div class="flex items-center justify-between gap-4 py-1">
    <div class="flex flex-col gap-0.5 min-w-0">
      <span class="text-sm font-medium text-brand-text-primary">
        {i18n.t("picard.missingPlaylistLabel")}
      </span>
      <p class="text-xs text-brand-text-secondary">{i18n.t("picard.missingPlaylistHint")}</p>
    </div>
    <Toggle
      checked={picardStore.missingPlaylistEnabled}
      onchange={(v) => picardStore.setMissingPlaylistEnabled(v)}
      label={i18n.t("picard.missingPlaylistLabel")}
    />
  </div>

  <div class="flex flex-col gap-1.5">
    <label for="picard-custom-path-input" class="label-field text-brand-text-secondary">
      {i18n.t("picard.customPathLabel")}
    </label>
    <div class="flex items-center gap-2">
      <div class="max-w-md flex-1">
        <Input
          id="picard-custom-path-input"
          type="text"
          bind:value={picardCustomPath}
          onchange={handlePicardCustomPathChange}
          placeholder={i18n.t(
            isWindows ? "picard.customPathPlaceholder" : "picard.customPathPlaceholderLinux",
          )}
          class="w-full"
        />
      </div>
      <Button onclick={handleBrowsePicardPath} variant="secondary" size="sm">
        <FolderOpen class="w-4 h-4" />
        {i18n.t("picard.browseBtn")}
      </Button>
    </div>

    <div class="flex items-center gap-2 text-xs font-medium pt-1">
      {#if picardStore.available}
        <Check class="w-3.5 h-3.5 text-brand-accent-text shrink-0" />
        <span class="text-brand-accent-text min-w-0 wrap-anywhere">
          {i18n.t("picard.foundAt", { path: picardStore.path ?? "" })}
        </span>
      {:else}
        <AlertTriangle class="w-3.5 h-3.5 text-brand-text-primary shrink-0" />
        <span class="text-brand-text-secondary">{i18n.t("picard.notFound")}</span>
      {/if}
      <IconActionButton
        variant="ghost"
        size="sm"
        onclick={handleRecheckPicard}
        disabled={isRecheckingPicard}
        class="ms-1"
        title={i18n.t("picard.recheckTooltip")}
      >
        {#snippet icon()}
          <RefreshCw class="w-3.5 h-3.5 {isRecheckingPicard ? 'animate-spin' : ''}" />
        {/snippet}
      </IconActionButton>
    </div>
  </div>
</div>
