<script lang="ts">
  import { isLiveSong, type Song } from "../types";

  /**
   * A thin, display-only progress strip for the bottom edge of the mini-player's cover art (#3222).
   * The parent frame supplies the border, clips to it, and must be a size container (`@container`):
   * the strip is about 2.2% of the cover's width, from 4px in the smallest window to 8px at full
   * size. It fills its width from the inline start (so right-to-left locales fill from the right).
   *
   * It draws nothing unless there is an honest fraction: live radio and streams, and songs
   * with no length, have none. It has no transition: it tracks a continuously updating
   * position, which the motion budget animates not at all, so reduced motion needs no special
   * case. It is decorative; the hover controls carry the times as text.
   */
  let { song, positionNanosec }: { song: Song | null | undefined; positionNanosec: number } =
    $props();

  let fraction = $derived.by(() => {
    const length = song?.length_nanosec;
    if (isLiveSong(song) || !length || length <= 0) return null;
    return Math.min(Math.max(positionNanosec / length, 0), 1);
  });
</script>

{#if fraction !== null}
  <div
    data-testid="miniplayer-progress"
    aria-hidden="true"
    class="pointer-events-none absolute inset-x-0 bottom-0 h-[clamp(4px,2.2cqw,8px)] bg-brand-main/70"
  >
    <div
      data-testid="miniplayer-progress-fill"
      class="absolute inset-y-0 start-0 bg-brand-accent"
      style:width="{fraction * 100}%"
    ></div>
  </div>
{/if}
