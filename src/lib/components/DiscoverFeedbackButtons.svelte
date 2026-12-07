<script lang="ts">
  import { ThumbsUpIcon as ThumbsUp, ThumbsDownIcon as ThumbsDown } from "phosphor-svelte";
  import CloseIcon from "./XIcon.svelte";
  import type { DiscoverFeedbackKind, DiscoverRecommendation } from "../types";
  import { i18n } from "../stores/i18n.svelte";

  interface Props {
    item: DiscoverRecommendation;
    onFeedback: (item: DiscoverRecommendation, kind: DiscoverFeedbackKind | null) => void;
    compact?: boolean;
    includeDismiss?: boolean;
  }

  let { item, onFeedback, compact = false, includeDismiss = true }: Props = $props();

  // 6px around a 12-14px icon keeps every button at least 24px (WCAG 2.5.8).
  const btnPad = "p-1.5";
  let iconSize = $derived(compact ? "w-3 h-3" : "w-3.5 h-3.5");

  function toggleFeedback(kind: DiscoverFeedbackKind) {
    onFeedback(item, item.feedback === kind ? null : kind);
  }
</script>

<div class="flex items-center {compact ? 'gap-0.5' : 'gap-1'} shrink-0">
  <button
    type="button"
    onclick={() => toggleFeedback("more_like_this")}
    class="{btnPad} rounded-md transition-colors {item.feedback === 'more_like_this'
      ? 'text-brand-accent bg-brand-accent/15'
      : 'text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10'}"
    title={i18n.t("discover.moreLikeThis", {}, "More like this")}
    aria-label={i18n.t("discover.moreLikeThis", {}, "More like this")}
    aria-pressed={item.feedback === "more_like_this"}
  >
    <ThumbsUp class={iconSize} />
  </button>
  <button
    type="button"
    onclick={() => toggleFeedback("less_like_this")}
    class="{btnPad} rounded-md transition-colors {item.feedback === 'less_like_this'
      ? 'text-brand-accent bg-brand-accent/15'
      : 'text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10'}"
    title={i18n.t("discover.lessLikeThis", {}, "Less like this")}
    aria-label={i18n.t("discover.lessLikeThis", {}, "Less like this")}
    aria-pressed={item.feedback === "less_like_this"}
  >
    <ThumbsDown class={iconSize} />
  </button>
  {#if includeDismiss}
    <button
      type="button"
      onclick={() => onFeedback(item, "not_interested")}
      class="{btnPad} rounded-md text-brand-text-secondary hover:text-brand-text-primary hover:bg-brand-text-primary/10 transition-colors"
      title={i18n.t("discover.notInterested", {}, "Not interested")}
      aria-label={i18n.t("discover.notInterested", {}, "Not interested")}
    >
      <CloseIcon class={iconSize} />
    </button>
  {/if}
</div>
