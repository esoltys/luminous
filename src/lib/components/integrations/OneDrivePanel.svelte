<script lang="ts">
  import { CheckIcon as Check, WarningCircleIcon as WarningCircle } from "phosphor-svelte";
  import { i18n } from "../../stores/i18n.svelte";
  import { onedriveStore } from "../../stores/onedrive.svelte";
  import Button from "../Button.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";

  const accountLabel = $derived(
    onedriveStore.displayName &&
      onedriveStore.email &&
      onedriveStore.displayName !== onedriveStore.email
      ? `${onedriveStore.displayName} (${onedriveStore.email})`
      : (onedriveStore.displayName ?? onedriveStore.email ?? "Microsoft"),
  );
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    {i18n.t("onedrive.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionAccount")}>
    <div class="flex flex-col gap-3">
      <div class="flex items-center justify-between gap-4">
        {#if onedriveStore.signedIn}
          <span
            class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium min-w-0"
          >
            <Check class="w-3 h-3 shrink-0" />
            <span class="truncate">{accountLabel}</span>
          </span>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => onedriveStore.signOut()}
            class="text-xs text-brand-text-secondary hover:text-brand-text-primary shrink-0"
          >
            {i18n.t("onedrive.signOut")}
          </Button>
        {:else}
          <span class="text-xs text-brand-text-secondary">
            {onedriveStore.busy ? i18n.t("onedrive.signingIn") : i18n.t("onedrive.notSignedIn")}
          </span>
          <Button
            variant="secondary"
            size="sm"
            disabled={onedriveStore.busy || !onedriveStore.clientConfigured}
            onclick={() => onedriveStore.signIn()}
            class="shrink-0"
          >
            {onedriveStore.busy ? i18n.t("onedrive.signingIn") : i18n.t("onedrive.signIn")}
          </Button>
        {/if}
      </div>

      {#if !onedriveStore.signedIn && !onedriveStore.clientConfigured}
        <p class="text-[11px] text-brand-text-secondary">
          {i18n.t("onedrive.notConfiguredHint")}
        </p>
      {/if}

      {#if onedriveStore.error}
        <p
          class="flex items-start gap-1.5 text-xs text-brand-text-primary leading-relaxed"
          role="alert"
        >
          <WarningCircle
            class="w-4 h-4 shrink-0 mt-0.5 text-brand-accent-text"
            aria-hidden="true"
          />
          <span>{onedriveStore.error}</span>
        </p>
      {/if}
    </div>
  </SettingsDetailSection>

  <SettingsDetailSection title={i18n.t("onedrive.sectionFeatures")}>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("onedrive.featuresHint")}
    </p>
  </SettingsDetailSection>
</div>
