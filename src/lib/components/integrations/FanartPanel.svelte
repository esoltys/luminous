<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { prefs } from "../../stores/prefs.svelte";
  import { fanartKeyStore } from "../../stores/fanartKey.svelte";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import Button from "../Button.svelte";
  import LinkButton from "../LinkButton.svelte";
  import SecretInput from "../SecretInput.svelte";
  import Toggle from "../Toggle.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";
  import { CircleNotchIcon as LoaderCircle } from "phosphor-svelte";
  import { ArrowUpRightIcon as ArrowUpRight } from "phosphor-svelte";

  let fanartKeyInput = $state("");
  let isValidatingFanartKey = $state(false);
  let fanartValidationError = $state<string | null>(null);

  async function handleValidateFanartKey() {
    const key = fanartKeyInput.trim();
    if (!key || isValidatingFanartKey) return;
    isValidatingFanartKey = true;
    fanartValidationError = null;
    try {
      await invoke("validate_fanart_api_key", { apiKey: key });
      prefs.setFanartApiKey(key);
      await fanartKeyStore.refresh();
    } catch (err) {
      fanartValidationError =
        typeof err === "string" ? err : i18n.t("settings.fanartValidateFailed");
    } finally {
      isValidatingFanartKey = false;
    }
  }

  async function handleClearFanartKey() {
    fanartKeyInput = "";
    fanartValidationError = null;
    prefs.setFanartApiKey("");
    await fanartKeyStore.refresh();
  }

  onMount(() => {
    fanartKeyStore.refresh();
    fanartKeyInput = prefs.fanartApiKey;
  });
</script>

<div class="space-y-4">
  <div class="pb-3 flex justify-between items-center">
    <div class="flex items-center gap-3">
      <img src="/fanart-icon.svg" alt="fanart.tv" class="w-9 h-9 shrink-0 object-contain" />
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("settings.fanartIntegration")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("settings.fanartDesc1")}<LinkButton
            tone="accent"
            onclick={() => openExternalUrl("https://fanart.tv")}
          >
            fanart.tv
          </LinkButton>{i18n.t("settings.fanartDesc2")}
        </p>
      </div>
    </div>
  </div>

  <div class="space-y-2 pt-2 border-t border-brand-border/60">
    <div class="flex items-center justify-between">
      <label for="fanart-key-input" class="label-field text-brand-text-secondary">
        {i18n.t("settings.fanartApiKeyLabel")}
      </label>
      <LinkButton
        tone="accent"
        iconPosition="end"
        onclick={() => openExternalUrl("https://fanart.tv/get-an-api-key/")}
        class="text-xs"
      >
        {#snippet icon()}
          <ArrowUpRight class="w-3 h-3" />
        {/snippet}
        {i18n.t("settings.fanartGetKeyLink")}
      </LinkButton>
    </div>

    {#if prefs.fanartApiKey}
      <div class="text-xs font-medium text-brand-accent-text flex items-center gap-2">
        <Check class="w-3.5 h-3.5" />
        <span>{i18n.t("settings.fanartCustomKeyActive")}</span>
      </div>
    {:else if fanartKeyStore.status.has_env_key}
      <div class="text-xs font-medium text-brand-accent-text flex items-center gap-2">
        <Check class="w-3.5 h-3.5" />
        <span>{i18n.t("settings.fanartEnvKeyFound", { env: "FANART_API_KEY" })}</span>
      </div>
    {:else if fanartKeyStore.status.has_build_key}
      <div class="text-xs font-medium text-brand-accent-text flex items-center gap-2">
        <Check class="w-3.5 h-3.5" />
        <span>{i18n.t("settings.fanartDefaultKeyActive")}</span>
      </div>
    {/if}

    <div class="flex items-center gap-2">
      <SecretInput
        id="fanart-key-input"
        bind:value={fanartKeyInput}
        oninput={() => {
          fanartValidationError = null;
        }}
        placeholder={i18n.t("settings.fanartPlaceholder")}
        showLabel={i18n.t("settings.showKey")}
        hideLabel={i18n.t("settings.hideKey")}
      />

      <Button
        onclick={handleValidateFanartKey}
        disabled={isValidatingFanartKey || !fanartKeyInput?.trim()}
        variant="secondary"
        size="sm"
      >
        {#if isValidatingFanartKey}
          <LoaderCircle class="w-4 h-4 animate-spin" />
        {:else}
          <Check class="w-4 h-4" />
        {/if}
        {i18n.t("settings.fanartValidateBtn")}
      </Button>

      {#if prefs.fanartApiKey}
        <Button onclick={handleClearFanartKey} variant="secondary" size="sm">
          {i18n.t("settings.fanartClearKeyBtn")}
        </Button>
      {/if}
    </div>

    {#if fanartValidationError}
      <InlineMessage class="pt-1">{fanartValidationError}</InlineMessage>
    {/if}
  </div>

  <div class="space-y-2 pt-2 border-t border-brand-border/60">
    <div class="space-y-0.5">
      <span class="label-field text-brand-text-secondary">
        {i18n.t("settings.fanartImagesLabel")}
      </span>
      <p class="text-xs text-brand-text-secondary">{i18n.t("settings.fanartImagesHint")}</p>
    </div>
    {#each [{ label: "settings.fanartFetchPhoto", hint: "settings.fanartFetchPhotoHint", checked: prefs.fanartFetchPhoto, set: (v: boolean) => prefs.setFanartFetchPhoto(v) }, { label: "settings.fanartFetchLogo", hint: "settings.fanartFetchLogoHint", checked: prefs.fanartFetchLogo, set: (v: boolean) => prefs.setFanartFetchLogo(v) }, { label: "settings.fanartFetchBackground", hint: "settings.fanartFetchBackgroundHint", checked: prefs.fanartFetchBackground, set: (v: boolean) => prefs.setFanartFetchBackground(v) }, { label: "settings.fanartFetchAlbumCover", hint: "settings.fanartFetchAlbumCoverHint", checked: prefs.fanartFetchAlbumCover, set: (v: boolean) => prefs.setFanartFetchAlbumCover(v) }, { label: "settings.fanartFetchDiscArt", hint: "settings.fanartFetchDiscArtHint", checked: prefs.fanartFetchDiscArt, set: (v: boolean) => prefs.setFanartFetchDiscArt(v) }] as row (row.label)}
      <div class="flex items-center justify-between gap-4 py-1">
        <div class="flex flex-col gap-0.5 min-w-0">
          <span class="text-sm font-medium text-brand-text-primary">{i18n.t(row.label)}</span>
          <p class="text-xs text-brand-text-secondary">{i18n.t(row.hint)}</p>
        </div>
        <Toggle checked={row.checked} onchange={row.set} label={i18n.t(row.label)} />
      </div>
    {/each}
  </div>
</div>
