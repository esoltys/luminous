<!--
  @component
  Supporting Luminous, opened from the app icon: the About header card (logo, tagline, creator,
  and dedication), the pay-what-you-want card, then the Microsoft Store add-ons, which show
  nothing in builds that can't sell them.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { navigationStore } from "../stores/navigation.svelte";
  import { supporterContentStore } from "../stores/supporterContent.svelte";
  import { retireAddonsMovedNotice } from "../utils/addonsMovedNotice";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import AddonThemesSection from "./AddonThemesSection.svelte";
  import LinkButton from "./LinkButton.svelte";
  import SupportCard from "./SupportCard.svelte";

  let addons = $state<HTMLElement>();

  onMount(() => {
    retireAddonsMovedNotice();
    void supporterContentStore.load();
  });

  // Whatever arrives while the view is open has been seen too.
  $effect(() => supporterContentStore.markSeen());

  $effect(() => {
    if (addons && navigationStore.consumeSupportTarget("addons")) {
      addons.scrollIntoView({ block: "start" });
    }
  });
</script>

<div class="@container h-full overflow-y-auto bg-brand-main">
  <div class="mx-auto max-w-3xl space-y-6 p-4 pb-dock @md:p-8 @md:pb-dock">
    <h1 class="text-2xl font-bold text-brand-text-primary">{i18n.t("support.title")}</h1>
    <div
      class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 flex flex-col @md:flex-row items-center gap-6 shadow-md"
    >
      <img
        src="app-icon.svg"
        alt={i18n.t("settings.aboutLogoAlt")}
        class="w-20 h-20 shrink-0 drop-shadow-md"
      />
      <div class="space-y-2 text-center @md:text-start flex-1 min-w-0">
        <div class="flex flex-wrap items-center justify-center @md:justify-start gap-2.5">
          <h2 class="text-2xl font-bold text-brand-text-primary">
            {i18n.t("settings.aboutAppName", {}, "Luminous Music Player")}<sup
              class="text-xs font-normal text-brand-text-secondary ms-0.5"
              aria-label="trademark"
            >
              ™
            </sup>
          </h2>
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
            Eric Soltys
          </LinkButton>
          {i18n.t("settings.aboutCreatedBySuffix", {}, " in the BC Kootenays, Canada")}
        </p>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          {i18n.t("settings.aboutDedication")}
        </p>
      </div>
      <img
        src="eric-soltys.jpg"
        alt="Eric Soltys"
        class="w-20 h-20 shrink-0 rounded-full object-cover border border-brand-border shadow-md"
      />
    </div>
    <SupportCard />
    <div bind:this={addons}>
      <AddonThemesSection />
    </div>
  </div>
</div>
