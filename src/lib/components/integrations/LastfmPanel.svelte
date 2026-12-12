<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { scrobblerStore } from "../../stores/scrobbler.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import Button from "../Button.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Input from "../Input.svelte";
  import SecretInput from "../SecretInput.svelte";
  import Toggle from "../Toggle.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
  import ScrobbleCacheRow from "./ScrobbleCacheRow.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";
  import { CircleNotchIcon as LoaderCircle } from "phosphor-svelte";
  import { ArrowUpRightIcon as ArrowUpRight } from "phosphor-svelte";
  import { HeartIcon as Heart } from "phosphor-svelte";

  // The Last.fm key form edits a draft; saving is explicit because changing the
  // credentials disconnects the current session (#2165).
  let lastfmKeyInput = $state("");
  let lastfmSecretInput = $state("");
  let isSavingLastfmCredentials = $state(false);
  $effect(() => {
    lastfmKeyInput = scrobblerStore.lastfmApiKey;
    lastfmSecretInput = scrobblerStore.lastfmApiSecret;
  });
  const lastfmCredentialsDirty = $derived(
    lastfmKeyInput.trim() !== scrobblerStore.lastfmApiKey ||
      lastfmSecretInput.trim() !== scrobblerStore.lastfmApiSecret,
  );
  async function saveLastfmCredentials() {
    isSavingLastfmCredentials = true;
    await scrobblerStore.saveLastfmCredentials(lastfmKeyInput, lastfmSecretInput);
    isSavingLastfmCredentials = false;
  }
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    <LinkButton tone="accent" onclick={() => openExternalUrl("https://www.last.fm")}>
      Last.fm
    </LinkButton>
    {i18n.t("lastfm.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionAccount")}>
    {#if scrobblerStore.lastfmUsername}
      <div class="flex items-center justify-between gap-4">
        <span
          class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium shrink-0"
        >
          <Check class="w-3 h-3" />
          {scrobblerStore.lastfmUsername}
        </span>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => scrobblerStore.disconnectLastfm()}
          class="text-xs text-brand-text-secondary hover:text-brand-text-primary shrink-0"
          aria-label={i18n.t("lastfm.disconnectBtn", {}, "Disconnect Last.fm")}
        >
          {i18n.t("common.disconnect", {}, "Disconnect")}
        </Button>
      </div>
    {:else}
      {#if scrobblerStore.lastfmPendingToken}
        <div class="settings-inset space-y-3">
          <div class="flex flex-col gap-1">
            <span class="text-sm font-medium text-brand-text-primary">
              {i18n.t("lastfm.authPendingTitle")}
            </span>
            <p class="text-xs text-brand-text-secondary">{i18n.t("lastfm.authPendingDesc")}</p>
          </div>
          <div class="flex items-center gap-2">
            <Button
              onclick={() => scrobblerStore.finishLastfmAuth()}
              disabled={scrobblerStore.isFinishingLastfm}
              variant="primary"
              size="sm"
              class="gap-1.5"
            >
              {#if scrobblerStore.isFinishingLastfm}
                <LoaderCircle class="w-4 h-4 animate-spin" />
              {:else}
                <Check class="w-4 h-4" />
              {/if}
              {i18n.t("lastfm.finishAuthBtn")}
            </Button>
            <Button
              onclick={() => scrobblerStore.cancelLastfmAuth()}
              disabled={scrobblerStore.isFinishingLastfm}
              variant="secondary"
              size="sm"
            >
              {i18n.t("lastfm.cancelAuthBtn")}
            </Button>
          </div>
        </div>
      {/if}

      {#if !scrobblerStore.lastfmPendingToken}
        <div class="flex justify-end">
          <Button
            onclick={() => scrobblerStore.startLastfmAuth()}
            disabled={scrobblerStore.isStartingLastfm ||
              !scrobblerStore.lastfmCredentialsConfigured ||
              lastfmCredentialsDirty}
            variant="secondary"
            size="sm"
            class="gap-1.5 shrink-0"
            aria-label={i18n.t("lastfm.connectBtn", {}, "Connect Last.fm")}
          >
            {#if scrobblerStore.isStartingLastfm}
              <LoaderCircle class="w-4 h-4 animate-spin" />
            {:else}
              <ArrowUpRight class="w-4 h-4" />
            {/if}
            {i18n.t("common.connect", {}, "Connect")}
          </Button>
        </div>
      {/if}
      {#if scrobblerStore.lastfmAuthError}
        <InlineMessage class="pt-1">{scrobblerStore.lastfmAuthError}</InlineMessage>
      {/if}
    {/if}
  </SettingsDetailSection>

  <!-- Also shown while connected without a key: a session made with a since-removed
       built-in key can't submit anything, and saying so beats silent no-ops (#2165). -->
  {#if !scrobblerStore.lastfmPendingToken && (!scrobblerStore.lastfmUsername || !scrobblerStore.lastfmCredentialsConfigured)}
    <SettingsDetailSection title={i18n.t("settingsCards.sectionApiKey")}>
      <div class="space-y-3">
        {#if scrobblerStore.lastfmUsername}
          <InlineMessage>{i18n.t("lastfm.connectedWithoutKey")}</InlineMessage>
        {/if}
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("lastfm.credentialsHint")}
          <LinkButton
            tone="accent"
            onclick={() => openExternalUrl("https://www.last.fm/api/account/create")}
          >
            {i18n.t("lastfm.createKeyLink")}
          </LinkButton>
        </p>
        <div class="flex flex-col gap-1">
          <label for="lastfm-api-key-input" class="text-xs font-semibold text-brand-text-primary">
            {i18n.t("lastfm.apiKeyLabel")}
          </label>
          <Input
            id="lastfm-api-key-input"
            bind:value={lastfmKeyInput}
            surface="sidebar"
            class="w-full max-w-md"
          />
        </div>
        <div class="flex flex-col gap-1">
          <label
            for="lastfm-api-secret-input"
            class="text-xs font-semibold text-brand-text-primary"
          >
            {i18n.t("lastfm.apiSecretLabel")}
          </label>
          <SecretInput
            id="lastfm-api-secret-input"
            bind:value={lastfmSecretInput}
            surface="sidebar"
            showLabel={i18n.t("settings.showToken")}
            hideLabel={i18n.t("settings.hideToken")}
            wrapperClass="relative max-w-md"
          />
        </div>
        <div class="flex items-center gap-2">
          <Button
            onclick={saveLastfmCredentials}
            disabled={isSavingLastfmCredentials || !lastfmCredentialsDirty}
            variant="secondary"
            size="sm"
          >
            {i18n.t("lastfm.saveCredentialsBtn")}
          </Button>
        </div>
        {#if scrobblerStore.lastfmCredentialsError}
          <InlineMessage>{scrobblerStore.lastfmCredentialsError}</InlineMessage>
        {/if}
      </div>
    </SettingsDetailSection>
  {/if}

  {#if scrobblerStore.lastfmUsername}
    <SettingsDetailSection title={i18n.t("settingsCards.sectionScrobbling")}>
      <div class="flex items-center justify-between gap-4">
        <div class="flex flex-col gap-0.5 min-w-0">
          <span class="text-sm font-medium text-brand-text-primary">
            {i18n.t("lastfm.enableLabel")}
          </span>
          <p class="text-xs text-brand-text-secondary">{i18n.t("lastfm.enableHint")}</p>
        </div>
        <Toggle
          checked={scrobblerStore.lastfmEnabled}
          onchange={(v) => scrobblerStore.setLastfmEnabled(v)}
          label={i18n.t("lastfm.enableLabel")}
        />
      </div>

      {#if scrobblerStore.lastfmEnabled}
        <ScrobbleCacheRow prefix="lastfm" pendingCount={scrobblerStore.lastfmPendingCount} />
      {/if}
    </SettingsDetailSection>

    {#if scrobblerStore.lastfmEnabled}
      <SettingsDetailSection title={i18n.t("settingsCards.sectionLovedSongs")}>
        <div class="flex items-center justify-between gap-4 py-1">
          <div class="flex flex-col gap-0.5 min-w-0">
            <span class="text-sm font-medium text-brand-text-primary">
              {i18n.t("lastfm.lovedTracksLabel")}
            </span>
            <p class="text-xs text-brand-text-secondary">{i18n.t("lastfm.lovedTracksHint")}</p>
          </div>
          <Toggle
            checked={scrobblerStore.ratingsEnabled}
            onchange={(v) => scrobblerStore.setRatingsEnabled(v)}
            label={i18n.t("lastfm.lovedTracksLabel")}
          />
        </div>

        {#if scrobblerStore.ratingsEnabled}
          <div class="settings-inset flex flex-wrap items-center justify-between gap-3">
            <div class="flex flex-col gap-0.5 min-w-0">
              <span class="text-xs font-semibold text-brand-text-primary">
                {i18n.t("lastfm.syncLovedBtn")}
              </span>
              <p class="text-[11px] text-brand-text-secondary">
                {i18n.t("lastfm.lovedTracksHint")}
              </p>
              {#if scrobblerStore.syncRatingsResult}
                {@const r = scrobblerStore.syncRatingsResult}
                <p class="text-[11px] text-brand-text-primary font-medium">
                  {i18n.t("lastfm.syncLovedSuccess", {
                    loved: r.pulled_loved,
                    pushed: r.pushed,
                  })}
                </p>
              {:else if scrobblerStore.syncRatingsError}
                <p class="text-[11px] text-brand-text-primary font-medium">
                  {scrobblerStore.syncRatingsError}
                </p>
              {/if}
            </div>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => scrobblerStore.syncRatings()}
              disabled={scrobblerStore.isSyncingRatings}
              class="gap-1.5 shrink-0"
            >
              {#if scrobblerStore.isSyncingRatings}
                <LoaderCircle class="w-3.5 h-3.5 animate-spin" />
                <span>{i18n.t("lastfm.syncingLovedBtn")}</span>
              {:else}
                <Heart weight="fill" class="w-3.5 h-3.5 text-brand-accent-text" />
                <span>{i18n.t("lastfm.syncLovedBtn")}</span>
              {/if}
            </Button>
          </div>
        {/if}
      </SettingsDetailSection>
    {/if}
  {/if}
</div>
