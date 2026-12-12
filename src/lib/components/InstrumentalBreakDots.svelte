<script lang="ts">
  import { LYRIC_WORD_UNSUNG, litBreakDots } from "../utils/lyricsStyle";

  interface Props {
    currentMs: number;
    startMs: number;
    nextStartMs: number | undefined;
  }

  let { currentMs, startMs, nextStartMs }: Props = $props();

  let litCount = $derived(litBreakDots(currentMs, startMs, nextStartMs));
</script>

{#each [0, 1, 2] as dotIdx (dotIdx)}
  {@const isLit = dotIdx < litCount}
  <span
    data-break-dot={dotIdx}
    data-lit={isLit ? "true" : "false"}
    class="break-dot inline-block motion-reduce:transition-none {isLit
      ? 'text-brand-text-primary opacity-100 filter drop-shadow-[0_0_6px_var(--color-brand-accent)]'
      : LYRIC_WORD_UNSUNG}"
  >
    •
  </span>
{/each}

<style>
  .break-dot {
    transition:
      color 150ms ease,
      opacity 150ms ease,
      filter 150ms ease;
  }

  @media (prefers-reduced-motion: reduce) {
    .break-dot {
      transition: none !important;
    }
  }

  :global(:root[data-reduced-motion="reduce"]) .break-dot {
    transition: none !important;
  }
</style>
