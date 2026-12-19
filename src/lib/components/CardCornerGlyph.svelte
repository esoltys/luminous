<!--
  @component
  The category glyph in the top-start corner of a playlist card cover (radio, file and warning icons). White with a drop shadow so it reads on any cover. Positions itself relative to the nearest positioned ancestor.
-->
<script lang="ts">
  import type { Component } from "svelte";

  interface Props {
    icon: Component<{ class?: string }>;
    /** Tooltip. The glyph only takes pointer events when it has one. */
    title?: string;
  }

  let { icon: Icon, title }: Props = $props();
</script>

<div
  class="absolute top-1 start-1 z-20 {title ? '' : 'pointer-events-none'}"
  {title}
  data-testid="card-corner-glyph"
>
  <Icon class="w-8 h-8 text-white drop-shadow-md" />
</div>
