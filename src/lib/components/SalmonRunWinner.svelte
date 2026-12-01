<script lang="ts">
  import type { SalmonRunWinner } from "../stores/salmonRunScore.svelte";

  let { winner }: { winner: SalmonRunWinner } = $props();
</script>

<!-- Celebration sprite rising or leaping directly above the Salmon Run scoreboard pill -->
<div
  data-testid="salmon-run-winner"
  data-winner={winner}
  aria-hidden="true"
  class="pointer-events-none absolute bottom-full left-1/2 -translate-x-1/2 mb-1 overflow-hidden h-12 w-20 flex items-end justify-center winner-fade"
>
  {#if winner === "salmon"}
    <svg
      viewBox="0 0 24 14"
      class="w-10 h-6 salmon-winner-leap drop-shadow-sm"
      shape-rendering="crispEdges"
    >
      <!-- Tail fin -->
      <rect x="19" y="3" width="3" height="2" fill="#c8281c" />
      <rect x="20" y="5" width="3" height="3" fill="#c8281c" />
      <rect x="19" y="8" width="3" height="2" fill="#c8281c" />
      <!-- Crimson spawning body -->
      <rect x="7" y="4" width="12" height="5" fill="#c8281c" />
      <rect x="9" y="3" width="8" height="1" fill="#c8281c" />
      <rect x="11" y="1" width="3" height="2" fill="#c8281c" />
      <rect x="9" y="9" width="7" height="1" fill="#c8281c" />
      <!-- Olive head -->
      <rect x="2" y="5" width="5" height="4" fill="#6f8322" />
      <rect x="4" y="4" width="3" height="1" fill="#6f8322" />
      <rect x="1" y="6" width="1" height="2" fill="#6f8322" />
      <rect x="3" y="5" width="1" height="1" fill="#182214" />
    </svg>
  {:else}
    <svg
      viewBox="0 0 20 18"
      class="w-9 h-8 bear-winner-rise drop-shadow-sm"
      shape-rendering="crispEdges"
    >
      <!-- Ears -->
      <rect x="2" y="1" width="4" height="4" fill="#7a4b2a" />
      <rect x="14" y="1" width="4" height="4" fill="#7a4b2a" />
      <!-- Head & shoulders -->
      <rect x="3" y="4" width="14" height="12" fill="#7a4b2a" />
      <rect x="1" y="12" width="18" height="6" fill="#7a4b2a" />
      <!-- Eyes -->
      <rect x="5" y="7" width="2" height="2" fill="#1c140e" />
      <rect x="13" y="7" width="2" height="2" fill="#1c140e" />
      <!-- Snout & nose -->
      <rect x="6" y="9" width="8" height="5" fill="#c99a6b" />
      <rect x="8" y="9" width="4" height="2" fill="#1c140e" />
    </svg>
  {/if}
</div>

<style>
  .winner-fade {
    animation: winner-fade 2.4s ease-out forwards;
  }

  .salmon-winner-leap {
    animation: salmon-winner-leap 1.15s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }

  .bear-winner-rise {
    animation: bear-winner-rise 0.5s cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  @keyframes winner-fade {
    0% {
      opacity: 0;
    }
    8% {
      opacity: 1;
    }
    82% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }

  @keyframes salmon-winner-leap {
    0% {
      transform: translate(12px, 18px) rotate(-18deg);
    }
    45% {
      transform: translate(0, -14px) rotate(0deg);
    }
    100% {
      transform: translate(-12px, 18px) rotate(18deg);
    }
  }

  @keyframes bear-winner-rise {
    0% {
      transform: translateY(100%);
    }
    70% {
      transform: translateY(-2px);
    }
    100% {
      transform: translateY(0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .salmon-winner-leap,
    .bear-winner-rise {
      animation: none;
    }
  }
</style>
