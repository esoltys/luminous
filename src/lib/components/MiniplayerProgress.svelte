<script lang="ts">
  import { isLiveSong, type Song } from "../types";

  /**
   * A thin, display-only progress strip for the bottom edge of the mini-player's cover art (#3222).
   * The parent frame supplies the border and clips to it; this fills its width from the inline
   * start (so right-to-left locales fill from the right).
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
    class="pointer-events-none absolute inset-x-0 bottom-0 h-[3px] bg-brand-main/70"
  >
    <div
      data-testid="miniplayer-progress-fill"
      class="absolute inset-y-0 start-0 bg-brand-accent"
      style:width="{fraction * 100}%"
    ></div>
  </div>
{/if}
