<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { scrobblerStore } from "../../stores/scrobbler.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import Button from "../Button.svelte";
  import LinkButton from "../LinkButton.svelte";
  import Input from "../Input.svelte";
  import SecretInput from "../SecretInput.svelte";
  import Toggle from "../Toggle.svelte";
  import InlineMessage from "../InlineMessage.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";
  import { ArrowsClockwiseIcon as RefreshCw } from "phosphor-svelte";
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

<div class="space-y-5">
  <div class="flex justify-between items-center gap-4">
    <div class="flex items-center gap-3 min-w-0">
      <img
        src="/lastfm-icon.svg"
        alt="Last.fm"
        class="w-9 h-9 shrink-0 object-contain rounded-lg"
      />
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("lastfm.integrationTitle")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          <LinkButton tone="accent" onclick={() => openExternalUrl("https://www.last.fm")}>
            Last.fm
          </LinkButton>
          {i18n.t("lastfm.integrationDesc")}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-3 shrink-0">
      {#if scrobblerStore.lastfmUsername}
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
      {:else if !scrobblerStore.lastfmPendingToken}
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
      {/if}
    </div>
  </div>

  <!-- Also shown while connected without a key: a session made with a since-removed
         built-in key can't submit anything, and saying so beats silent no-ops (#2165). -->
  {#if !scrobblerStore.lastfmPendingToken && (!scrobblerStore.lastfmUsername || !scrobblerStore.lastfmCredentialsConfigured)}
    <div class="space-y-3 pt-2 border-t border-brand-border/60">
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
        <label for="lastfm-api-secret-input" class="text-xs font-semibold text-brand-text-primary">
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
  {/if}

  {#if !scrobblerStore.lastfmUsername}
    {#if scrobblerStore.lastfmPendingToken}
      <div
        class="p-4 rounded-lg bg-brand-main/60 border border-brand-border/80 space-y-3 pt-2 border-t border-brand-border/60"
      >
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

    {#if scrobblerStore.lastfmAuthError}
      <InlineMessage class="pt-1">{scrobblerStore.lastfmAuthError}</InlineMessage>
    {/if}
  {:else}
    <div class="flex items-center justify-between gap-4 py-1 pt-2 border-t border-brand-border/60">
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
      <!-- Offline cache surface directly under Enable scrobbling -->
      <div
        class="ms-2 ps-3 border-s-2 border-brand-accent/30 flex flex-wrap items-center justify-between gap-3 py-1"
      >
        <div class="flex flex-col gap-0.5 min-w-0">
          <div class="flex items-center gap-2">
            <span class="text-xs font-semibold text-brand-text-primary">
              {scrobblerStore.lastfmPendingCount === 0
                ? i18n.t("lastfm.cacheEmpty")
                : i18n.plural("lastfm.cachePending", scrobblerStore.lastfmPendingCount)}
            </span>
            {#if scrobblerStore.flushSuccessMessage}
              <span class="text-xs text-brand-text-primary font-medium">
                ({scrobblerStore.flushSuccessMessage})
              </span>
            {/if}
          </div>
          {#if scrobblerStore.lastError}
            <InlineMessage size="compact">{scrobblerStore.lastError}</InlineMessage>
          {:else}
            <p class="text-[11px] text-brand-text-secondary">
              {i18n.t("lastfm.cacheDesc")}
            </p>
          {/if}
        </div>

        <Button
          onclick={() => scrobblerStore.flushCache()}
          disabled={scrobblerStore.isFlushing || scrobblerStore.lastfmPendingCount === 0}
          variant="secondary"
          size="sm"
        >
          <RefreshCw class="w-3.5 h-3.5 {scrobblerStore.isFlushing ? 'animate-spin' : ''}" />
          {i18n.t("lastfm.syncNowBtn")}
        </Button>
      </div>

      <div class="space-y-3 pt-3 border-t border-brand-border/60">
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
          <div
            class="ms-2 ps-3 border-s-2 border-brand-accent/30 flex flex-wrap items-center justify-between gap-3 py-1"
          >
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
      </div>
    {/if}
  {/if}
</div>
