<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    items?: any[];
    start?: number;
    end?: number;
    children?: Snippet<[{ item: any }]>;
  }

  // No fallback defaults: callers bind initially-undefined slots (e.g. `starts[column]`),
  // and Svelte 5 throws `props_invalid_value` when binding `undefined` to a defaulted `$bindable`.
  let { items = [], start = $bindable(), end = $bindable(), children }: Props = $props();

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
