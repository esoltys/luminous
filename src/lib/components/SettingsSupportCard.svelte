<!--
  @component
  The "support development" card on Settings → About: a heading, the pay-what-you-want pitch and
  three tip links (Ko-fi, PayPal, GitHub Sponsors). Copy matches the landing page.

  The sentence pointing at the Microsoft Store add-ons is shown in every build except the Store build
  itself, which already has the add-ons in Settings and would be describing the version the reader
  is running as another one. The card decides this itself from the detected install format, and
  waits for the backend's answer rather than guess: "unknown" is also what macOS reports.
-->
<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { updaterStore } from "../stores/updater.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { KOFI_URL, PAYPAL_URL, GITHUB_SPONSORS_URL } from "../utils/supportLinks";
  import { HeartIcon as Heart, PaypalLogoIcon as Paypal } from "phosphor-svelte";

  let showStoreNote = $derived(
    updaterStore.installFormatDetected && updaterStore.installFormat.format !== "msix",
  );

  const buttonClass =
    "shrink-0 inline-flex items-center gap-2.5 rounded-full border border-brand-border bg-brand-main hover:border-brand-accent/60 hover:bg-brand-accent/10 px-4 py-2 text-sm font-bold text-brand-text-primary transition-all group";
  const iconClass =
    "w-4 h-4 text-brand-accent-text shrink-0 group-hover:scale-105 transition-transform";
</script>

<div class="bg-brand-sidebar border border-brand-border rounded-2xl p-6 space-y-4">
  <div class="space-y-1.5">
    <h4 class="text-base font-bold text-brand-text-primary">
      {i18n.t("settings.aboutSupportTitle")}
    </h4>
    <p class="text-xs text-brand-text-secondary leading-relaxed">
      {i18n.t("settings.aboutSupportText")}
      {#if showStoreNote}
        {i18n.t("settings.aboutSupportStoreText")}
      {/if}
    </p>
  </div>
  <div class="flex flex-wrap items-center gap-2.5">
    <button onclick={() => openExternalUrl(KOFI_URL)} class={buttonClass}>
      <img
        src="/kofi-logo.png"
        alt=""
        class="w-5 h-5 object-contain shrink-0 drop-shadow-[0_0_1.5px_rgba(255,255,255,0.85)] group-hover:scale-105 transition-transform"
      />
      <span>{i18n.t("settings.aboutSupportButton")}</span>
    </button>
    <button onclick={() => openExternalUrl(PAYPAL_URL)} class={buttonClass}>
      <Paypal class={iconClass} weight="fill" />
      <span>{i18n.t("settings.aboutSupportPaypalButton")}</span>
    </button>
    <button onclick={() => openExternalUrl(GITHUB_SPONSORS_URL)} class={buttonClass}>
      <Heart class={iconClass} weight="fill" />
      <span>{i18n.t("settings.aboutSponsorButton")}</span>
    </button>
  </div>
</div>
