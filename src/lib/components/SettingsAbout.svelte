<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { GET_HELP_URL, REPORT_BUG_URL } from "../utils/supportLinks";
  import {
    HouseIcon as Home,
    InfoIcon as Info,
    ShieldIcon as Shield,
    RedditLogoIcon as Reddit,
    BugIcon as Bug,
    HeartIcon as Heart,
  } from "phosphor-svelte";
  import LinkButton from "./LinkButton.svelte";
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

  <div
    class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 flex flex-col @3xl:flex-row items-center justify-between gap-4"
  >
    <p
      class="flex-1 min-w-0 text-xs text-brand-text-secondary leading-relaxed text-center @3xl:text-start"
    >
      {i18n.t("settings.aboutSupportText")}
    </p>
    <div class="flex flex-wrap items-center justify-center gap-2.5 shrink-0">
      <button
        onclick={() => openExternalUrl("https://ko-fi.com/K3K711LEE")}
        class="shrink-0 inline-flex items-center gap-2.5 rounded-full border border-brand-border bg-brand-main hover:border-brand-accent/60 hover:bg-brand-accent/10 px-4 py-2 text-sm font-bold text-brand-text-primary transition-all group"
      >
        <img
          src="/kofi-logo.png"
          alt=""
          class="w-5 h-5 object-contain shrink-0 drop-shadow-[0_0_1.5px_rgba(255,255,255,0.85)] group-hover:scale-105 transition-transform"
        />
        <span>{i18n.t("settings.aboutSupportButton")}</span>
      </button>
      <button
        onclick={() => openExternalUrl("https://github.com/sponsors/esoltys")}
        class="shrink-0 inline-flex items-center gap-2 rounded-full border border-brand-border bg-brand-main hover:border-brand-accent/60 hover:bg-brand-accent/10 px-4 py-2 text-sm font-bold text-brand-text-primary transition-all group"
      >
        <Heart
          class="w-4 h-4 text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
          weight="fill"
        />
        <span>{i18n.t("settings.aboutSponsorButton")}</span>
      </button>
    </div>
  </div>

  <SettingsUpdatesCard />

  <div class="grid grid-cols-1 @3xl:grid-cols-3 gap-4">
    <button
      onclick={() => openExternalUrl("https://esoltys.dev/luminous")}
      class="bg-brand-sidebar/60 border border-brand-border hover:border-brand-accent/50 rounded-xl p-4 flex items-center gap-3 text-start transition-all group"
    >
      <div
        class="w-9 h-9 rounded-lg bg-brand-main border border-brand-border flex items-center justify-center text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
      >
        <Home class="w-5 h-5" />
      </div>
      <div class="min-w-0">
        <p class="text-sm font-bold text-brand-text-primary truncate">
          {i18n.t("settings.aboutHomepage")}
        </p>
        <p class="text-xs text-brand-text-secondary truncate">esoltys.dev/luminous</p>
      </div>
    </button>

    <button
      onclick={() => openExternalUrl(GET_HELP_URL)}
      class="bg-brand-sidebar/60 border border-brand-border hover:border-brand-accent/50 rounded-xl p-4 flex items-center gap-3 text-start transition-all group"
    >
      <div
        class="w-9 h-9 rounded-lg bg-brand-main border border-brand-border flex items-center justify-center text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
      >
        <Reddit class="w-5 h-5" />
      </div>
      <div class="min-w-0">
        <p class="text-sm font-bold text-brand-text-primary truncate">
          {i18n.t("settings.aboutDiscussions")}
        </p>
        <p class="text-xs text-brand-text-secondary truncate">reddit.com/r/LuminousMusicPlayer</p>
      </div>
    </button>

    <button
      onclick={() => openExternalUrl("https://github.com/esoltys/luminous")}
      class="bg-brand-sidebar/60 border border-brand-border hover:border-brand-accent/50 rounded-xl p-4 flex items-center gap-3 text-start transition-all group"
    >
      <div
        class="w-9 h-9 rounded-lg bg-brand-main border border-brand-border flex items-center justify-center text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
      >
        <svg viewBox="0 0 24 24" fill="currentColor" class="w-5 h-5" aria-hidden="true">
          <path
            d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.238 1.838 1.238 1.07 1.833 2.809 1.304 3.495.997.108-.775.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"
          />
        </svg>
      </div>
      <div class="min-w-0">
        <p class="text-sm font-bold text-brand-text-primary truncate">
          {i18n.t("settings.aboutGitHubRepo")}
        </p>
        <p class="text-xs text-brand-text-secondary truncate">github.com/esoltys/luminous</p>
      </div>
    </button>

    <button
      onclick={() => openExternalUrl(REPORT_BUG_URL)}
      class="bg-brand-sidebar/60 border border-brand-border hover:border-brand-accent/50 rounded-xl p-4 flex items-center gap-3 text-start transition-all group"
    >
      <div
        class="w-9 h-9 rounded-lg bg-brand-main border border-brand-border flex items-center justify-center text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform"
      >
        <Bug class="w-5 h-5" />
      </div>
      <div class="min-w-0">
        <p class="text-sm font-bold text-brand-text-primary truncate">
          {i18n.t("settings.aboutIssues")}
        </p>
        <p class="text-xs text-brand-text-secondary truncate">
          github.com/esoltys/luminous/issues/new
        </p>
      </div>
    </button>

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
