<script lang="ts">
  /**
   * A thin, display-only progress strip for the bottom edge of the mini-player's cover art (#3222).
   * The parent frame supplies the border and clips to it; this fills its width from the inline
   * start (so right-to-left locales fill from the right).
   *
   * It draws nothing unless there is an honest fraction: live radio and streams, and songs
   * with no length, pass `lengthNanosec` as undefined or 0. It has no transition: it tracks a
   * continuously updating position, which the motion budget animates not at all, so reduced
   * motion needs no special case. It is decorative; the hover controls carry the times as text.
   */
  let {
    positionNanosec,
    lengthNanosec,
  }: { positionNanosec: number; lengthNanosec: number | null | undefined } = $props();

  let fraction = $derived(
    lengthNanosec && lengthNanosec > 0
      ? Math.min(Math.max(positionNanosec / lengthNanosec, 0), 1)
      : null,
  );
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
