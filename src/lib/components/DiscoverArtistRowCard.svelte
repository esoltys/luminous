<!--
  @component
  The compact (row) form of DiscoverArtistCard, built on RowCard.
-->
<script lang="ts">
  import { ArrowSquareOutIcon as ExternalLink, CompassIcon as Compass } from "phosphor-svelte";
  import DiscoverFeedbackButtons from "./DiscoverFeedbackButtons.svelte";
  import RowCard from "./RowCard.svelte";
  import type { DiscoverFeedbackKind, DiscoverRecommendation } from "../types";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import {
    discoverArtistPrimaryTitle,
    discoverArtistPrimaryUrl,
    discoverArtistReasonText,
  } from "../utils/discoverLinks";

  interface Props {
    item: DiscoverRecommendation;
    onFeedback: (item: DiscoverRecommendation, kind: DiscoverFeedbackKind | null) => void;
  }

  let { item, onFeedback }: Props = $props();

  let reasonText = $derived(discoverArtistReasonText(item));
  let primaryUrl = $derived(discoverArtistPrimaryUrl(item));
  let primaryTitle = $derived(discoverArtistPrimaryTitle(item));
</script>

<RowCard
  label={item.artist_name}
  onclick={() => openExternalUrl(primaryUrl)}
  leadingClass="w-11 h-11 rounded-full bg-brand-accent/10 border border-brand-border/60 flex items-center justify-center text-brand-accent"
>
  {#snippet leading()}
    <Compass class="w-4 h-4" />
  {/snippet}

  <div class="flex items-center gap-1.5 min-w-0">
    <p class="truncate text-sm font-semibold text-brand-text-primary">{item.artist_name}</p>
    <button
      type="button"
      onclick={() => openExternalUrl(primaryUrl)}
      class="relative z-10 p-[5px] -m-[5px] text-brand-text-secondary hover:text-brand-accent-text transition-colors shrink-0 cursor-pointer"
      title={primaryTitle}
      aria-label={primaryTitle}
    >
      <ExternalLink class="w-3.5 h-3.5" />
    </button>
  </div>
  {#if reasonText}
    <p class="truncate text-xs text-brand-text-secondary">{reasonText}</p>
  {/if}

  {#snippet suffix()}
    <DiscoverFeedbackButtons {item} {onFeedback} />
  {/snippet}
</RowCard>
