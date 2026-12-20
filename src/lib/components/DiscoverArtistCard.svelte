<!--
  @component
  Artist recommendation card for the Discover view, showing the artist name, recommendation
  reason, external ListenBrainz/MusicBrainz links, and feedback actions.
-->
<script lang="ts">
  import CardShell from "./CardShell.svelte";
  import DiscoverArtistRowCard from "./DiscoverArtistRowCard.svelte";
  import IconActionButton from "./IconActionButton.svelte";
  import { ArrowSquareOutIcon as ExternalLink } from "phosphor-svelte";
  import CloseIcon from "./XIcon.svelte";
  import DiscoverFeedbackButtons from "./DiscoverFeedbackButtons.svelte";
  import type { DiscoverFeedbackKind, DiscoverRecommendation } from "../types";
  import type { CollectionViewMode } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import {
    discoverArtistPrimaryTitle,
    discoverArtistPrimaryUrl,
    discoverArtistReasonText,
    discoverArtistSeedNames,
    listenbrainzArtistUrl,
  } from "../utils/discoverLinks";
  import { useCardAppearance } from "../utils/cardAppearance";

  interface Props {
    item: DiscoverRecommendation;
    /** `"rows"` renders the compact row variant instead of a grid card. */
    mode?: CollectionViewMode;
    onFeedback: (item: DiscoverRecommendation, kind: DiscoverFeedbackKind | null) => void;
  }

  let { item, mode = "cards", onFeedback }: Props = $props();

  const plain = useCardAppearance() === "plain";

  let reasonText = $derived(discoverArtistReasonText(item));
  let seedNames = $derived(discoverArtistSeedNames(item));
  let listenbrainzUrl = $derived(listenbrainzArtistUrl(item));
  let primaryUrl = $derived(discoverArtistPrimaryUrl(item));
  let primaryTitle = $derived(discoverArtistPrimaryTitle(item));
</script>

{#if mode === "rows"}
  <DiscoverArtistRowCard {item} {onFeedback} />
{:else if mode === "compact"}
  <CardShell
    label={item.artist_name}
    onclick={() => openExternalUrl(primaryUrl)}
    class="flex flex-col justify-center gap-0.5 p-2.5 rounded-xl border border-brand-border/60 {plain
      ? 'bg-brand-sidebar/30 hover:bg-brand-sidebar/55'
      : 'bg-brand-sidebar/50 hover:bg-brand-sidebar/75'} transition-colors w-full h-full"
  >
    <div class="flex items-center gap-1.5 min-w-0">
      <h3
        dir="auto"
        class="text-xs font-semibold text-brand-text-primary leading-snug truncate min-w-0"
      >
        {item.artist_name}
      </h3>
      <button
        type="button"
        onclick={() => openExternalUrl(primaryUrl)}
        class="relative z-10 p-[5px] -m-[5px] text-brand-text-secondary hover:text-brand-accent-text transition-colors shrink-0 cursor-pointer"
        title={primaryTitle}
        aria-label={primaryTitle}
      >
        <ExternalLink class="w-3 h-3" />
      </button>
    </div>
    {#if seedNames}
      <p
        dir="auto"
        class="text-xs text-brand-text-secondary truncate w-full"
        title={reasonText || seedNames}
      >
        {seedNames}
      </p>
    {/if}
  </CardShell>
{:else}
  <CardShell
    label={item.artist_name}
    onclick={() => openExternalUrl(primaryUrl)}
    class="flex flex-col justify-between gap-3 p-3.5 rounded-xl border border-brand-border/60 {plain
      ? 'bg-brand-sidebar/30 hover:bg-brand-sidebar/55'
      : 'bg-brand-sidebar/50 hover:bg-brand-sidebar/75'} transition-colors w-full h-full"
  >
    <div class="relative z-[1] space-y-1.5 min-w-0">
      <div class="flex items-start justify-between gap-2">
        <h3 class="text-sm font-semibold text-brand-text-primary leading-snug line-clamp-2">
          {item.artist_name}
        </h3>
        <div class="relative z-10 -me-1 -mt-1 shrink-0">
          <IconActionButton
            variant="ghost"
            size="sm"
            onclick={() => onFeedback(item, "not_interested")}
            title={i18n.t("discover.notInterested", {}, "Not interested")}
          >
            {#snippet icon()}<CloseIcon class="w-3.5 h-3.5" />{/snippet}
          </IconActionButton>
        </div>
      </div>
      {#if reasonText}
        <p
          class="text-xs text-brand-text-secondary leading-relaxed line-clamp-2"
          title={reasonText}
        >
          {reasonText}
        </p>
      {/if}
    </div>

    <div class="relative z-10 flex flex-col gap-1.5 pt-2 border-t border-brand-border/40">
      <div class="flex flex-wrap items-center gap-x-2.5 text-[11px] min-w-0">
        {#if item.official_url}
          <button
            type="button"
            onclick={() => openExternalUrl(item.official_url!)}
            class="inline-flex items-center gap-1 py-1 -my-1 text-brand-text-secondary hover:text-brand-accent-text transition-colors cursor-pointer"
          >
            <span>{i18n.t("discover.officialLink", {}, "Official")}</span>
            <ExternalLink class="w-3 h-3" />
          </button>
        {/if}
        <button
          type="button"
          onclick={() => openExternalUrl(listenbrainzUrl)}
          class="inline-flex items-center gap-1 py-1 -my-1 text-brand-text-secondary hover:text-brand-accent-text transition-colors cursor-pointer"
        >
          <span>ListenBrainz</span>
          <ExternalLink class="w-3 h-3" />
        </button>
      </div>

      <div class="flex items-center justify-end">
        <DiscoverFeedbackButtons {item} {onFeedback} compact includeDismiss={false} />
      </div>
    </div>
  </CardShell>
{/if}
