<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { InfoIcon as Info, ShieldIcon as Shield } from "phosphor-svelte";
  import LinkButton from "./LinkButton.svelte";
  import SettingsSupportCard from "./SettingsSupportCard.svelte";
  import SettingsUpdatesCard from "./SettingsUpdatesCard.svelte";
</script>

<div class="space-y-6 max-w-4xl">
  <div
    class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 flex flex-col @3xl:flex-row items-center gap-6 shadow-md"
  >
    <img
      src="app-icon.svg"
      alt={i18n.t("settings.aboutLogoAlt")}
      class="w-20 h-20 shrink-0 drop-shadow-md"
    />
    <div class="space-y-2 text-center @3xl:text-start flex-1 min-w-0">
      <div class="flex flex-wrap items-center justify-center @3xl:justify-start gap-2.5">
        <h3 class="text-2xl font-bold text-brand-text-primary">
          {i18n.t("settings.aboutAppName", {}, "Luminous Music Player")}<sup
            class="text-xs font-normal text-brand-text-secondary ms-0.5"
            aria-label="trademark"
          >
            ™
          </sup>
        </h3>
      </div>
      <p class="text-sm text-brand-text-secondary">{i18n.t("settings.aboutTagline")}</p>
      <p class="text-xs text-brand-text-secondary">
        {i18n.t("settings.aboutCreatedByPrefix", {}, "Created by ")}
        <LinkButton
          tone="accent"
          onclick={() => openExternalUrl("https://esoltys.dev/")}
          class="font-bold"
          title="Eric Soltys — esoltys.dev"
        >
          Eric Soltys 🍁
        </LinkButton>
        {i18n.t("settings.aboutCreatedBySuffix", {}, " in the BC Kootenays, Canada")}
      </p>
    </div>
  </div>

  <SettingsSupportCard />

  <SettingsUpdatesCard />

  <div class="grid grid-cols-1 @3xl:grid-cols-2 gap-4">
    <div
      class="bg-brand-sidebar/60 border border-brand-border hover:border-brand-accent/50 rounded-xl p-4 flex items-center gap-3 text-start transition-all group"
    >
      <div
        class="w-9 h-9 rounded-lg bg-brand-main border border-brand-border flex items-center justify-center text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
      >
        <Info class="w-5 h-5" />
      </div>
      <div class="min-w-0">
        <LinkButton
          onclick={() =>
            openExternalUrl("https://github.com/esoltys/luminous/blob/main/CREDITS.md")}
          class="block w-full text-sm font-bold text-brand-text-primary truncate"
        >
          {i18n.t("settings.aboutViewCredits")}
        </LinkButton>
        <p class="text-xs text-brand-text-secondary truncate">
          <LinkButton
            onclick={() =>
              openExternalUrl("https://github.com/esoltys/luminous/blob/main/CREDITS.md")}
          >
            CREDITS.md
          </LinkButton>
          <span aria-hidden="true"> · </span>
          <LinkButton
            onclick={() =>
              openExternalUrl(
                "https://github.com/esoltys/luminous/blob/main/THIRD_PARTY_NOTICES.md",
              )}
          >
            THIRD_PARTY_NOTICES.md
          </LinkButton>
        </p>
      </div>
    </div>

    <div
      class="bg-brand-sidebar/60 border border-brand-border hover:border-brand-accent/50 rounded-xl p-4 flex items-center gap-3 text-start transition-all group"
    >
      <div
        class="w-9 h-9 rounded-lg bg-brand-main border border-brand-border flex items-center justify-center text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
      >
        <Shield class="w-5 h-5" />
      </div>
      <div class="min-w-0">
        <LinkButton
          onclick={() => openExternalUrl("https://github.com/esoltys/luminous/blob/main/LICENSE")}
          class="block w-full text-sm font-bold text-brand-text-primary truncate"
        >
          {i18n.t("settings.aboutViewLicense")}
        </LinkButton>
        <p class="text-xs text-brand-text-secondary truncate">
          <LinkButton
            onclick={() => openExternalUrl("https://github.com/esoltys/luminous/blob/main/LICENSE")}
          >
            {i18n.t("settings.aboutLicenseSubtitle", {}, "MIT license")}
          </LinkButton>
          <span aria-hidden="true"> · </span>
          <LinkButton
            onclick={() =>
              openExternalUrl("https://github.com/esoltys/luminous/blob/main/TRADEMARKS.md")}
          >
            {i18n.t("settings.aboutTrademarkPolicy", {}, "Trademark policy")}
          </LinkButton>
        </p>
      </div>
    </div>
  </div>

  <div class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 space-y-4">
    <h4 class="label-heading text-brand-text-secondary border-b border-brand-border pb-2">
      {i18n.t("settings.aboutInfluences")}
    </h4>

    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settings.aboutInfluencesText")}
    </p>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settings.aboutDedication")}
    </p>
  </div>
</div>
