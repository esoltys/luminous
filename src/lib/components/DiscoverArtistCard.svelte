<script lang="ts">
  import { ArrowSquareOutIcon as ExternalLink, CompassIcon as Compass } from "phosphor-svelte";
  import CloseIcon from "./XIcon.svelte";
  import DiscoverFeedbackButtons from "./DiscoverFeedbackButtons.svelte";
  import type { DiscoverFeedbackKind, DiscoverRecommendation } from "../types";
  import type { CollectionViewMode } from "../stores/prefs.svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";
  import { musicbrainzArtistUrl, listenbrainzArtistUrl } from "../utils/discoverLinks";
  import { rowClasses, useCardAppearance } from "../utils/cardAppearance";

  interface Props {
    item: DiscoverRecommendation;
    mode?: CollectionViewMode;
    onFeedback: (item: DiscoverRecommendation, kind: DiscoverFeedbackKind | null) => void;
  }

  let { item, mode = "cards", onFeedback }: Props = $props();

  const appearance = useCardAppearance();
  const plain = appearance === "plain";

  let reasonText = $derived.by(() => {
    const names = item.reasons.map((r) => r.artist_name).filter(Boolean);
    if (names.length === 0) return "";
    if (names.length === 1) {
      return i18n.t("discover.becauseOne", { artist: names[0] }, `Because you like ${names[0]}`);
    }
    const last = names[names.length - 1];
    const rest = names.slice(0, -1).join(", ");
    return i18n.t(
      "discover.becauseMany",
      { artists: rest, last },
      `Because you like ${rest} and ${last}`,
    );
  });

  let musicbrainzUrl = $derived(musicbrainzArtistUrl(item));
  let primaryUrl = $derived(item.official_url || musicbrainzUrl);
  let primaryLabel = $derived(
    item.official_url ? i18n.t("discover.officialLink", {}, "Official") : "MusicBrainz",
  );
  let listenbrainzUrl = $derived(listenbrainzArtistUrl(item));
</script>

{#if mode === "rows"}
  <div class={rowClasses(appearance)}>
    <div
      class="w-10 h-10 rounded-full bg-brand-accent/10 border border-brand-border/60 flex items-center justify-center shrink-0 text-brand-accent"
    >
      <Compass class="w-4 h-4" />
    </div>
    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-1.5 min-w-0">
        <p class="truncate text-sm font-semibold text-brand-text-primary">{item.artist_name}</p>
        <button
          type="button"
          onclick={() => openExternalUrl(musicbrainzUrl)}
          class="text-brand-text-secondary hover:text-brand-accent transition-colors shrink-0"
          title={i18n.t("discover.openMusicBrainz", {}, "Open on MusicBrainz")}
          aria-label={i18n.t("discover.openMusicBrainz", {}, "Open on MusicBrainz")}
        >
          <ExternalLink class="w-3.5 h-3.5" />
        </button>
      </div>
      {#if reasonText}
        <p class="truncate text-xs text-brand-text-secondary">{reasonText}</p>
      {/if}
    </div>
    <DiscoverFeedbackButtons {item} {onFeedback} />
  </div>
{:else}
  <div
    class="flex flex-col justify-between gap-3 p-3.5 rounded-xl border border-brand-border/60 {plain
      ? 'bg-brand-sidebar/30 hover:bg-brand-sidebar/55'
      : 'bg-brand-sidebar/50 hover:bg-brand-sidebar/75'} transition-colors w-full h-full"
  >
    <div class="space-y-1.5 min-w-0">
      <div class="flex items-start justify-between gap-2">
        <h3 class="text-sm font-semibold text-brand-text-primary leading-snug line-clamp-2">
          {item.artist_name}
        </h3>
        <button
          type="button"
          onclick={() => onFeedback(item, "not_interested")}
          class="p-1 -mr-1 -mt-1 rounded-md text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10 transition-colors shrink-0"
          title={i18n.t("discover.notInterested", {}, "Not interested")}
          aria-label={i18n.t("discover.notInterested", {}, "Not interested")}
        >
          <CloseIcon class="w-3.5 h-3.5" />
        </button>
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

    <div class="flex flex-col gap-1.5 pt-2 border-t border-brand-border/40">
      <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[11px] min-w-0">
        <button
          type="button"
          onclick={() => openExternalUrl(primaryUrl)}
          class="inline-flex items-center gap-1 text-brand-text-secondary hover:text-brand-accent transition-colors cursor-pointer"
        >
          <span>{primaryLabel}</span>
          <ExternalLink class="w-3 h-3" />
        </button>
        {#if listenbrainzUrl}
          <button
            type="button"
            onclick={() => openExternalUrl(listenbrainzUrl!)}
            class="inline-flex items-center gap-1 text-brand-text-secondary hover:text-brand-accent transition-colors cursor-pointer"
          >
            <span>ListenBrainz</span>
            <ExternalLink class="w-3 h-3" />
          </button>
        {/if}
      </div>

      <div class="flex items-center justify-end">
        <DiscoverFeedbackButtons {item} {onFeedback} compact includeDismiss={false} />
      </div>
    </div>
  </div>
{/if}
