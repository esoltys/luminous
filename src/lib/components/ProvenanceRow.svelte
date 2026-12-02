<script lang="ts">
  import {
    ShieldCheckIcon as ShieldCheck,
    ShieldWarningIcon as ShieldWarning,
  } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { provenanceStore } from "../stores/provenance.svelte";
  import { describeProvenance } from "../utils/provenanceCopy";
  import { isLocalLosslessSong, type Song } from "../types";

  /**
   * The info sidebar's Format row (#2535): for a local lossless file, its type
   * and lossless provenance verdict with a plain-language explanation, or a
   * Verify button when it has not been analyzed. Renders nothing for any other
   * song, since only local lossless files can be verified.
   */
  interface Props {
    song: Song;
  }

  let { song }: Props = $props();

  let eligible = $derived(isLocalLosslessSong(song));
  let provenance = $derived(provenanceStore.getDetails(song.id));
  let copy = $derived(provenance ? describeProvenance(provenance) : null);
  let verifyingId = $state<number | null>(null);

  $effect(() => {
    if (eligible) void provenanceStore.load(song.id);
  });

  async function verify() {
    const id = song.id;
    verifyingId = id;
    try {
      await provenanceStore.verifySongs([id], song.title);
    } catch {
      // The task toast reports the failure.
    } finally {
      if (verifyingId === id) verifyingId = null;
    }
  }
</script>

{#if eligible}
  <div class="space-y-1 text-xs" data-testid="provenance-row">
    <div class="flex items-start justify-between gap-3">
      <span class="text-brand-text-secondary shrink-0">
        {i18n.t("playerBar.formatLabel", {}, "Format")}
      </span>
      <div class="flex items-center gap-1.5 flex-wrap justify-end min-w-0 text-right">
        <span class="font-semibold code-caps text-brand-text-primary">{song.filetype}</span>
        {#if copy}
          <span
            class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[11px] font-medium {copy.suspect
              ? 'chip-neutral'
              : 'bg-brand-accent/15 text-brand-accent-text border border-brand-accent/30'}"
            data-testid="provenance-verdict"
          >
            {#if copy.suspect}
              <ShieldWarning class="w-3 h-3 shrink-0" aria-hidden="true" />
            {:else}
              <ShieldCheck class="w-3 h-3 shrink-0" aria-hidden="true" />
            {/if}
            {copy.label}
          </span>
          {#if provenance?.is_stale}
            <span class="text-brand-text-secondary">
              ({i18n.t("playerBar.provenanceStale", {}, "stale")})
            </span>
          {/if}
        {:else if verifyingId === song.id}
          <span class="text-brand-text-secondary">
            {i18n.t("playerBar.provenanceVerifying", {}, "Analyzing...")}
          </span>
        {:else}
          <span class="text-brand-text-secondary">
            {i18n.t("playerBar.provenanceUnverified", {}, "Unverified")}
          </span>
          <button
            type="button"
            onclick={verify}
            class="px-1.5 py-0.5 rounded border border-brand-border text-[11px] font-medium text-brand-text-secondary hover:text-brand-text-primary hover:border-brand-accent/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand-accent/50 transition-colors cursor-pointer"
          >
            {i18n.t("playerBar.provenanceVerify", {}, "Verify")}
          </button>
        {/if}
      </div>
    </div>
    {#if copy?.detail}
      <p class="text-brand-text-secondary text-right" data-testid="provenance-detail">
        {copy.detail}
      </p>
    {/if}
  </div>
{/if}
