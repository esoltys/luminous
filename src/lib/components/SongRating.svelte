<!--
  @component
  Adaptive rating control that renders `StarRating`, `HeartToggle`, or both according to
  `prefs.ratingStyle` (or always stars when `isAlbum` is `true`, since albums have no love flag).
-->
<script lang="ts">
  import { prefs } from "../stores/prefs.svelte";
  import HeartToggle from "./HeartToggle.svelte";
  import StarRating from "./StarRating.svelte";

  interface Props {
    /** Current rating: -1 (unrated) or 0.5–5.0 in half-star steps. */
    rating: number;
    onRate?: (rating: number) => void;
    /** Current loved state for tracks: 1 (loved), 0 (neutral), -1 (hated). */
    loved?: number;
    onSetLoved?: (loved: number) => void;
    size?: "sm" | "md";
    /** If true, strictly render stars (albums don't have a love flag). */
    isAlbum?: boolean;
    /** Hide the stars while unrated until the surrounding `group` is hovered or focused (see StarRating). */
    revealOnInteract?: boolean;
    /** Suppress star ratings (e.g. in narrow layouts) while keeping the heart toggle when active. */
    hideStars?: boolean;
    /**
     * For a row that shares this line with a name: below 16rem the stars give way so the name stays
     * readable, leaving a heart for a five-star album. The row must mark that line `@container`.
     */
    heartWhenNarrow?: boolean;
  }

  let {
    rating,
    onRate = () => {},
    loved,
    onSetLoved,
    size = "sm",
    isAlbum = false,
    revealOnInteract = false,
    hideStars = false,
    heartWhenNarrow = false,
  }: Props = $props();

  let showStars = $derived(
    !hideStars && (isAlbum || prefs.ratingStyle === "stars" || prefs.ratingStyle === "both"),
  );
  let showHeart = $derived(
    !isAlbum && (prefs.ratingStyle === "heart" || prefs.ratingStyle === "both"),
  );

  function handleHeartToggle() {
    if (onSetLoved) {
      const current = loved ?? (rating === 5 ? 1 : 0);
      onSetLoved(current === 1 ? 0 : 1);
    } else {
      onRate(rating === 5 ? -1 : 5);
    }
  }

  function handleHeartSetLoved(nextLoved: number) {
    if (onSetLoved) {
      onSetLoved(nextLoved);
    } else {
      onRate(nextLoved === 1 ? 5 : -1);
    }
  }
</script>

{#snippet heart()}
  <HeartToggle
    {loved}
    favorite={loved === 1 || (loved === undefined && rating === 5)}
    onToggle={handleHeartToggle}
    onSetLoved={handleHeartSetLoved}
    sizeClass={size === "md" ? "w-5 h-5" : "w-4 h-4"}
  />
{/snippet}

{#if showHeart && showStars}
  <div class="inline-flex items-center align-top gap-1.5 shrink-0">
    {@render heart()}
    <StarRating {rating} {onRate} {size} {revealOnInteract} />
  </div>
{:else if showHeart}
  {@render heart()}
{:else if showStars && heartWhenNarrow}
  <div class="hidden @min-[16rem]:block">
    <StarRating {rating} {onRate} {size} {revealOnInteract} />
  </div>
  {#if rating === 5}
    <span class="flex @min-[16rem]:hidden">{@render heart()}</span>
  {/if}
{:else if showStars}
  <StarRating {rating} {onRate} {size} {revealOnInteract} />
{/if}
