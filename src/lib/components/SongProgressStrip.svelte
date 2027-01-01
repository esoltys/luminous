<script lang="ts">
  import { isLiveSong, type Song } from "../types";

  /**
   * A thin, display-only song progress strip along the bottom edge of its parent (#3222, #3226).
   * The parent is positioned, clips the strip if it has a border to respect, and is a size
   * container (`@container`), because the thickness follows the parent's width:
   * - `cover` (the mini-player's cover art): about 2.2% of the width, 4px to 8px.
   * - `stage` (a full window, the immersive views): about 0.35% of the width, 4px to 10px.
   *   `AppShell` stands add-on figures on this line and repeats the `stage` thickness.
   * It fills from the inline start, so right-to-left locales fill from the right.
   *
   * It draws nothing unless there is an honest fraction: live radio and streams, and songs
   * with no length, have none. It has no transition: it tracks a continuously updating
   * position, which the motion budget animates not at all, so reduced motion needs no special
   * case. It is decorative; the times are available as text elsewhere in each view.
   */
  let {
    song,
    positionNanosec,
    variant = "cover",
  }: {
    song: Song | null | undefined;
    positionNanosec: number;
    variant?: "cover" | "stage";
  } = $props();

  const THICKNESS = {
    cover: "h-[clamp(4px,2.2cqw,8px)]",
    stage: "h-[clamp(4px,0.35cqw,10px)]",
  };

  let fraction = $derived.by(() => {
    const length = song?.length_nanosec;
    if (isLiveSong(song) || !length || length <= 0) return null;
    return Math.min(Math.max(positionNanosec / length, 0), 1);
  });
</script>

{#if fraction !== null}
  <div
    data-testid="song-progress-strip"
    aria-hidden="true"
    class="pointer-events-none absolute inset-x-0 bottom-0 {THICKNESS[variant]} bg-brand-main/70"
  >
    <div
      data-testid="song-progress-strip-fill"
      class="absolute inset-y-0 start-0 bg-brand-accent"
      style:width="{fraction * 100}%"
    ></div>
  </div>
{/if}
