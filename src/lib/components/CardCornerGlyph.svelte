<!--
  @component
  The category glyph in the top-start corner of a card cover (microphone on artists, disc on albums, the kind icon on playlists). White with a drop shadow so it reads on any cover. Positions itself relative to the nearest positioned ancestor.
-->
<script lang="ts">
  import type { Component } from "svelte";

  interface Props {
    icon: Component<{ class?: string }>;
    /** `"md"` (32px) matches the playlist covers; `"sm"` fits the 44px row-card thumbnails. */
    size?: "md" | "sm";
    /** Tooltip. The glyph only takes pointer events when it has one. */
    title?: string;
  }

  let { icon: Icon, size = "md", title }: Props = $props();
</script>

<div
  class="absolute z-20 {size === 'md' ? 'top-1 start-1' : 'top-0.5 start-0.5'} {title
    ? ''
    : 'pointer-events-none'}"
  {title}
  data-testid="card-corner-glyph"
>
  <Icon class="{size === 'md' ? 'w-8 h-8' : 'w-4 h-4'} text-white drop-shadow-md" />
</div>
