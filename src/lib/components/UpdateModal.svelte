<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import LinkButton from "./LinkButton.svelte";

  interface Props {
    version: string;
    bullets: string[];
    releaseUrl: string;
    onClose: () => void;
  }

  let { version, bullets, releaseUrl, onClose }: Props = $props();

  const headingId = $props.id();
</script>

<Modal {onClose} size="md" closeOnBackdropClick={true} ariaLabelledby={headingId}>
  <div class="flex flex-col items-center text-center p-8 overflow-y-auto flex-1 min-h-0">
    <img src="/app-icon.svg" alt="" class="w-14 h-14 mb-4 drop-shadow-md shrink-0" />

    <h1 id={headingId} class="text-xl font-bold text-brand-text-primary mb-1.5 text-balance">
      {i18n.t("updateModal.title", { version }, `Luminous ${version} is here`)}
    </h1>

    <p class="text-sm text-brand-text-secondary mb-5 leading-relaxed text-pretty">
      {bullets.length > 0
        ? i18n.t("updateModal.subtitle", {}, "Here's a quick look at what's new:")
        : i18n.t("updateModal.fallback", { version }, `You're all set on version ${version}.`)}
    </p>

    {#if bullets.length > 0}
      <ul
        class="w-full text-left text-sm text-brand-text-primary space-y-2 mb-6 bg-brand-main/60 border border-brand-border rounded-xl p-4"
      >
        {#each bullets as bullet (bullet)}
          <li class="flex items-start gap-2.5 leading-relaxed">
            <span class="mt-2 w-1.5 h-1.5 rounded-full bg-brand-accent shrink-0" aria-hidden="true"
            ></span>
            <span class="text-pretty">{bullet}</span>
          </li>
        {/each}
      </ul>
    {/if}

    <Button onclick={onClose} variant="primary" size="md" class="w-full">
      {i18n.t("updateModal.continue", {}, "Got it")}
    </Button>

    <div class="mt-4">
      <LinkButton tone="muted" onclick={() => openExternalUrl(releaseUrl)}>
        {i18n.t("updateModal.fullReleaseNotes", {}, "See all release notes (English only)")}
      </LinkButton>
    </div>
  </div>
</Modal>
