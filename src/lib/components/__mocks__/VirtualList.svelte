<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    items?: any[];
    start?: number;
    end?: number;
    children?: Snippet<[{ item: any }]>;
  }

  let { items = [], start = $bindable(0), end = $bindable(0), children }: Props = $props();

  $effect(() => {
    start = 0;
    end = items.length;
  });

  export function scrollToIndex(_index: number, _options?: unknown) {}
</script>

<div data-testid="virtual-list-mock">
  {#each items as item}
    {@render children?.({ item })}
  {/each}
</div>
