<!--
  @component
  Half-star rating control (`0.5`–`5.0` in `0.5` steps, or `-1` unrated) with RTL-aware
  hit regions, optional read-only display when `onRate` is omitted, and hover/focus reveal.
  The clear ("none") button stays in the DOM for accessibility but only appears on hover or
  focus-within when a rating is set (`rating > 0`).
-->
<script lang="ts">
  import { StarIcon as Star, ProhibitIcon as CircleSlash } from "phosphor-svelte";
  import { i18n } from "../stores/i18n.svelte";
  import { isElementRtl } from "../utils/rtl";

  interface Props {
    /** Current rating: -1 (unrated) or 0.5–5.0 in half-star steps. */
    rating: number;
    /** When provided, the stars are interactive; omitted = read-only display. */
    onRate?: (rating: number) => void;
    size?: "sm" | "md";
    /**
     * While unrated, keep the control's space but hide it until an ancestor with the Tailwind
     * `group` class is hovered or has focus within, or the control itself has focus. Hidden stars
     * stay in the tab order, so keyboard users reach them (focus reveals them). A rated item
     * always shows its stars.
     */
    revealOnInteract?: boolean;
  }

  let { rating, onRate, size = "sm", revealOnInteract = false }: Props = $props();

  let hoverValue = $state<number | null>(null);

  const awaitingReveal = $derived(revealOnInteract && rating <= 0 && hoverValue === null);

  const starClass = $derived(size === "md" ? "w-4 h-4" : "w-3.5 h-3.5");
  const clearClass = $derived(size === "md" ? "w-3.5 h-3.5" : "w-3 h-3");
  // Each button is a 24px box (WCAG 2.5.8) with the icon drawn at its own size in the middle.
  // No gap between them, so no two targets overlap.
  const hitClass = "flex items-center justify-center w-6 h-6";
  const shown = $derived(hoverValue ?? (rating > 0 ? rating : 0));

  // The half of a star the row reads from first (left in LTR, right in RTL) is the
  // half-star value, matching the side the partial fill is drawn on; the other half is
  // the full-star value.
  function valueAt(star: number, e: MouseEvent): number {
    const el = e.currentTarget as HTMLElement;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return star;
    const inLeftHalf = e.clientX - rect.left < rect.width / 2;
    const inStartHalf = isElementRtl(el) ? !inLeftHalf : inLeftHalf;
    return star - (inStartHalf ? 0.5 : 0);
  }

  function handleClick(star: number, e: MouseEvent) {
    e.stopPropagation();
    if (!onRate) return;
    const value = valueAt(star, e);
    // Clicking the current rating again clears it.
    onRate(value === rating ? -1 : value);
  }

  function handleClear(e: MouseEvent) {
    e.stopPropagation();
    onRate?.(-1);
  }

  function fillFraction(star: number): number {
    return Math.max(0, Math.min(1, shown - (star - 1)));
  }
  const clearButtonClass = $derived(
    rating > 0
      ? "opacity-0 pointer-events-none group-hover:opacity-100 group-hover:pointer-events-auto group-focus-within:opacity-100 group-focus-within:pointer-events-auto group-hover/rating:opacity-100 group-hover/rating:pointer-events-auto group-focus-within/rating:opacity-100 group-focus-within/rating:pointer-events-auto"
      : "opacity-0 pointer-events-none",
  );
</script>

<div
  class="group/rating flex items-center transition-opacity {awaitingReveal
    ? 'opacity-0 pointer-events-none group-hover:opacity-40 group-hover:pointer-events-auto group-focus-within:opacity-40 group-focus-within:pointer-events-auto focus-within:opacity-40 focus-within:pointer-events-auto'
    : rating <= 0 && !hoverValue
      ? 'opacity-40'
      : ''}"
  role="group"
  aria-label={i18n.t("rating.label")}
  onmouseleave={() => (hoverValue = null)}
>
  {#if onRate}
    <button
      type="button"
      disabled={rating <= 0}
      onclick={handleClear}
      class="{hitClass} text-brand-text-primary hover:text-brand-text-primary transition-opacity disabled:cursor-default disabled:pointer-events-none {clearButtonClass}"
      title={i18n.t("rating.clearTooltip")}
      aria-label={i18n.t("rating.clearTooltip")}
    >
      <CircleSlash class={clearClass} />
    </button>
  {/if}
  {#each [1, 2, 3, 4, 5] as star}
    <button
      type="button"
      disabled={!onRate}
      onclick={(e) => handleClick(star, e)}
      onmousemove={(e) => {
        if (onRate) hoverValue = valueAt(star, e);
      }}
      class="{hitClass} {onRate ? '' : 'cursor-default'} disabled:pointer-events-none"
      title={onRate ? i18n.t("rating.setTooltip", { value: hoverValue ?? star }) : undefined}
      aria-label={i18n.t("rating.setTooltip", { value: star })}
    >
      <!-- The star is drawn at its own size inside the 24px button; the partial fill is
           clipped to the star, not to the button. -->
      <span class="relative block">
        <Star class="{starClass} text-brand-text-primary" />
        {#if fillFraction(star) > 0}
          <span
            class="absolute inset-0 overflow-hidden pointer-events-none"
            style="width: {fillFraction(star) * 100}%"
          >
            <Star weight="fill" class="{starClass} text-brand-accent-text" />
          </span>
        {/if}
      </span>
    </button>
  {/each}
</div>
