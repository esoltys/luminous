<script lang="ts">
  import { i18n } from "../../stores/i18n.svelte";
  import { musicbrainzStore } from "../../stores/musicbrainz.svelte";
  import MusicBrainzLoginModal from "../MusicBrainzLoginModal.svelte";
  import { openExternalUrl } from "../../utils/openExternalUrl";
  import Button from "../Button.svelte";
  import LinkButton from "../LinkButton.svelte";
  import { CheckIcon as Check } from "phosphor-svelte";

  let showMusicBrainzLoginModal = $state(false);
</script>

<div class="space-y-4">
  <div class="flex justify-between items-center gap-4">
    <div class="flex items-center gap-3 min-w-0">
      <div
        class="w-9 h-9 rounded-lg bg-[#ba478f]/15 border border-[#ba478f]/25 shrink-0 flex items-center justify-center"
      >
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 25 28" class="w-5 h-5">
          <polygon fill="#ba478f" points="12 0 0 7 0 21 12 28 12 0" />
          <polygon fill="#eb743b" points="13 0 25 7 25 21 13 28 13 0" />
        </svg>
      </div>
      <div class="space-y-1 min-w-0">
        <h3 class="font-bold text-sm text-brand-text-primary">MusicBrainz</h3>
        <p class="text-xs text-brand-text-secondary leading-relaxed">
          <LinkButton tone="accent" onclick={() => openExternalUrl("https://musicbrainz.org")}>
            MusicBrainz
          </LinkButton>
          {i18n.t("musicbrainz.integrationDesc")}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-3 shrink-0">
      {#if musicbrainzStore.isLoggedIn && musicbrainzStore.username}
        <span
          class="inline-flex items-center gap-1 text-[11px] px-2 py-0.5 rounded-full bg-brand-accent/15 text-brand-text-primary border border-brand-accent/25 font-medium shrink-0"
        >
          <Check class="w-3 h-3" />
          {musicbrainzStore.username}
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
  </div>
</div>
{#if showMusicBrainzLoginModal}
  <MusicBrainzLoginModal onClose={() => (showMusicBrainzLoginModal = false)} />
{/if}
