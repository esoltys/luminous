<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import {
    CompassIcon as Compass,
    CaretLeftIcon as CaretLeft,
    CaretRightIcon as CaretRight,
    ThumbsUpIcon as ThumbsUp,
    ThumbsDownIcon as ThumbsDown,
    ArrowSquareOutIcon as ExternalLink,
  } from "phosphor-svelte";
  import CloseIcon from "./XIcon.svelte";
  import type { DiscoverFeedbackKind, DiscoverRecommendation, DiscoverResponse } from "../types";
  import { i18n } from "../stores/i18n.svelte";
  import { openExternalUrl } from "../utils/openExternalUrl";

  interface Props {
    artistName: string;
    class?: string;
  }

  let { artistName, class: className = "" }: Props = $props();

  let items = $state<DiscoverRecommendation[]>([]);
  let loading = $state(false);
  let page = $state(0);
  const pageSize = 5;

  let totalPages = $derived(Math.max(1, Math.ceil(items.length / pageSize)));
  let visibleItems = $derived(items.slice(page * pageSize, (page + 1) * pageSize));

  $effect(() => {
    const name = artistName?.trim();
    page = 0;
    if (!name) {
      items = [];
      return;
    }
    let cancelled = false;
    loading = true;
    invoke<DiscoverResponse>("get_artist_discover_recommendations", { artistName: name })
      .then((res) => {
        if (!cancelled) {
          items = res?.items ?? [];
        }
      })
      .catch(() => {
        if (!cancelled) items = [];
      })
      .finally(() => {
        if (!cancelled) loading = false;
      });
    return () => {
      cancelled = true;
    };
  });

  async function handleFeedback(item: DiscoverRecommendation, kind: DiscoverFeedbackKind | null) {
    try {
      await invoke<DiscoverResponse>("set_discover_feedback", {
        feedback: {
          artist_key: item.artist_key,
          artist_name: item.artist_name,
          musicbrainz_artist_id: item.musicbrainz_artist_id,
          kind,
        },
      });
      if (kind === "not_interested") {
        items = items.filter((i) => i.artist_key !== item.artist_key);
        if (page > 0 && page >= Math.ceil(items.length / pageSize)) {
          page = Math.max(0, Math.ceil(items.length / pageSize) - 1);
        }
      } else {
        items = items.map((i) => (i.artist_key === item.artist_key ? { ...i, feedback: kind } : i));
      }
    } catch {
      // Ignore transient persistence failures in sidebar
    }
  }

  function mbUrl(item: DiscoverRecommendation): string {
    return item.musicbrainz_artist_id
      ? `https://musicbrainz.org/artist/${item.musicbrainz_artist_id}`
      : `https://musicbrainz.org/search?query=${encodeURIComponent(item.artist_name)}&type=artist`;
  }
</script>

{#if !loading && items.length > 0}
  <section
    class="border border-brand-border/60 rounded-lg bg-brand-sidebar/40 overflow-hidden {className}"
  >
    <div class="flex items-center justify-between px-3 py-2">
      <div class="flex items-center gap-1.5 text-xs font-semibold text-brand-text-secondary">
        <Compass class="w-3.5 h-3.5 shrink-0" />
        <h3>{i18n.t("discover.similarTitle", {}, "Similar Outside Library")}</h3>
      </div>
      {#if totalPages > 1}
        <div class="flex items-center gap-1 text-[11px] text-brand-text-secondary">
          <button
            type="button"
            onclick={() => (page = Math.max(0, page - 1))}
            disabled={page === 0}
            class="p-0.5 rounded hover:text-brand-text-primary disabled:opacity-30"
            aria-label={i18n.t("artistEvents.previousPage", {}, "Previous page")}
          >
            <CaretLeft class="w-3.5 h-3.5" />
          </button>
          <span class="tabular-nums">{page + 1}/{totalPages}</span>
          <button
            type="button"
            onclick={() => (page = Math.min(totalPages - 1, page + 1))}
            disabled={page >= totalPages - 1}
            class="p-0.5 rounded hover:text-brand-text-primary disabled:opacity-30"
            aria-label={i18n.t("artistEvents.nextPage", {}, "Next page")}
          >
            <CaretRight class="w-3.5 h-3.5" />
          </button>
        </div>
      {/if}
    </div>

    <div class="px-3 pb-2.5 pt-2 border-t border-brand-border/40 divide-y divide-brand-border/30">
      {#each visibleItems as item (item.artist_key)}
        <div class="py-1.5 first:pt-0 last:pb-0 flex items-center justify-between gap-2">
          <div class="min-w-0 flex-1">
            <button
              type="button"
              onclick={() => openExternalUrl(mbUrl(item))}
              class="group inline-flex items-center gap-1 text-xs font-medium text-brand-text-primary hover:text-brand-accent transition-colors max-w-full cursor-pointer"
              title={i18n.t("discover.openMusicBrainz", {}, "Open on MusicBrainz")}
            >
              <span class="truncate">{item.artist_name}</span>
              <ExternalLink
                class="w-3 h-3 text-brand-text-secondary opacity-0 group-hover:opacity-100 transition-opacity shrink-0"
              />
            </button>
            {#if item.matched_tags.length > 0}
              <p class="text-[11px] text-brand-text-secondary truncate">
                {item.matched_tags.slice(0, 3).join(" · ")}
              </p>
            {/if}
          </div>

          <div class="flex items-center gap-0.5 shrink-0">
            <button
              type="button"
              onclick={() =>
                handleFeedback(item, item.feedback === "more_like_this" ? null : "more_like_this")}
              class="p-1 rounded transition-colors {item.feedback === 'more_like_this'
                ? 'text-brand-accent bg-brand-accent/15'
                : 'text-brand-text-secondary hover:text-brand-text-primary'}"
              title={i18n.t("discover.moreLikeThis", {}, "More like this")}
              aria-label={i18n.t("discover.moreLikeThis", {}, "More like this")}
            >
              <ThumbsUp class="w-3 h-3" />
            </button>
            <button
              type="button"
              onclick={() =>
                handleFeedback(item, item.feedback === "less_like_this" ? null : "less_like_this")}
              class="p-1 rounded transition-colors {item.feedback === 'less_like_this'
                ? 'text-brand-accent bg-brand-accent/15'
                : 'text-brand-text-secondary hover:text-brand-text-primary'}"
              title={i18n.t("discover.lessLikeThis", {}, "Less like this")}
              aria-label={i18n.t("discover.lessLikeThis", {}, "Less like this")}
            >
              <ThumbsDown class="w-3 h-3" />
            </button>
            <button
              type="button"
              onclick={() => handleFeedback(item, "not_interested")}
              class="p-1 rounded text-brand-text-secondary hover:text-brand-text-primary transition-colors"
              title={i18n.t("discover.notInterested", {}, "Not interested")}
              aria-label={i18n.t("discover.notInterested", {}, "Not interested")}
            >
              <CloseIcon class="w-3 h-3" />
            </button>
          </div>
        </div>
      {/each}
    </div>
  </section>
{/if}
