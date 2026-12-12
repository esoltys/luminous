<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { musicbrainzStore } from "../../stores/musicbrainz.svelte";
  import MusicBrainzLoginModal from "../MusicBrainzLoginModal.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import Button from "../Button.svelte";
  import LinkButton from "../LinkButton.svelte";
  import SettingsDetailSection from "../SettingsDetailSection.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";

  // Owned here, not by the page: the login dialog opens on top of the detail modal, so Modal's
  // stack sends Escape to it alone and focus returns to "Connect…".
  let showMusicBrainzLoginModal = $state(false);
</script>

<div class="flex flex-col gap-5">
  <p class="text-xs text-brand-text-secondary leading-relaxed">
    <LinkButton tone="accent" inline onclick={() => openExternalUrl("https://musicbrainz.org")}>
      MusicBrainz
    </LinkButton>
    {i18n.t("musicbrainz.integrationDesc")}
  </p>

  <SettingsDetailSection title={i18n.t("settingsCards.sectionAccount")}>
    <div class="flex items-center justify-between gap-4">
      {#if musicbrainzStore.isLoggedIn && musicbrainzStore.username}
        <span
          class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium min-w-0"
        >
          <Check class="w-3 h-3 shrink-0" />
          <span class="truncate">{musicbrainzStore.username}</span>
        </span>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => musicbrainzStore.logout()}
          class="text-xs text-brand-text-secondary hover:text-brand-text-primary shrink-0"
          aria-label="Disconnect MusicBrainz"
        >
          {i18n.t("common.disconnect", {}, "Disconnect")}
        </Button>
      {:else}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (showMusicBrainzLoginModal = true)}
          class="shrink-0"
          aria-label={i18n.t("auth.loginWithMb", {}, "Log in with MusicBrainz")}
        >
          {i18n.t("common.connectModal", {}, "Connect…")}
        </Button>
      {/if}
    </div>
  </SettingsDetailSection>
</div>
{#if showMusicBrainzLoginModal}
  <MusicBrainzLoginModal onClose={() => (showMusicBrainzLoginModal = false)} />
{/if}
