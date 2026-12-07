<script lang="ts">
  import { ArrowSquareOutIcon as ExternalLink, SparkleIcon as Sparkle } from "phosphor-svelte";
  import CloseIcon from "./XIcon.svelte";
  import type { FreshReleaseItem } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { formatArtistDate } from "../utils/artistInfo";
  import { openExternalUrl } from "../utils/openExternalUrl";

  interface Props {
    releases: FreshReleaseItem[];
    onDismiss: (releaseGroupMbid: string) => void;
  }

  let { releases, onDismiss }: Props = $props();

  function releaseGroupUrl(mbid: string): string {
    return `https://musicbrainz.org/release-group/${mbid}`;
  }
</script>

{#if releases.length > 0}
  <div class="flex flex-wrap items-center gap-2">
    {#each releases.slice(0, 3) as release (release.release_group_mbid)}
      <div
        class="inline-flex items-center gap-1.5 ps-2.5 pe-1.5 py-1 rounded-full border border-brand-accent/35 bg-brand-accent/10 text-xs text-brand-text-primary max-w-full"
      >
        <Sparkle class="w-3.5 h-3.5 text-brand-accent shrink-0" weight="fill" />
        <span class="font-medium text-brand-accent-text shrink-0">
          {i18n.t("artistDetail.newReleaseBadge", {}, "New Release")}
        </span>
        <button
          type="button"
          onclick={() => openExternalUrl(releaseGroupUrl(release.release_group_mbid))}
          class="inline-flex items-center gap-1 min-w-0 font-semibold text-brand-text-primary hover:text-brand-accent-text transition-colors cursor-pointer"
          title={i18n.t("artistDetail.openReleaseMusicBrainz", {}, "Open release on MusicBrainz")}
        >
          <span class="truncate max-w-52">{release.release_name}</span>
          {#if release.release_date}
            <span class="text-brand-text-primary font-normal shrink-0">
              · {formatArtistDate(release.release_date, i18n.currentLocale, "short")}
            </span>
          {/if}
          <ExternalLink class="w-3 h-3 text-brand-text-secondary shrink-0" />
        </button>
        <button
          type="button"
          onclick={() => onDismiss(release.release_group_mbid)}
          class="p-0.5 rounded-full text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10 transition-colors shrink-0 cursor-pointer"
          title={i18n.t("artistDetail.dismissNewRelease", {}, "Dismiss")}
          aria-label={i18n.t("artistDetail.dismissNewRelease", {}, "Dismiss")}
        >
          <CloseIcon class="w-3 h-3" />
        </button>
      </div>
    {/each}
  </div>
{/if}
