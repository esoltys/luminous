<script lang="ts">
  import { i18n } from "../stores/i18n.svelte";
  import type { HeroImage, HighlightSection } from "../stores/updateModal.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import LinkButton from "./LinkButton.svelte";

  interface Props {
    version: string;
    hero?: HeroImage | null;
    sections: HighlightSection[];
    releaseUrl: string;
    onClose: () => void;
  }

  let { version, hero = null, sections, releaseUrl, onClose }: Props = $props();

  const headingId = $props.id();
  let failedHeroUrl = $state<string | null>(null);
  const activeHero = $derived(hero?.url && hero.url !== failedHeroUrl ? hero : null);
  const hasHighlights = $derived(sections.some((section) => section.bullets.length > 0));
  const sectionTag = $derived(sections.some((section) => section.release) ? "h3" : "h2");
</script>

<Modal {onClose} size="md" closeOnBackdropClick={true} ariaLabelledby={headingId}>
  <div
    class="flex flex-col items-center gap-5 text-center px-8 pt-8 pb-6 overflow-y-auto flex-1 min-h-0"
  >
    <div class="flex flex-col items-center gap-4 shrink-0">
      <img src="app-icon.svg" alt="" class="w-14 h-14 drop-shadow-md" />

      <h1 id={headingId} class="text-xl font-bold text-brand-text-primary text-balance">
        {i18n.t("updateModal.title", { version }, `Luminous ${version} is here`)}
      </h1>
    </div>

    {#if activeHero}
      <img
        src={activeHero.url}
        alt={activeHero.alt}
        class="w-full rounded-xl border border-brand-border object-cover shrink-0"
        onerror={() => (failedHeroUrl = activeHero.url)}
      />
    {/if}

    {#if !hasHighlights}
      <p class="text-sm text-brand-text-secondary leading-relaxed text-pretty">
        {i18n.t("updateModal.fallback", { version }, `You're all set on version ${version}.`)}
      </p>
    {/if}

    {#if hasHighlights}
      <div
        class="w-full text-left text-sm text-brand-text-primary space-y-4 bg-brand-main/60 border border-brand-border rounded-xl p-4"
      >
        {#each sections as section, idx (idx)}
          {#if section.bullets.length > 0}
            <div>
              {#if section.release}
                <h2
                  class={[
                    "text-base font-semibold text-balance mb-2",
                    idx > 0 && "border-t border-brand-border pt-4",
                  ]}
                >
                  {section.release}
                </h2>
              {/if}
              {#if section.heading}
                <svelte:element
                  this={sectionTag}
                  class="label-heading text-brand-text-secondary mb-2"
                >
                  {section.heading}
                </svelte:element>
              {/if}
              <ul class="space-y-2">
                {#each section.bullets as bullet, bulletIdx (bulletIdx)}
                  <li class="flex items-start gap-2.5 leading-relaxed">
                    <span
                      class="mt-2 w-1.5 h-1.5 rounded-full bg-brand-accent shrink-0"
                      aria-hidden="true"
                    ></span>
                    <span class="text-pretty">{bullet}</span>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
        {/each}
      </div>
    {/if}
  </div>

  <div class="flex flex-col items-center shrink-0 border-t border-brand-border px-8 py-4">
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
