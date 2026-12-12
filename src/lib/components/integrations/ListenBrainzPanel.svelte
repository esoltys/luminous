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
</script>

<div class="space-y-5">
  <div class="flex justify-between items-center gap-4">
    <div class="flex items-center gap-3 min-w-0">
      <img
        src="/listenbrainz-icon.png"
        alt="ListenBrainz"
        class="w-9 h-9 shrink-0 object-contain"
      />
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">
          {i18n.t("listenbrainz.integrationTitle")}
        </h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          <LinkButton tone="accent" onclick={() => openExternalUrl("https://listenbrainz.org")}>
            ListenBrainz
          </LinkButton>
          {i18n.t("listenbrainz.integrationDesc")}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-3 shrink-0">
      {#if scrobblerStore.username}
        <span
          class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium shrink-0"
        >
          <Check class="w-3 h-3" />
          {scrobblerStore.username}
        </span>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => scrobblerStore.disconnectListenBrainz()}
          class="text-xs text-brand-text-secondary hover:text-brand-text-primary shrink-0"
        >
          {i18n.t("common.disconnect", {}, "Disconnect")}
        </Button>
      {/if}
    </div>
  </div>

  {#if !scrobblerStore.username}
    <div class="space-y-2 pt-2 border-t border-brand-border/60">
      <div class="flex items-center justify-between">
        <label for="listenbrainz-token-input" class="label-field text-brand-text-secondary">
          {i18n.t("listenbrainz.userTokenLabel")}
        </label>
        <LinkButton
          tone="accent"
          iconPosition="end"
          onclick={() => openExternalUrl("https://listenbrainz.org/profile/")}
          class="text-xs"
        >
          {#snippet icon()}
            <ArrowUpRight class="w-3 h-3" />
          {/snippet}
          {i18n.t("listenbrainz.getTokenLink")}
        </LinkButton>
      </div>

      <div class="flex items-center gap-2">
        <SecretInput
          id="listenbrainz-token-input"
          value={scrobblerStore.token}
          oninput={(e) => scrobblerStore.setToken((e.target as HTMLInputElement).value)}
          placeholder={i18n.t("listenbrainz.userTokenPlaceholder")}
          showLabel={i18n.t("settings.showToken")}
          hideLabel={i18n.t("settings.hideToken")}
        />

        <Button
          onclick={() => scrobblerStore.validateToken()}
          disabled={scrobblerStore.isValidating || !scrobblerStore.token?.trim()}
          variant="secondary"
          size="sm"
        >
          {#if scrobblerStore.isValidating}
            <LoaderCircle class="w-4 h-4 animate-spin" />
          {:else}
            <Check class="w-4 h-4" />
          {/if}
          {i18n.t("common.connect", {}, "Connect")}
        </Button>
      </div>

      {#if scrobblerStore.validationError}
        <InlineMessage class="pt-1">{scrobblerStore.validationError}</InlineMessage>
      {/if}
    </div>
  {:else}
    <div class="flex items-center justify-between gap-4 py-1 pt-2 border-t border-brand-border/60">
      <div class="flex flex-col gap-0.5 min-w-0">
        <span class="text-sm font-medium text-brand-text-primary">
          {i18n.t("listenbrainz.enableLabel")}
        </span>
        <p class="text-xs text-brand-text-secondary">{i18n.t("listenbrainz.enableHint")}</p>
      </div>
      <Toggle
        checked={scrobblerStore.enabled}
        onchange={(v) => scrobblerStore.setEnabled(v)}
        label={i18n.t("listenbrainz.enableLabel")}
      />
    </div>

    {#if scrobblerStore.enabled}
      <!-- Offline cache surface directly under Enable scrobbling -->
      <div
        class="ms-2 ps-3 border-s-2 border-brand-accent/30 flex flex-wrap items-center justify-between gap-3 py-1"
      >
        <div class="flex flex-col gap-0.5 min-w-0">
          <div class="flex items-center gap-2">
            <span class="text-xs font-semibold text-brand-text-primary">
              {scrobblerStore.pendingCount === 0
                ? i18n.t("listenbrainz.cacheEmpty")
                : i18n.plural("listenbrainz.cachePending", scrobblerStore.pendingCount)}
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
              {i18n.t("listenbrainz.cacheDesc")}
            </p>
          {/if}
        </div>

        <Button
          onclick={() => scrobblerStore.flushCache()}
          disabled={scrobblerStore.isFlushing ||
            scrobblerStore.pendingCount === 0 ||
            !scrobblerStore.token.trim()}
          variant="secondary"
          size="sm"
        >
          <RefreshCw class="w-3.5 h-3.5 {scrobblerStore.isFlushing ? 'animate-spin' : ''}" />
          {i18n.t("listenbrainz.syncNowBtn")}
        </Button>
      </div>

      <div class="space-y-3 pt-3 border-t border-brand-border/60">
        <div class="flex items-center justify-between gap-4 py-1">
          <div class="flex flex-col gap-0.5 min-w-0">
            <span class="text-sm font-medium text-brand-text-primary">
              {i18n.t("listenbrainz.ratingsLabel")}
            </span>
            <p class="text-xs text-brand-text-secondary">{i18n.t("listenbrainz.ratingsHint")}</p>
          </div>
          <Toggle
            checked={scrobblerStore.ratingsEnabled}
            onchange={(v) => scrobblerStore.setRatingsEnabled(v)}
            label={i18n.t("listenbrainz.ratingsLabel")}
          />
        </div>

        {#if scrobblerStore.ratingsEnabled}
          <div class="ms-2 ps-3 border-s-2 border-brand-accent/30 flex flex-col gap-3 py-1">
            <div class="flex flex-col gap-1">
              <label
                for="critiquebrainz-user-input"
                class="text-xs font-semibold text-brand-text-primary"
              >
                {i18n.t("listenbrainz.critiquebrainzUserLabel")}
              </label>
              <p class="text-[11px] text-brand-text-secondary">
                {i18n.t("listenbrainz.critiquebrainzUserHint")}
              </p>
              <Input
                id="critiquebrainz-user-input"
                value={scrobblerStore.critiquebrainzUserId}
                oninput={(e) =>
                  scrobblerStore.setCritiquebrainzUserId((e.target as HTMLInputElement).value)}
                placeholder={i18n.t("listenbrainz.critiquebrainzUserPlaceholder")}
                class="w-full max-w-md"
              />
            </div>
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div class="flex flex-col gap-0.5 min-w-0">
                <span class="text-xs font-semibold text-brand-text-primary">
                  {i18n.t("listenbrainz.syncRatingsLabel")}
                </span>
                <p class="text-[11px] text-brand-text-secondary">
                  {i18n.t("listenbrainz.syncRatingsHint")}
                </p>
                {#if scrobblerStore.syncRatingsResult}
                  {@const r = scrobblerStore.syncRatingsResult}
                  <p class="text-[11px] text-brand-text-primary font-medium">
                    {i18n.t("listenbrainz.syncRatingsSuccess", {
                      loved: r.pulled_loved,
                      hated: r.pulled_hated,
                      songRatings: r.pulled_song_ratings,
                      albumRatings: r.pulled_album_ratings,
                      pushed: r.pushed,
                    })}
                    {#if r.failed > 0}{i18n.t("listenbrainz.syncRatingsFailed", {
                        failed: r.failed,
                      })}{/if}
                  </p>
                  {#if !r.critiquebrainz_checked}
                    <p class="text-[11px] text-brand-text-secondary">
                      {i18n.t("listenbrainz.syncRatingsNoCritiquebrainz")}
                    </p>
                  {/if}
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
                  <span>{i18n.t("listenbrainz.syncingRatingsBtn")}</span>
                {:else}
                  <Heart weight="fill" class="w-3.5 h-3.5 text-brand-accent-text" />
                  <span>{i18n.t("listenbrainz.syncRatingsBtn")}</span>
                {/if}
              </Button>
            </div>
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>
