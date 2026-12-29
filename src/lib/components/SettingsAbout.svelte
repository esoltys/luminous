<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { InfoIcon as Info, ShieldIcon as Shield } from "phosphor-svelte";
  import LinkButton from "./LinkButton.svelte";
  import SettingsUpdatesCard from "./SettingsUpdatesCard.svelte";
</script>

<div class="space-y-6 max-w-4xl">
  <SettingsUpdatesCard />

  <div class="grid grid-cols-1 @xl:grid-cols-2 gap-4">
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
</div>
